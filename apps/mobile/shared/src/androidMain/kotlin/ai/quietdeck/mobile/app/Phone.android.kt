package ai.quietdeck.mobile.app

import android.content.Context
import android.os.Build
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import java.io.File
import java.security.KeyStore
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

/** An Android phone: settings in SharedPreferences, secrets in a Keystore-sealed file, Custom Tabs, OkHttp. */
class AndroidPhone(context: Context) : Phone {
    private val app = context.applicationContext

    override val name: String =
        Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL

    override val settings: Keep = object : Keep {
        private val prefs = app.getSharedPreferences("quietdeck", Context.MODE_PRIVATE)

        override fun read(name: String): String? = prefs.getString(name, null)

        override fun write(name: String, value: String?) {
            prefs.edit().apply { if (value == null) remove(name) else putString(name, value) }.apply()
        }
    }

    override val secrets: Keep = SealedKeep(File(app.filesDir, "secrets.sealed"), AesGcmSealer(::keystoreKey))

    override val sheet: SignInSheet = CustomTabSheet()

    override val files: Folder = Folder(File(app.filesDir, "quietdeck").path)

    override fun http(): HttpClient = HttpClient(OkHttp) { deckDefaults() }
}

/**
 * Secrets as one file sealed with a key that never leaves the Android Keystore: a copy of the file is useless on any
 * other phone. A file that won't open (restored from another phone) reads as empty, so the phone is signed out.
 */
class SealedKeep(private val file: File, private val sealer: AesGcmSealer) : Keep {
    private val codec = MapSerializer(String.serializer(), String.serializer())
    private var held: Map<String, String>? = null

    private fun all(): Map<String, String> = held ?: run {
        val plain = runCatching { if (file.exists()) sealer.open(file.readBytes()) else null }.getOrNull()
        (plain?.let { runCatching { Json.decodeFromString(codec, it.decodeToString()) }.getOrNull() } ?: emptyMap())
            .also { held = it }
    }

    override fun read(name: String): String? = all()[name]

    override fun write(name: String, value: String?) {
        val next = all().toMutableMap().apply { if (value == null) remove(name) else put(name, value) }
        held = next
        // A secret that can't be sealed (the Keystore broken) is held only while the app runs.
        try {
            val temp = File(file.parentFile, file.name + ".new")
            temp.writeBytes(sealer.seal(Json.encodeToString(codec, next).encodeToByteArray()))
            temp.renameTo(file)
        } catch (_: Exception) {
        }
    }
}

private const val KEY_NAME = "ai.quietdeck.app.secrets"

/** AES-256-GCM in the Android Keystore, needing no prompt (the token is read at every start), made on first use. */
private fun keystoreKey(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    return (store.getKey(KEY_NAME, null) as? SecretKey) ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
        init(
            KeyGenParameterSpec.Builder(KEY_NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        generateKey()
    }
}
