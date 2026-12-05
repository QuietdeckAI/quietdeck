package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.PushPlatform
import io.ktor.client.HttpClient
import io.ktor.client.engine.darwin.Darwin
import platform.Foundation.NSUserDefaults
import platform.UIKit.UIDevice

/** The iPhone: settings in `UserDefaults`, the token in the Keychain, `ASWebAuthenticationSession`, URLSession. */
class IosPhone : Phone {
    override val name: String = UIDevice.currentDevice.name

    override val settings: Keep = object : Keep {
        private val defaults = NSUserDefaults.standardUserDefaults

        override fun read(name: String): String? = defaults.stringForKey("quietdeck.$name")

        override fun write(name: String, value: String?) {
            if (value == null) defaults.removeObjectForKey("quietdeck.$name") else defaults.setObject(value, "quietdeck.$name")
        }
    }

    override val secrets: Keep = KeychainKeep()

    override val sheet: SignInSheet = WebSheet()

    override val files: Folder = Folder(applicationSupport() + "/quietdeck")

    override fun http(): HttpClient = HttpClient(Darwin) { deckDefaults() }

    /** Pings, from iOS 26, once the Swift host has set up [IosPushBridge]. */
    override val push: PushPlatform = IosPush(IosPush.group())
}
