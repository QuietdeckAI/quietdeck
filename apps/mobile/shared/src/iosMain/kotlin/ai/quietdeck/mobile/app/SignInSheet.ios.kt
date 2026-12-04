// Adapted from Fleetlayer's apps/mobile (SignInSheet.ios.kt), Apache License 2.0: only the sign-in sheet, for Quietdeck.
package ai.quietdeck.mobile.app

import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import platform.AuthenticationServices.ASPresentationAnchor
import platform.AuthenticationServices.ASWebAuthenticationPresentationContextProvidingProtocol
import platform.AuthenticationServices.ASWebAuthenticationSession
import platform.AuthenticationServices.ASWebAuthenticationSessionErrorCodeCanceledLogin
import platform.AuthenticationServices.ASWebAuthenticationSessionErrorDomain
import platform.Foundation.NSURL
import platform.UIKit.UIApplication
import platform.UIKit.UIWindow
import platform.UIKit.UIWindowScene
import platform.darwin.NSObject
import platform.darwin.dispatch_async
import platform.darwin.dispatch_get_main_queue

/**
 * The system's sign-in sheet, `ASWebAuthenticationSession`, sharing Safari's cookies (not an ephemeral session): a deck
 * already signed in to in Safari lets the app in with one tap.
 */
class WebSheet : SignInSheet {
    override suspend fun authenticate(url: String, callbackScheme: String): String? = present(url, callbackScheme)

    private suspend fun present(url: String, scheme: String): String? = withContext(Dispatchers.Main) {
        val address = NSURL.URLWithString(url) ?: throw SignInProblem("That sign-in service can't be used.")
        suspendCancellableCoroutine { going ->
            val anchor = Anchor()
            val session = ASWebAuthenticationSession(uRL = address, callbackURLScheme = scheme) { back, error ->
                showing = null
                when {
                    back != null -> going.resume(back.absoluteString)
                    error != null && error.domain == ASWebAuthenticationSessionErrorDomain && error.code == ASWebAuthenticationSessionErrorCodeCanceledLogin ->
                        going.resume(null)
                    else -> going.resumeWithException(SignInProblem("Sign-in didn't finish."))
                }
            }
            session.presentationContextProvider = anchor
            session.prefersEphemeralWebBrowserSession = false
            // Held while it's shown: the session must be kept, and it keeps its context provider only weakly.
            showing = session to anchor
            if (!session.start()) {
                showing = null
                going.resumeWithException(SignInProblem("Sign-in didn't finish."))
                return@suspendCancellableCoroutine
            }
            going.invokeOnCancellation { dispatch_async(dispatch_get_main_queue()) { session.cancel() } }
        }
    }

    private var showing: Pair<ASWebAuthenticationSession, Anchor>? = null

    /** The window the sheet is shown over: the app's key window. */
    private class Anchor : NSObject(), ASWebAuthenticationPresentationContextProvidingProtocol {
        override fun presentationAnchorForWebAuthenticationSession(session: ASWebAuthenticationSession): ASPresentationAnchor {
            for (scene in UIApplication.sharedApplication.connectedScenes) {
                val windows = (scene as? UIWindowScene)?.windows ?: continue
                windows.firstOrNull { (it as? UIWindow)?.isKeyWindow() == true }?.let { return it as UIWindow }
            }
            return UIApplication.sharedApplication.connectedScenes.firstNotNullOfOrNull { (it as? UIWindowScene)?.windows?.firstOrNull() as? UIWindow }
                ?: UIWindow()
        }
    }
}
