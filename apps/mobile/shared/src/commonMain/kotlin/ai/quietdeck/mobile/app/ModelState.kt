package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.DeckProblem
import ai.quietdeck.mobile.core.ReportAnswerAdd
import ai.quietdeck.mobile.core.Skipped
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.intOrNull

/** An answer waiting out its undo window, on the report of document `doc`. */
data class Pending(val doc: String, val answer: ReportAnswerAdd, val queued: Boolean = false)

/** A note shown as a toast; each has its own ID, so the same words twice are two toasts. */
data class Toast(val id: Long, val text: String, val undo: (() -> Unit)? = null, val ms: Long = 4_000)

/** Something loaded from the deck: not yet, what it answered, or why it couldn't. Kept while a refresh runs. */
data class Loaded<T>(val value: T? = null, val problem: String? = null, val loading: Boolean = false)

/**
 * One fetch under way; `again`: asked for once more meanwhile, so it runs once more after (its answer is newer). Its
 * own object, so a fetch for a deck signed out of since can't clear the entry of the next deck's fetch with the same key.
 * `settled` completes once what it fetched is on screen, or its rerun's (`linked`), or it ended without an answer.
 */
internal class Fetching {
    var again = false
    var linked = false
    val settled = CompletableDeferred<Unit>()
}

/**
 * The kinds of change the deck's event stream reports, refreshed in passes: the first 300 ms after an event, then at
 * most every 2 seconds while more come. A burst (60 agents posting their status) is one pass, not a refetch of every
 * report per event, which kept the main thread re-rendering (Nathan, 6 Dec 2026: "the main thread just keeps freezing
 * very regularly"). Used from the main thread only.
 */
internal class EventBatches(private val scope: CoroutineScope, private val pass: (Set<String>) -> Unit) {
    private val stale = mutableSetOf<String>()
    private var flushing: Job? = null

    fun add(what: String) {
        stale += what
        if (flushing?.isActive == true) return
        flushing = scope.launch {
            delay(SETTLE_MS)
            while (stale.isNotEmpty()) {
                val kinds = stale.toSet()
                stale.clear()
                pass(kinds)
                // Events meanwhile wait for the next pass.
                delay(GAP_MS)
            }
        }
    }

    fun cancel() {
        flushing?.cancel()
        flushing = null
        stale.clear()
    }

    companion object {
        const val SETTLE_MS = 300L
        const val GAP_MS = 2_000L
    }
}

/**
 * Saves of something the phone also reads, such as the deck's settings: a read that began while one ran, or during
 * which one began, may have read what the deck had before it, and landing after the save's own answer it would put the
 * old value back on screen (sc-10691: the undo window went back to 5 seconds after it was set to 15, in a test that
 * then waited for 15 until it timed out). Used from the main thread only.
 */
internal class Saves {
    private var running = 0
    private var begun = 0

    fun begin() {
        begun++
        running++
    }

    fun end() {
        running--
    }

    /** What `fetch` reads, or, when a save overlapped it, what's `shown` (the save's): the read may predate the save. */
    suspend fun <T> read(fetch: suspend () -> T, shown: () -> T?): T {
        val mark = if (running > 0) -1 else begun
        val read = fetch()
        return if (mark == begun && running == 0) read else shown() ?: read
    }
}

/** The undo window the deck's settings say, in seconds (3 until they've come, as the web app has it). */
val JsonObject?.undoSeconds: Int get() = (this?.get(AppModel.UNDO_SECONDS) as? JsonPrimitive)?.intOrNull ?: AppModel.UNDO_SECONDS_BEFORE

/** No answer from the deck (no connection, the deck restarting): what was sent goes in the outbox. */
internal fun retryable(e: DeckProblem) = e.status == 0 || e.status in setOf(502, 503, 504)

/** What changes a report (web/src/lib/events.ts's STALE). */
internal val REPORT_CHANGES = setOf("cards", "timeline", "rules", "documents", "sessions", "all")

/** What Approve All left alone, as its toast says it; nothing when it left nothing. */
internal fun leftForYou(skipped: List<Skipped>): String? {
    if (skipped.isEmpty()) return null
    val n = skipped.size
    return "$n left for you: ${skipped.first().reason}" + if (n > 1) ", and more" else ""
}

/** The undo window the deck's settings say, in seconds (3 until they've come, as the web app has it). */
val JsonObject?.undoSeconds: Int get() = (this?.get(AppModel.UNDO_SECONDS) as? JsonPrimitive)?.intOrNull ?: AppModel.UNDO_SECONDS_BEFORE
