package ai.quietdeck.mobile.core

/** Where an item stands, as Focus's three lists have it. */
enum class FocusStatus(val label: String) {
    Needs("Needs you"),
    Working("In progress"),
    Done("Done"),
}

/**
 * One item a report waits on, for Focus (the web app's `reportItems` and `statusOf`): a list item with a default or a
 * question, its title (its bold lead, or its first sentence), and the cards and questions it holds.
 */
data class FocusItem(
    val doc: String,
    val key: String,
    val title: String,
    val preview: String,
    val item: Block.Item,
    val cards: List<Long>,
    val asks: List<String>,
    val defaults: List<String>,
)

object Focus {
    private const val TITLE_MAX = 90
    private val FINISHED = setOf("done", "automatic", "handled_elsewhere", "later")
    val WORKING = setOf("approved", "executing", "handed_off", "revising")

    private val firstSentence = Regex("^(.{20,}?[.?!])\\s+(\\S.*)$")

    /** The items of one document's report that hold a default or a question. */
    fun items(doc: String, markdown: String): List<FocusItem> = items(doc, ReportText.parse(markdown))

    /** The same, from the report already read ([ai.quietdeck.mobile.app.ParsedReport]). */
    fun items(doc: String, blocks: List<Block>): List<FocusItem> {
        val used = mutableSetOf<String>()
        return blocks.filterIsInstance<Block.Item>().filter { it.tags.isNotEmpty() }.mapIndexed { i, item ->
            val defaults = item.tags.filterIsInstance<Tag.Default>().map { d -> d.id ?: "cards:${d.cards.joinToString(" ") { "c_$it" }}" }
            val asks = item.tags.filterIsInstance<Tag.Ask>().mapNotNull { it.id }
            val cards = item.tags.flatMap {
                when (it) {
                    is Tag.Default -> it.cards
                    is Tag.Ask -> it.cards
                }
            }.distinct()
            var key = asks.firstOrNull() ?: defaults.firstOrNull()?.removePrefix("cards:")?.split(' ', ',')?.first() ?: "item-${i + 1}"
            while (key in used) key += "+"
            used += key
            val (title, preview) = titleOf(item)
            FocusItem(doc, key, title, preview, item, cards, asks, defaults)
        }
    }

    /** Its bold lead ("**Harbour Lights renewal:** …"), else its first sentence, else its first words. */
    fun titleOf(item: Block.Item): Pair<String, String> {
        val about = item.tags.firstOrNull()?.let {
            when (it) {
                is Tag.Default -> it.about
                is Tag.Ask -> it.question
            }
        }.orEmpty()
        val lead = item.text.firstOrNull() as? Span.Bold
        val whole = plain(item.text)
        if (lead != null) {
            val rest = plain(item.text.drop(1)).trimStart(':', '.', ' ')
            return lead.text.trim().trimEnd(':', '.').trim() to rest.ifEmpty { about }
        }
        if (whole.isEmpty()) return about.ifEmpty { "Untitled" } to ""
        if (whole.length <= TITLE_MAX) return whole.trimEnd('.', ':') to about
        val sentence = firstSentence.find(whole)
        if (sentence != null && sentence.groupValues[1].length <= TITLE_MAX) {
            return closed(sentence.groupValues[1].trimEnd('.')) to sentence.groupValues[2]
        }
        val cut = whole.lastIndexOf(' ', 70)
        return closed(whole.take(if (cut > 30) cut else 70)) + "…" to whole
    }

    /** A title cut inside a code span closes it, so no lone backtick shows. */
    private fun closed(title: String): String = if (title.count { it == '`' } % 2 == 1) "$title`" else title

    private fun plain(spans: List<Span>): String = spans.joinToString("") {
        when (it) {
            is Span.Plain -> it.text
            is Span.Bold -> it.text
            is Span.Italic -> it.text
            is Span.Code -> "`${it.text}`"
            is Span.Link -> it.text
        }
    }.trim()

    /**
     * Needs you while a question is unanswered or a card is still open; in progress while a card is being carried out
     * (or `approved` here a moment ago); done once every card is finished.
     */
    fun status(item: FocusItem, inbox: Inbox, approved: Set<Long> = emptySet()): FocusStatus {
        val answers = inbox.report?.answers.orEmpty()
        val openAsk = item.asks.any { a -> answers.none { it.control == a && it.kind == "choice" } }
        val states = item.cards.map { id -> if (id in inbox.finished_cards) "done" else inbox.cardsById[id]?.state ?: "done" }
        if (openAsk || states.any { it == "open" || it == "failed" }) {
            if (!openAsk && item.cards.isNotEmpty() && item.cards.all { it in approved }) return FocusStatus.Working
            if (!openAsk && inbox.approving?.cards?.let { c -> item.cards.isNotEmpty() && item.cards.all { it in c } } == true) return FocusStatus.Working
            return FocusStatus.Needs
        }
        if (item.cards.isEmpty() && item.asks.isEmpty()) return FocusStatus.Needs
        if (states.any { it in WORKING }) return FocusStatus.Working
        return if (states.all { it in FINISHED }) FocusStatus.Done else FocusStatus.Needs
    }
}
