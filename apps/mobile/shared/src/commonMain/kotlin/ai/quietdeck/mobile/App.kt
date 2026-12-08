package ai.quietdeck.mobile

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.app.Folder
import ai.quietdeck.mobile.app.MemoryFolder
import ai.quietdeck.mobile.app.MemoryKeep
import ai.quietdeck.mobile.app.Phone
import ai.quietdeck.mobile.app.SignInSheet
import ai.quietdeck.mobile.demo.DemoDeck
import ai.quietdeck.mobile.ui.DeckTheme
import ai.quietdeck.mobile.ui.Root
import ai.quietdeck.mobile.ui.activitySpinning
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/**
 * The whole app, the same on iOS and Android: each platform's host only puts it on screen, with its launch arguments
 * and the [Phone] it runs on. `-demo` opens on the made-up deck and keeps nothing on the phone; `-demoTheme light` or
 * `dark` picks the theme (otherwise Settings' choice, or the phone's); `-tab Status` opens on that tab and `-open settings`
 * on Settings (the screenshots). `-shotReady <folder>` writes `shot-ready` there once the screen has drawn and the
 * deck's answers are in, so CI's screenshot waits for that instead of a fixed time (a shot taken before the first frame
 * came out blank).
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
    val shotReady = arguments.zipWithNext().firstOrNull { it.first == "-shotReady" }?.second
    DeckTheme(dark) { Root(model, tab, open) }
    if (shotReady != null) LaunchedEffect(shotReady) { drawn(model, Folder(shotReady)) }
}

/**
 * The screen is ready to photograph: it has drawn, the deck has answered at least once (a signed-in screen asks at
 * once; sign-in never does, so that wait gives up), and for a second and a half nothing has loaded and the activity
 * spinner hasn't been on screen. One check of `busy` wasn't enough: a load that began during the wait after it left its
 * spinner in two pictures of three (sc-10691), and `busy` is false before the first load begins. Nor was the model's
 * quiet alone: on a slow runner the spinner, which outlives its load by its fade, was still in a Sessions picture.
 */
private suspend fun drawn(model: AppModel, folder: Folder) {
    repeat(2) { withFrameNanos {} }
    withTimeoutOrNull(5_000) { model.answers.first { it > 0 } }
    // At most 20 seconds of this: a picture with a spinner beats none.
    val active = combine(model.busy, activitySpinning) { busy, spinning -> busy || spinning }
    withTimeoutOrNull(20_000) {
        do {
            active.first { !it }
        } while (withTimeoutOrNull(1_500) { active.first { it } } != null)
    }
    repeat(2) { withFrameNanos {} }
    folder.write("shot-ready", ByteArray(0))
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
