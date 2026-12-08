package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.demo.DemoDeck
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * What the phone keeps (what the deck showed, the outbox), against the demo deck as a signed-in deck that can go offline.
 * The model runs in runTest's backgroundScope, on its virtual clock: the outbox's retries (5 s, 10 s…) pass when the
 * test has nothing else to do, and each test waits for what it expects with no deadline of its own; see ActionTests.
 * The cache is written as a load lands, before anything waiting for that load runs, so a test waits for the load.
 */
class OfflineTests {
    private class OfflinePhone(override val files: Folder, var offline: Boolean = false, var revised: Boolean = false) : Phone {
        override val name = "Test phone"
        override val settings = MemoryKeep(mapOf(AppModel.ADDRESS to "https://demo.quietdeck.invalid"))
        override val secrets = MemoryKeep(mapOf(AppModel.TOKEN to "qdp_test"))
        override val sheet = object : SignInSheet {
            override suspend fun authenticate(url: String, callbackScheme: String): String? = null
        }

        override fun http() = DemoDeck.http(offline = { offline }, revised = { revised })
    }

    private fun TestScope.model(phone: Phone, undoMs: Long = 100) =
        AppModel(phone, backgroundScope, DemoDeck::http, undoMs).also { it.start() }

    @Test
    fun aTabOpensWithWhatTheDeckShowedLastTimeEvenOffline() = runTest {
        val files = MemoryFolder()
        val online = model(OfflinePhone(files))
        online.documents.first { it.value != null }
        online.reports.first { it[AppModel.INBOX]?.value != null }
        assertNotNull(files.read("cache-documents.json"))
        assertNotNull(files.read("cache-report-inbox.json"))
        online.signOutQuietly()

        val offline = model(OfflinePhone(files, offline = true))
        // At once, before the deck has been asked anything.
        assertNotNull(offline.documents.value.value)
        assertNotNull(offline.reports.value[AppModel.INBOX]?.value?.report)
        // The deck doesn't answer: what was kept stays, with the problem beside it.
        val failed = offline.documents.first { it.problem != null }
        assertNotNull(failed.value)
    }

    @Test
    fun anAnswerMadeOfflineWaitsInTheOutboxThenSends() = runTest {
        val files = MemoryFolder()
        val phone = OfflinePhone(files)
        val model = model(phone)
        model.want("inbox")
        val report = model.reports.first { it["inbox"]?.value?.report != null }["inbox"]!!.value!!.report!!
        phone.offline = true
        model.answer("inbox", report, "signin", "choice", "Was this you?", "No", "c_102")
        model.outbox.first { it.size == 1 }
        assertTrue(model.pending.value["inbox/signin"]!!.queued, "the item says Will send")
        assertNotNull(files.read(OutboxFile.FILE), "kept on the phone, in case the app closes")

        phone.offline = false
        model.outbox.first { it.isEmpty() }
        val sent = model.reports.first { it["inbox"]?.value?.report?.answers.orEmpty().any { a -> a.control == "signin" } }["inbox"]!!.value!!.report!!.answers.filter { it.control == "signin" }
        assertEquals("No", sent.single().value)
        assertTrue(model.pending.value.isEmpty())
        assertNull(files.read(OutboxFile.FILE))
    }

    @Test
    fun theOutboxSurvivesTheAppClosing() = runTest {
        val files = MemoryFolder()
        val phone = OfflinePhone(files)
        val first = model(phone)
        first.want("inbox")
        val report = first.reports.first { it["inbox"]?.value?.report != null }["inbox"]!!.value!!.report!!
        phone.offline = true
        first.answer("inbox", report, "signin", "choice", "Was this you?", "Yes, that was me", "c_102")
        first.outbox.first { it.size == 1 }
        first.signOutQuietly()

        // Opened again, still offline: the answer is still waiting, on its item.
        val again = model(OfflinePhone(files, offline = true))
        assertEquals("Yes, that was me", again.outbox.value.single().answer?.value)
        assertTrue(again.pending.value["inbox/signin"]!!.queued)
        // Taken back: out of the outbox and off the phone.
        assertEquals("Yes, that was me", again.takeBack("inbox", "signin"))
        assertTrue(again.outbox.value.isEmpty())
        assertNull(files.read(OutboxFile.FILE))
    }

    @Test
    fun anApproveAllQueuedOfflineIsRefusedWhenTheReportChangedMeanwhile() = runTest {
        val phone = OfflinePhone(MemoryFolder())
        val model = model(phone)
        val seen = model.reports.first { it[AppModel.INBOX]?.value?.report != null }[AppModel.INBOX]!!.value!!
        phone.offline = true
        model.approveAll(AppModel.INBOX, onScreen = emptyList())
        val queued = model.outbox.first { it.size == 1 }.single()
        assertEquals(seen.report!!.version, queued.report!!.report_version, "the version on screen at the tap")

        // The agents rewrite the report before the phone is back online: what he saw is no longer what's there.
        phone.revised = true
        phone.offline = false
        model.outbox.first { it.isEmpty() }
        val said = model.notSent.first { it != null }!!
        assertEquals("Not sent: Approve All. The report changed while it waited: read it again.", said.text)
        assertEquals(AppModel.STICKY, said.ms, "it stays until he taps it")
        val now = model.reports.first { it[AppModel.INBOX]?.value?.report?.version == seen.report.version + 1 }[AppModel.INBOX]!!.value!!
        assertNull(now.approving, "nothing was approved")
        assertTrue(now.finished_cards.isEmpty())
    }

    @Test
    fun aCardsOwnApproveQueuedOfflineLeavesACardThatChanged() = runTest {
        val phone = OfflinePhone(MemoryFolder())
        val model = model(phone)
        model.reports.first { it[AppModel.INBOX]?.value?.report != null }
        phone.offline = true
        model.approveCards(AppModel.INBOX, listOf(101L), "Approved: reply that it does")
        model.outbox.first { it.size == 1 }

        phone.revised = true
        phone.offline = false
        model.outbox.first { it.isEmpty() }
        val said = model.notSent.first { it != null }!!
        assertEquals("Not approved: Approved: reply that it does. It changed while it waited: read it again.", said.text)
        val now = model.reports.first { it[AppModel.INBOX]?.value?.cardsById?.get(101L)?.version == 2L }[AppModel.INBOX]!!.value!!
        assertNull(now.approving)
        assertTrue(101L !in now.finished_cards)
    }

    @Test
    fun signingOutForgetsWhatThePhoneKept() = runTest {
        val files = MemoryFolder()
        val model = model(OfflinePhone(files))
        // Kept just after it's shown.
        model.reports.first { it[AppModel.INBOX]?.value != null }
        assertTrue(files.names().any { it.startsWith("cache-") })
        model.signOut()
        assertTrue(files.names().isEmpty(), "left: ${files.names()}")
    }
}

/** Closes the model as the app closing would: what it kept stays on the phone (not a sign-out, which forgets it). */
private fun AppModel.signOutQuietly() = closeForTests()
