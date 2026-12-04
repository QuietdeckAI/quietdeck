package ai.quietdeck.mobile

import ai.quietdeck.mobile.core.Document
import ai.quietdeck.mobile.ui.Tab
import kotlin.test.Test
import kotlin.test.assertEquals

// Proves the shared tests run on every target (JVM, Android's host tests, iOS); the client's own tests come with it.
class ProductTest {
    @Test
    fun theAppIsCalledQuietdeck() = assertEquals("Quietdeck", Product.NAME)

    @Test
    fun theTabsAreThePhoneLayouts() = assertEquals(listOf("Inbox", "Work", "Status", "Focus", "Sessions"), Tab.of(null).map { it.title })

    @Test
    fun theDecksDocumentsMakeTheTopTabs() {
        val docs = listOf(
            Document(3, "later", "Later", "Inbox", position = 2),
            Document(1, "inbox", "Inbox", "Inbox", position = 0),
            Document(2, "work", "Work", "Work", position = 1),
            Document(4, "money", "Money", "Money", position = 3),
        )
        val tabs = Tab.of(docs)
        assertEquals(listOf("Inbox", "Work", "Money", "Status", "Focus", "Sessions"), tabs.map { it.title })
        assertEquals(Tab.Doc("Inbox", "inbox"), tabs.first())
    }
}
