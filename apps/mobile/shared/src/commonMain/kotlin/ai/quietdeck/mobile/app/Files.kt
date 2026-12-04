package ai.quietdeck.mobile.app

// Folder, its rules for names and its platform versions are adapted from Fleetlayer's app (apps/mobile/shared/.../app/
// Disk.kt, Disk.ios.kt and Disk.java.kt, Apache 2.0), cut down to what Quietdeck keeps.

/**
 * A folder on the phone holding small files written whole: what the deck last showed (so a tab opens at once, and
 * with no connection) and the outbox. Each write is atomic, to a temporary file renamed over the old one, so a file is
 * always all of one version or all of the one before. On iOS a file is readable once the phone has been unlocked since
 * it started.
 *
 * Names are a file's own name, never a path: one with a `/` or starting with `.` (the temporary files) is refused.
 */
interface Folder {
    fun read(name: String): ByteArray?

    /** False when it couldn't be written (the disk full): what was there stays. */
    fun write(name: String, bytes: ByteArray): Boolean

    fun remove(name: String)

    /** The files in it, by name, temporary ones left out. */
    fun names(): List<String>
}

/** The folder at `path`, on the platform's own files; made when the first file is written. */
expect fun Folder(path: String): Folder

/** Whether `name` is a file's own name: not a path, not hidden, not a temporary file. */
internal fun fileName(name: String): Boolean = name.isNotEmpty() && '/' !in name && '\\' !in name && !name.startsWith(".")

/** A folder held in memory: gone when the app closes (the demo deck, tests). */
class MemoryFolder : Folder {
    private val held = HashMap<String, ByteArray>()

    override fun read(name: String): ByteArray? = held[name]?.copyOf()

    override fun write(name: String, bytes: ByteArray): Boolean {
        if (!fileName(name)) return false
        held[name] = bytes.copyOf()
        return true
    }

    override fun remove(name: String) {
        held.remove(name)
    }

    override fun names(): List<String> = held.keys.sorted()
}
