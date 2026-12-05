package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.DeckClient
import ai.quietdeck.mobile.core.forgetPush
import ai.quietdeck.mobile.core.refreshPush
import io.ktor.client.HttpClient
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Keeps the phone's push registration current for the deck it's signed in to (core/Push.kt): when the deck opens and
 * when the system gives a new push token. A deck that can't be reached now is tried again the next time it opens.
 */
internal class Pushing(private val phone: Phone, private val scope: CoroutineScope) {
    private val push = phone.push
    private var deck: DeckClient? = null
    private var job: Job? = null

    /** The relays' client, made the first time one is needed. */
    private val http: HttpClient by lazy { phone.http() }

    init {
        push?.listen(tokenChanged = {
            job?.cancel()
            run()
        })
    }

    fun refresh(deck: DeckClient) {
        this.deck = deck
        run()
    }

    fun stop() {
        job?.cancel()
        deck = null
    }

    /** Signed out: the relay forgets the phone (the deck dropped its registration with the sign-in). */
    fun forget() {
        stop()
        val push = push ?: return
        if (push.load() == null) return
        scope.launch { forgetPush(push, http) }
    }

    private fun run() {
        val push = push ?: return
        val deck = deck ?: return
        if (job?.isActive == true) return
        job = scope.launch {
            try {
                refreshPush(push, deck, http)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                println("Quietdeck: push registration: $e")
            }
        }
    }
}
