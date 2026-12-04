package ai.quietdeck.mobile.app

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
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Waits in real time: runTest's clock is virtual, and the model works on Dispatchers.Default. */
private suspend fun <T> soon(ms: Long = 5_000, block: suspend () -> T): T = withContext(Dispatchers.Default) { withTimeout(ms) { block() } }

/** What the phone keeps (what the deck showed, the outbox), against the demo deck as a signed-in deck that can go offline. */
class OfflineTests {
    private class OfflinePhone(override val files: Folder, var offline: Boolean = false) : Phone {
        override val name = "Test phone"
        override val settings = MemoryKeep(mapOf(AppModel.ADDRESS to "https://demo.quietdeck.invalid"))
        override val secrets = MemoryKeep(mapOf(AppModel.TOKEN to "qdp_test"))
        override val sheet = object : SignInSheet {
            override suspend fun authenticate(url: String, callbackScheme: String): String? = null
        }

        override fun http() = DemoDeck.http { offline }
    }

    private fun model(phone: Phone, undoMs: Long = 100) =
        AppModel(phone, CoroutineScope(SupervisorJob() + Dispatchers.Default), DemoDeck::http, undoMs).also { it.start() }

    @Test
    fun aTabOpensWithWhatTheDeckShowedLastTimeEvenOffline() = runTest {
        val files = MemoryFolder()
        val online = model(OfflinePhone(files))
        soon { while (files.read("cache-documents.json") == null || files.read("cache-report-inbox.json") == null) delay(20) }
        online.signOutQuietly()

        val offline = model(OfflinePhone(files, offline = true))
        // At once, before the deck has been asked anything.
        assertNotNull(offline.documents.value.value)
        assertNotNull(offline.reports.value[AppModel.INBOX]?.value?.report)
        // The deck doesn't answer: what was kept stays, with the problem beside it.
        val failed = soon { offline.documents.first { it.problem != null } }
        assertNotNull(failed.value)
    }

    @Test
    fun anAnswerMadeOfflineWaitsInTheOutboxThenSends() = runTest {
        val files = MemoryFolder()
        val phone = OfflinePhone(files)
        val model = model(phone)
        model.want("work")
        val report = soon { model.reports.first { it["work"]?.value?.report != null } }["work"]!!.value!!.report!!
        phone.offline = true
        model.answer("work", report, "refund", "choice", "Which refund?", "Refund half", "c_1")
        soon { model.outbox.first { it.size == 1 } }
        assertTrue(model.pending.value["work/refund"]!!.queued, "the item says Will send")
        assertNotNull(files.read(OutboxFile.FILE), "kept on the phone, in case the app closes")

        phone.offline = false
        soon(15_000) { model.outbox.first { it.isEmpty() } }
        val sent = soon { model.reports.first { it["work"]?.value?.report?.answers?.isNotEmpty() == true } }["work"]!!.value!!.report!!.answers
        assertEquals("Refund half", sent.single().value)
        assertTrue(model.pending.value.isEmpty())
        assertNull(files.read(OutboxFile.FILE))
    }

    @Test
    fun theOutboxSurvivesTheAppClosing() = runTest {
        val files = MemoryFolder()
        val phone = OfflinePhone(files)
        val first = model(phone)
        first.want("work")
        val report = soon { first.reports.first { it["work"]?.value?.report != null } }["work"]!!.value!!.report!!
        phone.offline = true
        first.answer("work", report, "refund", "choice", "Which refund?", "Refund whole", "c_1")
        soon { first.outbox.first { it.size == 1 } }
        first.signOutQuietly()

        // Opened again, still offline: the answer is still waiting, on its item.
        val again = model(OfflinePhone(files, offline = true))
        assertEquals("Refund whole", again.outbox.value.single().answer?.value)
        assertTrue(again.pending.value["work/refund"]!!.queued)
        // Taken back: out of the outbox and off the phone.
        assertEquals("Refund whole", again.takeBack("work", "refund"))
        assertTrue(again.outbox.value.isEmpty())
        assertNull(files.read(OutboxFile.FILE))
    }

    @Test
    fun signingOutForgetsWhatThePhoneKept() = runTest {
        val files = MemoryFolder()
        val model = model(OfflinePhone(files))
        // Kept just after it's shown.
        soon { while (files.names().none { it.startsWith("cache-") }) delay(20) }
        model.signOut()
        assertTrue(files.names().isEmpty(), "left: ${files.names()}")
    }
}

/** Closes the model as the app closing would: what it kept stays on the phone (not a sign-out, which forgets it). */
private fun AppModel.signOutQuietly() = closeForTests()
