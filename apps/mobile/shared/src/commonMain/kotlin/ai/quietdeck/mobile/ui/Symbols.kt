package ai.quietdeck.mobile.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.PathData
import androidx.compose.ui.graphics.vector.group
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

// The way symbols are drawn (symbol, stroke, fill and the shape helpers), the sessions and gauge symbols, Symbol and
// Spinner are adapted from Fleetlayer's app (apps/mobile/shared/.../ui/Symbols.kt and Lists.kt, Apache 2.0).

/** The tab bar's symbols, in the shapes of SF Symbols (which only Apple's platforms have), one colour each. */
object Symbols {
    /** tray.fill */
    val inbox = symbol("inbox") {
        fill(evenOdd = true) {
            roundRect(2.5f, 4f, 21.5f, 20f, 3f)
            moveTo(4.7f, 6.2f)
            lineTo(19.3f, 6.2f)
            lineTo(19.3f, 12.4f)
            lineTo(15.3f, 12.4f)
            curveTo(15.3f, 14.4f, 13.8f, 15.7f, 12f, 15.7f)
            curveTo(10.2f, 15.7f, 8.7f, 14.4f, 8.7f, 12.4f)
            lineTo(4.7f, 12.4f)
            close()
        }
    }

    /** briefcase.fill */
    val work = symbol("work") {
        fill { roundRect(2.5f, 7.2f, 21.5f, 20.2f, 2.6f) }
        fill(evenOdd = true) {
            roundRect(8.2f, 3.6f, 15.8f, 8f, 1.8f)
            roundRect(9.9f, 5.3f, 14.1f, 8f, 0.6f)
        }
    }

    /** gauge.with.needle.fill */
    val status = symbol("status") {
        fill(evenOdd = true) {
            circle(12f, 12f, 10.6f)
            moveTo(6.9f, 6.9f)
            lineTo(13.5f, 11.2f)
            arcTo(1.7f, 1.7f, 0f, false, true, 11.2f, 13.5f)
            close()
        }
    }

    /** scope */
    val focus = symbol("focus") {
        stroke(2f) {
            circle(12f, 12f, 7.6f)
            moveTo(12f, 1.8f); lineTo(12f, 5.4f)
            moveTo(12f, 18.6f); lineTo(12f, 22.2f)
            moveTo(1.8f, 12f); lineTo(5.4f, 12f)
            moveTo(18.6f, 12f); lineTo(22.2f, 12f)
        }
        fill { circle(12f, 12f, 2.6f) }
    }

    /** Two speech bubbles: the agents' sessions. */
    val sessions = symbol("sessions", 28f, 24f) {
        group(clipPathData = PathData { rect(0f, 0f, 28f, 24f); roundRectReversed(9.27f, 5.05f, 28.6f, 20.2f, 3.7f) }) {
            fill { roundRect(0.3f, 1.6f, 20.85f, 17.05f, 2.55f) }
            fill {
                moveTo(5f, 16.5f)
                lineTo(5f, 20f)
                lineTo(5.6f, 20.9f)
                lineTo(6.3f, 20.6f)
                lineTo(9.8f, 16.5f)
                close()
            }
        }
        fill(evenOdd = true) {
            roundRect(10.37f, 6.15f, 27.5f, 19.1f, 2.65f)
            roundRect(14.65f, 10.25f, 23.6f, 11.65f, 0.7f)
            roundRect(14.65f, 13.55f, 21.1f, 14.95f, 0.7f)
        }
        fill {
            moveTo(18f, 18.8f)
            lineTo(22.3f, 22.5f)
            lineTo(22.9f, 22.8f)
            lineTo(23.5f, 22.5f)
            lineTo(23.8f, 21.8f)
            lineTo(23.8f, 18.8f)
            close()
        }
    }

    /** A terminal in a rounded square, as the web app's session menu draws it (lucide's square-terminal shape). */
    val terminal = symbol("terminal") {
        stroke(2f) {
            roundRect(3f, 3f, 21f, 21f, 2f)
            moveTo(7f, 11f); lineTo(9f, 9f); lineTo(7f, 7f)
            moveTo(11f, 13f); lineTo(15f, 13f)
        }
    }

    /** A document's own tab (one the deck adds beyond the Inbox and Work): doc.text.fill */
    val document = symbol("document") {
        fill(evenOdd = true) {
            roundRect(4.5f, 2.5f, 19.5f, 21.5f, 2.4f)
            roundRect(7.6f, 7.2f, 16.4f, 8.7f, 0.7f)
            roundRect(7.6f, 11.2f, 16.4f, 12.7f, 0.7f)
            roundRect(7.6f, 15.2f, 13.4f, 16.7f, 0.7f)
        }
    }
}

/** A symbol in one colour, as tall as `size` (a wide symbol is wider). */
@Composable
fun Symbol(symbol: ImageVector, tint: Color, size: Dp = 17.dp, modifier: Modifier = Modifier) {
    val ratio = symbol.viewportWidth / symbol.viewportHeight
    Image(
        painter = rememberVectorPainter(symbol),
        contentDescription = null,
        colorFilter = ColorFilter.tint(tint),
        modifier = modifier.size(size * ratio, size),
    )
}

/** The system's spinner: eight spokes, the brightest going round. */
@Composable
fun Spinner(modifier: Modifier = Modifier, size: Dp = 18.dp, colour: Color = Deck.colours.neutral) {
    val turn by rememberInfiniteTransition("spinner").animateFloat(
        0f, 8f, infiniteRepeatable(tween(800, easing = LinearEasing), RepeatMode.Restart), label = "spinner",
    )
    Canvas(modifier.size(size)) {
        val step = turn.toInt()
        val r = this.size.minDimension / 2
        for (i in 0 until 8) {
            val angle = 2 * PI * i / 8 - PI / 2
            val alpha = 0.25f + 0.75f * (((i - step) % 8 + 8) % 8).let { 1f - it / 8f }
            val from = Offset(center.x + (r * 0.45f * cos(angle)).toFloat(), center.y + (r * 0.45f * sin(angle)).toFloat())
            val to = Offset(center.x + (r * 0.92f * cos(angle)).toFloat(), center.y + (r * 0.92f * sin(angle)).toFloat())
            drawLine(colour.copy(alpha = colour.alpha * alpha), from, to, r * 0.2f, cap = StrokeCap.Round)
        }
    }
}

private fun symbol(name: String, width: Float = 24f, height: Float = 24f, block: ImageVector.Builder.() -> Unit): ImageVector =
    ImageVector.Builder(name, width.dp, height.dp, width, height).apply(block).build()

private fun ImageVector.Builder.stroke(width: Float, block: PathBuilder.() -> Unit) = path(
    stroke = SolidColor(Color.Black),
    strokeLineWidth = width,
    strokeLineCap = StrokeCap.Round,
    strokeLineJoin = StrokeJoin.Round,
    pathBuilder = block,
)

private fun ImageVector.Builder.fill(evenOdd: Boolean = false, block: PathBuilder.() -> Unit) = path(
    fill = SolidColor(Color.Black),
    pathFillType = if (evenOdd) PathFillType.EvenOdd else PathFillType.NonZero,
    pathBuilder = block,
)

private fun PathBuilder.circle(cx: Float, cy: Float, r: Float) {
    moveTo(cx - r, cy)
    arcTo(r, r, 0f, true, true, cx + r, cy)
    arcTo(r, r, 0f, true, true, cx - r, cy)
    close()
}

private fun PathBuilder.rect(left: Float, top: Float, right: Float, bottom: Float) {
    moveTo(left, top)
    lineTo(right, top)
    lineTo(right, bottom)
    lineTo(left, bottom)
    close()
}

private fun PathBuilder.roundRect(left: Float, top: Float, right: Float, bottom: Float, r: Float) {
    moveTo(left + r, top)
    lineTo(right - r, top)
    arcTo(r, r, 0f, false, true, right, top + r)
    lineTo(right, bottom - r)
    arcTo(r, r, 0f, false, true, right - r, bottom)
    lineTo(left + r, bottom)
    arcTo(r, r, 0f, false, true, left, bottom - r)
    lineTo(left, top + r)
    arcTo(r, r, 0f, false, true, left + r, top)
    close()
}

private fun PathBuilder.roundRectReversed(left: Float, top: Float, right: Float, bottom: Float, r: Float) {
    moveTo(left + r, top)
    arcTo(r, r, 0f, false, false, left, top + r)
    lineTo(left, bottom - r)
    arcTo(r, r, 0f, false, false, left + r, bottom)
    lineTo(right - r, bottom)
    arcTo(r, r, 0f, false, false, right, bottom - r)
    lineTo(right, top + r)
    arcTo(r, r, 0f, false, false, right - r, top)
    close()
}
