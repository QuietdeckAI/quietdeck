package ai.quietdeck.mobile.core

import io.ktor.client.HttpClient
import io.ktor.client.plugins.HttpTimeout
import io.ktor.client.plugins.HttpTimeoutConfig
import io.ktor.client.plugins.pluginOrNull
import io.ktor.client.plugins.timeout
import io.ktor.client.request.HttpRequestBuilder
import io.ktor.client.request.header
import io.ktor.client.request.prepareGet
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsChannel
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpMethod
import io.ktor.http.encodeURLParameter
import io.ktor.http.HttpStatusCode
import io.ktor.http.Url
import io.ktor.http.contentType
import io.ktor.http.isSuccess
import io.ktor.utils.io.readLine
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.withContext
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.serializer

/** What the deck answered with, in words for the person: its status and its message. */
class DeckProblem(val status: Int, message: String, cause: Throwable? = null, val offline: Boolean = false) : Exception(message, cause) {
    val signedOut: Boolean get() = status == 401
}

/**
 * The deck didn't answer: one plain line for the person (never the platform's error dump), the detail in the log.
 * On iOS a deck on the local network fails as "offline" until the app is allowed to reach it.
 */
fun unreachable(host: String, e: Throwable): DeckProblem {
    println("Quietdeck: $host didn't answer: $e")
    val off = offline(e)
    val words = if (off) {
        "Couldn't reach $host. Check that Quietdeck may use the local network (Settings, Privacy & Security, Local Network)."
    } else {
        "Couldn't reach $host. Check the address and your connection."
    }
    return DeckProblem(0, words, e, off)
}

/**
 * Tries again every second for up to two minutes while the phone says it's offline: on iOS the first request to a
 * deck on the local network fails that way until the person answers the Local Network prompt, and the try after they
 * allow it goes through. Such a request never reached the deck, so a one-time code isn't spent by it.
 */
suspend fun <T> patiently(seconds: Int = 120, work: suspend () -> T): T {
    var left = seconds
    while (true) {
        try {
            return work()
        } catch (e: DeckProblem) {
            if (!e.offline || left-- <= 0) throw e
            kotlinx.coroutines.delay(1_000)
        }
    }
}

/**
 * The deck's v1 API (`<deck>/api/v1/…`), as the owner on this phone: every request carries the phone's token
 * (`Authorization: Bearer qdp_…`). `http` is Ktor's client over the platform's own stack, or a made-up deck's.
 */
class DeckClient(
    val address: String,
    private val token: String?,
    private val http: HttpClient,
    /** Where answers are decoded: off the main thread in the app (a report can be large). */
    private val decode: CoroutineContext = EmptyCoroutineContext,
) {
    private fun url(path: String) = address.trimEnd('/') + "/api/v1" + path

    private fun HttpRequestBuilder.auth() {
        token?.let { header("Authorization", "Bearer $it") }
    }

    suspend fun <T> call(method: HttpMethod, path: String, body: String?, answer: KSerializer<T>): T {
        val response = try {
            http.request(url(path)) {
                this.method = method
                auth()
                if (body != null) {
                    contentType(ContentType.Application.Json)
                    setBody(body)
                }
            }
        } catch (e: DeckProblem) {
            throw e
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            throw unreachable(Url(address).host, e)
        }
        val text = response.bodyAsText()
        if (!response.status.isSuccess()) {
            val message = runCatching { DeckJson.decodeFromString(ApiError.serializer(), text).error }.getOrNull()
                ?: "${response.status.value} ${response.status.description}"
            throw DeckProblem(response.status.value, message)
        }
        // T is Unit exactly when the serializer is Unit's, so the cast can't fail.
        @Suppress("UNCHECKED_CAST")
        return if (answer == Unit.serializer()) Unit as T else withContext(decode) { DeckJson.decodeFromString(answer, text.ifEmpty { "null" }) }
    }

    suspend inline fun <reified T> get(path: String): T = call(HttpMethod.Get, path, null, serializer())

    suspend inline fun <reified B, reified T> post(path: String, body: B): T =
        call(HttpMethod.Post, path, DeckJson.encodeToString(serializer<B>(), body), serializer())

    suspend fun authState(): AuthState = get("/auth/state")

    /**
     * Checks that the address is a Quietdeck deck (`/.well-known/quietdeck`, public), before sign-in opens there:
     * another service's address (a dashboard that would sign in on its own) is refused with a reason.
     */
    suspend fun identify(): DeckIdentity {
        val host = Url(address).host
        val notADeck = DeckProblem(0, "$host isn't a Quietdeck deck. Check the address: it's the one you open the deck at in a browser.")
        val response = try {
            http.request(address.trimEnd('/') + "/.well-known/quietdeck") { method = HttpMethod.Get }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            throw unreachable(host, e)
        }
        if (!response.status.isSuccess()) throw notADeck
        val identity = runCatching { DeckJson.decodeFromString(DeckIdentity.serializer(), response.bodyAsText()) }.getOrNull()
        if (identity?.service != "quietdeck") throw notADeck
        return identity
    }

    /** A document's report and the cards it names: the Inbox (`inbox`), Work (`work`)… */
    suspend fun inbox(doc: String = "inbox"): Inbox = get(if (doc == "inbox") "/inbox" else "/inbox?doc=${doc.encodeURLParameter()}")

    suspend fun documents(): List<Document> = get("/documents")

    suspend fun info(): DeckInfo = get("/info")

    suspend fun board(): Board = get("/board")

    suspend fun sessions(): List<SessionRow> = get("/sessions")

    suspend fun approveReport(request: ApproveReport): Approving = post("/report/approve", request)

    /** A card's own Approve (`single: true`): the same undo window as Approve All. */
    suspend fun approveCards(request: ApproveAll): Approving = post("/decisions/approve-all", request)

    suspend fun undo(batch: String) {
        call(HttpMethod.Post, "/decisions/undo", DeckJson.encodeToString(Batch.serializer(), Batch(batch)), Unit.serializer())
    }

    suspend fun stop(): StopResult = call(HttpMethod.Post, "/decisions/stop", null, StopResult.serializer())

    suspend fun answer(answer: ReportAnswerAdd): Report = post("/report/answers", answer)

    suspend fun phoneToken(code: String, name: String, verifier: String? = null): PhoneToken =
        post("/auth/phone/token", PhoneTokenRequest(code, name, verifier))

    suspend fun signOut() {
        call(HttpMethod.Post, "/auth/logout", null, AuthState.serializer())
    }

    /**
     * The deck's settings, kept whole as JSON: the phone changes only the fields it shows and sends the rest back as
     * they came, so a setting a newer deck has isn't lost.
     */
    suspend fun settings(): JsonObject = get("/settings")

    suspend fun saveSettings(settings: JsonObject): JsonObject =
        call(HttpMethod.Put, "/settings", DeckJson.encodeToString(JsonObject.serializer(), settings), JsonObject.serializer())

    suspend fun phones(): List<PhoneInfo> = get("/phones")

    /** Signs a phone out: its token stops working at once. */
    suspend fun removePhone(id: Long) {
        call(HttpMethod.Delete, "/phones/$id", null, Unit.serializer())
    }

    /** Where this phone may register for pings, and whether it has (core/Push.kt). */
    suspend fun pushOffer(): PushOffer = get("/phones/push")

    suspend fun givePush(given: PushGiven) {
        call(HttpMethod.Put, "/phones/push", DeckJson.encodeToString(PushGiven.serializer(), given), Unit.serializer())
    }

    suspend fun takeBackPush() {
        call(HttpMethod.Delete, "/phones/push", null, Unit.serializer())
    }

    /**
     * The deck's event stream (`GET /events`, server-sent events): what changed, one name at a time (`Changed`:
     * `cards`, `sessions`, `all`…). It ends when the connection does; the caller opens it again. A channelFlow: Ktor's
     * native engine runs the response's block on its own dispatcher, where a plain flow may not emit.
     */
    fun events(): Flow<String> = channelFlow {
        http.prepareGet(url("/events")) {
            auth()
            header("Accept", "text/event-stream")
            // A stream stays open: no limit on the whole request, only on a silence longer than three keep-alives.
            if (http.pluginOrNull(HttpTimeout) != null) {
                timeout { requestTimeoutMillis = HttpTimeoutConfig.INFINITE_TIMEOUT_MS; socketTimeoutMillis = 60_000 }
            }
        }.execute { response ->
            if (response.status == HttpStatusCode.Unauthorized) throw DeckProblem(401, "Signed out")
            if (!response.status.isSuccess()) throw DeckProblem(response.status.value, "The event stream answered ${response.status.value}")
            val channel = response.bodyAsChannel()
            var event: String? = null
            while (true) {
                val line = channel.readLine() ?: break
                when {
                    line.startsWith("event:") -> event = line.removePrefix("event:").trim()
                    line.startsWith("data:") && event == "changed" -> {
                        val data = line.removePrefix("data:").trim()
                        send(runCatching { DeckJson.decodeFromString(String.serializer(), data) }.getOrDefault("all"))
                    }
                    line.isEmpty() -> event = null
                }
            }
        }
    }

    companion object {
        /** `deck.example.com` → `https://deck.example.com`: what the person types, as an address. Null when it can't be one. */
        fun address(typed: String): String? {
            val t = typed.trim().trimEnd('/')
            if (t.isEmpty() || t.any { it.isWhitespace() }) return null
            val withScheme = if (t.startsWith("https://") || t.startsWith("http://")) t else "https://$t"
            val host = withScheme.substringAfter("://").substringBefore('/')
            return if (host.isEmpty()) null else withScheme
        }
    }
}
