package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.demo.DemoDeck
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * The phone's Settings, against the demo deck as a signed-in deck. The model runs in runTest's backgroundScope, on its
 * virtual clock, and each test waits for what it expects with no deadline of its own; see ActionTests.
 */
class SettingsTests {
    private class SettingsPhone(override val settings: MemoryKeep = MemoryKeep(mapOf(AppModel.ADDRESS to "https://demo.quietdeck.invalid"))) : Phone {
        override val name = "Test phone"
        override val secrets = MemoryKeep(mapOf(AppModel.TOKEN to "qdp_test"))
        override val files = MemoryFolder()
        override val sheet = object : SignInSheet {
            override suspend fun authenticate(url: String, callbackScheme: String): String? = null
        }
        private val deck = DemoDeck.http()

        override fun http() = deck
    }

    private fun TestScope.model(phone: Phone) = AppModel(phone, backgroundScope, DemoDeck::http).also { it.start() }

    @Test
    fun theThemeIsKeptOnThePhone() = runTest {
        val keep = MemoryKeep(mapOf(AppModel.ADDRESS to "https://demo.quietdeck.invalid"))
        val model = model(SettingsPhone(keep))
        assertEquals(AppModel.SYSTEM, model.theme.value)
        model.setTheme(AppModel.DARK)
        assertEquals(AppModel.DARK, model.theme.value)
        // Opened again: still dark. Back to the phone's own: nothing kept.
        assertEquals(AppModel.DARK, model(SettingsPhone(keep)).theme.value)
        model.setTheme(AppModel.SYSTEM)
        assertNull(keep.read(AppModel.THEME))
    }

    @Test
    fun theUndoWindowChangesOnTheDeckAndLeavesItsOtherSettingsAlone() = runTest {
        val model = model(SettingsPhone())
        model.refreshSettings()
        val before = model.deckSettings.first { it.value != null }.value!!
        assertEquals(5, before.undoSeconds)
        model.setUndoSeconds(15)
        assertEquals(15, model.deckSettings.value.value!!.undoSeconds, "shown at once")
        // What the deck kept, read again: 15, and the chat shortcuts the phone doesn't show are still there.
        model.refreshSettings()
        val after = model.deckSettings.first { !it.loading && it.value?.undoSeconds == 15 }.value!!
        assertEquals(before["chat_shortcuts"]!!.jsonArray, after["chat_shortcuts"]!!.jsonArray)
    }

    @Test
    fun aReadThatASaveOverlappedKeepsWhatTheSaveShows() = runTest {
        // The race behind a flaky run of the test above (sc-10691): the deck's settings, read again just after the
        // undo window was set, answered with the old window after the save had answered, and put 5 seconds back.
        val saves = Saves()
        assertEquals("read", saves.read({ "read" }) { "shown" }, "no save: the read stands")
        assertEquals("shown", saves.read({ saves.begin(); "before the save" }) { "shown" }, "a save began during the read")
        saves.end()
        saves.begin()
        assertEquals("shown", saves.read({ saves.end(); "before the save" }) { "shown" }, "began while a save ran")
        assertEquals("read", saves.read({ "read" }) { null }, "nothing shown yet: the read")
    }

    @Test
    fun anAnswerWaitsTheDecksUndoWindow() = runTest {
        // Before the deck's settings have come: the web app's 3 seconds.
        assertEquals(3, (null as JsonObject?).undoSeconds)
        val model = model(SettingsPhone())
        model.deckSettings.first { it.value != null }
        model.setUndoSeconds(0)
        model.deckSettings.first { !it.loading && it.value.undoSeconds == 0 }
        model.want("work")
        val report = model.reports.first { it["work"]?.value?.report != null }["work"]!!.value!!.report!!
        val asked = currentTime
        model.answer("work", report, "refund", "choice", "Which refund?", "Refund half", "c_1")
        // Off: sent at once, not after the 3 seconds it would otherwise wait (on the virtual clock, which only the
        // model's own waits move: the demo deck holds the event stream open, as a quiet deck does).
        model.pending.first { it.isEmpty() }
        assertTrue(currentTime - asked < 3_000, "sent after ${currentTime - asked} ms")
    }

    @Test
    fun signingAnotherPhoneOutTakesItOffTheList() = runTest {
        val model = model(SettingsPhone())
        model.refreshSettings()
        val phones = model.phones.first { it.value != null }.value!!
        val other = phones.first { !it.this_device }
        model.removePhone(other.id)
        model.phones.first { p -> p.value!!.none { it.id == other.id } }
        assertTrue(model.toast.first { it != null }!!.text.startsWith("Signed out: "))
        model.refreshSettings()
        model.phones.first { !it.loading && it.value!!.size == phones.size - 1 }
    }

    @Test
    fun signingThisPhoneOutIsSignOut() = runTest {
        val model = model(SettingsPhone())
        model.refreshSettings()
        val me = model.phones.first { it.value != null }.value!!.first { it.this_device }
        model.removePhone(me.id)
        assertIs<Screen.SignedOut>(model.screen.value)
    }
}
