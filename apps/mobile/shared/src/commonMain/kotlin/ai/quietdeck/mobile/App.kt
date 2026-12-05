package ai.quietdeck.mobile

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.app.MemoryFolder
import ai.quietdeck.mobile.app.MemoryKeep
import ai.quietdeck.mobile.app.Phone
import ai.quietdeck.mobile.app.SignInSheet
import ai.quietdeck.mobile.demo.DemoDeck
import ai.quietdeck.mobile.ui.DeckTheme
import ai.quietdeck.mobile.ui.Root
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

/**
 * The whole app, the same on iOS and Android: each platform's host only puts it on screen, with its launch arguments
 * and the [Phone] it runs on. `-demo` opens on the made-up deck and keeps nothing on the phone; `-demoTheme light` or
 * `dark` picks the theme (otherwise Settings' choice, or the phone's); `-tab Status` opens on that tab and `-open settings`
 * on Settings (the screenshots).
 */
@Composable
fun App(arguments: List<String> = emptyList(), phone: Phone? = null) {
    val model = remember { Started.get(arguments, phone) }
    val theme = arguments.zipWithNext().firstOrNull { it.first == "-demoTheme" }?.second
    val chosen by model.theme.collectAsState()
    val dark = when (theme ?: chosen) {
        AppModel.LIGHT -> false
        AppModel.DARK -> true
        else -> isSystemInDarkTheme()
    }
    val tab = arguments.zipWithNext().firstOrNull { it.first == "-tab" }?.second ?: "Inbox"
    val open = arguments.zipWithNext().firstOrNull { it.first == "-open" }?.second
    DeckTheme(dark) { Root(model, tab, open) }
}

object Product {
    const val NAME = "Quietdeck"
}

/**
 * The app's state, made once for the process: it outlives the host's screen (an Android activity made again when the
 * phone turns).
 */
private object Started {
    private var model: AppModel? = null

    fun get(arguments: List<String>, phone: Phone?): AppModel = model ?: run {
        val demo = "-demo" in arguments || phone == null
        val on = phone?.takeUnless { demo } ?: DemoPhone
        AppModel(on, CoroutineScope(SupervisorJob() + Dispatchers.Main), DemoDeck::http, work = Dispatchers.Default).also {
            model = it
            if (demo) it.demo() else it.start()
        }
    }
}

/** With `-demo`: a phone that keeps nothing and has no sign-in sheet. */
internal object DemoPhone : Phone {
    override val name = "Demo"
    override val settings = MemoryKeep()
    override val secrets = MemoryKeep()
    override val files = MemoryFolder()
    override val sheet = object : SignInSheet {
        override suspend fun authenticate(url: String, callbackScheme: String): String? = null
    }

    override fun http() = DemoDeck.http()
}
