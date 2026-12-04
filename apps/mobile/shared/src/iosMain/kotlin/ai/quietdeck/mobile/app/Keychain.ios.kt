// Adapted from Fleetlayer's apps/mobile (Keychain.ios.kt), Apache License 2.0: changed for Quietdeck's service name
// and its Keep interface.
package ai.quietdeck.mobile.app

import kotlinx.cinterop.CPointer
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.IntVar
import kotlinx.cinterop.UByteVar
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.alloc
import kotlinx.cinterop.convert
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.usePinned
import kotlinx.cinterop.value
import platform.CoreFoundation.CFDataCreate
import platform.CoreFoundation.CFDataGetBytePtr
import platform.CoreFoundation.CFDataGetLength
import platform.CoreFoundation.CFDataRef
import platform.CoreFoundation.CFDictionaryCreateMutable
import platform.CoreFoundation.CFDictionarySetValue
import platform.CoreFoundation.CFNumberCreate
import platform.CoreFoundation.CFMutableDictionaryRef
import platform.CoreFoundation.CFRelease
import platform.CoreFoundation.CFStringCreateWithCString
import platform.CoreFoundation.CFTypeRef
import platform.CoreFoundation.CFTypeRefVar
import platform.CoreFoundation.kCFAllocatorDefault
import platform.CoreFoundation.kCFBooleanTrue
import platform.CoreFoundation.kCFNumberSInt32Type
import platform.CoreFoundation.kCFStringEncodingUTF8
import platform.CoreFoundation.kCFTypeDictionaryKeyCallBacks
import platform.CoreFoundation.kCFTypeDictionaryValueCallBacks
import platform.Security.SecItemAdd
import platform.Security.SecItemCopyMatching
import platform.Security.SecItemDelete
import platform.Security.errSecSuccess
import platform.Security.kSecAttrAccessible
import platform.Security.kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
import platform.Security.kSecAttrAccount
import platform.Security.kSecAttrService
import platform.Security.kSecClass
import platform.Security.kSecClassGenericPassword
import platform.Security.kSecReturnData
import platform.Security.kSecValueData

/**
 * Secrets in the Keychain: a generic password per name, service `ai.quietdeck.app`, readable only on this phone once it
 * has been unlocked since starting (never in a backup that goes to another phone).
 */
@OptIn(ExperimentalForeignApi::class)
class KeychainKeep : Keep {
    override fun read(name: String): String? = Cf.scoped { cf ->
        val query = cf.dictionary(
            kSecClass to kSecClassGenericPassword,
            kSecAttrService to cf.string(SERVICE),
            kSecAttrAccount to cf.string(name),
            kSecReturnData to kCFBooleanTrue,
        )
        memScoped {
            val out = alloc<CFTypeRefVar>()
            if (SecItemCopyMatching(query, out.ptr) != errSecSuccess) return@scoped null
            val data = out.value ?: return@scoped null
            try {
                Cf.bytes(data.reinterpret())?.decodeToString()
            } finally {
                CFRelease(data)
            }
        }
    }

    override fun write(name: String, value: String?) {
        Cf.scoped { cf ->
            val base = arrayOf(
                kSecClass to kSecClassGenericPassword,
                kSecAttrService to cf.string(SERVICE),
                kSecAttrAccount to cf.string(name),
            )
            SecItemDelete(cf.dictionary(*base))
            if (value == null) return@scoped
            val add = cf.dictionary(
                *base,
                kSecValueData to cf.data(value.encodeToByteArray()),
                kSecAttrAccessible to kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            )
            SecItemAdd(add, null)
        }
    }

    companion object {
        const val SERVICE = "ai.quietdeck.app"
    }
}

/** Core Foundation values made for one call, released together when it ends. */
@OptIn(ExperimentalForeignApi::class)
internal class Cf private constructor() {
    private val made = mutableListOf<CFTypeRef>()

    /** Keeps `value` until the scope ends, and answers it. */
    fun <T : CPointer<*>> own(value: T?): T? {
        value?.let { made += it.reinterpret() }
        return value
    }

    fun string(text: String): CFTypeRef? = own(CFStringCreateWithCString(kCFAllocatorDefault, text, kCFStringEncodingUTF8))

    fun number(value: Int): CFTypeRef? = own(
        memScoped {
            val held = alloc<IntVar>()
            held.value = value
            CFNumberCreate(kCFAllocatorDefault, kCFNumberSInt32Type, held.ptr)
        },
    )

    fun data(bytes: ByteArray): CFTypeRef? = own(
        if (bytes.isEmpty()) {
            CFDataCreate(kCFAllocatorDefault, null, 0)
        } else {
            bytes.usePinned { CFDataCreate(kCFAllocatorDefault, it.addressOf(0).reinterpret<UByteVar>(), bytes.size.convert()) }
        },
    )

    fun dictionary(vararg pairs: Pair<CFTypeRef?, CFTypeRef?>): CFMutableDictionaryRef? {
        val dictionary = own(CFDictionaryCreateMutable(kCFAllocatorDefault, 0, kCFTypeDictionaryKeyCallBacks.ptr, kCFTypeDictionaryValueCallBacks.ptr))
        for ((key, value) in pairs) CFDictionarySetValue(dictionary, key, value)
        return dictionary
    }

    private fun release() {
        for (value in made.asReversed()) CFRelease(value)
        made.clear()
    }

    companion object {
        fun <R> scoped(work: (Cf) -> R): R {
            val cf = Cf()
            try {
                return work(cf)
            } finally {
                cf.release()
            }
        }

        /** A `CFData`'s bytes. */
        fun bytes(data: CFDataRef?): ByteArray? {
            data ?: return null
            val size = CFDataGetLength(data).toInt()
            if (size == 0) return ByteArray(0)
            return CFDataGetBytePtr(data)?.readBytes(size)
        }
    }
}
