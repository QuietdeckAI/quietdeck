package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.sha256
import ai.quietdeck.mobile.demo.DemoDeck
import kotlin.io.encoding.Base64
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.Url
import io.ktor.http.headersOf
import io.ktor.http.content.TextContent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Waits in real time: runTest's clock is virtual, and the model works on Dispatchers.Default. */
private suspend fun <T> soon(block: suspend () -> T): T = withContext(Dispatchers.Default) { withTimeout(5_000) { block() } }

class SignInTests {
    private class TestPhone(
        val deck: (HttpRequestData) -> Pair<HttpStatusCode, String>,
        val answer: (String) -> String?,
        val isDeck: Boolean = true,
    ) : Phone {
        val opened = mutableListOf<String>()
        override val name = "Test phone"
        override val settings = MemoryKeep()
        override val secrets = MemoryKeep()
        override val files = MemoryFolder()
        override val sheet = object : SignInSheet {
            override suspend fun authenticate(url: String, callbackScheme: String): String? {
                opened += url
                assertEquals("ai.quietdeck.app", callbackScheme)
                return answer(url)
            }
        }

        override fun http() = HttpClient(MockEngine { request ->
            if (request.url.encodedPath == "/.well-known/quietdeck") {
                // Another service answers its own page (a dashboard's HTML), not Quietdeck's JSON.
                return@MockEngine if (isDeck) {
                    respond("""{"service":"quietdeck","version":"0.1.0","api":"1.17.0","phone_signin":"/phone"}""", HttpStatusCode.OK, headersOf(HttpHeaders.ContentType, "application/json"))
                } else {
                    respond("<!doctype html><title>Fleetlayer</title>", HttpStatusCode.OK, headersOf(HttpHeaders.ContentType, "text/html"))
                }
            }
            val (status, body) = deck(request)
            respond(body, status, headersOf(HttpHeaders.ContentType, "application/json"))
        })
    }

    private fun model(phone: Phone) = AppModel(phone, CoroutineScope(SupervisorJob() + Dispatchers.Default), DemoDeck::http)

    @Test
    fun thePhonesSignInSwapsTheDecksCodeForAToken() = runTest {
        var swapped: String? = null
        val phone = TestPhone(
            deck = { request ->
                when (request.url.encodedPath) {
                    "/api/v1/auth/phone/token" -> {
                        swapped = (request.body as TextContent).text
                        HttpStatusCode.OK to """{"token":"qdp_new"}"""
                    }
                    "/api/v1/inbox" -> HttpStatusCode.OK to """{"report":null}"""
                    else -> HttpStatusCode.NotFound to """{"error":"no"}"""
                }
            },
            answer = { url -> "ai.quietdeck.app:/signin?code=one-time&state=${Url(url).parameters["state"]}" },
        )
        val model = model(phone)
        model.signIn("deck.example.com")
        val on = soon { model.screen.first { it is Screen.OnDeck } }
        assertEquals(Screen.OnDeck("https://deck.example.com", demo = false), on)
        assertTrue(phone.opened.single().startsWith("https://deck.example.com/phone?state="))
        assertEquals("qdp_new", phone.secrets.read(AppModel.TOKEN))
        assertEquals("https://deck.example.com", phone.settings.read(AppModel.ADDRESS))
        assertTrue(swapped.orEmpty().contains("one-time") && swapped.orEmpty().contains("Test phone"), swapped)
        // PKCE: the page got the challenge, and the swap the verifier that hashes to it.
        val challenge = Url(phone.opened.single()).parameters["code_challenge"]!!
        val verifier = Regex("\"code_verifier\":\"([^\"]+)\"").find(swapped!!)!!.groupValues[1]
        assertEquals(challenge, Base64.UrlSafe.withPadding(Base64.PaddingOption.ABSENT).encode(sha256(verifier.encodeToByteArray())))
        assertTrue(verifier.length in 43..128, verifier)
        model.signOut()
    }

    @Test
    fun anAddressThatIsntADeckIsRefusedBeforeSignIn() = runTest {
        val phone = TestPhone(deck = { HttpStatusCode.OK to "{}" }, answer = { "ai.quietdeck.app:/signin?code=x&state=y" }, isDeck = false)
        val model = model(phone)
        model.signIn("fleetlayer.example.com")
        val out = soon { model.screen.first { it is Screen.SignedOut && !it.busy && it.problem != null } } as Screen.SignedOut
        assertEquals("fleetlayer.example.com", out.address)
        assertTrue(out.problem!!.startsWith("fleetlayer.example.com isn't a Quietdeck deck"), out.problem)
        assertTrue(phone.opened.isEmpty(), "the sign-in sheet never opened")
    }

    @Test
    fun anAnswerForAnotherSignInIsRefused() = runTest {
        val phone = TestPhone(deck = { HttpStatusCode.OK to """{"token":"qdp_new"}""" }, answer = { "ai.quietdeck.app:/signin?code=x&state=someone-elses" })
        val model = model(phone)
        model.signIn("deck.example.com")
        val out = soon { model.screen.first { it is Screen.SignedOut && !it.busy && it.problem != null } }
        assertIs<Screen.SignedOut>(out)
        assertNull(phone.secrets.read(AppModel.TOKEN))
    }

    @Test
    fun aClosedSheetChangesNothing() = runTest {
        val phone = TestPhone(deck = { HttpStatusCode.OK to "{}" }, answer = { null })
        val model = model(phone)
        model.signIn("deck.example.com")
        val out = soon { model.screen.first { it is Screen.SignedOut && !it.busy } } as Screen.SignedOut
        assertNull(out.problem)
        assertNull(phone.secrets.read(AppModel.TOKEN))
    }

    @Test
    fun theDemoDeckShowsItsReport() = runTest {
        val model = model(TestPhone(deck = { HttpStatusCode.NotFound to "{}" }, answer = { null }))
        model.demo()
        val inbox = soon { model.inbox.first { it.value != null } }.value!!
        assertTrue(inbox.report!!.markdown.startsWith("# Inbox"))
        assertEquals(5, inbox.cardsById.size)
    }
}
