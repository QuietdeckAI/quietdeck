package ai.quietdeck.mobile

import ai.quietdeck.mobile.ui.DeckTheme
import ai.quietdeck.mobile.ui.Shell
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable

/**
 * The whole app, the same on iOS and Android: each platform's host only puts it on screen, with its launch arguments
 * (`-demoTheme light|dark` picks the theme for pictures; otherwise it follows the phone).
 */
@Composable
fun App(arguments: List<String> = emptyList()) {
    val theme = arguments.zipWithNext().firstOrNull { it.first == "-demoTheme" }?.second
    val dark = when (theme) {
        "light" -> false
        "dark" -> true
        else -> isSystemInDarkTheme()
    }
    DeckTheme(dark) { Shell() }
}

object Product {
    const val NAME = "Quietdeck"
}
