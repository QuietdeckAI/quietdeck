package ai.quietdeck.mobile.app

// Adapted from Fleetlayer's apps/mobile/shared/src/iosMain/kotlin/ai/fleetlayer/mobile/app/Push.ios.kt (Apache-2.0,
// same owner): one registration for the one deck, kept as one Keychain item.

import ai.quietdeck.mobile.core.PushPlatform
import ai.quietdeck.mobile.core.PushRegistration
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.alloc
import kotlinx.cinterop.convert
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.usePinned
import kotlinx.cinterop.value
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import platform.CoreFoundation.CFRelease
import platform.CoreFoundation.CFTypeRefVar
import platform.CoreFoundation.kCFBooleanTrue
import platform.Foundation.NSBundle
import platform.Foundation.NSData
import platform.Foundation.NSOperatingSystemVersion
import platform.Foundation.NSProcessInfo
import platform.Foundation.create
import platform.Foundation.dataWithContentsOfFile
import platform.Security.SecItemAdd
import platform.Security.SecItemCopyMatching
import platform.Security.SecItemDelete
import platform.Security.SecRandomCopyBytes
import platform.Security.errSecSuccess
import platform.Security.kSecAttrAccessGroup
import platform.Security.kSecAttrAccessible
import platform.Security.kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
import platform.Security.kSecAttrAccount
import platform.Security.kSecAttrService
import platform.Security.kSecClass
import platform.Security.kSecClassGenericPassword
import platform.Security.kSecRandomDefault
import platform.Security.kSecReturnData
import platform.Security.kSecValueData
import platform.UserNotifications.UNAuthorizationOptionAlert
import platform.UserNotifications.UNAuthorizationOptionBadge
import platform.UserNotifications.UNAuthorizationOptionSound
import platform.UserNotifications.UNUserNotificationCenter

/**
 * What the iPhone app's Swift side does for push, which Kotlin can't: the X-Wing key's recipient (CryptoKit's, in
 * AgePq.swift) and Apple's push token (the app delegate's). The host sets [recipient] and [askApple] when it starts and
 * calls the others as the system does.
 */
@OptIn(ExperimentalForeignApi::class)
object IosPushBridge {
    /** The `age1pq1…` recipient of the identity a 32-byte seed makes; null before iOS 26. Set by the host. */
    var recipient: ((NSData) -> String?)? = null

    /** `UIApplication.shared.registerForRemoteNotifications()`, which Kotlin can't call. Set by the host. */
    var askApple: (() -> Unit)? = null

    internal var waiting: CompletableDeferred<String?>? = null
    internal var lastToken: String? = null

    /** Called when the token changes, so the relay hears it. Set by the app. */
    internal var changed: (() -> Unit)? = null

    /** `application(_:didRegisterForRemoteNotificationsWithDeviceToken:)`. */
    fun tokenArrived(token: NSData) {
        val size = token.length.toInt()
        val bytes = if (size == 0) ByteArray(0) else token.bytes?.readBytes(size) ?: ByteArray(0)
        val hex = bytes.joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
        val before = lastToken
        lastToken = hex
        waiting?.complete(hex)
        if (before != null && before != hex) changed?.invoke()
    }

    /** `application(_:didFailToRegisterForRemoteNotificationsWithError:)`: no push on this phone for now. */
    fun tokenFailed() {
        waiting?.complete(null)
    }
}

/**
 * Push on the iPhone (sc-9545): only from iOS 26, whose CryptoKit has the X-Wing key pings are sealed to. Apple's
 * sandbox for builds signed for development (their profile says `aps-environment` development), production for the
 * App Store's. The registration (with its key's seed) is a Keychain item in the App Group, where the notification
 * service extension reads the seed.
 */
@OptIn(ExperimentalForeignApi::class)
class IosPush(private val group: String?) : PushPlatform {
    override val app: String = NSBundle.mainBundle.bundleIdentifier ?: "ai.quietdeck.app"

    override val platform: String?
        get() {
            val ios26 = NSProcessInfo.processInfo.isOperatingSystemAtLeastVersion(
                kotlinx.cinterop.cValue<NSOperatingSystemVersion> {
                    majorVersion = 26
                    minorVersion = 0
                    patchVersion = 0
                },
            )
            val ready = ios26 && IosPushBridge.recipient != null && IosPushBridge.askApple != null
            return if (!ready) null else if (sandbox()) "apns-sandbox" else "apns"
        }

    override suspend fun token(): String? = withContext(Dispatchers.Main) {
        IosPushBridge.lastToken?.let { return@withContext it }
        val allowed = CompletableDeferred<Boolean>()
        UNUserNotificationCenter.currentNotificationCenter().requestAuthorizationWithOptions(
            UNAuthorizationOptionAlert or UNAuthorizationOptionSound or UNAuthorizationOptionBadge,
        ) { granted, _ -> allowed.complete(granted) }
        if (!allowed.await()) return@withContext null
        val arrived = CompletableDeferred<String?>()
        IosPushBridge.waiting = arrived
        val askApple = IosPushBridge.askApple ?: return@withContext null
        askApple()
        withTimeoutOrNull(30_000) { arrived.await() }.also { IosPushBridge.waiting = null }
    }

    override fun newSeed(): ByteArray {
        val seed = ByteArray(32)
        // A seed left as zeros would be a key anyone can make: no registration rather than that.
        val status = seed.usePinned { SecRandomCopyBytes(kSecRandomDefault, 32u, it.addressOf(0)) }
        check(status == errSecSuccess) { "SecRandomCopyBytes failed ($status): not registering for push" }
        return seed
    }

    override fun listen(tokenChanged: () -> Unit) {
        IosPushBridge.changed = tokenChanged
    }

    override fun recipient(seed: ByteArray): String? {
        val data = seed.usePinned { NSData.create(bytes = it.addressOf(0), length = seed.size.convert()) }
        return IosPushBridge.recipient?.invoke(data)
    }

    override fun load(): PushRegistration? = Cf.scoped { cf ->
        val query = cf.dictionary(*item(cf), kSecReturnData to kCFBooleanTrue)
        memScoped {
            val out = alloc<CFTypeRefVar>()
            if (SecItemCopyMatching(query, out.ptr) != errSecSuccess) return@scoped null
            val data = out.value ?: return@scoped null
            try {
                Cf.bytes(data.reinterpret())?.decodeToString()?.let { PushRegistration.read(it) }
            } finally {
                CFRelease(data)
            }
        }
    }

    override fun save(registration: PushRegistration?) {
        Cf.scoped { cf ->
            SecItemDelete(cf.dictionary(*item(cf)))
            if (registration == null) return@scoped
            SecItemAdd(
                cf.dictionary(
                    *item(cf),
                    kSecValueData to cf.data(registration.write().encodeToByteArray()),
                    // The notification service opens pings on a locked phone, once it has been unlocked since starting.
                    kSecAttrAccessible to kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
                ),
                null,
            )
        }
    }

    private fun item(cf: Cf) = listOfNotNull(
        kSecClass to kSecClassGenericPassword,
        kSecAttrService to cf.string(SERVICE),
        kSecAttrAccount to cf.string(ACCOUNT),
        group?.let { kSecAttrAccessGroup to cf.string(it) },
    ).toTypedArray()

    companion object {
        /** The Keychain item the notification service extension reads (NotificationService.swift). */
        const val SERVICE = "ai.quietdeck.mobile.push"
        const val ACCOUNT = "deck"

        /** The App Group the app and its notification service share, from Info.plist (`QuietdeckAppGroup`). */
        fun group(): String? = (NSBundle.mainBundle.objectForInfoDictionaryKey("QuietdeckAppGroup") as? String)?.takeIf { it.isNotEmpty() }

        /** Whether this build's profile is a development one: its push token is for Apple's sandbox. */
        private fun sandbox(): Boolean {
            val path = NSBundle.mainBundle.pathForResource("embedded", "mobileprovision") ?: return false
            val data = NSData.dataWithContentsOfFile(path) ?: return false
            val text = data.bytes?.readBytes(data.length.toInt())?.decodeToString() ?: return false
            val at = text.indexOf("<key>aps-environment</key>")
            if (at < 0) return false
            return text.substring(at, minOf(text.length, at + 80)).contains("<string>development</string>")
        }
    }
}
