package ai.quietdeck.mobile.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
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
data class PhoneTokenRequest(val code: String, val name: String, val code_verifier: String? = null)

@Serializable
data class PhoneToken(val token: String)

/** A phone signed in to the deck (`GET /phones`), as Settings lists them: `this_device` is the one asking. */
@Serializable
data class PhoneInfo(val id: Long, val name: String, val created_at: String, val last_seen_at: String, val this_device: Boolean = false)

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
    /** The actions it proposes, kept as the deck sent them: a suggestion's approval sends them back as they stand. */
    val actions: List<JsonElement> = emptyList(),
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
    /** Until the agent has it: `retrying`, `told` or `gave_up` (`Delivery.line` says each). */
    val delivery: String? = null,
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
data class Skipped(val card_id: Long, val reason: String)

/** What Approve All did: nothing is released until `release_at`, and Undo with `batch` cancels it until then. */
@Serializable
data class Approving(val batch: String, val release_at: String, val cards: List<Long> = emptyList(), val skipped: List<Skipped> = emptyList())

/** Approve All for a report: the deck approves the cards of each `<Default>` the person didn't change. */
@Serializable
data class ApproveReport(val report_id: Long, val report_version: Long, val timeline: List<Long>, val on_screen: List<Long>)

/** The part of the deck's `/info` the phone reads: Fleetlayer's dashboard, where Work's question lines link to. */
@Serializable
data class DeckInfo(val fleetlayer_dashboard_url: String? = null)

/** What a deck says it is at `/.well-known/quietdeck`, before anyone signs in. */
@Serializable
data class DeckIdentity(val service: String = "", val version: String = "", val api: String = "", val phone_signin: String = "/phone")

@Serializable
data class Batch(val batch: String)

/** The person's decision on one card version: `approve`, or `edit` with its actions for a suggestion. */
@Serializable
data class CardDecision(val card_id: Long, val version: Long, val kind: String, val fields: List<JsonElement>? = null)

/** A card's own Approve (`single`), or Approve All without a report: the cards with their decisions. */
@Serializable
data class ApproveAll(
    val cards: List<CardDecision>,
    val timeline: List<Long> = emptyList(),
    val single: Boolean? = null,
    val on_screen: List<Long>? = null,
)

@Serializable
data class StopResult(val actions: Int = 0, val decisions: Int = 0)

/** An answer from the Inbox: a choice on an `<Ask>`, or a change to a `<Default>` (or a reply in a question panel). */
@Serializable
data class ReportAnswerAdd(
    val report_id: Long,
    val report_version: Long,
    val control: String,
    val kind: String,
    val about: String,
    val value: String,
    val cards: String? = null,
)

/** A document agents write (`GET /documents`): the Inbox, Work… Each sits under a top-level tab. */
@Serializable
data class Document(val id: Long, val slug: String, val name: String, val tab: String, val kind: String = "", val position: Int = 0)

/** One agent's row on the Status board (`GET /board`). */
@Serializable
data class BoardRow(
    val node: String,
    val session_id: String,
    val tab: String? = null,
    val group: String = "",
    val title: String? = null,
    val progress: Int? = null,
    val ongoing: Boolean = false,
    val story: String? = null,
    val story_url: String? = null,
    val pr: String? = null,
    val pr_url: String? = null,
    val updated_at: String? = null,
    val summary: String? = null,
    val status_since: String = "",
    val checkin_at: String? = null,
)

@Serializable
data class Board(val rows: List<BoardRow> = emptyList(), val checkins: Boolean = false)

/** A session as the deck serves it (`GET /sessions`): the fields the phone shows. */
@Serializable
data class SessionRow(
    val node: String,
    val session_id: String,
    val tab: String? = null,
    val project: String? = null,
    val sentence: String? = null,
    val status: String = "",
    val status_changed_at: String = "",
    val running: Boolean = false,
    val node_online: Boolean = true,
    val last_activity: String? = null,
    val cwd: String? = null,
    val closed_at: String? = null,
    val pushed_at: String? = null,
)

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
    /** Cards resolved without being carried out (archived or answered in Gmail, dismissed): the neutral mark. */
    val closed_cards: List<Long> = emptyList(),
) {
    /** Every card the Inbox holds, by ID: the report's defaults name them. */
    val cardsById: Map<Long, Card> by lazy { (actions + suggestions + archive_list + sent).associateBy { it.id } }
}
