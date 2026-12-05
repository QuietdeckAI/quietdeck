package ai.quietdeck.mobile

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.demo.DemoDeck
import ai.quietdeck.mobile.ui.DeckTheme
import ai.quietdeck.mobile.ui.Root
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.unit.Density
import androidx.compose.ui.use
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import org.jetbrains.skia.EncodedImageFormat
import kotlin.test.Test

/**
 * Pictures of the app's screens on the demo deck, at an iPhone's size, light and dark: for looking at a change without
 * a phone (`scripts/on-dev kmp screens` copies them to apps/mobile/out/screens). Only with QUIETDECK_SCREENS set to
 * the folder to write them in; otherwise it does nothing.
 */
class ScreensTest {
    @Test
    fun screens() {
        val out = System.getenv("QUIETDECK_SCREENS")?.let(::File) ?: return
        out.mkdirs()
        for (dark in listOf(false, true)) {
            for (tab in listOf("Inbox", "Work", "Status", "Focus", "Sessions")) {
                shoot(File(out, "${tab.lowercase()}-${if (dark) "dark" else "light"}.png"), dark, tab)
            }
        }
        shoot(File(out, "signin-dark.png"), dark = true, tab = null)
        for (dark in listOf(false, true)) shoot(File(out, "settings-${if (dark) "dark" else "light"}.png"), dark, "Inbox", open = "settings")
    }

    private fun shoot(file: File, dark: Boolean, tab: String?, open: String? = null) {
        val model = AppModel(DemoPhone, CoroutineScope(SupervisorJob() + Dispatchers.Default), DemoDeck::http)
        if (tab != null) model.demo()
        ImageComposeScene(width = 1179, height = 2556, density = Density(3f)) {
            DeckTheme(dark) { Root(model, start = tab ?: "Inbox", open = open) }
        }.use { scene ->
            // The demo deck answers on other threads: render until what the screen asked for has come back.
            var time = 0L
            repeat(12) {
                scene.render(time)
                time += 100_000_000L
                Thread.sleep(100)
            }
            file.writeBytes(scene.render(time).encodeToData(EncodedImageFormat.PNG)!!.bytes)
        }
    }
}
