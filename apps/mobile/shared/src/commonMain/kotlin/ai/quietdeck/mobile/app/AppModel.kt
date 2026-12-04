package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.DeckClient
import ai.quietdeck.mobile.core.DeckProblem
import ai.quietdeck.mobile.core.patiently
import ai.quietdeck.mobile.core.sha256
import kotlin.io.encoding.Base64
import ai.quietdeck.mobile.core.ApproveAll
import ai.quietdeck.mobile.core.ApproveReport
import ai.quietdeck.mobile.core.CardDecision
import ai.quietdeck.mobile.core.Board
import ai.quietdeck.mobile.core.Document
import ai.quietdeck.mobile.core.Inbox
import ai.quietdeck.mobile.core.Report
import ai.quietdeck.mobile.core.ReportAnswerAdd
import ai.quietdeck.mobile.core.SessionRow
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

/** Where the app is: signing in, or on a deck. */
sealed interface Screen {
    data class SignedOut(val address: String = "", val problem: String? = null, val busy: Boolean = false) : Screen

    data class OnDeck(val address: String, val demo: Boolean) : Screen
}

/** An answer waiting out its undo window, on the report of document `doc`. */
data class Pending(val doc: String, val answer: ReportAnswerAdd)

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
    private val undoMs: Long = UNDO_MS,
) {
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

    /** A short note for the person, shown as a toast: what Approve All left alone, an answer that didn't send. */
    private val _toast = MutableStateFlow<Toast?>(null)
    val toast: StateFlow<Toast?> = _toast.asStateFlow()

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

    private var client: DeckClient? = null
    private var http: HttpClient? = null
    private var listening: Job? = null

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

    /** Refetches everything a screen has asked for. */
    fun refresh() {
        for (doc in _reports.value.keys.ifEmpty { setOf(INBOX) }) refreshReport(doc)
        refreshDocuments()
        if (_board.value.value != null || _board.value.loading) refreshBoard()
        if (_sessions.value.value != null || _sessions.value.loading) refreshSessions()
    }

    fun refreshReport(doc: String) = load(doc, { _reports.value[doc] ?: Loaded() }, { v -> _reports.value = _reports.value + (doc to v) }) { it.inbox(doc) }

    fun refreshDocuments() = load("documents", { _documents.value }, { _documents.value = it }) { it.documents() }

    fun refreshBoard() = load("board", { _board.value }, { _board.value = it }) { it.board() }

    fun refreshSessions() = load("sessions", { _sessions.value }, { _sessions.value = it }) { it.sessions() }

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

    private fun <T> load(what: String, now: () -> Loaded<T>, set: (Loaded<T>) -> Unit, fetch: suspend (DeckClient) -> T) {
        val client = client ?: return
        set(now().copy(loading = true))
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
            }
            // Signed out or moved to another deck meanwhile: what came back is for the old one.
            if (this@AppModel.client === client) set(next)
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
        _approving.value = true
        scope.launch {
            try {
                // An answer in its undo window goes first, so Approve All leaves alone what it changes.
                for (key in _pending.value.filterValues { it.doc == doc }.keys) {
                    pendingJobs.remove(key)?.cancel()
                    send(key)
                }
                val done = client.approveReport(ApproveReport(report.id, report.version, inbox.timeline.map { it.id }, onScreen))
                if (done.skipped.isNotEmpty()) {
                    val n = done.skipped.size
                    note("$n left for you: ${done.skipped.first().reason}" + if (n > 1) ", and more" else "")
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
                val a = client.approveCards(ApproveAll(decisions, single = true, on_screen = decisions.map { it.card_id }))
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
            delay(undoMs)
            send(key)
        }
    }

    /** Undo on an answer still in its window: it isn't sent, and its words come back for editing. */
    fun takeBack(doc: String, control: String): String? {
        val key = "$doc/$control"
        pendingJobs.remove(key)?.cancel()
        val was = _pending.value[key] ?: return null
        _pending.value = _pending.value - key
        return was.answer.value
    }

    /** Sends a waiting answer now: its window ended, or Approve All needs it first. */
    private suspend fun send(key: String) {
        val waiting = _pending.value[key] ?: return
        pendingJobs.remove(key)
        val client = client ?: return
        try {
            client.answer(waiting.answer)
        } catch (e: CancellationException) {
            throw e
        } catch (e: DeckProblem) {
            if (e.signedOut) return signedOut()
            note(e.message ?: "That didn't send.")
        } finally {
            _pending.value = _pending.value - key
        }
        refreshReport(waiting.doc)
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
    }

    private fun open(address: String, token: String, demo: Boolean) {
        close()
        val http = if (demo) demoHttp() else phone.http()
        this.http = http
        val client = DeckClient(address, token, http)
        this.client = client
        _screen.value = Screen.OnDeck(address, demo)
        refresh()
        if (!demo) listening = scope.launch { listen(client) }
    }

    /** The event stream, opened again after it drops (1, 2, 4… up to 30 seconds), with a refresh each time it's back. */
    private suspend fun listen(client: DeckClient) {
        var wait = 1_000L
        var first = true
        while (true) {
            try {
                if (!first) refresh()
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
    private fun changed(what: String) {
        if (what in REPORT_CHANGES) for (doc in _reports.value.keys) refreshReport(doc)
        if (what in setOf("documents", "all")) refreshDocuments()
        if (what in setOf("sessions", "all")) {
            if (_board.value.value != null) refreshBoard()
            if (_sessions.value.value != null) refreshSessions()
        }
    }

    private fun signedOut() {
        close()
        phone.secrets.write(TOKEN, null)
        _screen.value = Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty(), "This phone was signed out of the deck. Sign in again.")
    }

    private fun close() {
        listening?.cancel()
        listening = null
        client = null
        http = null
        _reports.value = emptyMap()
        _documents.value = Loaded()
        _board.value = Loaded()
        _sessions.value = Loaded()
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

        private val BASE64URL = Base64.UrlSafe.withPadding(Base64.PaddingOption.ABSENT)

        /** How long an answer waits before it's sent, for Undo (the web app's five seconds). */
        const val UNDO_MS = 5_000L

        /** What changes a report (web/src/lib/events.ts's STALE). */
        val REPORT_CHANGES = setOf("cards", "timeline", "rules", "documents", "sessions", "all")
    }
}
