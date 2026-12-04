package ai.quietdeck.mobile.demo

import ai.quietdeck.mobile.app.deckDefaults
import ai.quietdeck.mobile.core.ApiError
import ai.quietdeck.mobile.core.AuthState
import ai.quietdeck.mobile.core.Card
import ai.quietdeck.mobile.core.DeckJson
import ai.quietdeck.mobile.core.Fact
import ai.quietdeck.mobile.core.Inbox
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
object DemoDeck {
    fun http(): HttpClient = HttpClient(MockEngine { request ->
        val path = request.url.encodedPath.removePrefix("/api/v1")
        val json = headersOf(HttpHeaders.ContentType, "application/json")
        when (path) {
            "/auth/state" -> respond(DeckJson.encodeToString(AuthState.serializer(), AuthState(signed_in = true)), headers = json)
            "/inbox" -> respond(DeckJson.encodeToString(Inbox.serializer(), inbox), headers = json)
            "/auth/logout" -> respond(DeckJson.encodeToString(AuthState.serializer(), AuthState(signed_in = false)), headers = json)
            else -> respond(
                DeckJson.encodeToString(ApiError.serializer(), ApiError("the demo deck doesn't answer $path")),
                HttpStatusCode.NotFound,
                json,
            )
        }
    }) { deckDefaults() }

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
