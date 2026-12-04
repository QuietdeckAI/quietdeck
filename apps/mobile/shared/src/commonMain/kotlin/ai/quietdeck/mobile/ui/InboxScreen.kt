package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.Loaded
import ai.quietdeck.mobile.core.Block
import ai.quietdeck.mobile.core.Inbox
import ai.quietdeck.mobile.core.Report
import ai.quietdeck.mobile.core.ReportText
import ai.quietdeck.mobile.core.Tag
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.unit.dp

/**
 * The Inbox: the triage agent's report, as the web app shows it on a phone, read-only for now (stage 2 of sc-9230).
 * Each item with what the agent will do (its defaults) and the questions it asks; pull down to refresh.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InboxScreen(inbox: Loaded<Inbox>, refresh: () -> Unit, contentPadding: PaddingValues) {
    val report = inbox.value?.report
    val blocks = remember(report?.markdown) { report?.markdown?.let(ReportText::parse).orEmpty() }
    PullToRefreshBox(isRefreshing = inbox.loading && inbox.value != null, onRefresh = refresh, modifier = Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = contentPadding) {
            inbox.problem?.let { problem ->
                item { Notice(problem) }
            }
            when {
                inbox.value == null && inbox.loading -> item { Quiet("Loading…") }
                report == null && inbox.value != null -> item { Quiet("No report yet.") }
                report != null && report.finished -> item { Quiet("All done.") }
            }
            val loaded = inbox.value
            if (loaded != null && report != null && !report.finished) {
                itemsIndexed(blocks) { index, block ->
                    BlockView(block, first = index == 0, inbox = loaded, report = report)
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
        }
    }
}

@Composable
private fun BlockView(block: Block, first: Boolean, inbox: Inbox, report: Report) {
    val colours = Deck.colours
    when (block) {
        is Block.Heading -> BasicText(
            spans(block.text),
            style = if (block.level == 1) Type.title else Type.heading,
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = if (first) 8.dp else 28.dp, bottom = 10.dp),
        )
        is Block.Paragraph -> BasicText(spans(block.text), style = Type.body, modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp))
        is Block.Rule -> Box(Modifier.padding(20.dp).fillMaxWidth().height(1.dp).background(colours.rule))
        is Block.Item -> ItemView(block, inbox, report)
    }
}

@Composable
private fun ItemView(item: Block.Item, inbox: Inbox, report: Report) {
    val colours = Deck.colours
    val indent = (item.depth * 16).dp
    Row(Modifier.fillMaxWidth().padding(start = 20.dp + indent, end = 20.dp, top = 7.dp, bottom = 7.dp)) {
        BasicText(item.ordered?.let { "$it." } ?: "•", style = Type.body.copy(color = colours.neutral), modifier = Modifier.width(18.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (item.text.isNotEmpty()) BasicText(spans(item.text), style = Type.body)
            for (tag in item.tags) {
                when (tag) {
                    is Tag.Default -> DefaultView(tag, inbox, report)
                    is Tag.Ask -> AskView(tag, report)
                }
            }
        }
    }
}

/** What the agent will do, and whether it's done: Approve All approves its cards unless the person changed it. */
@Composable
private fun DefaultView(tag: Tag.Default, inbox: Inbox, report: Report) {
    val colours = Deck.colours
    val done = tag.cards.isNotEmpty() && tag.cards.all { it in inbox.finished_cards }
    val key = tag.id ?: "cards:${tag.cards.joinToString(" ") { "c_$it" }}"
    val thread = report.answers.filter { it.control == key || (it.cards != null && ReportText.cardIds(it.cards).any { c -> c in tag.cards }) }
    Column(
        Modifier.fillMaxWidth().background(colours.paper2, RoundedCornerShape(10.dp)).border(1.dp, colours.rule, RoundedCornerShape(10.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            BasicText(if (done) "✓" else "→", style = Type.body.copy(color = if (done) colours.ok else colours.accentText), modifier = Modifier.width(20.dp))
            BasicText(tag.about, style = Type.body.copy(color = if (done) colours.neutral else colours.ink))
        }
        for (answer in thread) {
            BasicText("You: ${answer.value}", style = Type.small.copy(color = colours.muted, fontStyle = FontStyle.Italic), modifier = Modifier.padding(start = 20.dp))
        }
    }
}

/** A question the agent asks: its options, or a question answered in words. Answering comes in stage 3. */
@Composable
private fun AskView(tag: Tag.Ask, report: Report) {
    val colours = Deck.colours
    val answer = report.answers.lastOrNull { it.control == tag.id }
    Column(
        Modifier.fillMaxWidth().background(colours.paper2, RoundedCornerShape(10.dp)).border(1.dp, colours.rule, RoundedCornerShape(10.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        BasicText(tag.question, style = Type.body.copy(color = colours.ink))
        if (tag.options.isNotEmpty()) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (option in tag.options) {
                    val picked = answer?.value == option
                    BasicText(
                        option,
                        style = Type.small.copy(color = if (picked) colours.accentInk else colours.ink),
                        modifier = Modifier.background(if (picked) colours.accent else colours.paper3, RoundedCornerShape(8.dp))
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                    )
                }
            }
        } else if (answer != null) {
            BasicText("You: ${answer.value}", style = Type.small.copy(color = colours.muted, fontStyle = FontStyle.Italic))
        }
    }
}

@Composable
private fun Quiet(text: String) {
    Box(Modifier.fillMaxWidth().padding(vertical = 96.dp), contentAlignment = Alignment.Center) {
        BasicText(text, style = Type.heading.copy(color = Deck.colours.neutral))
    }
}

@Composable
fun Notice(text: String) {
    val colours = Deck.colours
    BasicText(
        text,
        style = Type.small.copy(color = colours.danger),
        modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp).fillMaxWidth()
            .background(colours.paper2, RoundedCornerShape(8.dp)).padding(10.dp),
    )
}
