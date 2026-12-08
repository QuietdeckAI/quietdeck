package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.DemoPhone
import ai.quietdeck.mobile.demo.DemoDeck
import io.ktor.client.plugins.HttpSend
import io.ktor.client.plugins.plugin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * What the Inbox and Work do, against the demo deck: Approve All, Undo, answers and their undo window. The model runs in
 * runTest's backgroundScope, on its virtual clock: an undo window passes when the test has nothing else to do, not
 * after real milliseconds, and each test waits for what it expects with no deadline of its own (runTest's covers a
 * hang). A real-time wait with a 5-second deadline on Dispatchers.Default failed once on a busy iOS simulator, and
 * each test's model went on running into the next; backgroundScope ends with its test.
 */
class ActionTests {
    private fun TestScope.model(undoMs: Long = 200) = AppModel(DemoPhone, backgroundScope, DemoDeck::http, undoMs).also { it.demo() }

    private suspend fun AppModel.report(doc: String) = reports.first { it[doc]?.value != null }[doc]!!.value!!

    @Test
    fun approveAllThenUndo() = runTest {
        val model = model()
        model.report(AppModel.INBOX)
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        val approving = model.reports.first { it[AppModel.INBOX]?.value?.approving != null }[AppModel.INBOX]!!.value!!.approving!!
        assertEquals(listOf(101L, 103L, 104L, 105L), approving.cards)
        model.undo(AppModel.INBOX, approving.batch)
        model.reports.first { it[AppModel.INBOX]?.value?.approving == null }
        assertTrue(model.reports.value[AppModel.INBOX]!!.value!!.finished_cards.isEmpty())
    }

    @Test
    fun anAnswerWaitsOutItsWindowThenSends() = runTest {
        val model = model()
        model.want("inbox")
        val report = model.report("inbox").report!!
        model.answer("inbox", report, "signin", "choice", "Was this you?", "No", "c_102")
        assertEquals("No", model.pending.value["inbox/signin"]?.answer?.value)
        val sent = model.reports.first { it["inbox"]?.value?.report?.answers.orEmpty().any { a -> a.control == "signin" } }["inbox"]!!.value!!.report!!.answers.filter { it.control == "signin" }
        assertEquals("signin", sent.single().control)
        assertEquals("No", sent.single().value)
        assertTrue(model.pending.value.isEmpty())
    }

    @Test
    fun undoTakesAnAnswerBackBeforeItSends() = runTest {
        val model = model(undoMs = 1_000)
        model.want("inbox")
        val report = model.report("inbox").report!!
        model.answer("inbox", report, "renewal", "change", "reply that it does, from the drafted text, then archive", "Ask about next year too")
        assertEquals("Ask about next year too", model.takeBack("inbox", "renewal"))
        assertNull(model.takeBack("inbox", "renewal"))
        delay(1_300)
        model.refreshReport("inbox")
        model.reports.first { it["inbox"]?.loading == false }
        assertTrue(model.reports.value["inbox"]!!.value!!.report!!.answers.none { it.control == "renewal" })
    }

    @Test
    fun approveAllSendsAWaitingChangeFirstAndLeavesItsCards() = runTest {
        val model = model(undoMs = 60_000)
        val report = model.report(AppModel.INBOX).report!!
        model.answer(AppModel.INBOX, report, "renewal", "change", "reply that it does", "Say it rises 5% next year")
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        val inbox = model.reports.first { it[AppModel.INBOX]?.value?.approving != null }[AppModel.INBOX]!!.value!!
        assertEquals(listOf(103L, 104L, 105L), inbox.approving!!.cards)
        assertTrue(inbox.report!!.answers.any { it.control == "renewal" && it.kind == "change" })
        assertTrue(model.pending.value.isEmpty())
    }

    @Test
    fun everyTabLoadsInTheBackgroundWithoutBeingOpened() = runTest {
        // Nothing asks for them: opening the deck loads every tab's data, so switching to one never waits.
        val model = model()
        assertEquals(4, model.board.first { it.value != null }.value!!.rows.size)
        assertEquals(4, model.sessions.first { it.value != null }.value!!.size)
        assertEquals(listOf("inbox", "work"), model.documents.first { it.value != null }.value!!.map { it.slug })
        model.report("work")
        model.report(AppModel.INBOX)
    }

    @Test
    fun aBurstOfEventsIsOneRefreshAndAnAnswerWithNothingNewChangesNothing() = runTest {
        // 60 agents posting their status sent the phone an event each, and each refetched every report: the main
        // thread kept re-rendering what hadn't changed (6 Dec 2026). Now a burst is one pass, and a same answer is
        // never set, so nothing on screen recomposes.
        var asked = 0
        val http = { DemoDeck.http().also { c -> c.plugin(HttpSend).intercept { r -> asked++; execute(r) } } }
        val model = AppModel(DemoPhone, backgroundScope, http, 200).also { it.demo() }
        model.report("work")
        model.report(AppModel.INBOX)
        model.board.first { it.value != null && !it.loading }
        model.sessions.first { it.value != null && !it.loading }
        testScheduler.advanceTimeBy(5_000)
        val reports = model.reports.value
        asked = 0
        repeat(50) { model.changed("sessions") }
        testScheduler.advanceTimeBy(EventBatches.SETTLE_MS + 100)
        testScheduler.runCurrent()
        assertEquals(reports.size + 2, asked, "each report, the board and the sessions, once")
        testScheduler.advanceTimeBy(EventBatches.GAP_MS * 3)
        assertEquals(reports.size + 2, asked, "and no second pass")
        // The reports (what re-renders markdown) are untouched. The demo deck stamps board and session times from
        // the real clock on each request, so those answers really do differ here.
        assertSame(reports, model.reports.value)
    }

    @Test
    fun aCardsOwnApproveIsSingleAndOnScreenWithUndoInItsToast() = runTest {
        val model = model()
        model.report(AppModel.INBOX)
        var ok: Boolean? = null
        model.approveCards(AppModel.INBOX, listOf(101L), "Approved: reply") { ok = it }
        val toast = model.toast.first { it?.undo != null }!!
        assertEquals("Approved: reply", toast.text)
        assertEquals(true, ok)
        val approving = model.reports.first { it[AppModel.INBOX]?.value?.approving != null }[AppModel.INBOX]!!.value!!.approving!!
        assertEquals(listOf(101L), approving.cards)
        toast.undo!!.invoke()
        model.reports.first { it[AppModel.INBOX]?.value?.approving == null }
    }

    @Test
    fun approvingStaysUntilTheReportShowsTheUndoWindow() = runTest {
        // "Approving…" went away when the deck answered, and the button stood blank until the report came back with
        // the undo window (6 Dec 2026): it now lasts until the report shows it.
        val model = model()
        model.report(AppModel.INBOX)
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        model.approving.first { it }
        model.approving.first { !it }
        assertTrue(model.reports.value[AppModel.INBOX]!!.value!!.approving != null, "the undo window is on screen as Approving… ends")
    }

    @Test
    fun aReportIsReadOnceForEachTextItHas() = runTest {
        // Screens draw what the model read off the main thread; an inbox whose text didn't change isn't read again.
        val model = model()
        val inbox = model.report(AppModel.INBOX)
        val read = model.parsed.first { it[AppModel.INBOX] != null }[AppModel.INBOX]!!
        assertEquals(inbox.report!!.markdown, read.markdown)
        assertTrue(read.focus.isNotEmpty())
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        model.reports.first { it[AppModel.INBOX]?.value?.approving != null }
        testScheduler.runCurrent()
        assertSame(read, model.parsed.value[AppModel.INBOX], "the same text, the same reading")
    }
}
