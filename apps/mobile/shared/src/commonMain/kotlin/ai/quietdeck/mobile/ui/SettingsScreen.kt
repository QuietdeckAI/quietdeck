package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.app.Screen
import ai.quietdeck.mobile.app.undoSeconds
import ai.quietdeck.mobile.core.PhoneInfo
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp

/** What can be pushed over the deck's tabs (the menu's Settings). */
enum class Page { Settings }

/**
 * The phone's Settings (the web app's Settings, what a phone needs of it): the theme, kept on this phone; the deck's
 * undo window; the phones signed in to the deck, each with Sign out; and the deck itself. Fetched each time it opens.
 */
@Composable
fun SettingsScreen(model: AppModel, deck: Screen.OnDeck, back: () -> Unit) {
    val colours = Deck.colours
    val theme by model.theme.collectAsState()
    val settings by model.deckSettings.collectAsState()
    val phones by model.phones.collectAsState()
    val toast by model.toast.collectAsState()
    LaunchedEffect(Unit) { model.refreshSettings() }
    val insets = WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal).asPaddingValues()
    val scroll = rememberScrollState()
    ScrollsToTop(scroll)
    Box(Modifier.fillMaxSize().background(colours.paper)) {
        Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(insets).padding(bottom = 32.dp)) {
            BasicText(
                "‹ Back",
                style = Type.label.copy(color = colours.accentText),
                modifier = Modifier.padding(start = 12.dp, top = 8.dp).clickable(onClick = back).padding(8.dp),
            )
            BasicText("Settings", style = Type.title, modifier = Modifier.padding(start = 20.dp, top = 4.dp, bottom = 8.dp))

            Section("Appearance") {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for ((value, label) in listOf(AppModel.SYSTEM to "System", AppModel.LIGHT to "Light", AppModel.DARK to "Dark")) {
                        Choice(label, chosen = theme == value) { model.setTheme(value) }
                    }
                }
                Note("On this phone only.")
            }

            Section("Approving") {
                val s = settings.value
                Line(
                    title = "Undo window",
                    detail = "How long Approve All and a card's Approve wait before anything runs.",
                ) {
                    if (s != null) {
                        Menu(
                            shown = seconds(s.undoSeconds),
                            choices = AppModel.UNDO_CHOICES.map { it to seconds(it) },
                            chosen = s.undoSeconds,
                            choose = model::setUndoSeconds,
                        )
                    } else {
                        BasicText(if (settings.problem != null) "Not loaded" else "…", style = Type.small)
                    }
                }
                settings.problem?.let { Note(it, danger = true) }
            }

            Section("Phones") {
                val list = phones.value
                when {
                    list == null -> Note(phones.problem ?: "Loading…", danger = phones.problem != null)
                    list.isEmpty() -> Note("No phones signed in.")
                    else -> list.sortedByDescending { it.this_device }.forEachIndexed { i, p ->
                        if (i > 0) Rule()
                        PhoneLine(p) { model.removePhone(p.id) }
                    }
                }
            }

            Section("Deck") {
                Line(title = if (deck.demo) "A demo deck" else deck.address.substringAfter("://"), detail = if (deck.demo) "Made up, for trying the app." else null) {}
                Rule()
                Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp)) {
                    Pill(if (deck.demo) "Leave the demo" else "Sign out", danger = !deck.demo, onClick = model::signOut)
                }
            }
        }
        // Notes from what was changed here (a phone signed out, a setting the deck refused) show over this screen too.
        ToastView(toast, model::dismiss, Modifier.align(Alignment.BottomCenter).padding(insets).padding(bottom = 16.dp))
    }
}

private fun seconds(n: Int) = when (n) {
    0 -> "Off"
    1 -> "1 second"
    else -> "$n seconds"
}

/** A titled group of rows on a card, as the web app's Settings sections are. */
@Composable
private fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    val colours = Deck.colours
    val shape = RoundedCornerShape(12.dp)
    BasicText(title, style = Type.heading, modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 24.dp, bottom = 10.dp))
    Column(
        Modifier.padding(horizontal = 16.dp).fillMaxWidth()
            .clip(shape).background(colours.paper2, shape).border(1.dp / LocalDensity.current.density, colours.rule, shape),
        content = content,
    )
}

/** A row: what it is (and a line on what it does), with its control at the end. */
@Composable
private fun Line(title: String, detail: String? = null, control: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            BasicText(title, style = Type.body)
            if (detail != null) BasicText(detail, style = Type.small, modifier = Modifier.padding(top = 2.dp))
        }
        control()
    }
}

@Composable
private fun PhoneLine(phone: PhoneInfo, signOut: () -> Unit) {
    val colours = Deck.colours
    val now = now()
    val name = if (phone.this_device) "${phone.name} (this phone)" else phone.name
    Line(title = name, detail = "Signed in ${since(phone.created_at, now)} ago · used ${since(phone.last_seen_at, now).let { if (it == "now") "now" else "$it ago" }}") {
        // This phone's own Sign out is the Deck section's.
        if (!phone.this_device) {
            BasicText(
                "Sign out",
                style = Type.label.copy(color = colours.danger),
                modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = signOut).padding(horizontal = 8.dp, vertical = 6.dp),
            )
        }
    }
}

@Composable
private fun Note(text: String, danger: Boolean = false) {
    val colours = Deck.colours
    BasicText(text, style = Type.small.copy(color = if (danger) colours.danger else colours.neutral), modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp, top = 2.dp))
}

@Composable
private fun Rule() {
    Spacer(Modifier.fillMaxWidth().padding(start = 16.dp).height(1.dp / LocalDensity.current.density).background(Deck.colours.rule))
}

/** One of a few choices side by side (the theme), the chosen one on the accent's tint, as the web app's are. */
@Composable
private fun Choice(label: String, chosen: Boolean, choose: () -> Unit) {
    val colours = Deck.colours
    val haptics = LocalHapticFeedback.current
    val shape = RoundedCornerShape(50)
    BasicText(
        label,
        style = Type.label.copy(color = if (chosen) colours.ink else colours.neutral),
        modifier = Modifier.clip(shape)
            .background(if (chosen) colours.accent.copy(alpha = 0.14f) else colours.paper2, shape)
            .border(1.dp, if (chosen) colours.accent else colours.rule, shape)
            .clickable {
                haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                choose()
            }
            .padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

/** The value, which opens the choices in a menu (the web app's select). */
@Composable
private fun <T> Menu(shown: String, choices: List<Pair<T, String>>, chosen: T, choose: (T) -> Unit) {
    val colours = Deck.colours
    val haptics = LocalHapticFeedback.current
    var open by remember { mutableStateOf(false) }
    Box {
        BasicText(
            "$shown ▾",
            style = Type.label.copy(color = colours.accentText),
            modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable { open = true }.padding(horizontal = 8.dp, vertical = 6.dp),
        )
        MaterialTheme(colorScheme = if (colours.dark) darkColorScheme(surface = colours.paper2, onSurface = colours.ink) else lightColorScheme(surface = colours.paper2, onSurface = colours.ink)) {
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                for ((value, label) in choices) {
                    DropdownMenuItem(
                        text = { Text(if (value == chosen) "$label  ✓" else label) },
                        onClick = {
                            open = false
                            haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                            if (value != chosen) choose(value)
                        },
                    )
                }
            }
        }
    }
}
