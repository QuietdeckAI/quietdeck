package ai.quietdeck.mobile

import ai.quietdeck.mobile.app.IosPhone
import androidx.compose.ui.uikit.OnFocusBehavior
import androidx.compose.ui.window.ComposeUIViewController
import platform.Foundation.NSProcessInfo
import platform.UIKit.UIViewController

/** What the iOS host shows: the shared app in a view controller, with the app's launch arguments and the iPhone. */
// Named like the type it makes, and called only from Swift, which Kotlin can't see.
@Suppress("FunctionName", "unused")
fun MainViewController(): UIViewController {
    val arguments = NSProcessInfo.processInfo.arguments.map { it.toString() }
    val phone = IosPhone()
    // Screens make room for the keyboard themselves, so the whole app isn't moved up to keep a focused field in view.
    return ComposeUIViewController(configure = { onFocusBehavior = OnFocusBehavior.DoNothing }) { App(arguments, phone) }
}
