package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.DeckClient
import ai.quietdeck.mobile.core.DeckProblem
import ai.quietdeck.mobile.core.Inbox
import io.ktor.client.HttpClient
import io.ktor.http.Url
import kotlin.random.Random
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Where the app is: signing in, or on a deck. */
sealed interface Screen {
    data class SignedOut(val address: String = "", val problem: String? = null, val busy: Boolean = false) : Screen

    data class OnDeck(val address: String, val demo: Boolean) : Screen
}

/** Something loaded from the deck: not yet, what it answered, or why it couldn't. Kept while a refresh runs. */
data class Loaded<T>(val value: T? = null, val problem: String? = null, val loading: Boolean = false)

/**
 * The app's state, the same on both platforms: whether it's signed in, the deck's client, and what the screens show.
 * Signing in opens the deck's `/phone` page in the sign-in sheet; the page hands back a one-time code, swapped here
 * for the phone's token, which is kept in the phone's secrets. Screens refresh from the deck's event stream.
 */
class AppModel(private val phone: Phone, private val scope: CoroutineScope, private val demoHttp: MakeHttp) {
    private val _screen = MutableStateFlow<Screen>(Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty()))
    val screen: StateFlow<Screen> = _screen.asStateFlow()

    private val _inbox = MutableStateFlow(Loaded<Inbox>())
    val inbox: StateFlow<Loaded<Inbox>> = _inbox.asStateFlow()

    private var client: DeckClient? = null
    private var http: HttpClient? = null
    private var listening: Job? = null

    /** Opens on the deck the phone signed in to last, if it still has its token. */
    fun start() {
        val address = phone.settings.read(ADDRESS) ?: return
        val token = phone.secrets.read(TOKEN) ?: return
        open(address, token, demo = false)
    }

    fun demo() = open(DEMO_ADDRESS, "qdp_demo", demo = true)

    /** Signs this phone in to the deck at `typed`, through its `/phone` page in the sign-in sheet. */
    fun signIn(typed: String) {
        val address = DeckClient.address(typed)
        if (address == null) {
            _screen.value = Screen.SignedOut(typed, "Type your deck's address, like deck.example.com.")
            return
        }
        _screen.value = Screen.SignedOut(typed, busy = true)
        scope.launch {
            val problem = try {
                val state = Random.nextBytes(24).joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
                val back = phone.sheet.authenticate("$address/phone?state=$state", SCHEME)
                if (back == null) {
                    null
                } else {
                    val url = Url(back)
                    val code = url.parameters["code"]
                    if (url.parameters["state"] != state || code.isNullOrEmpty()) {
                        "That sign-in didn't come from this app. Try again."
                    } else {
                        val http = phone.http()
                        val token = try {
                            DeckClient(address, null, http).phoneToken(code, phone.name.take(60).ifBlank { "Phone" }).token
                        } finally {
                            http.close()
                        }
                        phone.settings.write(ADDRESS, address)
                        phone.secrets.write(TOKEN, token)
                        open(address, token, demo = false)
                        return@launch
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                e.message
            } catch (e: SignInProblem) {
                e.message
            } catch (e: Exception) {
                "Sign-in didn't finish: ${e.message}"
            }
            _screen.value = Screen.SignedOut(typed, problem)
        }
    }

    fun signOut() {
        val was = client
        val wasHttp = http
        val demo = (screen.value as? Screen.OnDeck)?.demo == true
        close()
        if (!demo) {
            phone.secrets.write(TOKEN, null)
            scope.launch {
                try {
                    was?.signOut()
                } catch (_: Exception) {
                }
                wasHttp?.close()
            }
        } else {
            wasHttp?.close()
        }
        _screen.value = Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty())
    }

    fun refresh() {
        val client = client ?: return
        _inbox.value = _inbox.value.copy(loading = true)
        scope.launch {
            _inbox.value = try {
                Loaded(client.inbox())
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return@launch signedOut()
                Loaded(_inbox.value.value, e.message)
            }
        }
    }

    private fun open(address: String, token: String, demo: Boolean) {
        close()
        val http = if (demo) demoHttp() else phone.http()
        this.http = http
        val client = DeckClient(address, token, http)
        this.client = client
        _screen.value = Screen.OnDeck(address, demo)
        _inbox.value = Loaded(loading = true)
        refresh()
        if (!demo) listening = scope.launch { listen(client) }
    }

    /** The event stream, opened again after it drops (1, 2, 4… up to 30 seconds), with a refresh each time it's back. */
    private suspend fun listen(client: DeckClient) {
        var wait = 1_000L
        var first = true
        while (true) {
            try {
                if (!first) refresh()
                first = false
                client.events().collect { what ->
                    wait = 1_000L
                    if (what in INBOX_CHANGES) refresh()
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DeckProblem) {
                if (e.signedOut) return signedOut()
            } catch (_: Exception) {
            }
            delay(wait)
            wait = (wait * 2).coerceAtMost(30_000L)
        }
    }

    private fun signedOut() {
        close()
        phone.secrets.write(TOKEN, null)
        _screen.value = Screen.SignedOut(phone.settings.read(ADDRESS).orEmpty(), "This phone was signed out of the deck. Sign in again.")
    }

    private fun close() {
        listening?.cancel()
        listening = null
        client = null
        http = null
        _inbox.value = Loaded()
    }

    companion object {
        const val SCHEME = "ai.quietdeck.app"
        const val ADDRESS = "deck"
        const val TOKEN = "token"
        const val DEMO_ADDRESS = "https://demo.quietdeck.invalid"

        /** What changes the Inbox (web/src/lib/events.ts's STALE). */
        val INBOX_CHANGES = setOf("cards", "timeline", "rules", "documents", "all")
    }
}
