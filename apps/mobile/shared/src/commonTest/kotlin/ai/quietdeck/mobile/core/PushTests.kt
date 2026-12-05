package ai.quietdeck.mobile.core

import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.content.TextContent
import io.ktor.http.headersOf
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class PushTests {
    private class FakePlatform(var token: String? = "t1") : PushPlatform {
        var kept: PushRegistration? = null
        override val app = "ai.quietdeck.app"
        override val platform: String? = "apns-sandbox"

        override suspend fun token() = token

        override fun newSeed() = ByteArray(32) { 7 }

        override fun recipient(seed: ByteArray) = "age1pq1fake"

        override fun load() = kept

        override fun save(registration: PushRegistration?) {
            kept = registration
        }
    }

    /** A deck at deck.test and a relay at relay.test, recording each request as `METHOD host/path [auth] body`. */
    private class World(var relays: List<String> = listOf(RELAY), var deckKnowsPush: Boolean = true) {
        var on = false
        var relayStatus = HttpStatusCode.OK
        val asked = mutableListOf<String>()
        val http = HttpClient(MockEngine { request ->
            val body = (request.body as? TextContent)?.text.orEmpty()
            val auth = request.headers[HttpHeaders.Authorization]?.removePrefix("Bearer ")?.let { " [$it]" }.orEmpty()
            asked += "${request.method.value} ${request.url.host}${request.url.encodedPath}$auth $body".trim()
            val json = headersOf(HttpHeaders.ContentType, "application/json")
            when (request.url.host) {
                "deck.test" -> when {
                    !deckKnowsPush -> respond("""{"error":"Not found"}""", HttpStatusCode.NotFound, json)
                    request.method.value == "GET" -> respond(
                        DeckJson.encodeToString(PushOffer.serializer(), PushOffer(relays, on)),
                        headers = json,
                    )
                    request.method.value == "PUT" -> {
                        on = true
                        respond("""{"push":true}""", headers = json)
                    }
                    else -> respond("""{"push":false}""", headers = json)
                }
                else -> if (relayStatus != HttpStatusCode.OK) {
                    respond("{}", relayStatus, json)
                } else {
                    respond("""{"handle":"ph_1","key":"k1"}""", headers = json)
                }
            }
        })
        val deck = DeckClient("https://deck.test", "qdp_x", http)
    }

    @Test
    fun registersWithTheOfferedRelayAndGivesTheDeckItOnce() = runTest {
        val world = World()
        val phone = FakePlatform()
        refreshPush(phone, world.deck, world.http)
        assertEquals(
            listOf(
                "GET deck.test/api/v1/phones/push [qdp_x]",
                """POST relay.test/v1/devices {"app":"ai.quietdeck.app","platform":"apns-sandbox","token":"t1"}""",
                """PUT deck.test/api/v1/phones/push [qdp_x] {"relay":"https://relay.test","handle":"ph_1","recipient":"age1pq1fake"}""",
            ),
            world.asked,
        )
        assertEquals(PushRegistration("https://relay.test", "ph_1", "k1", "t1", "apns-sandbox", "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=", given = true), phone.kept)

        world.asked.clear()
        refreshPush(phone, world.deck, world.http)
        assertEquals(listOf("GET deck.test/api/v1/phones/push [qdp_x]"), world.asked, "nothing new: nothing sent")
    }

    @Test
    fun aNewTokenGoesToTheRelayWithTheKey() = runTest {
        val world = World()
        val phone = FakePlatform()
        refreshPush(phone, world.deck, world.http)
        world.asked.clear()
        phone.token = "t2"
        refreshPush(phone, world.deck, world.http)
        assertEquals(
            listOf("GET deck.test/api/v1/phones/push [qdp_x]", """PUT relay.test/v1/devices/ph_1 [k1] {"platform":"apns-sandbox","token":"t2"}"""),
            world.asked,
        )
        assertEquals("t2", phone.kept?.token)
    }

    @Test
    fun aRelayThatForgotThePhoneIsRegisteredWithAfresh() = runTest {
        val world = World()
        val phone = FakePlatform()
        refreshPush(phone, world.deck, world.http)
        phone.token = "t2"
        world.relayStatus = HttpStatusCode.NotFound
        world.asked.clear()
        // This fake relay refuses the new registration too: the refresh fails, to be tried again later.
        assertTrue(runCatching { refreshPush(phone, world.deck, world.http) }.isFailure)
        assertTrue(world.asked.any { it.startsWith("PUT relay.test/v1/devices/ph_1") })
        assertTrue(world.asked.any { it.startsWith("POST relay.test/v1/devices") }, "${world.asked}")
    }

    @Test
    fun aDeckThatStopsPushingHasTheRelayForgetThePhone() = runTest {
        val world = World()
        val phone = FakePlatform()
        refreshPush(phone, world.deck, world.http)
        world.relays = emptyList()
        world.asked.clear()
        refreshPush(phone, world.deck, world.http)
        assertEquals(listOf("GET deck.test/api/v1/phones/push [qdp_x]", "DELETE relay.test/v1/devices/ph_1 [k1]"), world.asked)
        assertNull(phone.kept)
    }

    @Test
    fun aDeckFromBeforePushIsLeftBe() = runTest {
        val world = World(deckKnowsPush = false)
        val phone = FakePlatform()
        refreshPush(phone, world.deck, world.http)
        assertEquals(listOf("GET deck.test/api/v1/phones/push [qdp_x]"), world.asked)
        assertNull(phone.kept)
    }

    @Test
    fun noTokenNoRegistration() = runTest {
        val world = World()
        val phone = FakePlatform(token = null)
        refreshPush(phone, world.deck, world.http)
        assertEquals(listOf("GET deck.test/api/v1/phones/push [qdp_x]"), world.asked)
        assertNull(phone.kept)
    }

    private companion object {
        const val RELAY = "https://relay.test"
    }
}
