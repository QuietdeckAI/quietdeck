package ai.quietdeck.mobile.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush

/**
 * The web app's report-busy-wrap: while an Approve All waits out its undo window the report darkens, and once its
 * actions run a slow sheen moves across it, so it's plain the whole report is being dealt with. Both fade in and out.
 * It runs with reduced motion too: Nathan asked for this sheen. The sheen is drawn, never composed: a frame of it
 * redraws this one layer and nothing else, and nothing runs once it has faded out.
 */
@Composable
fun BusyVeil(busy: Boolean, working: Boolean, modifier: Modifier = Modifier) {
    val dark = animateFloatAsState(if (busy && !working) 1f else 0f, tween(400), label = "dark")
    val sheen = animateFloatAsState(if (busy && working) 1f else 0f, tween(400), label = "sheen")
    if (!busy && dark.value == 0f && sheen.value == 0f) return
    val colours = Deck.colours
    val veil = colours.paper.copy(alpha = 0.5f)
    val band = colours.rule.copy(alpha = 0.32f)
    val pass by rememberInfiniteTransition(label = "sheen").animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(2_600, easing = LinearEasing)),
        label = "pass",
    )
    Box(
        modifier.drawBehind {
            if (dark.value > 0f) drawRect(veil, alpha = dark.value)
            if (sheen.value > 0f) {
                // A gradient three widths long, slanted as the web's 100deg, moved so its band crosses from just past
                // the left edge to just past the right.
                val w = size.width * 3
                val x = -size.width * 2 * (1 - pass)
                val brush = Brush.linearGradient(
                    0f to veil, 0.4f to veil, 0.5f to band, 0.6f to veil, 1f to veil,
                    start = Offset(x, 0f),
                    end = Offset(x + w * 0.985f, w * 0.174f),
                )
                drawRect(brush, alpha = sheen.value)
            }
        },
    )
}
