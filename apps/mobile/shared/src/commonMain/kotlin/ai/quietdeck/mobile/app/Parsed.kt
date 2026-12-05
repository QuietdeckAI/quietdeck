package ai.quietdeck.mobile.app

import ai.quietdeck.mobile.core.Block
import ai.quietdeck.mobile.core.Focus
import ai.quietdeck.mobile.core.FocusItem
import ai.quietdeck.mobile.core.Inbox
import ai.quietdeck.mobile.core.ReportText
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A report's Markdown, read into what the phone draws, and Focus's items from it. */
data class ParsedReport(val markdown: String, val blocks: List<Block>, val focus: List<FocusItem>) {
    companion object {
        fun of(doc: String, markdown: String): ParsedReport {
            val blocks = ReportText.parse(markdown)
            return ParsedReport(markdown, blocks, Focus.items(doc, blocks))
        }
    }
}

/**
 * Every loaded report, read off the main thread, and again only when its Markdown changes: a card finishing or a
 * question answered changes the inbox but not its text, so nothing is read again. Screens draw from this, never parse.
 */
class ParsedReports(scope: CoroutineScope, work: CoroutineContext, reports: StateFlow<Map<String, Loaded<Inbox>>>) {
    private val _all = MutableStateFlow<Map<String, ParsedReport>>(emptyMap())
    val all: StateFlow<Map<String, ParsedReport>> = _all.asStateFlow()

    init {
        scope.launch {
            reports.collect { now ->
                val kept = _all.value.filterKeys { it in now }
                val stale = now.mapNotNull { (doc, loaded) ->
                    val markdown = loaded.value?.report?.markdown ?: return@mapNotNull null
                    if (kept[doc]?.markdown == markdown) null else doc to markdown
                }
                if (stale.isEmpty() && kept.size == _all.value.size) return@collect
                val fresh = withContext(work) { stale.associate { (doc, markdown) -> doc to ParsedReport.of(doc, markdown) } }
                _all.value = kept + fresh
            }
        }
    }
}
