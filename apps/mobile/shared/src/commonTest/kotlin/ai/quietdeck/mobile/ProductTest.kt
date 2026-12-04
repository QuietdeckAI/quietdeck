package ai.quietdeck.mobile

import ai.quietdeck.mobile.ui.Tab
import kotlin.test.Test
import kotlin.test.assertEquals

// Proves the shared tests run on every target (JVM, Android's host tests, iOS); the client's own tests come with it.
class ProductTest {
    @Test
    fun theAppIsCalledQuietdeck() = assertEquals("Quietdeck", Product.NAME)

    @Test
    fun theTabsAreThePhoneLayouts() = assertEquals(listOf("Inbox", "Work", "Status", "Sessions"), Tab.entries.map { it.title })
}
