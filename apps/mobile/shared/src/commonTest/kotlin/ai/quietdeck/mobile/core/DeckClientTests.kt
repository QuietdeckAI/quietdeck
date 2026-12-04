package ai.quietdeck.mobile.core

import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull
import kotlin.test.assertTrue

class DeckClientTests {
    @Test
    fun whatThePersonTypesBecomesAnAddress() {
        assertEquals("https://deck.example.com", DeckClient.address(" deck.example.com/ "))
        assertEquals("http://localhost:18080", DeckClient.address("http://localhost:18080"))
        assertNull(DeckClient.address(""))
        assertNull(DeckClient.address("not an address"))
    }

    @Test
    fun requestsCarryThePhonesTokenAndErrorsTheDecksWords() = runTest {
        val seen = mutableListOf<String?>()
        val http = HttpClient(MockEngine { request ->
            seen += request.headers["Authorization"]
            when (request.url.encodedPath) {
                "/api/v1/inbox" -> respond("""{"actions":[],"report":null,"unknown_field":1}""", headers = headersOf(HttpHeaders.ContentType, "application/json"))
                else -> respond("""{"error":"this phone was signed out"}""", HttpStatusCode.Unauthorized)
            }
        })
        val client = DeckClient("https://deck.example.com", "qdp_x", http)
        assertEquals(null, client.inbox().report)
        val problem = assertFailsWith<DeckProblem> { client.authState() }
        assertTrue(problem.signedOut)
        assertEquals("this phone was signed out", problem.message)
        assertEquals(listOf<String?>("Bearer qdp_x", "Bearer qdp_x"), seen)
    }

    @Test
    fun theEventStreamNamesWhatChanged() = runTest {
        val http = HttpClient(MockEngine {
            respond(": keep-alive\n\nevent: changed\ndata: \"cards\"\n\nevent: changed\ndata: \"sessions\"\n\n", headers = headersOf(HttpHeaders.ContentType, "text/event-stream"))
        })
        assertEquals(listOf("cards", "sessions"), DeckClient("https://deck.example.com", "qdp_x", http).events().toList())
    }

    @Test
    fun patientlyWaitsThroughOfflineButNotOtherProblems() = runTest {
        var tries = 0
        val got = patiently {
            if (++tries < 3) throw DeckProblem(0, "offline", offline = true)
            "answered"
        }
        assertEquals("answered" to 3, got to tries)
        tries = 0
        val e = runCatching { patiently { tries++; throw DeckProblem(401, "signed out") } }.exceptionOrNull()
        assertEquals(401, (e as DeckProblem).status)
        assertEquals(1, tries)
    }
}
