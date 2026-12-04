package ai.quietdeck.mobile.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * The deck's JSON, as its v1 API answers it (`api/openapi.json`). Within v1 the deck only adds, so fields the app
 * doesn't know are skipped, and the models here carry only what the phone shows.
 */
val DeckJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    coerceInputValues = true
}

@Serializable
data class ApiError(val error: String)

@Serializable
data class AuthState(val signed_in: Boolean, val setup_needed: Boolean = false, val signin: Boolean = false)

@Serializable
data class PhoneTokenRequest(val code: String, val name: String)

@Serializable
data class PhoneToken(val token: String)

@Serializable
data class SessionRef(val node: String, val tab: String, val session_id: String? = null)

@Serializable
data class Fact(val label: String, val value: String)

@Serializable
data class Sender(val name: String? = null, val email: String? = null)

/** A card as the deck serves it: the fields the phone shows. */
@Serializable
data class Card(
    val id: Long,
    val version: Long,
    val state: String,
    val section: String,
    val account: String = "",
    val subject: String = "",
    val summary: String = "",
    val facts: List<Fact> = emptyList(),
    val sender: Sender? = null,
    val excerpt: String? = null,
    val prepared_at: String? = null,
)

@Serializable
data class ReportAnswer(
    val id: Long,
    val report_version: Long,
    val control: String,
    val kind: String,
    val about: String = "",
    val value: String = "",
    val answered_at: String = "",
    val picked_up: Boolean = false,
    val cards: String? = null,
)

@Serializable
data class Report(
    val id: Long,
    val version: Long,
    val markdown: String,
    val posted_by: SessionRef? = null,
    val updated_at: String = "",
    val answers: List<ReportAnswer> = emptyList(),
    val cards_not_in_report: List<Long> = emptyList(),
    val finished: Boolean = false,
    val document_id: Long = 1,
)

@Serializable
data class TimelineEntry(val id: Long, val text: String, val count: Int = 1, val created_at: String = "")

@Serializable
data class Approving(val batch: String, val release_at: String, val cards: List<Long> = emptyList())

/** The Inbox (`GET /inbox`): the triage agent's report, and the cards it names. */
@Serializable
data class Inbox(
    val actions: List<Card> = emptyList(),
    val suggestions: List<Card> = emptyList(),
    val archive_list: List<Card> = emptyList(),
    val sent: List<Card> = emptyList(),
    val timeline: List<TimelineEntry> = emptyList(),
    val approving: Approving? = null,
    val running: Boolean = false,
    val report: Report? = null,
    val finished_cards: List<Long> = emptyList(),
) {
    /** Every card the Inbox holds, by ID: the report's defaults name them. */
    val cardsById: Map<Long, Card> by lazy { (actions + suggestions + archive_list + sent).associateBy { it.id } }
}
