package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.core.BoardRow
import ai.quietdeck.mobile.core.SessionRow
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The stages behind a percentage, as the web app's Status names them. */
private val STAGES = listOf(
    100 to "Live and checked",
    95 to "Deploying",
    90 to "Merged",
    80 to "PR open, CI green",
    60 to "Tests pass locally",
    20 to "Building",
    0 to "Planning",
)

private fun stage(progress: Int) = STAGES.firstOrNull { progress >= it.first }?.second ?: "Planning"

/** A row older than this shows its bar in grey. */
private const val STALE_MS = 60 * 60_000L

private val GROUPS = listOf("waiting" to "Waiting on you", "working" to "Working", "idle" to "Idle in the last 30 minutes")

/** What each agent is working on now and how far along it is, by its own report (the web app's Status). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun StatusScreen(model: AppModel, contentPadding: PaddingValues) {
    LaunchedEffect(Unit) { model.wantBoard() }
    val board by model.board.collectAsState()
    val now = now()
    val rows = board.value?.rows.orEmpty()
    PullToRefreshBox(isRefreshing = board.loading && board.value != null, onRefresh = model::refreshBoard, modifier = Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = contentPadding) {
            item(key = "title") {
                BasicText("Status", style = Type.title, modifier = Modifier.padding(start = 20.dp, end = 64.dp, top = 8.dp, bottom = 4.dp))
            }
            board.problem?.let { item(key = "problem") { Notice(it) } }
            when {
                board.value == null && board.loading -> item(key = "quiet") { Quiet("Loading…") }
                board.value != null && rows.isEmpty() -> item(key = "quiet") { Quiet("No agents are reporting.") }
            }
            for ((group, title) in GROUPS) {
                val these = rows.filter { it.group == group }
                if (these.isEmpty()) continue
                item(key = "g:$group") {
                    BasicText("$title · ${these.size}", style = Type.small, modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 4.dp))
                }
                items(these, key = { "${it.node}/${it.session_id}" }) { BoardRowView(it, now) }
            }
            item(key = "end") { Spacer(Modifier.height(24.dp)) }
        }
    }
}

@Composable
private fun Dot(colour: Color) {
    Box(Modifier.padding(top = 7.dp).size(8.dp).background(colour, CircleShape))
}

@Composable
private fun BoardRowView(r: BoardRow, now: Long) {
    val colours = Deck.colours
    val uri = LocalUriHandler.current
    val stale = millis(r.updated_at)?.let { now - it > STALE_MS } == true
    val shown = r.title ?: r.summary
    val updated = r.updated_at?.let { since(it, now).let { s -> if (s == "now") "updated just now" else "updated $s ago" } }
    val whenText = when {
        r.group == "waiting" -> "blocked ${since(r.status_since, now)}"
        r.ongoing -> "ongoing role"
        updated == null -> "no report yet"
        r.group == "idle" -> "idle ${since(r.status_since, now)} · $updated"
        else -> updated
    }
    val dot = when (r.group) {
        "waiting" -> colours.danger
        "working" -> colours.busy
        else -> colours.ok
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Dot(dot)
            BasicText(r.tab ?: r.session_id.take(8), style = Type.label)
            BasicText(r.node, style = Type.small.copy(fontFamily = FontFamily.Monospace), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        BasicText(whenText, style = Type.small, modifier = Modifier.padding(start = 16.dp))
        Column(Modifier.padding(start = 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (shown != null) {
                BasicText(
                    if (r.title != null) shown else "$shown (Fleetlayer's summary)",
                    style = Type.body.copy(color = if (r.title != null) colours.ink else colours.muted, fontStyle = if (r.title != null) FontStyle.Normal else FontStyle.Italic),
                )
            } else {
                BasicText("Nothing reported yet.", style = Type.body.copy(color = colours.neutral))
            }
            val progress = r.progress
            if (r.title != null && progress != null && !r.ongoing) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Bar(progress, if (progress >= 100) colours.ok else if (stale) colours.neutral else colours.accent, Modifier.weight(1f))
                    BasicText("$progress%", style = Type.label.copy(fontFamily = FontFamily.Monospace, fontSize = 14.sp))
                }
                BasicText(if (stale) "Stale: last update ${since(r.updated_at, now)} ago" else stage(progress), style = Type.small.copy(color = colours.muted))
            }
            val story = r.story
            val pr = r.pr
            if (story != null || pr != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (story != null) Chip(story, r.story_url?.let { url -> { uri.openUri(url) } })
                    if (pr != null) Chip("PR #${pr.substringAfterLast('#')}", r.pr_url?.let { url -> { uri.openUri(url) } })
                }
            }
            if (r.group == "waiting") BasicText("Waiting on you: see Work", style = Type.small.copy(color = colours.danger))
        }
    }
    Box(Modifier.padding(horizontal = 20.dp).fillMaxWidth().height(1.dp).background(colours.rule))
}

@Composable
private fun Bar(progress: Int, colour: Color, modifier: Modifier) {
    val colours = Deck.colours
    Box(modifier.height(8.dp).background(colours.paper3, RoundedCornerShape(4.dp))) {
        Box(Modifier.fillMaxWidth(progress.coerceIn(0, 100) / 100f).height(8.dp).background(colour, RoundedCornerShape(4.dp)))
    }
}

@Composable
private fun Chip(text: String, open: (() -> Unit)?) {
    val colours = Deck.colours
    BasicText(
        text,
        style = Type.small.copy(color = if (open != null) colours.accentText else colours.muted, fontFamily = FontFamily.Monospace),
        modifier = Modifier.border(1.dp, colours.rule, RoundedCornerShape(4.dp))
            .then(if (open != null) Modifier.clickable(onClick = open) else Modifier)
            .padding(horizontal = 6.dp, vertical = 2.dp),
    )
}

/** What a session is doing, in words: running sessions by their status, the rest by how they ended. */
fun stateWords(s: SessionRow, now: Long): String = when {
    !s.node_online -> "as of ${since(s.pushed_at, now)} ago"
    !s.running -> s.closed_at?.let { "closed ${since(it, now)} ago" } ?: "not running"
    s.status == "working" -> "working"
    s.status == "blocked" -> "waiting on you"
    s.status == "done" -> "finished a turn"
    s.status == "idle" -> "idle"
    else -> "running"
}

/** The name to show: its tab, or for a session without one, its project or directory. */
fun sessionTitle(s: SessionRow): String = s.tab ?: s.project ?: s.cwd?.split('/')?.lastOrNull { it.isNotEmpty() } ?: "Untitled session"

/** Every session on every machine, running ones first (the web app's Sessions, without search yet). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SessionsScreen(model: AppModel, contentPadding: PaddingValues) {
    LaunchedEffect(Unit) { model.wantSessions() }
    val sessions by model.sessions.collectAsState()
    val now = now()
    val all = sessions.value.orEmpty()
    val running = all.filter { it.running && it.node_online }
    val rest = all.filterNot { it.running && it.node_online }
    PullToRefreshBox(isRefreshing = sessions.loading && sessions.value != null, onRefresh = model::refreshSessions, modifier = Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = contentPadding) {
            item(key = "title") {
                BasicText("Sessions", style = Type.title, modifier = Modifier.padding(start = 20.dp, end = 64.dp, top = 8.dp, bottom = 4.dp))
            }
            sessions.problem?.let { item(key = "problem") { Notice(it) } }
            when {
                sessions.value == null && sessions.loading -> item(key = "quiet") { Quiet("Loading…") }
                sessions.value != null && all.isEmpty() -> item(key = "quiet") { Quiet("No sessions yet.") }
            }
            for ((title, these) in listOf("Running" to running, "Earlier" to rest)) {
                if (these.isEmpty()) continue
                item(key = "g:$title") {
                    BasicText("$title · ${these.size}", style = Type.small, modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 4.dp))
                }
                items(these, key = { "${it.node}/${it.session_id}" }) { SessionView(it, now) }
            }
            item(key = "end") { Spacer(Modifier.height(24.dp)) }
        }
    }
}

@Composable
private fun SessionView(s: SessionRow, now: Long) {
    val colours = Deck.colours
    val dot = when {
        !s.running || !s.node_online -> colours.rule
        s.status == "blocked" -> colours.danger
        s.status == "working" -> colours.busy
        else -> colours.ok
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Dot(dot)
            BasicText(sessionTitle(s), style = Type.heading.copy(fontSize = 19.sp, lineHeight = 24.sp), modifier = Modifier.weight(1f))
        }
        Row(Modifier.padding(start = 16.dp)) {
            BasicText(
                listOfNotNull(s.node, s.project, stateWords(s, now)).joinToString(" · "),
                style = Type.small,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        BasicText(
            s.sentence ?: "No summary yet.",
            style = if (s.sentence != null) Type.body.copy(color = colours.muted) else Type.small,
            modifier = Modifier.padding(start = 16.dp),
        )
    }
    Box(Modifier.padding(horizontal = 20.dp).fillMaxWidth().height(1.dp).background(colours.rule))
}
