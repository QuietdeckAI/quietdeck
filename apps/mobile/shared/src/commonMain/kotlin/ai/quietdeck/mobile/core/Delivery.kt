package ai.quietdeck.mobile.core

/**
 * The line under his newest message, word for word as the web app's (`web/src/components/DeliveryStatus.tsx`): sent,
 * or why it isn't yet. The deck tries again every minute until the agent is told, and for a day at most (sc-11569).
 * Null for the agent's own replies.
 */
object Delivery {
    fun line(answer: ReportAnswer, agent: String): String? = when {
        answer.kind == "reply" -> null
        answer.picked_up -> "Sent to $agent."
        answer.delivery == "told" -> "Told $agent; it hasn't read it yet."
        answer.delivery == "gave_up" -> "Not delivered after a day."
        else -> "Not delivered yet, trying again…"
    }
}
