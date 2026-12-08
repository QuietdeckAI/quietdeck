package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.PushPlatform
import io.ktor.client.HttpClient

/**
 * What the app needs from the phone it runs on, made by each platform (`Phone.ios.kt`, `Phone.android.kt`): its name
 * (Settings on the deck lists it), where it keeps the deck's address, its token and its files, the sign-in sheet, and an HTTP
 * client over the platform's own stack.
 */
interface Phone {
    val name: String

    /** Plain settings: the deck's address. */
    val settings: Keep

    /** Secrets: the phone's token, in the Keychain on iOS and in a file sealed by the Android Keystore. */
    val secrets: Keep

    val sheet: SignInSheet

    /** The app's own folder: what the deck last showed, and the outbox (app/Keeping.kt). */
    val files: Folder

    fun http(): HttpClient

    /** Pings as notifications (core/Push.kt): null where the app doesn't get them (Android for now, tests). */
    val push: PushPlatform? get() = null
}

/** Small values kept on the phone, by name; null forgets one. */
interface Keep {
    fun read(name: String): String?

    fun write(name: String, value: String?)
}

class MemoryKeep(initial: Map<String, String> = emptyMap()) : Keep {
    private val held = HashMap(initial)

    override fun read(name: String): String? = held[name]

    override fun write(name: String, value: String?) {
        if (value == null) held.remove(name) else held[name] = value
    }
}

/**
 * The system's sign-in sheet: `ASWebAuthenticationSession` on iOS, a Custom Tab on Android. It opens `url` and answers
 * the address the page sends the person back to (`ai.quietdeck.app:/signin?…`), or null when they closed it.
 */
interface SignInSheet {
    suspend fun authenticate(url: String, callbackScheme: String): String?
}

class SignInProblem(message: String) : Exception(message)
