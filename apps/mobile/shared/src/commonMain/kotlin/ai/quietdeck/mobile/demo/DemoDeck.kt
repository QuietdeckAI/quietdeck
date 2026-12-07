package ai.quietdeck.mobile.demo

import ai.quietdeck.mobile.app.deckDefaults
import ai.quietdeck.mobile.core.ApiError
import ai.quietdeck.mobile.core.ApproveAll
import ai.quietdeck.mobile.core.ApproveReport
import ai.quietdeck.mobile.core.Approving
import ai.quietdeck.mobile.core.Block
import ai.quietdeck.mobile.core.Board
import ai.quietdeck.mobile.core.DeckIdentity
import ai.quietdeck.mobile.core.BoardRow
import ai.quietdeck.mobile.core.Document
import ai.quietdeck.mobile.core.ReportAnswerAdd
import ai.quietdeck.mobile.core.ReportText
import ai.quietdeck.mobile.core.SessionRow
import ai.quietdeck.mobile.core.Skipped
import ai.quietdeck.mobile.core.StopResult
import ai.quietdeck.mobile.core.Tag
import io.ktor.http.content.TextContent
import kotlin.time.Clock
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.ExperimentalTime
import kotlin.time.Instant
import kotlinx.coroutines.awaitCancellation
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import ai.quietdeck.mobile.core.AuthState
import ai.quietdeck.mobile.core.Card
import ai.quietdeck.mobile.core.DeckJson
import ai.quietdeck.mobile.core.Fact
import ai.quietdeck.mobile.core.Inbox
import ai.quietdeck.mobile.core.PhoneInfo
import io.ktor.http.HttpMethod
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.add
import ai.quietdeck.mobile.core.Report
import ai.quietdeck.mobile.core.ReportAnswer
import ai.quietdeck.mobile.core.Sender
import ai.quietdeck.mobile.core.SessionRef
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf

/**
 * A made-up deck, answered inside the app: for "Look around a demo deck" on the sign-in screen, the screenshots and
 * the tests. Its people, mail and companies are invented. It answers the v1 API's paths the phone reads, through
 * Ktor's mock engine, so the app decodes the same JSON it gets from a real deck.
 */
@OptIn(ExperimentalTime::class)
object DemoDeck {
    /** One demo deck's state: what Approve All, Undo and answers changed, kept while the app runs. */
    private class State {
        var inbox = DemoDeck.inbox
        var work = DemoDeck.work
        var nextAnswer = 100L
        var batches = 0
        var revised = false

        // Settings as a deck has them, with one the phone doesn't show, which must come back untouched.
        var settings: JsonObject = buildJsonObject {
            put("undo_seconds", 5)
            put("show_pending_count", true)
            put("report", true)
            putJsonArray("chat_shortcuts") { add("Just archive and nothing else") }
        }
        // Times counted back from now, so "last used" reads the same in every screenshot.
        var phones = Clock.System.now().let { now ->
            listOf(
                PhoneInfo(1, "This iPhone", (now - (3 * 24 * 60).minutes).toString(), now.toString(), this_device = true),
                PhoneInfo(2, "Pixel 9", (now - (15 * 24 * 60).minutes).toString(), (now - (2 * 24 * 60).minutes).toString()),
            )
        }
    }

    /** Both reports and every card as the agents changing them would leave them: one version newer each. */
    private fun revise(inbox: Inbox): Inbox {
        fun newer(cards: List<Card>) = cards.map { it.copy(version = it.version + 1) }
        return inbox.copy(
            report = inbox.report?.let { it.copy(version = it.version + 1) },
            actions = newer(inbox.actions),
            suggestions = newer(inbox.suggestions),
            archive_list = newer(inbox.archive_list),
            sent = newer(inbox.sent),
        )
    }

    /**
     * The demo deck's client. For tests: `offline` makes every request fail as a phone with no connection does, and
     * `revised` has the agents change the reports and cards once (each a version newer), as the deck checks versions.
     */
    fun http(offline: () -> Boolean = { false }, revised: () -> Boolean = { false }): HttpClient {
        val state = State()
        return HttpClient(MockEngine { request ->
            if (offline()) throw IllegalStateException("The Internet connection appears to be offline.")
            if (revised() && !state.revised) {
                state.revised = true
                state.inbox = revise(state.inbox)
                state.work = revise(state.work)
            }
            val path = request.url.encodedPath.removePrefix("/api/v1")
            val json = headersOf(HttpHeaders.ContentType, "application/json")
            fun <T> ok(serializer: KSerializer<T>, value: T) = respond(DeckJson.encodeToString(serializer, value), headers = json)
            fun body() = (request.body as? TextContent)?.text.orEmpty()
            settle(state)
            when (if (path.startsWith("/phones/")) "/phones/{id}" else path) {
                "/settings" -> {
                    if (request.method == HttpMethod.Put) state.settings = DeckJson.decodeFromString(JsonObject.serializer(), body())
                    ok(JsonObject.serializer(), state.settings)
                }
                "/phones" -> ok(ListSerializer(PhoneInfo.serializer()), state.phones)
                "/phones/{id}" -> {
                    val id = path.substringAfterLast('/').toLongOrNull()
                    state.phones = state.phones.filter { it.id != id }
                    respond("null", headers = json)
                }
                // Open, and quiet, as a deck's event stream is while nothing changes. The app's demo never asks;
                // a test's signed-in model does, and a refusal would have it retrying (1 s, 2 s, 4 s…) throughout.
                "/events" -> awaitCancellation()
                "/.well-known/quietdeck" -> ok(DeckIdentity.serializer(), DeckIdentity("quietdeck", "demo", "1.16.0"))
                "/auth/state" -> ok(AuthState.serializer(), AuthState(signed_in = true))
                "/auth/logout" -> ok(AuthState.serializer(), AuthState(signed_in = false))
                "/inbox" -> ok(Inbox.serializer(), if (request.url.parameters["doc"] == "work") state.work else state.inbox)
                "/documents" -> ok(ListSerializer(Document.serializer()), documents)
                "/board" -> ok(Board.serializer(), board())
                "/sessions" -> ok(ListSerializer(SessionRow.serializer()), sessions())
                "/report/approve" -> {
                    val req = DeckJson.decodeFromString(ApproveReport.serializer(), body())
                    val which = if (req.report_id == state.work.report?.id) state.work else state.inbox
                    // As the deck does: Approve All approves only the report the person saw.
                    if (req.report_version != which.report?.version) {
                        return@MockEngine respond(
                            DeckJson.encodeToString(ApiError.serializer(), ApiError("the report changed (version ${which.report?.version} is newer than the ${req.report_version} on screen): read it, then approve")),
                            HttpStatusCode.Conflict,
                            json,
                        )
                    }
                    val cards = defaults(which).filter { it !in which.finished_cards }
                    val wait = if (cards.isNotEmpty() && cards.all { it in req.on_screen }) 1 else 5
                    val approving = Approving("demo-${++state.batches}", (Clock.System.now() + wait.seconds).toString(), cards)
                    if (which === state.work) state.work = which.copy(approving = approving) else state.inbox = which.copy(approving = approving)
                    ok(Approving.serializer(), approving)
                }
                "/decisions/approve-all" -> {
                    val req = DeckJson.decodeFromString(ApproveAll.serializer(), body())
                    val ids = req.cards.map { it.card_id }
                    val work = ids.any { it in state.work.cardsById }
                    val which = if (work) state.work else state.inbox
                    // As the deck does: a card that changed since it was on screen is left alone.
                    val stale = req.cards.filter { d -> which.cardsById[d.card_id]?.version.let { it != null && it != d.version } }
                    val skipped = stale.map { d -> Skipped(d.card_id, "changed: version ${which.cardsById[d.card_id]?.version} is newer than the one on screen") }
                    val cards = ids.filter { it !in which.finished_cards && stale.none { d -> d.card_id == it } }
                    val wait = if (cards.all { it in req.on_screen.orEmpty() }) 1 else 5
                    val approving = Approving("demo-${++state.batches}", (Clock.System.now() + wait.seconds).toString(), cards, skipped)
                    if (cards.isEmpty()) return@MockEngine ok(Approving.serializer(), approving)
                    if (work) state.work = which.copy(approving = approving) else state.inbox = which.copy(approving = approving)
                    ok(Approving.serializer(), approving)
                }
                "/decisions/undo" -> {
                    state.inbox = state.inbox.copy(approving = null)
                    state.work = state.work.copy(approving = null)
                    respond("null", headers = json)
                }
                "/decisions/stop" -> ok(StopResult.serializer(), StopResult())
                "/report/answers" -> {
                    val add = DeckJson.decodeFromString(ReportAnswerAdd.serializer(), body())
                    val answer = ReportAnswer(++state.nextAnswer, add.report_version, add.control, add.kind, add.about, add.value, AT, cards = add.cards)
                    val work = add.report_id == state.work.report?.id
                    val which = if (work) state.work else state.inbox
                    val report = which.report!!.copy(answers = which.report.answers + answer)
                    if (work) state.work = which.copy(report = report) else state.inbox = which.copy(report = report)
                    ok(Report.serializer(), report)
                }
                else -> respond(
                    DeckJson.encodeToString(ApiError.serializer(), ApiError("the demo deck doesn't answer $path")),
                    HttpStatusCode.NotFound,
                    json,
                )
            }
        }) { deckDefaults() }
    }

    /** An Approve All whose window has ended: its cards are done. */
    private fun settle(state: State) {
        val now = Clock.System.now()
        fun done(inbox: Inbox): Inbox {
            val a = inbox.approving ?: return inbox
            if (Instant.parse(a.release_at) > now) return inbox
            return inbox.copy(approving = null, finished_cards = inbox.finished_cards + a.cards)
        }
        state.inbox = done(state.inbox)
        state.work = done(state.work)
    }

    /** The cards of a report's defaults that the person didn't change. */
    private fun defaults(inbox: Inbox): List<Long> {
        val report = inbox.report ?: return emptyList()
        val changed = report.answers.filter { it.kind == "change" }.map { it.control }.toSet()
        return ReportText.parse(report.markdown).filterIsInstance<Block.Item>().flatMap { it.tags }.filterIsInstance<Tag.Default>()
            .filter { (it.id ?: "") !in changed }
            .flatMap { it.cards }
    }

    val documents = listOf(
        Document(1, "inbox", "Inbox", "Inbox", "inbox", 0),
        Document(2, "work", "Work", "Work", "work", 1),
    )

    /**
     * A time `minutes` and a half ago, so the board and sessions look current whenever the demo opens. The half minute
     * keeps "21 min" the same in every picture: the screen's clock ticks every 30 seconds, so it can be behind this one
     * (an exact 21 minutes showed as 20 in some screenshots, sc-10691).
     */
    private fun ago(minutes: Int) = (Clock.System.now() - minutes.minutes - 30.seconds).toString()

    fun board() = Board(
        rows = listOf(
            BoardRow("laptop", "a1b2c3d4", "billing", "waiting", "Refund for Harbour Lights", 60, story = "sc-412", status_since = ago(21), updated_at = ago(24)),
            BoardRow("server", "e5f6a7b8", "website", "working", "New pricing page", 80, story = "sc-398", pr = "acme/site#77", status_since = ago(40), updated_at = ago(6)),
            BoardRow("server", "c9d0e1f2", "triage", "working", "Email triage", ongoing = true, status_since = ago(90), updated_at = ago(2)),
            BoardRow("laptop", "a3b4c5d6", "docs", "idle", "API guide for webhooks", 100, status_since = ago(12), updated_at = ago(13)),
        ),
    )

    fun sessions() = listOf(
        SessionRow("server", "e5f6a7b8", "website", "site", "Building the new pricing page's comparison table.", "working", ago(1), running = true),
        SessionRow("laptop", "a1b2c3d4", "billing", "billing", "Asks whether to refund the December charge in full.", "blocked", ago(21), running = true),
        SessionRow("server", "c9d0e1f2", "triage", "mail", "Sorted 14 new emails; three wait in the Inbox.", "idle", ago(9), running = true),
        SessionRow("laptop", "a3b4c5d6", "docs", "site", "Wrote the webhooks guide and opened its PR.", "done", ago(200), closed_at = ago(180)),
    )

    private const val AT = "2026-12-01T08:41:00Z"

    private fun card(id: Long, section: String, subject: String, summary: String, from: String, vararg facts: Pair<String, String>) = Card(
        id = id,
        version = 1,
        state = "open",
        section = section,
        account = "work",
        subject = subject,
        summary = summary,
        sender = Sender(name = from),
        facts = facts.map { Fact(it.first, it.second) },
        prepared_at = AT,
    )

    val markdown = """
        # Inbox
        - **Harbour Lights renewal:** their annual plan renews on 15 December at ${'$'}4,800, and Mia asks whether the
          price holds. <Default id="renewal" cards="c_101">reply that it does, from the drafted text, then archive</Default>
        - **Sign-in from a new laptop:** a sign-in to the Northwind dashboard from Wellington at 7:58.
          <Ask id="signin" options="Yes, that was me|No" cards="c_102">Was this you?</Ask>
        - **Conference talk:** Rotorua DevDays offers a 30-minute slot on 12 March.
          <Default id="talk" cards="c_103">keep it for later, with a reminder on Monday</Default>
        - **Office lease:** the landlord wants to know how many desks you need next year.
          <Ask id="desks">How many desks should I tell them?</Ask>

        # Archive
        - Three infrastructure alerts overnight, each resolved within ten minutes.
          <Default id="archive-all" cards="c_104 c_105">archive all</Default>
        - The weekly newsletter from Kiwi Builders.
    """.trimIndent()

    val work = Inbox(
        report = Report(
            id = 2,
            version = 3,
            document_id = 2,
            markdown = """
                # Work
                ## Waiting on you
                - **billing** asks whether to refund Harbour Lights' December charge in full (${'$'}400).
                  <Ask id="refund" options="Refund in full|Refund half|Don't refund" other>Which refund?</Ask>
                ## Working
                - **website** has the new pricing page's PR open, CI green.
                - **docs** finished the webhooks guide. <Default id="docs-wrap">wrap up the session</Default>
            """.trimIndent(),
            posted_by = SessionRef(node = "server", tab = "overseer"),
            updated_at = AT,
        ),
    )

    val inbox = Inbox(
        actions = listOf(
            card(101, "actions", "Re: Harbour Lights renewal", "Customer asks whether the price holds", "Mia Thompson", "Amount" to "${'$'}4,800", "Renews" to "15 Dec"),
            card(102, "actions", "New sign-in to Northwind", "Security alert: new device", "Northwind"),
            card(103, "actions", "Speaking at Rotorua DevDays", "Talk invitation", "Rotorua DevDays"),
        ),
        archive_list = listOf(
            card(104, "archive_list", "[resolved] disk usage on build-2", "Alert, resolved", "Alerts"),
            card(105, "archive_list", "[resolved] queue latency", "Alert, resolved", "Alerts"),
        ),
        report = Report(
            id = 1,
            version = 12,
            markdown = markdown,
            posted_by = SessionRef(node = "server", tab = "triage"),
            updated_at = AT,
            answers = listOf(
                ReportAnswer(
                    id = 1,
                    report_version = 11,
                    control = "talk",
                    kind = "chat",
                    about = "keep it for later, with a reminder on Monday",
                    value = "Ask them if a 20-minute slot works instead",
                    answered_at = AT,
                    picked_up = true,
                ),
            ),
        ),
    )
}
