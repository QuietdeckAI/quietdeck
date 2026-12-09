package ai.quietdeck.mobile.core

import ai.quietdeck.mobile.demo.DemoDeck
import kotlin.test.Test
import kotlin.test.assertEquals

class FocusTests {
    private val items = Focus.items("inbox", DemoDeck.markdown)

    @Test
    fun theItemsAreTheReportsItemsWithAControl() {
        assertEquals(listOf("Harbour Lights renewal", "Sign-in from a new laptop", "Conference talk", "Office lease", "Three infrastructure alerts overnight, each resolved within ten minutes"), items.map { it.title })
        assertEquals(listOf("renewal", "signin", "talk", "desks", "archive-all"), items.map { it.key })
        assertEquals(listOf(104L, 105L), items.last().cards)
    }

    @Test
    fun anItemNeedsYouUntilItsCardsAreDoneOrItsQuestionAnswered() {
        val inbox = DemoDeck.inbox
        assertEquals(FocusStatus.Needs, Focus.status(items[0], inbox))
        assertEquals(FocusStatus.Done, Focus.status(items[0], inbox.copy(finished_cards = listOf(101L))))
        assertEquals(FocusStatus.Working, Focus.status(items[0], inbox, approved = setOf(101L)))
        // Resolved without being carried out (answered in Gmail, dismissed): closed, never Done (sc-11157).
        assertEquals(FocusStatus.Closed, Focus.status(items[0], inbox.copy(closed_cards = listOf(101L))))
        val answered = inbox.copy(
            finished_cards = listOf(102L),
            report = inbox.report!!.copy(answers = listOf(ReportAnswer(9, 12, "signin", "choice", value = "No"))),
        )
        assertEquals(FocusStatus.Needs, Focus.status(items[1], inbox))
        assertEquals(FocusStatus.Done, Focus.status(items[1], answered))
    }

    @Test
    fun aTitleKeepsItsCodeForThePhoneToShowAsCode() {
        val item = Focus.items("work", "- Forward the invoice to `dep updates` once it's paid. <Ask id=\"fwd\" options=\"Yes|No\">Forward it?</Ask>\n").single()
        assertEquals("Forward the invoice to `dep updates` once it's paid", item.title)
    }

    @Test
    fun aLongTitleCutInsideCodeClosesIt() {
        val words = "Forward every one of the overnight invoices to `the dep updates session on the agents machine` when paid"
        val item = Focus.items("work", "- $words <Ask id=\"fwd\" options=\"Yes|No\">Forward them?</Ask>\n").single()
        assertEquals("Forward every one of the overnight invoices to `the dep updates`…", item.title)
    }
}
