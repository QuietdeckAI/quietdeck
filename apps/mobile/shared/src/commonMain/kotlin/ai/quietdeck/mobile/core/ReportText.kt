package ai.quietdeck.mobile.core

/**
 * The triage report's Markdown, read into what the phone draws: headings, list items and paragraphs, with their
 * inline styles, and the report's own tags (`<Default>`, `<Ask>`, `<Session>`) as parts of their item. The web app renders the same
 * text with markdown-to-jsx (web/src/components/Report.tsx); this reads only what reports are written with.
 */
sealed interface Block {
    data class Heading(val level: Int, val text: List<Span>) : Block

    data class Paragraph(val text: List<Span>) : Block

    /**
     * A list item, at `depth` (0 for the top level), with its text and the report's tags written in it. `bare`: a
     * paragraph that holds tags (an "Archive all" default under a list), shown with no bullet. `session`: the
     * `tab@node` its `<Session name="…"/>` line names (a Work entry about one session), shown as "on <machine>".
     * `question`: the id its `<Question id="q_…"/>` line names, shown as a link to Fleetlayer's Questions page.
     */
    data class Item(
        val depth: Int,
        val ordered: Int?,
        val text: List<Span>,
        val tags: List<Tag>,
        val bare: Boolean = false,
        val session: String? = null,
        val question: String? = null,
    ) : Block

    data object Rule : Block
}

sealed interface Span {
    val text: String

    data class Plain(override val text: String) : Span

    data class Bold(override val text: String) : Span

    data class Italic(override val text: String) : Span

    data class Code(override val text: String) : Span

    data class Link(override val text: String, val url: String) : Span
}

sealed interface Tag {
    /** `<Default id="…" cards="c_1 c_2">what the agent will do</Default>`: Approve All approves its cards. */
    data class Default(val id: String?, val cards: List<Long>, val about: String) : Tag {
        /** Its identity, as the web app keys it (`defaultKey`): its id, or else its cards as written. */
        fun key(cardsAttribute: String?): String = id ?: "cards:${cardsAttribute.orEmpty()}"
    }

    /** `<Ask id="…" options="Yes|No">question</Ask>`; with no options, a question panel answered in words. */
    data class Ask(val id: String?, val options: List<String>, val other: Boolean, val cards: List<Long>, val question: String) : Tag
}

object ReportText {
    private val tagPattern = Regex("""<(Default|Ask)\b([^>]*)>([\s\S]*?)</\1>""")
    private val sessionPattern = Regex("""<Session\b([^>]*?)/?>(?:\s*</Session>)?""")
    private val questionPattern = Regex("""<Question\b([^>]*?)/?>(?:\s*</Question>)?""")
    private val attrPattern = Regex("""(\w+)(?:="([^"]*)")?""")
    // Compiled once: Kotlin/Native's Regex is slow to build, and a report is read on every change the deck sends.
    private val headingLine = Regex("^(#{1,6})\\s+(.*)$")
    private val bulletLine = Regex("^[-*+]\\s+(.*)$")
    private val numberLine = Regex("^(\\d+)[.)]\\s+(.*)$")
    private val ruleLine = Regex("^(-{3,}|\\*{3,}|_{3,})$")
    private val lineBreak = Regex("\\s*\\n\\s*")
    private val cardSeparator = Regex("[\\s,]+")
    private val boldAt = Regex("\\*\\*(.+?)\\*\\*")
    private val codeAt = Regex("`([^`]+)`")
    private val linkAt = Regex("\\[([^\\]]+)]\\(([^)\\s]+)\\)")
    private val italicAt = Regex("([*_])(?!\\s)(.+?)(?<!\\s)\\1(?![*_\\w])")

    fun parse(markdown: String): List<Block> {
        val blocks = mutableListOf<Block>()
        val paragraph = StringBuilder()
        fun flush() {
            // A session or question line outside an item has nothing to name, so it goes.
            val raw = question(session(paragraph.toString()).first).first
            if (raw.isNotBlank()) {
                // A tag standing in a paragraph of its own works as it does in an item; it was shown as its source.
                val (text, tags) = tags(raw)
                blocks += if (tags.isEmpty()) Block.Paragraph(inline(text)) else Block.Item(0, null, inline(text), tags, bare = true)
            }
            paragraph.clear()
        }
        var current: Pair<String, Int>? = null // an item's raw text so far, and its line's indent
        var currentOrdered: Int? = null
        fun flushItem() {
            val (withSession, indent) = current ?: return
            val (withQuestion, session) = session(withSession)
            val (raw, question) = question(withQuestion)
            val (text, tags) = tags(raw)
            blocks += Block.Item(indent / 2, currentOrdered, inline(text.trim()), tags, session = session, question = question)
            current = null
        }
        for (line in joinTags(markdown).lines()) {
            val trimmed = line.trimStart()
            val indent = line.length - trimmed.length
            val heading = headingLine.find(trimmed)
            val bullet = bulletLine.find(trimmed)
            val number = numberLine.find(trimmed)
            when {
                trimmed.isEmpty() -> {
                    flushItem()
                    flush()
                }
                heading != null && indent < 4 -> {
                    flushItem()
                    flush()
                    blocks += Block.Heading(heading.groupValues[1].length, inline(heading.groupValues[2].trim()))
                }
                trimmed.matches(ruleLine) -> {
                    flushItem()
                    flush()
                    blocks += Block.Rule
                }
                bullet != null -> {
                    flushItem()
                    flush()
                    current = bullet.groupValues[1] to indent
                    currentOrdered = null
                }
                number != null -> {
                    flushItem()
                    flush()
                    current = number.groupValues[2] to indent
                    currentOrdered = number.groupValues[1].toInt()
                }
                current != null -> current = current!!.first + "\n" + trimmed to current!!.second
                else -> paragraph.append(trimmed).append(' ')
            }
        }
        flushItem()
        flush()
        return blocks
    }

    /** A tag written across lines is read as one line, so the item it's in keeps it. */
    private fun joinTags(markdown: String): String =
        tagPattern.replace(markdown) { it.value.replace(lineBreak, " ") }

    /** Takes `<Session name="tab@node"/>` lines out of an item's text: the text without them, and the first name. */
    fun session(raw: String): Pair<String, String?> = takeLines(raw, sessionPattern, "name") { '@' in it }

    /** Takes `<Question id="q_…"/>` lines out of an item's text: the text without them, and the first id. */
    fun question(raw: String): Pair<String, String?> = takeLines(raw, questionPattern, "id") { it.isNotEmpty() }

    private fun takeLines(raw: String, pattern: Regex, attr: String, valid: (String) -> Boolean): Pair<String, String?> {
        var value: String? = null
        val text = pattern.replace(raw) { m ->
            if (value == null) value = attributes(m.groupValues[1])[attr]?.trim()?.takeIf(valid)
            ""
        }
        return text to value
    }

    /** Takes the report's tags out of an item's text. */
    fun tags(raw: String): Pair<String, List<Tag>> {
        val tags = mutableListOf<Tag>()
        val text = tagPattern.replace(raw) { m ->
            val attrs = attributes(m.groupValues[2])
            val body = m.groupValues[3].trim()
            tags += when (m.groupValues[1]) {
                "Default" -> Tag.Default(attrs["id"], cardIds(attrs["cards"]), body)
                else -> Tag.Ask(
                    id = attrs["id"],
                    options = attrs["options"]?.split('|')?.map { it.trim() }?.filter { it.isNotEmpty() }.orEmpty(),
                    other = attrs.containsKey("other"),
                    cards = cardIds(attrs["cards"]),
                    question = body,
                )
            }
            ""
        }
        // A line break inside an item is Markdown's soft break: a space, as the web app shows it.
        return text.replace(lineBreak, " ").trim() to tags
    }

    fun attributes(text: String): Map<String, String> =
        attrPattern.findAll(text).associate { it.groupValues[1] to it.groupValues[2] }

    /** `c_12 c_13` or `12,13`: the card IDs. */
    fun cardIds(cards: String?): List<Long> =
        cards.orEmpty().split(cardSeparator).mapNotNull { it.removePrefix("c_").toLongOrNull() }

    /**
     * `**bold**`, `*italic*` / `_italic_`, `` `code` `` and `[text](url)`; anything else is plain. One pass: a run of
     * ordinary characters is copied at once, and a pattern is tried only where its first character is.
     */
    fun inline(text: String): List<Span> {
        val spans = mutableListOf<Span>()
        val plain = StringBuilder()
        fun flush() {
            if (plain.isNotEmpty()) spans += Span.Plain(plain.toString())
            plain.clear()
        }
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (c !in MARKS) {
                var end = i + 1
                while (end < text.length && text[end] !in MARKS) end++
                plain.append(text, i, end)
                i = end
                continue
            }
            val bold = if (c == '*') boldAt.matchAt(text, i) else null
            val code = if (c == '`') codeAt.matchAt(text, i) else null
            val link = if (c == '[') linkAt.matchAt(text, i) else null
            val italic = if (c == '*' || c == '_') italicAt.matchAt(text, i) else null
            when {
                bold != null -> { flush(); spans += Span.Bold(bold.groupValues[1]); i += bold.value.length }
                code != null -> { flush(); spans += Span.Code(code.groupValues[1]); i += code.value.length }
                link != null -> { flush(); spans += Span.Link(link.groupValues[1], link.groupValues[2]); i += link.value.length }
                italic != null && (i == 0 || !text[i - 1].isLetterOrDigit()) -> {
                    flush(); spans += Span.Italic(italic.groupValues[2]); i += italic.value.length
                }
                c == '\\' && i + 1 < text.length -> { plain.append(text[i + 1]); i += 2 }
                else -> { plain.append(c); i++ }
            }
        }
        flush()
        return spans
    }

    private const val MARKS = "*_`[\\"
}
