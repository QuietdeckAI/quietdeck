package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.DeckClient
import ai.quietdeck.mobile.core.DeckProblem
import ai.quietdeck.mobile.core.patiently
import ai.quietdeck.mobile.core.sha256
import kotlin.concurrent.Volatile
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.io.encoding.Base64
import ai.quietdeck.mobile.core.ApproveAll
import ai.quietdeck.mobile.core.ApproveReport
import ai.quietdeck.mobile.core.CardDecision
import ai.quietdeck.mobile.core.Board
import ai.quietdeck.mobile.core.Document
import ai.quietdeck.mobile.core.Inbox
import ai.quietdeck.mobile.core.PhoneInfo
import ai.quietdeck.mobile.core.Report
import ai.quietdeck.mobile.core.ReportAnswerAdd
import ai.quietdeck.mobile.core.SessionRow
import ai.quietdeck.mobile.core.Skipped
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.intOrNull
import io.ktor.client.HttpClient
import io.ktor.http.Url
import kotlin.random.Random
import kotlin.time.Clock
import kotlin.time.ExperimentalTime
import kotlin.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Where the app is: signing in, or on a deck. */
sealed interface Screen {
    data class SignedOut(val address: String = "", val problem: String? = null, val busy: Boolean = false) : Screen

    data class OnDeck(val address: String, val demo: Boolean) : Screen
}

/** An answer waiting out its undo window, on the report of document `doc`. */
data class Pending(val doc: String, val answer: ReportAnswerAdd, val queued: Boolean = false)

/** A note shown as a toast; each has its own ID, so the same words twice are two toasts. */
data class Toast(val id: Long, val text: String, val undo: (() -> Unit)? = null, val ms: Long = 4_000)

/** Something loaded from the deck: not yet, what it answered, or why it couldn't. Kept while a refresh runs. */
data class Loaded<T>(val value: T? = null, val problem: String? = null, val loading: Boolean = false)

/**
 * The app's state, the same on both platforms: whether it's signed in, the deck's client, and what the screens show.
 * Signing in opens the deck's `/phone` page in the sign-in sheet; the page hands back a one-time code, swapped here
 * for the phone's token, which is kept in the phone's secrets. Screens refresh from the deck's event stream.
 */
@OptIn(ExperimentalTime::class)
class AppModel(
    private val phone: Phone,
    private val scope: CoroutineScope,
    private val demoHttp: MakeHttp,
    /** For tests: the undo window, in place of the deck's setting. */
    private val undoMs: Long? = null,
    /**
     * Where the deck's answers are decoded and the phone's copies written: the app passes Dispatchers.Default, so a
     * large report never holds up the main thread. Tests leave it empty, to stay on their own virtual clock.
     */
    private val work: CoroutineContext = EmptyCoroutineContext,
) {
    /** One cache write at a time: two refreshes of one report would otherwise write the same file at once. */
    private val writing = Mutex()

    private val _screen = MutableStateFlow<Screen>(Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty()))
    val screen: StateFlow<Screen> = _screen.asStateFlow()

    /** Each document's report, by slug (`inbox`, `work`…), once a screen has asked for it. */
    private val _reports = MutableStateFlow<Map<String, Loaded<Inbox>>>(emptyMap())
    val reports: StateFlow<Map<String, Loaded<Inbox>>> = _reports.asStateFlow()

    /** The Inbox's report: the first document's. */
    val inbox: StateFlow<Loaded<Inbox>> = _reports.map { it[INBOX] ?: Loaded() }.stateIn(scope, SharingStarted.Eagerly, Loaded())

    private val _documents = MutableStateFlow(Loaded<List<Document>>())
    val documents: StateFlow<Loaded<List<Document>>> = _documents.asStateFlow()

    private val _board = MutableStateFlow(Loaded<Board>())
    val board: StateFlow<Loaded<Board>> = _board.asStateFlow()

    private val _sessions = MutableStateFlow(Loaded<List<SessionRow>>())
    val sessions: StateFlow<Loaded<List<SessionRow>>> = _sessions.asStateFlow()

    /** The deck's settings (Settings), whole: see [DeckClient.settings]. Asked for when Settings opens. */
    private val _deckSettings = MutableStateFlow(Loaded<JsonObject>())
    val deckSettings: StateFlow<Loaded<JsonObject>> = _deckSettings.asStateFlow()

    /** The phones signed in to the deck, this one among them (Settings). */
    private val _phones = MutableStateFlow(Loaded<List<PhoneInfo>>())
    val phones: StateFlow<Loaded<List<PhoneInfo>>> = _phones.asStateFlow()

    /** The theme chosen in Settings, kept on this phone: `system` (the phone's own), `light` or `dark`. */
    private val _theme = MutableStateFlow(phone.settings.read(THEME) ?: SYSTEM)
    val theme: StateFlow<String> = _theme.asStateFlow()

    /** A short note for the person, shown as a toast: what Approve All left alone, an answer that didn't send. */
    private val _toast = MutableStateFlow<Toast?>(null)
    val toast: StateFlow<Toast?> = _toast.asStateFlow()

    /**
     * What the outbox couldn't send (the deck refused it: the report or a card changed while it waited), in a toast
     * that stays until the person taps it, above the ordinary one, so nothing they did vanishes unseen.
     */
    private val _notSent = MutableStateFlow<Toast?>(null)
    val notSent: StateFlow<Toast?> = _notSent.asStateFlow()

    /** An Approve All being sent (from the tap until the deck answers): the bar shows it's busy. */
    private val _approving = MutableStateFlow(false)
    val approving: StateFlow<Boolean> = _approving.asStateFlow()

    /**
     * Answers in their undo window, by `doc/control`: sent when it ends, or at once when Approve All is pressed, and
     * taken back with Undo until then (the web app's useUndoWindow).
     */
    private val _loads = MutableStateFlow(0)

    /** Something being fetched from the deck in the background: the small spinner beside the menu. */
    val busy: StateFlow<Boolean> = _loads.map { it > 0 }.stateIn(scope, SharingStarted.Eagerly, false)

    private val _pending = MutableStateFlow<Map<String, Pending>>(emptyMap())
    val pending: StateFlow<Map<String, Pending>> = _pending.asStateFlow()
    private val pendingJobs = mutableMapOf<String, Job>()

    /**
     * What the person did while the deck couldn't be reached, oldest first: sent in order when it answers again
     * (app/Keeping.kt). Answers in it also stay in [pending], marked `queued`, so their item says "Will send".
     */
    private val _outbox = MutableStateFlow<List<Outgoing>>(emptyList())
    val outbox: StateFlow<List<Outgoing>> = _outbox.asStateFlow()
    private var outboxFile: OutboxFile? = null
    private var draining: Job? = null
    private val leftAlone = mutableMapOf<Long, List<Skipped>>()
    private var outgoing = 0L

    /** What the deck last showed, on the phone: a tab opens with it while a fresh copy comes. */
    private var cache: Cache? = null

    /** Read off the main thread too, by a cache write checking it still belongs to this deck. */
    @Volatile
    private var client: DeckClient? = null
    private var http: HttpClient? = null
    private var listening: Job? = null

    /**
     * Kinds of change the event stream reported that haven't been refreshed yet, and the job refreshing them: a burst
     * of events (60 agents posting their status) becomes one pass, at most every [EVENT_GAP_MS], not a refetch of every
     * report per event, which kept the main thread busy re-rendering (Nathan, 6 Dec 2026: "the main thread just keeps
     * freezing very regularly").
     */
    private val stale = mutableSetOf<String>()
    private var flushing: Job? = null

    /** What's being fetched now, by key, and whether another fetch was asked for meanwhile (one runs after it). */
    private val inFlight = mutableMapOf<String, Fetching>()

    /** One fetch under way; `again`: asked for once more meanwhile. Its own object, so a fetch for a deck signed out of
     * since can't clear the entry of the next deck's fetch with the same key. */
    private class Fetching {
        var again = false
    }

    /** Opens on the deck the phone signed in to last, if it still has its token. */
    fun start() {
        val address = phone.settings.read(ADDRESS) ?: return
        val token = phone.secrets.read(TOKEN) ?: return
        open(address, token, demo = false)
    }

    fun demo() = open(DEMO_ADDRESS, "qdp_demo", demo = true)

    /** Signs this phone in to the deck at `typed`, through its `/phone` page in the sign-in sheet. */
    fun signIn(typed: String) {
        val address = DeckClient.address(typed)
        if (address == null) {
            _screen.value = Screen.SignedOut(typed, "Type your deck's address, like deck.example.com.")
            return
        }
        _screen.value = Screen.SignedOut(typed, busy = true)
        scope.launch {
            val problem = try {
                // Only a Quietdeck deck gets the sign-in sheet: another service at that address would sign in there.
                // The first request may wait on iOS's Local Network prompt (patiently).
                val identity = phone.http().let { http ->
                    try {
                        patiently { DeckClient(address, null, http).identify() }
                    } finally {
                        http.close()
                    }
                }
                val state = Random.nextBytes(24).joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
                // PKCE: the code the page hands back works only with this verifier, which never leaves the app.
                val verifier = BASE64URL.encode(Random.nextBytes(48))
                val challenge = BASE64URL.encode(sha256(verifier.encodeToByteArray()))
                val page = identity.phone_signin.takeIf { it.startsWith("/") && !it.startsWith("//") } ?: "/phone"
                val back = phone.sheet.authenticate("$address$page?state=$state&code_challenge=$challenge", SCHEME)
                if (back == null) {
                    null
                } else {
                    val url = Url(back)
                    val code = url.parameters["code"]
                    if (url.parameters["state"] != state || code.isNullOrEmpty()) {
                        "That sign-in didn't come from this app. Try again."
                    } else {
                        val http = phone.http()
                        val token = try {
                            patiently { DeckClient(address, null, http).phoneToken(code, phone.name.take(60).ifBlank { "Phone" }, verifier) }.token
                        } finally {
                            http.close()
                        }
                        phone.settings.write(ADDRESS, address)
                        phone.secrets.write(TOKEN, token)
                        open(address, token, demo = false)
                        return@launch
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                e.message
            } catch (e: SignInProblem) {
                e.message
            } catch (e: Exception) {
                println("Quietdeck: sign-in failed: $e")
                "Sign-in didn't finish. Try again."
            }
            _screen.value = Screen.SignedOut(typed, problem)
        }
    }

    fun signOut() {
        val was = client
        val wasHttp = http
        val demo = (screen.value as? Screen.OnDeck)?.demo == true
        close()
        if (!demo) {
            phone.secrets.write(TOKEN, null)
            forget()
            scope.launch {
                try {
                    was?.signOut()
                } catch (_: Exception) {
                }
                wasHttp?.close()
            }
        } else {
            wasHttp?.close()
        }
        _screen.value = Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty())
    }

    /**
     * Refetches everything every tab shows, whether or not it's on screen: switching tabs never waits for the deck.
     * Each document's report comes too, once the list of documents is in ([refreshDocuments]).
     */
    fun refresh() {
        for (doc in _reports.value.keys + INBOX + documentSlugs()) refreshReport(doc, shown = false)
        refreshDocuments(shown = false)
        // The undo window answers wait for is the deck's setting.
        load("settings", { _deckSettings.value }, { _deckSettings.value = it }, {}, shown = false) { it.settings() }
        refreshBoard(shown = false)
        refreshSessions(shown = false)
    }

    private fun documentSlugs() = _documents.value.value.orEmpty().map { it.slug }

    /** `shown`: the person asked (pull to refresh), so the list shows it's loading; a background refresh doesn't. */
    fun refreshReport(doc: String, shown: Boolean = true) = load(
        doc,
        { _reports.value[doc] ?: Loaded() },
        { v -> _reports.value = _reports.value + (doc to v) },
        { cache?.write(Cache.REPORT + doc, Inbox.serializer(), it) },
        shown = shown,
    ) { it.inbox(doc) }

    /** The deck's documents, then the report of each one not loaded yet, so every tab is ready before it's opened. */
    fun refreshDocuments(shown: Boolean = true) = load(
        "documents",
        { _documents.value },
        { _documents.value = it },
        { cache?.write(DOCUMENTS, DOCUMENT_LIST, it) },
        then = { docs -> docs.forEach { want(it.slug) } },
        shown = shown,
    ) { it.documents() }

    fun refreshBoard(shown: Boolean = true) =
        load("board", { _board.value }, { _board.value = it }, { cache?.write(BOARD, Board.serializer(), it) }, shown = shown) { it.board() }

    fun refreshSessions(shown: Boolean = true) =
        load("sessions", { _sessions.value }, { _sessions.value = it }, { cache?.write(SESSIONS, SESSION_LIST, it) }, shown = shown) { it.sessions() }

    /** Settings opening: the deck's settings and its phones, fetched each time, since another device may change them. */
    fun refreshSettings() {
        load("settings", { _deckSettings.value }, { _deckSettings.value = it }, {}) { it.settings() }
        load("phones", { _phones.value }, { _phones.value = it }, {}) { it.phones() }
    }

    fun setTheme(theme: String) {
        phone.settings.write(THEME, theme.takeUnless { it == SYSTEM })
        _theme.value = theme
    }

    /**
     * The undo window of Approve All and a card's own Approve, on the deck (the web app's Settings, Approving). Shown at
     * once; put back, with a note, if the deck refuses it.
     */
    fun setUndoSeconds(seconds: Int) {
        val client = client ?: return
        val was = _deckSettings.value.value ?: return
        val next = JsonObject(was + (UNDO_SECONDS to JsonPrimitive(seconds)))
        _deckSettings.value = _deckSettings.value.copy(value = next)
        scope.launch {
            try {
                val saved = client.saveSettings(next)
                if (this@AppModel.client === client) _deckSettings.value = Loaded(saved)
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                if (this@AppModel.client !== client) return@launch
                _deckSettings.value = _deckSettings.value.copy(value = was)
                note("The undo window didn't change: ${e.message}")
            }
        }
    }

    /** Signs a phone out of the deck. This phone is signed out as Sign out does; another is taken off the list. */
    fun removePhone(id: Long) {
        val client = client ?: return
        val phones = _phones.value.value ?: return
        val gone = phones.firstOrNull { p -> p.id == id } ?: return
        if (gone.this_device) return signOut()
        scope.launch {
            try {
                client.removePhone(id)
                if (this@AppModel.client !== client) return@launch
                _phones.value = _phones.value.copy(value = _phones.value.value?.filter { p -> p.id != id })
                note("Signed out: ${gone.name}")
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                if (this@AppModel.client === client) note("${gone.name} is still signed in: ${e.message}")
            }
        }
    }

    /** A screen showing `doc` asks for it once: the first time loads it, later times keep what's there. */
    fun want(doc: String) {
        if (doc !in _reports.value) refreshReport(doc)
    }

    fun wantBoard() {
        if (_board.value.value == null && !_board.value.loading) refreshBoard()
    }

    fun wantSessions() {
        if (_sessions.value.value == null && !_sessions.value.loading) refreshSessions()
    }

    private fun <T> load(
        what: String,
        now: () -> Loaded<T>,
        set: (Loaded<T>) -> Unit,
        keep: (T) -> Unit,
        then: (T) -> Unit = {},
        shown: Boolean = true,
        fetch: suspend (DeckClient) -> T,
    ) {
        val client = client ?: return
        // A list shows it's loading when the person asked, or when it has nothing to show yet; a background refresh
        // changes nothing on screen until something new arrives.
        val showing = shown || now().value == null
        if (showing && !now().loading) set(now().copy(loading = true))
        // One fetch per key at a time: asked again meanwhile, it runs once more after this one (its answer is newer).
        inFlight[what]?.let {
            it.again = true
            return
        }
        val mine = Fetching().also { inFlight[what] = it }
        _loads.update { it + 1 }
        scope.launch {
            val next = try {
                Loaded(fetch(client))
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                Loaded(now().value, e.message)
            } finally {
                _loads.update { it - 1 }
                if (inFlight[what] === mine) inFlight.remove(what)
            }
            // Signed out or moved to another deck meanwhile: what came back is for the old one.
            if (this@AppModel.client !== client) return@launch
            // The same as on screen (most refreshes): nothing is set, so nothing recomposes. Compared off the main thread.
            val current = now()
            val same = withContext(work) { next.value == current.value && next.problem == current.problem }
            if (!same) set(next) else if (current.loading) set(current.copy(loading = false))
            if (mine.again) load(what, now, set, keep, then, shown = false, fetch)
            val value = next.value.takeIf { next.problem == null } ?: return@launch
            then(value)
            if (same) return@launch
            // The phone's copy, written off the main thread, unless the phone signed out or moved deck meanwhile.
            withContext(work) { writing.withLock { if (this@AppModel.client === client) keep(value) } }
        }
    }

    /**
     * Approve All on a report: the deck approves the cards of every default the person didn't change. `onScreen` is the
     * cards whose default was on screen at the tap, which settle in a second instead of five.
     */
    fun approveAll(doc: String, onScreen: List<Long>) {
        val client = client ?: return
        val inbox = _reports.value[doc]?.value ?: return
        val report = inbox.report ?: return
        if (_approving.value) return
        // Already waiting to send for this report: once is enough.
        if (_outbox.value.any { it.doc == doc && it.report?.report_version == report.version }) return note("Will send when the deck answers.")
        _approving.value = true
        scope.launch {
            try {
                // An answer in its undo window goes first, so Approve All leaves alone what it changes.
                for (key in _pending.value.filterValues { it.doc == doc }.keys) {
                    pendingJobs.remove(key)?.cancel()
                    send(key)
                }
                val approve = ApproveReport(report.id, report.version, inbox.timeline.map { it.id }, onScreen)
                val item = Outgoing(++outgoing, doc, "Approve All", report = approve)
                // Behind what's already waiting to send, in order.
                if (_outbox.value.isNotEmpty()) return@launch queue(item)
                try {
                    approved(client.approveReport(approve).skipped)
                } catch (e: DeckProblem) {
                    if (!retryable(e)) throw e
                    return@launch queue(item)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                note(e.message ?: "Approve All didn't go through.")
            } finally {
                _approving.value = false
            }
            refreshReport(doc)
        }
    }

    /**
     * A card's own Approve (a default's, or an item's in Focus): the cards still open, sent `single` with all of them
     * on screen, so they settle in a second. The toast offers Undo while the deck holds them.
     */
    fun approveCards(doc: String, ids: List<Long>, label: String, done: (Boolean) -> Unit = {}) {
        val client = client ?: return
        val inbox = _reports.value[doc]?.value ?: return
        val decisions = ids.mapNotNull { inbox.cardsById[it] }
            .filter { it.state == "open" || it.state == "handed_off" }
            .map { c -> if (c.section == "suggestion") CardDecision(c.id, c.version, "edit", c.actions) else CardDecision(c.id, c.version, "approve") }
        if (decisions.isEmpty()) return done(false)
        scope.launch {
            var ok = false
            try {
                val approve = ApproveAll(decisions, single = true, on_screen = decisions.map { it.card_id })
                val item = Outgoing(++outgoing, doc, label, cards = approve)
                val a = try {
                    if (_outbox.value.isNotEmpty()) null else client.approveCards(approve)
                } catch (e: DeckProblem) {
                    if (!retryable(e)) throw e
                    null
                }
                if (a == null) {
                    queue(item)
                    return@launch done(true)
                }
                if (a.skipped.isNotEmpty()) note("Left alone: ${a.skipped.map { it.reason }.distinct().joinToString("; ")}")
                if (a.cards.isNotEmpty()) {
                    ok = true
                    // Undo is offered while the deck holds them (the web app's Focus toast).
                    val left = runCatching { Instant.parse(a.release_at).toEpochMilliseconds() - Clock.System.now().toEpochMilliseconds() }.getOrDefault(4_000)
                    _toast.value = Toast(++toasts, label, undo = { undo(doc, a.batch) }, ms = left.coerceIn(1_500, 6_000))
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                note(e.message ?: "That didn't go through.")
            }
            done(ok)
            refreshReport(doc)
        }
    }

    fun undo(doc: String, batch: String) = act(doc, "Undo didn't go through.") { it.undo(batch) }

    fun stop(doc: String) = act(doc, "Stop didn't go through.") { it.stop() }

    /** Sends an answer after the undo window; Undo ([takeBack]) cancels it meanwhile. */
    fun answer(doc: String, report: Report, control: String, kind: String, about: String, value: String, cards: String? = null) {
        val key = "$doc/$control"
        pendingJobs.remove(key)?.cancel()
        val add = ReportAnswerAdd(report.id, report.version, control, kind, about, value, cards)
        _pending.value = _pending.value + (key to Pending(doc, add))
        pendingJobs[key] = scope.launch {
            // The deck's undo window, as the web app's useUndoWindow waits.
            delay(undoMs ?: (_deckSettings.value.value.undoSeconds * 1_000L))
            send(key)
        }
    }

    /** Undo on an answer still in its window: it isn't sent, and its words come back for editing. */
    fun takeBack(doc: String, control: String): String? {
        val key = "$doc/$control"
        pendingJobs.remove(key)?.cancel()
        val was = _pending.value[key] ?: return null
        _pending.value = _pending.value - key
        if (was.queued) {
            val next = _outbox.value.filterNot { it.answer == was.answer && it.doc == doc }
            outboxFile?.write(next)
            _outbox.value = next
        }
        return was.answer.value
    }

    /** Sends a waiting answer now: its window ended, or Approve All needs it first. */
    private suspend fun send(key: String) {
        val waiting = _pending.value[key]?.takeIf { !it.queued } ?: return
        pendingJobs.remove(key)
        val client = client ?: return
        val item = Outgoing(++outgoing, waiting.doc, waiting.answer.value, answer = waiting.answer)
        if (_outbox.value.isNotEmpty()) return queue(item)
        try {
            client.answer(waiting.answer)
        } catch (e: CancellationException) {
            throw e
        } catch (e: DeckProblem) {
            if (e.signedOut) return signedOut()
            if (retryable(e)) return queue(item)
            note(e.message ?: "That didn't send.")
        }
        _pending.value = _pending.value - key
        refreshReport(waiting.doc)
    }

    /** What Approve All left alone, said in a toast. */
    private fun approved(skipped: List<Skipped>) {
        if (skipped.isEmpty()) return
        val n = skipped.size
        note("$n left for you: ${skipped.first().reason}" + if (n > 1) ", and more" else "")
    }

    /** No answer from the deck (no connection, the deck restarting): what was sent goes in the outbox. */
    private fun retryable(e: DeckProblem) = e.status == 0 || e.status in setOf(502, 503, 504)

    /** Into the outbox, saved, to send when the deck answers; a queued answer stays on its item as "Will send". */
    private fun queue(item: Outgoing) {
        // Saved and on its item before the outbox shows it, so whoever sees the outbox sees all of it.
        val next = _outbox.value + item
        outboxFile?.write(next)
        item.answer?.let { a -> _pending.value = _pending.value + ("${item.doc}/${a.control}" to Pending(item.doc, a, queued = true)) }
        _outbox.value = next
        if (_outbox.value.size == 1) note("Will send when the deck answers.")
        drain(after = 3_000)
    }

    /**
     * Sends the outbox, oldest first, one at a time: each is removed (and the outbox saved) once the deck has answered
     * it. With no answer it waits (5 seconds, doubling to a minute) and tries again; the event stream coming back sends
     * at once. The deck refusing one (a report that moved on) drops it with a toast.
     */
    private fun drain(after: Long = 0, now: Boolean = false) {
        if (now) draining?.cancel() else if (draining?.isActive == true) return
        val client = client ?: return
        if (_outbox.value.isEmpty()) return
        draining = scope.launch {
            delay(after)
            var wait = 5_000L
            while (true) {
                val item = _outbox.value.firstOrNull() ?: break
                val problem = try {
                    when {
                        item.answer != null -> client.answer(item.answer)
                        item.report != null -> approved(client.approveReport(item.report).skipped)
                        item.cards != null -> client.approveCards(item.cards).skipped.let { s ->
                            if (s.isNotEmpty()) leftAlone[item.id] = s
                        }
                    }
                    null
                } catch (e: CancellationException) {
                    throw e
                } catch (e: DeckProblem) {
                    e
                }
                if (this@AppModel.client !== client) return@launch
                if (problem != null && problem.signedOut) return@launch signedOut()
                // A card left alone was approved by nobody: say so, as for a refusal.
                val left = if (problem == null) leftAlone[item.id] else null
                leftAlone.remove(item.id)
                if (problem != null && retryable(problem)) {
                    delay(wait)
                    wait = (wait * 2).coerceAtMost(60_000L)
                    continue
                }
                val next = _outbox.value.filterNot { it.id == item.id }
                outboxFile?.write(next)
                item.answer?.let { a -> _pending.value = _pending.value - "${item.doc}/${a.control}" }
                _outbox.value = next
                if (problem != null) {
                    val why = if (problem.status == 409) "The report changed while it waited: read it again." else problem.message.orEmpty()
                    notSent("Not sent: ${item.label}. $why")
                } else if (left != null) {
                    val changed = left.any { it.reason.startsWith("changed") }
                    val why = if (changed) "It changed while it waited: read it again." else left.map { it.reason }.distinct().joinToString("; ")
                    notSent("Not approved: ${item.label}. $why")
                }
                refreshReport(item.doc)
            }
        }
    }

    private fun act(doc: String, failed: String, work: suspend (DeckClient) -> Unit) {
        val client = client ?: return
        scope.launch {
            try {
                work(client)
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                note(e.message ?: failed)
            }
            refreshReport(doc)
        }
    }

    private var toasts = 0L

    fun note(text: String) {
        _toast.value = Toast(++toasts, text)
    }

    fun dismiss(toast: Toast) {
        if (_toast.value == toast) _toast.value = null
        if (_notSent.value == toast) _notSent.value = null
    }

    /** One more line for the not-sent toast, which keeps the ones before until it's tapped away. */
    private fun notSent(line: String) {
        val was = _notSent.value?.text
        _notSent.value = Toast(++toasts, if (was == null) line else "$was\n$line", ms = STICKY)
    }

    private fun open(address: String, token: String, demo: Boolean) {
        close()
        val http = if (demo) demoHttp() else phone.http()
        this.http = http
        val client = DeckClient(address, token, http, decode = work)
        this.client = client
        // What the deck showed last time, at once; the refresh below replaces it. The demo deck keeps nothing.
        val folder = if (demo) MemoryFolder() else phone.files
        val cache = Cache(folder, address).also { this.cache = it }
        _documents.value = Loaded(cache.read(DOCUMENTS, DOCUMENT_LIST))
        _board.value = Loaded(cache.read(BOARD, Board.serializer()))
        _sessions.value = Loaded(cache.read(SESSIONS, SESSION_LIST))
        _reports.value = cache.reports().mapNotNull { doc -> cache.read(Cache.REPORT + doc, Inbox.serializer())?.let { doc to Loaded(it) } }.toMap()
        val outbox = OutboxFile(folder, address).also { outboxFile = it }
        _outbox.value = outbox.read()
        outgoing = _outbox.value.maxOfOrNull { it.id } ?: 0L
        _pending.value = _outbox.value.mapNotNull { o -> o.answer?.let { "${o.doc}/${it.control}" to Pending(o.doc, it, queued = true) } }.toMap()
        _screen.value = Screen.OnDeck(address, demo)
        refresh()
        drain()
        if (!demo) listening = scope.launch { listen(client) }
    }

    /** The event stream, opened again after it drops (1, 2, 4… up to 30 seconds), with a refresh each time it's back. */
    private suspend fun listen(client: DeckClient) {
        var wait = 1_000L
        var first = true
        while (true) {
            try {
                if (!first) {
                    refresh()
                    drain(now = true)
                }
                first = false
                client.events().collect { what ->
                    wait = 1_000L
                    changed(what)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return signedOut()
            } catch (_: Exception) {
            }
            delay(wait)
            wait = (wait * 2).coerceAtMost(30_000L)
        }
    }

    /** What each kind of change makes stale (web/src/lib/events.ts's STALE). */
    internal fun changed(what: String) {
        stale += what
        if (flushing?.isActive == true) return
        flushing = scope.launch {
            delay(EVENT_SETTLE_MS)
            while (stale.isNotEmpty()) {
                val kinds = stale.toSet()
                stale.clear()
                refreshFor(kinds)
                // Events meanwhile wait for the next pass.
                delay(EVENT_GAP_MS)
            }
        }
    }

    private fun refreshFor(kinds: Set<String>) {
        if (kinds.any { it in REPORT_CHANGES }) for (doc in _reports.value.keys) refreshReport(doc, shown = false)
        if (kinds.any { it in setOf("documents", "all") }) refreshDocuments(shown = false)
        if (kinds.any { it in setOf("settings", "all") }) {
            load("settings", { _deckSettings.value }, { _deckSettings.value = it }, {}, shown = false) { it.settings() }
        }
        if (kinds.any { it in setOf("sessions", "all") }) {
            refreshBoard(shown = false)
            refreshSessions(shown = false)
        }
    }

    private fun signedOut() {
        close()
        phone.secrets.write(TOKEN, null)
        forget()
        _screen.value = Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty(), "This phone was signed out of the deck. Sign in again.")
    }

    /** Stops talking to the deck and keeps what's on the phone, as the app closing does (tests). */
    internal fun closeForTests() = close()

    /** Signed out: nothing the deck showed stays on the phone, and the outbox can't be sent any more. */
    private fun forget() {
        Cache.clear(phone.files)
        phone.files.remove(OutboxFile.FILE)
        // A copy being written off the main thread as the phone signed out can land after that: clear again once it has
        // (writes take the same lock, and check the client, which close() has already let go of).
        scope.launch(work) { writing.withLock { Cache.clear(phone.files) } }
    }

    private fun close() {
        listening?.cancel()
        listening = null
        flushing?.cancel()
        flushing = null
        stale.clear()
        inFlight.clear()
        draining?.cancel()
        draining = null
        _outbox.value = emptyList()
        _notSent.value = null
        leftAlone.clear()
        outboxFile = null
        cache = null
        client = null
        http = null
        _reports.value = emptyMap()
        _documents.value = Loaded()
        _board.value = Loaded()
        _sessions.value = Loaded()
        _deckSettings.value = Loaded()
        _phones.value = Loaded()
        _approving.value = false
        pendingJobs.values.forEach { it.cancel() }
        pendingJobs.clear()
        _pending.value = emptyMap()
    }

    companion object {
        const val SCHEME = "ai.quietdeck.app"
        const val ADDRESS = "deck"
        const val TOKEN = "token"
        const val DEMO_ADDRESS = "https://demo.quietdeck.invalid"

        const val INBOX = "inbox"

        /** The theme, in the phone's settings; its values. */
        const val THEME = "theme"
        const val SYSTEM = "system"
        const val LIGHT = "light"
        const val DARK = "dark"

        /** The deck setting for the undo window, and the choices the web app offers. */
        const val UNDO_SECONDS = "undo_seconds"
        val UNDO_CHOICES = listOf(0, 1, 2, 3, 5, 10, 15, 30, 60)

        private const val DOCUMENTS = "documents"
        private const val BOARD = "board"
        private const val SESSIONS = "sessions"
        private val DOCUMENT_LIST = ListSerializer(Document.serializer())
        private val SESSION_LIST = ListSerializer(SessionRow.serializer())

        private val BASE64URL = Base64.UrlSafe.withPadding(Base64.PaddingOption.ABSENT)

        /** The undo window until the deck's settings have come: the web app's (web/src/components/Report.tsx). */
        const val UNDO_SECONDS_BEFORE = 3

        /** A toast that stays until it's tapped. */
        const val STICKY = Long.MAX_VALUE

        /** What changes a report (web/src/lib/events.ts's STALE). */
        /** A burst of events settles this long before its refresh, and passes are at least [EVENT_GAP_MS] apart. */
        const val EVENT_SETTLE_MS = 300L
        const val EVENT_GAP_MS = 2_000L
        val REPORT_CHANGES = setOf("cards", "timeline", "rules", "documents", "sessions", "all")
    }
}

/** The undo window the deck's settings say, in seconds (3 until they've come, as the web app has it). */
val JsonObject?.undoSeconds: Int get() = (this?.get(AppModel.UNDO_SECONDS) as? JsonPrimitive)?.intOrNull ?: AppModel.UNDO_SECONDS_BEFORE
