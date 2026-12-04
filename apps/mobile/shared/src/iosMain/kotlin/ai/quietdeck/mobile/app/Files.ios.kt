// Adapted from Fleetlayer's app (apps/mobile/shared/src/iosMain/.../app/Disk.ios.kt, Apache 2.0).
package ai.quietdeck.mobile.app

import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.usePinned
import platform.Foundation.NSApplicationSupportDirectory
import platform.Foundation.NSData
import platform.Foundation.NSDataWritingAtomic
import platform.Foundation.NSDataWritingFileProtectionCompleteUntilFirstUserAuthentication
import platform.Foundation.NSFileManager
import platform.Foundation.NSSearchPathForDirectoriesInDomains
import platform.Foundation.NSUserDomainMask
import platform.Foundation.create
import platform.Foundation.dataWithContentsOfFile
import platform.Foundation.writeToFile

actual fun Folder(path: String): Folder = IosFolder(path)

/** The app's own Application Support folder, where what it keeps lives (not backed up to other phones' use). */
fun applicationSupport(): String =
    (NSSearchPathForDirectoriesInDomains(NSApplicationSupportDirectory, NSUserDomainMask, true).firstOrNull() as? String)
        ?: error("no Application Support folder")

@OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)
private class IosFolder(private val path: String) : Folder {
    private val files get() = NSFileManager.defaultManager

    private fun at(name: String) = "$path/$name"

    override fun read(name: String): ByteArray? {
        if (!fileName(name)) return null
        val data = NSData.dataWithContentsOfFile(at(name)) ?: return null
        val size = data.length.toInt()
        if (size == 0) return ByteArray(0)
        return data.bytes?.readBytes(size)
    }

    override fun write(name: String, bytes: ByteArray): Boolean {
        if (!fileName(name)) return false
        if (!files.createDirectoryAtPath(path, withIntermediateDirectories = true, attributes = null, error = null)) return false
        val data = if (bytes.isEmpty()) {
            NSData()
        } else {
            bytes.usePinned { NSData.create(bytes = it.addressOf(0), length = bytes.size.convert()) }
        }
        // Written beside it and renamed over it, and readable only once the phone has been unlocked since starting.
        return data.writeToFile(at(name), options = NSDataWritingAtomic or NSDataWritingFileProtectionCompleteUntilFirstUserAuthentication, error = null)
    }

    override fun remove(name: String) {
        if (fileName(name)) files.removeItemAtPath(at(name), error = null)
    }

    override fun names(): List<String> =
        files.contentsOfDirectoryAtPath(path, error = null).orEmpty().mapNotNull { it as? String }.filter(::fileName)
}
