package ai.quietdeck.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class DeliveryTests {
    private fun mine(pickedUp: Boolean = false, delivery: String? = null) =
        ReportAnswer(1, 1, "renewal", "change", value = "Make it 11", picked_up = pickedUp, delivery = delivery)

    @Test
    fun eachStateReadsAsTheWebAppSaysIt() {
        assertEquals("Not delivered yet, trying again…", Delivery.line(mine(delivery = "retrying"), "triage"))
        assertEquals("Told triage; it hasn't read it yet.", Delivery.line(mine(delivery = "told"), "triage"))
        assertEquals("Not delivered after a day.", Delivery.line(mine(delivery = "gave_up"), "triage"))
        assertEquals("Sent to triage.", Delivery.line(mine(pickedUp = true), "triage"))
    }

    @Test
    fun anOlderDeckWithoutTheStateStillSaysItsTrying() {
        assertEquals("Not delivered yet, trying again…", Delivery.line(mine(), "triage"))
    }

    @Test
    fun theAgentsOwnReplyHasNoLine() {
        assertNull(Delivery.line(ReportAnswer(2, 1, "renewal", "reply", value = "Done"), "triage"))
    }

    @Test
    fun theDeckSendsTheStateAsSnakeCase() {
        val json = """{"id":1,"report_version":1,"control":"x","kind":"change","picked_up":false,"delivery":"gave_up"}"""
        assertEquals("gave_up", DeckJson.decodeFromString(ReportAnswer.serializer(), json).delivery)
    }
}
