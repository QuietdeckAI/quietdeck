package ai.quietdeck.mobile.app

import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp

/** A phone on the JVM, for the tests: kept in memory, with no sign-in sheet. */
class JvmPhone(override val sheet: SignInSheet = object : SignInSheet {
    override suspend fun authenticate(url: String, callbackScheme: String): String? = null
}) : Phone {
    override val name = "JVM"
    override val settings: Keep = MemoryKeep()
    override val secrets: Keep = MemoryKeep()
    override val files: Folder = MemoryFolder()

    override fun http(): HttpClient = HttpClient(OkHttp) { deckDefaults() }
}
