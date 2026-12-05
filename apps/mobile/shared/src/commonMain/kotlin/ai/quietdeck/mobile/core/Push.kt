package ai.quietdeck.mobile.core

// Adapted from Fleetlayer's apps/mobile/shared/src/commonMain/kotlin/ai/fleetlayer/mobile/core/Push.kt (Apache-2.0,
// same owner): one deck in place of several fleets, and Ktor in place of Fleetlayer's transport.

import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import io.ktor.http.contentType
import io.ktor.http.isSuccess
import kotlin.coroutines.cancellation.CancellationException
import kotlin.io.encoding.Base64
import kotlinx.serialization.Serializable

/**
 * Pings on the phone (sc-9545). The deck says which push relays it pushes through (`GET /phones/push`); the phone
 * registers its system push token with one of them, which gives back a handle (the right to push to this phone) and a
 * key (the right to change or remove the registration). The phone then gives the deck the relay, the handle and the
 * recipient of a key only the phone holds (`PUT /phones/push`), and the deck seals every ping to that key: the relay
 * and Apple carry it without being able to read it.
 */
@Serializable
data class PushOffer(
    /** The relays the deck pushes through, the first one preferred. Empty: it doesn't push to phones. */
    val relays: List<String> = emptyList(),
    /** Whether the deck already has this phone's registration. */
    val on: Boolean = false,
)

@Serializable
data class PushGiven(val relay: String, val handle: String, val recipient: String)

/** What the phone keeps of its registration. The seed is the key that opens its pings. */
@Serializable
data class PushRegistration(
    val relay: String,
    val handle: String,
    val key: String,
    /** The system push token it was registered with, to notice when the system gives a new one. */
    val token: String,
    val platform: String,
    /** The identity's 32 bytes, base64. */
    val seed: String,
    /** Whether the deck has been given this registration. */
    val given: Boolean = false,
) {
    val seedBytes: ByteArray get() = Base64.Default.decode(seed)

    fun write(): String = DeckJson.encodeToString(serializer(), this)

    companion object {
        fun read(text: String): PushRegistration? = runCatching { DeckJson.decodeFromString(serializer(), text) }.getOrNull()
    }
}

/** What the platform gives push: its token, the key's recipient, and where the registration is kept. */
interface PushPlatform {
    /** The app's ID, as the relay knows it (the bundle ID). */
    val app: String

    /** `apns` or `apns-sandbox`; null where this phone can't open sealed pings (before iOS 26). */
    val platform: String?

    /** The system's push token, after asking the person the first time; null when refused or not to be had. */
    suspend fun token(): String?

    /** 32 random bytes, a new identity's seed; throws when the system's random source fails. */
    fun newSeed(): ByteArray

    /** The `age1pq1…` recipient of the identity a seed makes. */
    fun recipient(seed: ByteArray): String?

    fun load(): PushRegistration?

    /** Keeps the registration where the code that opens pings can read it; null removes it. */
    fun save(registration: PushRegistration?)

    /** Tells the app when the system's push token changes. */
    fun listen(tokenChanged: () -> Unit) {}
}

/** A push relay's answer that wasn't a success. */
class RelayProblem(val status: Int, message: String) : Exception(message)

/** A push relay (Fleetlayer's `fleetlayer-push`): `POST /v1/devices`, then `PUT` and `DELETE` with the key. */
class PushRelay(private val address: String, private val http: HttpClient) {
    private suspend fun send(method: HttpMethod, path: String, key: String?, body: String?): HttpResponse {
        val response = http.request(address.trimEnd('/') + path) {
            this.method = method
            key?.let { header("Authorization", "Bearer $it") }
            if (body != null) {
                contentType(ContentType.Application.Json)
                setBody(body)
            }
        }
        if (!response.status.isSuccess()) throw RelayProblem(response.status.value, "the push relay answered ${response.status.value}")
        return response
    }

    @Serializable
    private data class Device(val app: String? = null, val platform: String, val token: String)

    @Serializable
    private data class Registered(val handle: String, val key: String)

    /** Registers the phone: its handle and key. */
    suspend fun register(app: String, platform: String, token: String): Pair<String, String> {
        val body = DeckJson.encodeToString(Device.serializer(), Device(app, platform, token))
        val r = DeckJson.decodeFromString(Registered.serializer(), send(HttpMethod.Post, "/v1/devices", null, body).bodyAsText())
        return r.handle to r.key
    }

    suspend fun update(handle: String, key: String, platform: String, token: String) {
        send(HttpMethod.Put, "/v1/devices/$handle", key, DeckJson.encodeToString(Device.serializer(), Device(null, platform, token)))
    }

    suspend fun remove(handle: String, key: String) {
        send(HttpMethod.Delete, "/v1/devices/$handle", key, null)
    }
}

/**
 * Makes the phone's push registration current: registers with the offered relay when there's none (or the deck stopped
 * offering its relay), tells the relay a new system token, and gives the deck the registration when it doesn't have it.
 * Errors are left to the caller, which tries again later. A deck from before push (no `GET /phones/push`) is left be.
 */
suspend fun refreshPush(platform: PushPlatform, deck: DeckClient, http: HttpClient) {
    val kind = platform.platform ?: return
    val offer = try {
        deck.pushOffer()
    } catch (e: DeckProblem) {
        if (e.status == HttpStatusCode.NotFound.value) return else throw e
    }
    val held = platform.load()
    if (offer.relays.isEmpty()) {
        if (held != null) forgetPush(platform, http)
        return
    }
    val token = platform.token() ?: return
    var registration = held?.takeIf { it.relay in offer.relays }
    if (held != null && registration == null) forgetPush(platform, http)
    if (registration != null && (registration.token != token || registration.platform != kind)) {
        registration = try {
            PushRelay(registration.relay, http).update(registration.handle, registration.key, kind, token)
            registration.copy(token = token, platform = kind)
        } catch (e: RelayProblem) {
            // The relay forgot it (or its key): register afresh.
            if (e.status == 404 || e.status == 401) null else throw e
        }?.also { platform.save(it) }
    }
    if (registration == null) {
        val address = offer.relays.first()
        val seed = platform.newSeed()
        val (handle, key) = PushRelay(address, http).register(platform.app, kind, token)
        registration = PushRegistration(address, handle, key, token, kind, Base64.Default.encode(seed))
        platform.save(registration)
    }
    if (registration.given && offer.on) return
    val recipient = platform.recipient(registration.seedBytes) ?: return
    deck.givePush(PushGiven(registration.relay, registration.handle, recipient))
    platform.save(registration.copy(given = true))
}

/** Takes the push registration away: from the relay, then from the phone. Best effort: the relay may be gone. */
suspend fun forgetPush(platform: PushPlatform, http: HttpClient) {
    val held = platform.load() ?: return
    try {
        PushRelay(held.relay, http).remove(held.handle, held.key)
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
    }
    platform.save(null)
}
