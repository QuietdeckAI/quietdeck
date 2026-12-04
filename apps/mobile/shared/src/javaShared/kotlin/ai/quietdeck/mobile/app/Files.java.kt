// Compiled into both Android and the JVM (shared/build.gradle.kts adds this folder to each). Adapted from Fleetlayer's
// app (apps/mobile/shared/src/javaShared/.../app/Disk.java.kt, Apache 2.0).
package ai.quietdeck.mobile.app

import java.io.File
import java.io.IOException
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption

actual fun Folder(path: String): Folder = JavaFolder(path)

private class JavaFolder(path: String) : Folder {
    private val dir = File(path)

    override fun read(name: String): ByteArray? {
        if (!fileName(name)) return null
        return try {
            File(dir, name).takeIf { it.isFile }?.readBytes()
        } catch (_: IOException) {
            null
        }
    }

    override fun write(name: String, bytes: ByteArray): Boolean {
        if (!fileName(name)) return false
        val target = File(dir, name)
        var temporary: File? = null
        return try {
            dir.mkdirs()
            temporary = File.createTempFile(".$name.", ".tmp", dir)
            temporary.writeBytes(bytes)
            try {
                Files.move(temporary.toPath(), target.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
            } catch (_: AtomicMoveNotSupportedException) {
                Files.move(temporary.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
            }
            true
        } catch (_: IOException) {
            temporary?.delete()
            false
        } catch (_: SecurityException) {
            temporary?.delete()
            false
        }
    }

    override fun remove(name: String) {
        if (fileName(name)) File(dir, name).delete()
    }

    override fun names(): List<String> = dir.list()?.filter { fileName(it) && File(dir, it).isFile }.orEmpty()
}
