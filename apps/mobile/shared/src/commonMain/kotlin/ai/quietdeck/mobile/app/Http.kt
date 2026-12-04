package ai.quietdeck.mobile.app

import io.ktor.client.HttpClient
import io.ktor.client.HttpClientConfig
import io.ktor.client.plugins.HttpTimeout

/** The settings every client takes: requests give up after 30 seconds (the event stream sets its own). */
fun HttpClientConfig<*>.deckDefaults() {
    expectSuccess = false
    install(HttpTimeout) {
        requestTimeoutMillis = 30_000
        connectTimeoutMillis = 15_000
    }
}

typealias MakeHttp = () -> HttpClient
