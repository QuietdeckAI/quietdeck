package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.core.Document
import ai.quietdeck.mobile.core.Focus
import ai.quietdeck.mobile.core.FocusItem
import ai.quietdeck.mobile.core.FocusStatus
import ai.quietdeck.mobile.core.Inbox
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.abs

/** One item in Focus, with what it came from. */
private data class Entry(val doc: Document, val inbox: Inbox, val item: FocusItem, val status: FocusStatus)

/** Where an item comes from, as Focus names it: its tab, with the document when it has its own name. */
private fun placeOf(doc: Document): String =
    if (doc.name.isNotEmpty() && doc.name != doc.tab && doc.slug != AppModel.INBOX && doc.id != 1L) "${doc.tab} · ${doc.name}" else doc.tab

/**
 * Focus (the web app's): every item the agents' reports wait on, as a list you open one at a time, in three lists
 * (Needs you, In progress, Done). An item opens on its own with its defaults and questions, Approve for its cards,
 * and Next (or a swipe) to the next item that needs you.
 */
@Composable
fun FocusScreen(model: AppModel, contentPadding: PaddingValues) {
    val documents by model.documents.collectAsState()
    val reports by model.reports.collectAsState()
    val pending by model.pending.collectAsState()
    val parsed by model.parsed.collectAsState()
    val docs = remember(documents.value) { documents.value.orEmpty().sortedBy { it.position } }
    LaunchedEffect(docs.map { it.slug }) { docs.forEach { model.want(it.slug) } }
    // Approved here a moment ago, before the deck's answer: shown as in progress at once.
    var approved by remember { mutableStateOf(emptySet<Long>()) }
    // Its items come read from the model (off the main thread); only where each stands is worked out here.
    val entries = remember(docs, reports, parsed, approved) {
        docs.flatMap { doc ->
            val inbox = reports[doc.slug]?.value ?: return@flatMap emptyList()
            val report = inbox.report ?: return@flatMap emptyList()
            if (report.finished) return@flatMap emptyList()
            parsed[doc.slug]?.focus.orEmpty().map { Entry(doc, inbox, it, Focus.status(it, inbox, approved)) }
                .filter { it.status != FocusStatus.Closed }
        }
    }
    val loading = documents.value == null || docs.any { reports[it.slug]?.value == null }
    var tab by rememberSaveable { mutableStateOf(FocusStatus.Needs) }
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    val at = entries.indexOfFirst { "${it.item.doc}/${it.item.key}" == open }
    if (open != null && at >= 0) {
        val next = {
            val after = (entries.drop(at + 1) + entries.take(at)).firstOrNull { it.status == FocusStatus.Needs }
            open = after?.let { "${it.item.doc}/${it.item.key}" }
        }
        ItemScreen(
            model = model,
            entries = entries,
            at = at,
            pending = pending,
            contentPadding = contentPadding,
            back = { open = null },
            next = next,
            approved = { ids -> approved = approved + ids },
        )
        return
    }
    val shown = entries.filter { it.status == tab }
    val list = rememberLazyListState()
    ScrollsToTop(list)
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = contentPadding) {
        item(key = "title") {
            BasicText("Focus", style = Type.title, modifier = Modifier.padding(start = 20.dp, end = 64.dp, top = 8.dp, bottom = 12.dp))
        }
        item(key = "tabs") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(22.dp)) {
                for (t in FocusStatus.lists) {
                    val n = entries.count { it.status == t }
                    val on = t == tab
                    Column(Modifier.width(IntrinsicSize.Max).clickable { tab = t }) {
                        BasicText(
                            if (n > 0) "${t.label} $n" else t.label,
                            style = Type.small.copy(color = if (on) Deck.colours.ink else Deck.colours.neutral),
                            modifier = Modifier.padding(vertical = 8.dp),
                        )
                        Box(Modifier.height(2.dp).fillMaxWidth().background(if (on) Deck.colours.accent else Deck.colours.paper))
                    }
                }
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(Deck.colours.rule))
        }
        if (shown.isEmpty() && !loading) {
            item(key = "empty") {
                Quiet(
                    when (tab) {
                        FocusStatus.Needs -> "Nothing needs you."
                        FocusStatus.Working -> "Nothing in progress."
                        FocusStatus.Done, FocusStatus.Closed -> "Nothing done yet."
                    },
                )
            }
        } else if (shown.isEmpty()) {
            item(key = "empty") { Quiet("Loading…") }
        }
        items(shown, key = { "${it.item.doc}/${it.item.key}" }) { e ->
            Row(
                Modifier.fillMaxWidth().clickable { open = "${e.item.doc}/${e.item.key}" }
                    .padding(horizontal = 20.dp, vertical = 12.dp),
                verticalAlignment = Alignment.Top,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                StatusMark(e.status)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    BasicText(inline(e.item.title), style = Type.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (e.item.preview.isNotEmpty()) {
                        BasicText(inline(e.item.preview), style = Type.small.copy(color = Deck.colours.muted), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    BasicText(placeOf(e.doc), style = Type.small)
                }
            }
            Box(Modifier.padding(start = 52.dp, end = 20.dp).fillMaxWidth().height(1.dp).background(Deck.colours.rule))
        }
        item(key = "end") { Spacer(Modifier.height(24.dp)) }
    }
}

@Composable
private fun StatusMark(status: FocusStatus) {
    val colours = Deck.colours
    Box(Modifier.padding(top = 3.dp).size(20.dp), contentAlignment = Alignment.Center) {
        when (status) {
            FocusStatus.Needs -> Box(Modifier.size(8.dp).background(colours.accent, CircleShape))
            FocusStatus.Working -> BasicText("…", style = Type.label.copy(color = colours.accentText))
            FocusStatus.Done -> BasicText("✓", style = Type.label.copy(color = colours.ok))
            FocusStatus.Closed -> BasicText("–", style = Type.label.copy(color = colours.neutral))
        }
    }
}

/** One item on its own: where it's from, "2 of 7", its defaults and questions, Approve and Next. */
@Composable
private fun ItemScreen(
    model: AppModel,
    entries: List<Entry>,
    at: Int,
    pending: Map<String, ai.quietdeck.mobile.app.Pending>,
    contentPadding: PaddingValues,
    back: () -> Unit,
    next: () -> Unit,
    approved: (List<Long>) -> Unit,
) {
    val colours = Deck.colours
    val haptics = LocalHapticFeedback.current
    val e = entries[at]
    val report = e.inbox.report ?: return
    val actions = Actions(model, e.item.doc, report, pending)
    val needing = entries.filter { it.status == FocusStatus.Needs }
    val place = needing.indexOf(e).takeIf { it >= 0 }?.let { "${it + 1} of ${needing.size}" }
    val approvable = e.item.cards.filter { id ->
        id !in e.inbox.finished_cards && e.inbox.cardsById[id]?.state.let { it == "open" || it == "handed_off" }
    }
    val changed = report.answers.any { it.kind == "change" && it.control in e.item.defaults } ||
        e.item.defaults.any { "${e.item.doc}/$it" in pending }
    var busy by remember(e.item.key) { mutableStateOf(false) }
    val label = e.item.item.tags.filterIsInstance<ai.quietdeck.mobile.core.Tag.Default>().firstOrNull()?.about ?: "Approved"
    val scroll = rememberScrollState()
    ScrollsToTop(scroll)
    val direction = LocalLayoutDirection.current
    val bottom = contentPadding.calculateBottomPadding()
    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxSize().verticalScroll(scroll)
                .padding(
                    start = contentPadding.calculateStartPadding(direction),
                    end = contentPadding.calculateEndPadding(direction),
                    top = contentPadding.calculateTopPadding(),
                    bottom = bottom + 62.dp,
                )
                .pointerInput(e.item.key) {
                    var dx = 0f
                    detectHorizontalDragGestures(onDragStart = { dx = 0f }, onDragEnd = {
                        if (abs(dx) > 120) {
                            haptics.performHapticFeedback(HapticFeedbackType.ContextClick)
                            if (dx < 0) next() else back()
                        }
                    }) { _, amount -> dx += amount }
                },
        ) {
            Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 64.dp), verticalAlignment = Alignment.CenterVertically) {
                BasicText("‹ Focus", style = Type.label.copy(color = colours.accentText), modifier = Modifier.clickable(onClick = back).padding(8.dp))
                Spacer(Modifier.weight(1f))
                if (place != null) BasicText(place, style = Type.small)
            }
            BasicText(placeOf(e.doc), style = Type.small, modifier = Modifier.padding(start = 20.dp, top = 12.dp))
            BasicText(inline(e.item.title), style = Type.heading, modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 4.dp))
            ItemView(e.item.item, e.inbox, actions)
            val words = when {
                e.status == FocusStatus.Done -> "Done"
                e.status == FocusStatus.Working -> "In progress"
                changed -> "Changed: the agent will do what you said"
                else -> null
            }
            if (words != null) BasicText(words, style = Type.small.copy(color = colours.muted), modifier = Modifier.padding(start = 20.dp, top = 12.dp))
            Spacer(Modifier.height(24.dp))
        }
        // Next and Approve float above the tab bar in the corner, as Approve All does.
        Row(
            Modifier.align(Alignment.BottomEnd).padding(end = contentPadding.calculateEndPadding(direction) + 20.dp, bottom = bottom - 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Pill("Next", floating = true, onClick = next)
            if (approvable.isNotEmpty() && !changed && e.status == FocusStatus.Needs) {
                Pill("Approve", strong = true, floating = true, enabled = !busy, modifier = Modifier.width(120.dp), onClick = {
                    busy = true
                    actions.approve(approvable, "$label: ${e.item.title.replace("`", "")}") { ok ->
                        busy = false
                        if (ok) {
                            approved(approvable)
                            next()
                        }
                    }
                })
            }
        }
    }
}
