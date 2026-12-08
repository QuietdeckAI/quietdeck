package ai.quietdeck.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull

class ReportTextTests {
    @Test
    fun anItemKeepsItsDefaultWrittenOnTheNextLine() {
        val blocks = ReportText.parse(
            """
            # Inbox
            - **Renewal:** the price holds?
              <Default id="renewal" cards="c_101 c_102">reply that it does,
              then archive</Default>
            - Plain line
            """.trimIndent(),
        )
        assertEquals(3, blocks.size)
        assertEquals(Block.Heading(1, listOf(Span.Plain("Inbox"))), blocks[0])
        val item = assertIs<Block.Item>(blocks[1])
        assertEquals(listOf(Span.Bold("Renewal:"), Span.Plain(" the price holds?")), item.text)
        assertEquals(listOf<Tag>(Tag.Default("renewal", listOf(101L, 102L), "reply that it does, then archive")), item.tags)
        assertEquals(listOf(Span.Plain("Plain line")), assertIs<Block.Item>(blocks[2]).text)
    }

    @Test
    fun asksReadTheirOptionsCardsAndOther() {
        val (text, tags) = ReportText.tags("""Sign-in <Ask id="signin" options="Yes|No, not me" other cards="c_7">Was this you?</Ask>""")
        assertEquals("Sign-in", text)
        assertEquals(listOf<Tag>(Tag.Ask("signin", listOf("Yes", "No, not me"), true, listOf(7L), "Was this you?")), tags)
        val (_, panel) = ReportText.tags("""<Ask id="budget">How much?</Ask>""")
        assertEquals(listOf<Tag>(Tag.Ask("budget", emptyList(), false, emptyList(), "How much?")), panel)
    }

    @Test
    fun sessionAndQuestionLinesNameTheirsAndAreNeverShownAsText() {
        val blocks = ReportText.parse(
            """
            # Decisions
            1. **mobile asks:** which push provider?
               <Question id="q_204"/>
               <Session name="mobile@agents"/>
            2. **No session here.**

            <Session name="stray@agents"/>
            <Question id="q_9"/>
            """.trimIndent(),
        )
        assertEquals(3, blocks.size)
        val item = assertIs<Block.Item>(blocks[1])
        assertEquals("mobile@agents", item.session)
        assertEquals("q_204", item.question)
        assertEquals(emptyList(), item.tags, "neither line is a control: Focus leaves the entry out")
        assertFalse(item.text.any { "Session" in it.text || "Question" in it.text }, "${item.text}")
        assertNull(assertIs<Block.Item>(blocks[2]).session)
        assertNull(assertIs<Block.Item>(blocks[2]).question)
    }

    @Test
    fun inlineStyles() {
        assertEquals(
            listOf(
                Span.Bold("Bold"), Span.Plain(" and "), Span.Italic("it"), Span.Plain(", "), Span.Code("code"),
                Span.Plain(", "), Span.Link("a link", "https://example.com"), Span.Plain(", snake_case_word and 2*3*4"),
            ),
            ReportText.inline("**Bold** and *it*, `code`, [a link](https://example.com), snake_case_word and 2*3*4"),
        )
    }

    @Test
    fun nestedAndNumberedItems() {
        val blocks = ReportText.parse("1. First\n   - inner\n2. Second")
        assertEquals(1, (blocks[0] as Block.Item).ordered)
        assertEquals(1, (blocks[1] as Block.Item).depth)
        assertEquals(2, (blocks[2] as Block.Item).ordered)
    }

    @Test
    fun cardIdsTakeEitherForm() {
        assertEquals(listOf(1L, 2L, 3L), ReportText.cardIds("c_1 c_2,3"))
        assertEquals(emptyList(), ReportText.cardIds(null))
    }

    @Test
    fun aLineBreakInAnItemIsASpace() {
        val item = ReportText.parse("- **Renewal:** Mia asks whether the\n  price holds. <Default id=\"r\">reply</Default>").single() as Block.Item
        assertEquals("Mia asks whether the price holds.", item.text.drop(1).joinToString("") { (it as Span.Plain).text }.trim())
        assertEquals(1, item.tags.size)
    }

    @Test
    fun marksAnywhereInALongLineReadAsBeforeInOnePass() {
        // The scanner copies runs of ordinary text and tries a pattern only at its own first character.
        val line = "plain ".repeat(500) + "**b** \\*not italic\\* `c` [l](https://x.io) _i_ end_of_line [no link] trailing\\"
        val spans = ReportText.inline(line)
        assertEquals(Span.Plain("plain ".repeat(500)), spans.first())
        assertEquals(
            listOf(
                Span.Bold("b"), Span.Plain(" *not italic* "), Span.Code("c"), Span.Plain(" "), Span.Link("l", "https://x.io"),
                Span.Plain(" "), Span.Italic("i"), Span.Plain(" end_of_line [no link] trailing\\"),
            ),
            spans.drop(1),
        )
    }

    @Test
    fun aDefaultInAParagraphOfItsOwnIsATagNotItsSource() {
        // Nathan, 7 Dec 2026: the Inbox showed <Default id="archive-all" …> as text under its list.
        val md = "- Calendar: meet Judy.\n- Sign-in links.\n\n<Default id=\"archive-all\" cards=\"c_2083,c_2085\n,c_2086\">Archive all</Default>\n\nA plain line."
        val blocks = ReportText.parse(md)
        assertEquals(4, blocks.size)
        val item = assertIs<Block.Item>(blocks[2])
        assertEquals(true, item.bare)
        assertEquals(emptyList(), item.text)
        assertEquals(listOf<Tag>(Tag.Default("archive-all", listOf(2083, 2085, 2086), "Archive all")), item.tags)
        assertEquals(false, assertIs<Block.Item>(blocks[0]).bare)
        assertIs<Block.Paragraph>(blocks[3])
    }
}
