package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.demo.DemoDeck
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

private suspend fun <T> soon(ms: Long = 5_000, block: suspend () -> T): T = withContext(Dispatchers.Default) { withTimeout(ms) { block() } }

/** The phone's Settings, against the demo deck as a signed-in deck. */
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

    private fun model(phone: Phone) =
        AppModel(phone, CoroutineScope(SupervisorJob() + Dispatchers.Default), DemoDeck::http).also { it.start() }

    @Test
    fun theThemeIsKeptOnThePhone() {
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
        val before = soon { model.deckSettings.first { it.value != null } }.value!!
        assertEquals(5, before.undoSeconds)
        model.setUndoSeconds(15)
        assertEquals(15, model.deckSettings.value.value!!.undoSeconds, "shown at once")
        // What the deck kept, read again: 15, and the chat shortcuts the phone doesn't show are still there.
        model.refreshSettings()
        val after = soon { model.deckSettings.first { !it.loading && it.value?.undoSeconds == 15 } }.value!!
        assertEquals(before["chat_shortcuts"]!!.jsonArray, after["chat_shortcuts"]!!.jsonArray)
    }

    @Test
    fun anAnswerWaitsTheDecksUndoWindow() = runTest {
        // Before the deck's settings have come: the web app's 3 seconds.
        assertEquals(3, (null as JsonObject?).undoSeconds)
        val model = model(SettingsPhone())
        soon { model.deckSettings.first { it.value != null } }
        model.setUndoSeconds(0)
        soon { model.deckSettings.first { !it.loading && it.value.undoSeconds == 0 } }
        model.want("work")
        val report = soon { model.reports.first { it["work"]?.value?.report != null } }["work"]!!.value!!.report!!
        model.answer("work", report, "refund", "choice", "Which refund?", "Refund half", "c_1")
        // Off: sent at once, well before the 3 seconds it would otherwise wait.
        soon(1_500) { model.pending.first { it.isEmpty() } }
    }

    @Test
    fun signingAnotherPhoneOutTakesItOffTheList() = runTest {
        val model = model(SettingsPhone())
        model.refreshSettings()
        val phones = soon { model.phones.first { it.value != null } }.value!!
        val other = phones.first { !it.this_device }
        model.removePhone(other.id)
        soon { model.phones.first { p -> p.value!!.none { it.id == other.id } } }
        assertTrue(soon { model.toast.first { it != null } }!!.text.startsWith("Signed out: "))
        model.refreshSettings()
        soon { model.phones.first { !it.loading && it.value!!.size == phones.size - 1 } }
    }

    @Test
    fun signingThisPhoneOutIsSignOut() = runTest {
        val model = model(SettingsPhone())
        model.refreshSettings()
        val me = soon { model.phones.first { it.value != null } }.value!!.first { it.this_device }
        model.removePhone(me.id)
        assertIs<Screen.SignedOut>(model.screen.value)
    }
}
