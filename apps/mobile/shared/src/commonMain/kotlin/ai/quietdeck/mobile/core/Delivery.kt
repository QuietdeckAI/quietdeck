package ai.quietdeck.mobile.core

/**
 * The line under his newest message, word for word as the web app's (`web/src/components/DeliveryStatus.tsx`): read,
 * or why not yet. The deck tries again every minute until the agent is told, and for a day at most (sc-11569).
 * Null for the agent's own replies.
 */
object Delivery {
    fun line(answer: ReportAnswer, agent: String): String? = when {
        answer.kind == "reply" -> null
        answer.picked_up -> "$agent has read it."
        answer.delivery == "told" -> "Delivered to $agent, not read yet."
        answer.delivery == "gave_up" -> "Not delivered. Stopped trying after a day."
        else -> "Not delivered yet, trying again…"
    }
}
