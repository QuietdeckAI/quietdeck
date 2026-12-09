package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.app.Loaded
import ai.quietdeck.mobile.app.Pending
import ai.quietdeck.mobile.core.Block
import ai.quietdeck.mobile.core.Delivery
import ai.quietdeck.mobile.core.Inbox
import ai.quietdeck.mobile.core.Report
import ai.quietdeck.mobile.core.ReportAnswer
import ai.quietdeck.mobile.core.ReportText
import ai.quietdeck.mobile.core.Focus
import ai.quietdeck.mobile.core.Tag
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/** How the report screen reaches the model: one document's report, and what the person does on it. */
internal class Actions(
    val model: AppModel,
    val doc: String,
    val report: Report,
    val pending: Map<String, Pending>,
    private val single: (List<Long>) -> Unit = {},
) {
    fun waiting(control: String): String? = pending["$doc/$control"]?.answer?.value

    /** Waiting in the outbox for the deck to answer, rather than in its undo window. */
    fun queued(control: String): Boolean = pending["$doc/$control"]?.queued == true

    fun answer(control: String, kind: String, about: String, value: String, cards: String? = null) =
        model.answer(doc, report, control, kind, about, value, cards)

    fun takeBack(control: String): String? = model.takeBack(doc, control)

    /** A default's own Approve: its cards, settled in a second, with Undo in the toast. */
    fun approve(cards: List<Long>, label: String, done: (Boolean) -> Unit = {}) {
        single(cards)
        model.approveCards(doc, cards, label, done)
    }
}

/**
 * A document's report (the Inbox, Work…), as the web app shows it on a phone: each item with what the agent will do
 * (its defaults, which the person can change) and the questions it asks, Approve All at the bottom, and pull to
 * refresh.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReportScreen(model: AppModel, doc: String, contentPadding: PaddingValues) {
    LaunchedEffect(doc) { model.want(doc) }
    val pending by model.pending.collectAsState()
    val sending by model.approving.collectAsState()
    val outbox by model.outbox.collectAsState()
    // This document's report alone, compared by identity (never a deep compare here): another tab's change, or a
    // refresh that brought nothing new, leaves this screen be.
    val loaded by remember(doc) { model.reports.map { it[doc] ?: Loaded(loading = true) }.distinctUntilChanged { a, b -> a === b } }
        .collectAsState(model.reports.value[doc] ?: Loaded(loading = true))
    val inbox = loaded.value
    val report = inbox?.report
    // Read off the main thread by the model; a report just arrived shows a frame later, never parsed here.
    val read by remember(doc) { model.parsed.map { it[doc] }.distinctUntilChanged { a, b -> a === b } }.collectAsState(model.parsed.value[doc])
    val blocks = read?.blocks.orEmpty()
    // Cards approved one at a time: they get their own spinner and check, but the sheen is Approve All's alone.
    var singles by remember(doc) { mutableStateOf(emptySet<Long>()) }
    val reportCards = remember(blocks) { blocks.defaultCards() }
    val working = inbox != null && reportCards.any { it !in singles && inbox.cardsById[it]?.state in Focus.WORKING }
    val list = rememberLazyListState()
    ScrollsToTop(list)
    // A report opens at its top, said outright the first time its items are there: left to the list, the Inbox has
    // opened at its end (VisualCI's ios/inbox, twice), whatever was laid out a frame before the items.
    val shown = inbox != null && report != null && !report.finished && read != null
    var opened by remember(doc) { mutableStateOf(false) }
    if (shown && !opened) {
        SideEffect {
            opened = true
            list.requestScrollToItem(0)
        }
    }
    val direction = LocalLayoutDirection.current
    val showBar = inbox != null && report != null && !report.finished
    // The floating Approve All sits above the tab bar; the list scrolls clear of it.
    val bottom = contentPadding.calculateBottomPadding()
    val listPadding = PaddingValues(
        start = contentPadding.calculateStartPadding(direction),
        end = contentPadding.calculateEndPadding(direction),
        top = contentPadding.calculateTopPadding(),
        // 24 dp of air under the last item: padding, not an item of its own for the list to hold on to.
        bottom = bottom + 24.dp + if (showBar) 62.dp else 0.dp,
    )
    Box(Modifier.fillMaxSize()) {
        Refreshable(loading = loaded.loading, refresh = { model.refreshReport(doc) }, modifier = Modifier.fillMaxSize()) {
            LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = listPadding) {
                loaded.problem?.let { problem -> item(key = "problem") { Notice(problem) } }
                when {
                    inbox == null && loaded.loading -> item(key = "quiet") { Quiet("Loading…") }
                    report == null && inbox != null -> item(key = "quiet") { Quiet("No report yet.") }
                    report != null && report.finished -> item(key = "quiet") { Quiet("All done.") }
                }
                // Nothing until the model has read the report, so the items arrive together.
                if (shown) {
                    val actions = Actions(model, doc, report, pending) { singles = singles + it }
                    itemsIndexed(blocks, key = { index, _ -> "b$index" }) { index, block ->
                        BlockView(block, first = index == 0, inbox = inbox, actions = actions)
                    }
                }
            }
            val held = inbox?.approving?.cards.orEmpty()
            BusyVeil(busy = sending || held.any { it !in singles } || working, working = working && !sending && held.isEmpty(), Modifier.matchParentSize())
        }
        if (showBar) {
            ApproveButton(
                inbox = inbox,
                blocks = blocks,
                sending = sending,
                working = working,
                queued = outbox.any { it.doc == doc && it.report != null },
                approve = { model.approveAll(doc, onScreen(list, blocks)) },
                undo = { batch -> model.undo(doc, batch) },
                stop = { model.stop(doc) },
                modifier = Modifier.align(Alignment.BottomEnd).padding(
                    end = contentPadding.calculateEndPadding(direction) + 20.dp,
                    bottom = bottom - 4.dp,
                ),
            )
        }
    }
}

/** The cards of the defaults on screen at the tap: those settle in a second rather than five (`on_screen`). */
private fun onScreen(list: LazyListState, blocks: List<Block>): List<Long> =
    list.layoutInfo.visibleItemsInfo
        .mapNotNull { (it.key as? String)?.removePrefix("b")?.toIntOrNull() }
        .mapNotNull { blocks.getOrNull(it) as? Block.Item }
        .flatMap { item -> item.tags.filterIsInstance<Tag.Default>().flatMap { it.cards } }
        .distinct()

/** Every card a default in the report holds: what an Approve All on it sets going. */
private fun List<Block>.defaultCards(): Set<Long> =
    filterIsInstance<Block.Item>().flatMap { it.tags }.filterIsInstance<Tag.Default>().flatMap { it.cards }.toSet()

/** The defaults still waiting: what Approve All would approve. */
private fun open(blocks: List<Block>, inbox: Inbox): Int =
    blocks.filterIsInstance<Block.Item>().flatMap { it.tags }.filterIsInstance<Tag.Default>()
        .count { tag -> tag.cards.isNotEmpty() && !tag.cards.all { it in inbox.finished_cards } }

/**
 * The one button, floating above the tab bar in the corner: Approve All, then Undo for the undo window with what it's
 * approving beside it, and Stop while anything runs (the web app's ApproveAllBar). It never counts what's waiting.
 */
@Composable
private fun ApproveButton(
    inbox: Inbox,
    blocks: List<Block>,
    sending: Boolean,
    working: Boolean,
    queued: Boolean,
    approve: () -> Unit,
    undo: (String) -> Unit,
    stop: () -> Unit,
    modifier: Modifier,
) {
    val colours = Deck.colours
    val approving = inbox.approving
    val nothing = open(blocks, inbox) == 0 && inbox.timeline.isEmpty()
    // Working from the first card picked up to the last one finished (the cards' own states, as the web app's
    // `executing`), so there's no blank moment between the undo window and the deck's `running`.
    val busy = inbox.running || working
    if (nothing && approving == null && !busy && !sending) return
    // Undo and Approve All share the corner: a tap meant for Undo that lands just after the window must not approve
    // what's on screen now, so Approve All waits a moment after each window.
    var settling by remember { mutableStateOf(false) }
    var lastBatch by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(approving?.batch) {
        if (approving != null) {
            lastBatch = approving.batch
        } else if (lastBatch != null) {
            lastBatch = null
            settling = true
            kotlinx.coroutines.delay(1_500)
            settling = false
        }
    }
    // Ticking only for the countdown: four recompositions a second on every kept report screen otherwise.
    val now = if (approving != null) now(every = 250) else 0L
    Row(
        modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // Which state it's in, so a change of state fades while the countdown within one just ticks.
        val phase = when {
            approving != null -> "approving"
            sending -> "sending"
            queued -> "queued"
            busy -> "working"
            else -> null
        }
        AnimatedContent(phase, transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(150)) }, label = "phase") { shown ->
            val words = when (shown) {
                "approving" -> approving?.let {
                    val left = ((millis(it.release_at) ?: now) - now).coerceAtLeast(0) / 1000 + 1
                    val n = it.cards.size
                    "${if (n == 1) "1 card" else "$n cards"} · ${left}s"
                }
                "sending" -> "Approving…"
                "queued" -> "Approve All will send when the deck answers"
                "working" -> "Working…"
                else -> null
            }
            if (words != null) {
                BasicText(
                    words,
                    style = Type.small.copy(color = colours.muted),
                    modifier = Modifier.background(colours.paper2.copy(alpha = 0.92f), RoundedCornerShape(50))
                        .border(1.dp, colours.rule, RoundedCornerShape(50)).padding(horizontal = 12.dp, vertical = 6.dp),
                )
            }
        }
        if (inbox.running) Pill("Stop", danger = true, floating = true, onClick = stop)
        when {
            approving != null -> Pill("Undo", floating = true, onClick = { undo(approving.batch) })
            !nothing && !queued -> Pill("Approve All", strong = true, floating = true, enabled = !sending && !settling, onClick = approve)
        }
    }
}

@Composable
private fun BlockView(block: Block, first: Boolean, inbox: Inbox, actions: Actions) {
    val colours = Deck.colours
    when (block) {
        is Block.Heading -> BasicText(
            spans(block.text),
            style = if (block.level == 1) Type.title else Type.heading,
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = if (first) 8.dp else 28.dp, bottom = 10.dp),
        )
        is Block.Paragraph -> BasicText(spans(block.text), style = Type.body, modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp))
        is Block.Rule -> Box(Modifier.padding(20.dp).fillMaxWidth().height(1.dp).background(colours.rule))
        is Block.Item -> ItemView(block, inbox, actions)
    }
}

/** Fleetlayer's page for a question: its Questions page for now; per-question links are this one line (`?q=$id`). */
internal fun questionUrl(dashboard: String, id: String): String = "$dashboard/questions"

/**
 * A Work entry's question (`<Question id="q_…"/>`): a link to answer it on Fleetlayer's Questions page, as the web app
 * shows it, or plain words when the deck doesn't know the dashboard's address.
 */
@Composable
private fun QuestionLink(id: String, model: AppModel) {
    val colours = Deck.colours
    val info by model.info.collectAsState()
    val dashboard = info.value?.fleetlayer_dashboard_url?.trimEnd('/')
    val uri = LocalUriHandler.current
    if (dashboard == null) {
        BasicText("Answer on Fleetlayer's Questions page", style = Type.small.copy(color = colours.muted))
        return
    }
    BasicText(
        "Answer on the Questions page →",
        style = Type.small.copy(color = colours.accentText, textDecoration = TextDecoration.Underline),
        modifier = Modifier.clickable(onClickLabel = id) { uri.openUri(questionUrl(dashboard, id)) },
    )
}

/**
 * A Work entry's session (`<Session name="tab@node"/>`), as the web app shows it: the terminal symbol and "on <machine>".
 * The entry's own text names the session. The web app's menu on it (Park, Snooze, Ignore) isn't on the phone yet.
 */
@Composable
private fun SessionName(address: String) {
    val colours = Deck.colours
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Symbol(Symbols.terminal, colours.muted, size = 15.dp)
        BasicText(
            "on ${address.substringAfterLast('@')}",
            style = Type.small.copy(color = colours.muted),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
internal fun ItemView(item: Block.Item, inbox: Inbox, actions: Actions) {
    val colours = Deck.colours
    val indent = (item.depth * 16).dp
    Row(Modifier.fillMaxWidth().padding(start = 20.dp + indent, end = 20.dp, top = 7.dp, bottom = 7.dp)) {
        if (!item.bare) BasicText(item.ordered?.let { "$it." } ?: "•", style = Type.body.copy(color = colours.neutral), modifier = Modifier.width(18.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            // Finished or closed, it no longer asks for anything: its words go quiet, its number stays (sc-11157).
            val defaults = item.tags.filterIsInstance<Tag.Default>()
            val quiet = defaults.isNotEmpty() && defaults.all { resolved(it.cards, inbox) }
            if (item.text.isNotEmpty()) BasicText(spans(item.text), style = Type.body.copy(color = if (quiet) colours.muted else colours.ink))
            item.question?.let { QuestionLink(it, actions.model) }
            item.session?.let { SessionName(it) }
            for (tag in item.tags) {
                when (tag) {
                    is Tag.Default -> DefaultView(tag, inbox, actions)
                    is Tag.Ask -> AskView(tag, actions)
                }
            }
        }
    }
}

@Composable
private fun Panel(content: @Composable () -> Unit) {
    val colours = Deck.colours
    Column(
        Modifier.fillMaxWidth().background(colours.paper2, RoundedCornerShape(10.dp)).border(1.dp, colours.rule, RoundedCornerShape(10.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) { content() }
}

/** A thread under a control: what the person said, the agent's replies, and whether his newest reached the agent. */
@Composable
private fun Thread(answers: List<ReportAnswer>, agent: String?, status: Boolean) {
    val colours = Deck.colours
    for (answer in answers) {
        val mine = answer.kind != "reply"
        BasicText(
            inline("${if (mine) "You" else agent ?: "Agent"}: ${answer.value}"),
            style = Type.small.copy(color = if (mine) colours.muted else colours.ink, fontStyle = if (mine) FontStyle.Italic else FontStyle.Normal),
        )
    }
    if (status) StatusLine(answers.lastOrNull(), agent)
}

/** Under his newest answer while the agent hasn't replied: sent, or why not yet. */
@Composable
private fun StatusLine(answer: ReportAnswer?, agent: String?) {
    val line = answer?.let { Delivery.line(it, agent ?: "the agent") } ?: return
    BasicText(line, style = Type.small)
}

/** A message waiting out its undo window, with Undo. */
@Composable
private fun Waiting(value: String, queued: Boolean, undo: () -> Unit) {
    val colours = Deck.colours
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        BasicText(if (queued) "Will send: $value" else "Sending: $value", style = Type.small.copy(color = colours.muted, fontStyle = FontStyle.Italic), modifier = Modifier.weight(1f))
        Pill("Undo", onClick = undo)
    }
}

/** Every one of these cards was carried out or closed: nothing in them waits for the person. */
private fun resolved(cards: List<Long>, inbox: Inbox): Boolean =
    cards.isNotEmpty() && cards.all { it in inbox.finished_cards || it in inbox.closed_cards }

/**
 * What the agent will do, and whether it's done. Approve All approves its cards unless the person changed it: Change
 * tells the agent what to do instead (an answer of kind `change`, after the undo window).
 */
@Composable
private fun DefaultView(tag: Tag.Default, inbox: Inbox, actions: Actions) {
    val colours = Deck.colours
    val done = tag.cards.isNotEmpty() && tag.cards.all { it in inbox.finished_cards }
    // Resolved without being carried out (archived or answered in Gmail, dismissed): a neutral mark, never the check.
    val closed = !done && resolved(tag.cards, inbox)
    val key = tag.id ?: "cards:${tag.cards.joinToString(" ") { "c_$it" }}"
    val thread = actions.report.answers.filter {
        it.control == key || (it.cards != null && ReportText.cardIds(it.cards).any { c -> c in tag.cards })
    }
    var open by rememberSaveable(key) { mutableStateOf(false) }
    var draft by rememberSaveable(key) { mutableStateOf("") }
    val waiting = actions.waiting(key)
    Panel {
        Row(verticalAlignment = Alignment.Top) {
            val mark = if (done) "✓" else if (closed) "–" else "→"
            val markColour = if (done) colours.ok else if (closed) colours.neutral else colours.accentText
            // A screen reader hears what the mark means, not "check mark" or "dash".
            val said = if (done) "Done" else if (closed) "Closed" else "To do"
            BasicText(mark, style = Type.body.copy(color = markColour), modifier = Modifier.width(20.dp).semantics { contentDescription = said })
            BasicText(
                inline(tag.about),
                style = Type.body.copy(color = if (done || closed) colours.muted else colours.ink),
                modifier = Modifier.weight(1f),
            )
            if (!done && !closed && !open && waiting == null) {
                BasicText(
                    "Change",
                    style = Type.small.copy(color = colours.accentText),
                    modifier = Modifier.padding(start = 8.dp).clickable { open = true }.padding(4.dp),
                )
            }
        }
        // Its own Approve, as the web app's default has: only for cards still open, and not once he's changed it.
        val changed = thread.any { it.kind == "change" }
        val approvable = tag.cards.filter { id -> id !in inbox.finished_cards && inbox.cardsById[id]?.state.let { it == "open" || it == "handed_off" } }
        val approving = inbox.approving?.cards.orEmpty()
        if (!done && !open && waiting == null && !changed && approvable.isNotEmpty() && !approvable.all { it in approving }) {
            Row(Modifier.fillMaxWidth().padding(start = 20.dp), horizontalArrangement = Arrangement.Start) {
                Pill("Approve", onClick = { actions.approve(approvable, "Approved: ${tag.about}") })
            }
        }
        if (thread.isNotEmpty()) Column(Modifier.padding(start = 20.dp)) { Thread(thread, actions.report.posted_by?.tab, waiting == null) }
        if (waiting != null) {
            Waiting(waiting, actions.queued(key)) {
                draft = actions.takeBack(key).orEmpty()
                open = true
            }
        } else if (open) {
            ReplyBox(draft, { draft = it }, "What should it do instead?") {
                val value = draft.trim()
                if (value.isNotEmpty()) {
                    actions.answer(key, "change", tag.about, value)
                    draft = ""
                    open = false
                }
            }
        }
    }
}

/**
 * A question the agent asks: its options (and Other, when it takes one), or a question answered in words. A choice
 * waits out the undo window, then goes as an answer of kind `choice`.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AskView(tag: Tag.Ask, actions: Actions) {
    val colours = Deck.colours
    val control = tag.id ?: "ask:${tag.question}"
    val thread = actions.report.answers.filter { it.control == control }
    val picked = thread.lastOrNull { it.kind == "choice" }?.value
    val waiting = actions.waiting(control)
    val cards = tag.cards.takeIf { it.isNotEmpty() }?.joinToString(" ") { "c_$it" }
    var other by rememberSaveable(control) { mutableStateOf(false) }
    var draft by rememberSaveable(control) { mutableStateOf("") }
    val words = tag.options.isEmpty()
    Panel {
        BasicText(inline(tag.question), style = Type.body.copy(color = colours.ink))
        if (!words) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (option in tag.options) {
                    val on = (waiting ?: picked) == option
                    Pill(option, strong = on, onClick = {
                        other = false
                        actions.answer(control, "choice", tag.question, option, cards)
                    })
                }
                if (tag.other) Pill("Other", strong = other, onClick = { other = !other })
            }
        }
        if (words) Thread(thread, actions.report.posted_by?.tab, waiting == null)
        else if (waiting == null) StatusLine(thread.lastOrNull { it.kind == "choice" }, actions.report.posted_by?.tab)
        if (waiting != null && (words || waiting !in tag.options)) {
            Waiting(waiting, actions.queued(control)) {
                val back = actions.takeBack(control).orEmpty()
                if (words || back !in tag.options) {
                    draft = back
                    other = !words
                }
            }
        } else if (waiting != null) {
            Row(horizontalArrangement = Arrangement.End, modifier = Modifier.fillMaxWidth()) {
                Pill("Undo", onClick = { actions.takeBack(control) })
            }
        } else if (words || other) {
            ReplyBox(draft, { draft = it }, if (words) "Your answer" else "Something else") {
                val value = draft.trim()
                if (value.isNotEmpty()) {
                    actions.answer(control, "choice", tag.question, value, cards)
                    draft = ""
                    other = false
                }
            }
        }
    }
}

@Composable
fun Quiet(text: String) {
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
