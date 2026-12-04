package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.Toast
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import kotlin.time.Clock
import kotlin.time.ExperimentalTime
import kotlin.time.Instant
import kotlinx.coroutines.delay

/** A small button: `strong` for the one thing to do (accent), otherwise quiet. */
@Composable
fun Pill(text: String, strong: Boolean = false, danger: Boolean = false, enabled: Boolean = true, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val colours = Deck.colours
    val haptics = LocalHapticFeedback.current
    val background = when {
        !enabled -> colours.paper3
        strong -> colours.accent
        else -> colours.paper3
    }
    val ink = when {
        !enabled -> colours.neutral
        strong -> colours.accentInk
        danger -> colours.danger
        else -> colours.ink
    }
    Box(
        modifier.heightIn(min = 36.dp).background(background, RoundedCornerShape(9.dp))
            .clickable(enabled = enabled) {
                haptics.performHapticFeedback(if (strong) HapticFeedbackType.Confirm else HapticFeedbackType.ContextClick)
                onClick()
            }
            .padding(horizontal = 14.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(text, style = Type.label.copy(color = ink))
    }
}

/** A box to type a reply in, with its Send button. */
@Composable
fun ReplyBox(value: String, onValue: (String) -> Unit, placeholder: String, send: () -> Unit) {
    val colours = Deck.colours
    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(
            Modifier.weight(1f).heightIn(min = 40.dp).background(colours.paper, RoundedCornerShape(9.dp))
                .border(1.dp, colours.rule, RoundedCornerShape(9.dp)).padding(horizontal = 10.dp, vertical = 9.dp),
        ) {
            if (value.isEmpty()) BasicText(placeholder, style = Type.body.copy(color = colours.neutral))
            BasicTextField(
                value = value,
                onValueChange = onValue,
                textStyle = Type.body,
                cursorBrush = SolidColor(colours.accent),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(onSend = { send() }),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        Pill("Send", strong = true, enabled = value.isNotBlank(), onClick = send)
    }
}

/** The app's toast, above the tab bar: gone after a few seconds, or when tapped. */
@Composable
fun ToastView(toast: Toast?, dismiss: (Toast) -> Unit, modifier: Modifier = Modifier) {
    val colours = Deck.colours
    LaunchedEffect(toast?.id) {
        if (toast != null) {
            delay(toast.ms)
            dismiss(toast)
        }
    }
    AnimatedVisibility(
        visible = toast != null,
        enter = fadeIn() + slideInVertically { it / 2 },
        exit = fadeOut() + slideOutVertically { it / 2 },
        modifier = modifier,
    ) {
        val shown = remember(toast?.id) { toast } ?: return@AnimatedVisibility
        Row(
            Modifier.padding(horizontal = 16.dp, vertical = 10.dp).fillMaxWidth()
                .background(colours.paper3, RoundedCornerShape(10.dp)).border(1.dp, colours.rule, RoundedCornerShape(10.dp))
                .clickable { dismiss(shown) }.padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicText(shown.text, style = Type.small.copy(color = colours.ink), modifier = Modifier.weight(1f).padding(vertical = 5.dp))
            val undo = shown.undo
            if (undo != null) {
                BasicText(
                    "Undo",
                    style = Type.label.copy(color = colours.accentText),
                    modifier = Modifier.clickable {
                        dismiss(shown)
                        undo()
                    }.padding(horizontal = 10.dp, vertical = 5.dp),
                )
            }
        }
    }
}

/** Now, ticking every `every` milliseconds, for "3 min ago" and countdowns. */
@OptIn(ExperimentalTime::class)
@Composable
fun now(every: Long = 30_000): Long {
    val now by produceState(Clock.System.now().toEpochMilliseconds(), every) {
        while (true) {
            value = Clock.System.now().toEpochMilliseconds()
            delay(every)
        }
    }
    return now
}

/** An ISO time as epoch milliseconds, or null when it's empty or not a time. */
@OptIn(ExperimentalTime::class)
fun millis(iso: String?): Long? = iso?.takeIf { it.isNotBlank() }?.let { runCatching { Instant.parse(it).toEpochMilliseconds() }.getOrNull() }

/** "now", "14 min", "2 hr", "3 d": how long since, as the web app's Status says it. */
fun since(iso: String?, now: Long): String {
    val at = millis(iso) ?: return "a while"
    val mins = ((now - at) / 60_000).coerceAtLeast(0)
    return when {
        mins < 1 -> "now"
        mins < 60 -> "$mins min"
        mins < 60 * 24 -> "${mins / 60} hr"
        else -> "${mins / 60 / 24} d"
    }
}
