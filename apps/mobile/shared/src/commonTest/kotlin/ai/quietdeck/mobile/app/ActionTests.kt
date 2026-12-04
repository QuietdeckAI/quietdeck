package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.DemoPhone
import ai.quietdeck.mobile.demo.DemoDeck
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Waits in real time: runTest's clock is virtual, and the model works on Dispatchers.Default. */
private suspend fun <T> soon(block: suspend () -> T): T = withContext(Dispatchers.Default) { withTimeout(5_000) { block() } }

/** What the Inbox and Work do, against the demo deck: Approve All, Undo, answers and their undo window. */
class ActionTests {
    private fun model(undoMs: Long = 200) =
        AppModel(DemoPhone, CoroutineScope(SupervisorJob() + Dispatchers.Default), DemoDeck::http, undoMs).also { it.demo() }

    private suspend fun AppModel.report(doc: String) = soon { reports.first { it[doc]?.value != null } }[doc]!!.value!!

    @Test
    fun approveAllThenUndo() = runTest {
        val model = model()
        model.report(AppModel.INBOX)
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        val approving = soon { model.reports.first { it[AppModel.INBOX]?.value?.approving != null } }[AppModel.INBOX]!!.value!!.approving!!
        assertEquals(listOf(101L, 103L, 104L, 105L), approving.cards)
        model.undo(AppModel.INBOX, approving.batch)
        soon { model.reports.first { it[AppModel.INBOX]?.value?.approving == null } }
        assertTrue(model.reports.value[AppModel.INBOX]!!.value!!.finished_cards.isEmpty())
    }

    @Test
    fun anAnswerWaitsOutItsWindowThenSends() = runTest {
        val model = model()
        model.want("work")
        val report = model.report("work").report!!
        model.answer("work", report, "refund", "choice", "Which refund?", "Refund half", "c_1")
        assertEquals("Refund half", model.pending.value["work/refund"]?.answer?.value)
        val sent = soon { model.reports.first { it["work"]?.value?.report?.answers?.isNotEmpty() == true } }["work"]!!.value!!.report!!.answers
        assertEquals("refund", sent.single().control)
        assertEquals("Refund half", sent.single().value)
        assertTrue(model.pending.value.isEmpty())
    }

    @Test
    fun undoTakesAnAnswerBackBeforeItSends() = runTest {
        val model = model(undoMs = 1_000)
        model.want("work")
        val report = model.report("work").report!!
        model.answer("work", report, "docs-wrap", "change", "wrap up the session", "Leave it open")
        assertEquals("Leave it open", model.takeBack("work", "docs-wrap"))
        assertNull(model.takeBack("work", "docs-wrap"))
        withContext(Dispatchers.Default) { delay(1_300) }
        model.refreshReport("work")
        withContext(Dispatchers.Default) { delay(300) }
        assertTrue(model.reports.value["work"]!!.value!!.report!!.answers.isEmpty())
    }

    @Test
    fun approveAllSendsAWaitingChangeFirstAndLeavesItsCards() = runTest {
        val model = model(undoMs = 60_000)
        val report = model.report(AppModel.INBOX).report!!
        model.answer(AppModel.INBOX, report, "renewal", "change", "reply that it does", "Say it rises 5% next year")
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        val inbox = soon { model.reports.first { it[AppModel.INBOX]?.value?.approving != null } }[AppModel.INBOX]!!.value!!
        assertEquals(listOf(103L, 104L, 105L), inbox.approving!!.cards)
        assertTrue(inbox.report!!.answers.any { it.control == "renewal" && it.kind == "change" })
        assertTrue(model.pending.value.isEmpty())
    }

    @Test
    fun statusAndSessionsLoadWhenAsked() = runTest {
        val model = model()
        model.wantBoard()
        model.wantSessions()
        assertEquals(4, soon { model.board.first { it.value != null } }.value!!.rows.size)
        assertEquals(4, soon { model.sessions.first { it.value != null } }.value!!.size)
        assertEquals(listOf("inbox", "work"), soon { model.documents.first { it.value != null } }.value!!.map { it.slug })
    }

    @Test
    fun aCardsOwnApproveIsSingleAndOnScreenWithUndoInItsToast() = runTest {
        val model = model()
        model.report(AppModel.INBOX)
        var ok: Boolean? = null
        model.approveCards(AppModel.INBOX, listOf(101L), "Approved: reply") { ok = it }
        val toast = soon { model.toast.first { it?.undo != null } }!!
        assertEquals("Approved: reply", toast.text)
        assertEquals(true, ok)
        val approving = soon { model.reports.first { it[AppModel.INBOX]?.value?.approving != null } }[AppModel.INBOX]!!.value!!.approving!!
        assertEquals(listOf(101L), approving.cards)
        toast.undo!!.invoke()
        soon { model.reports.first { it[AppModel.INBOX]?.value?.approving == null } }
    }
}
