package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.core.Span
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.sp

/** The deck's type, at phone sizes: the web app's text-base is 15px, its headings are its serif's. */
object Type {
    val body: TextStyle @Composable get() = TextStyle(color = Deck.colours.ink, fontSize = 16.sp, lineHeight = 23.sp)
    val small: TextStyle @Composable get() = TextStyle(color = Deck.colours.neutral, fontSize = 13.sp, lineHeight = 18.sp)
    val title: TextStyle @Composable get() =
        TextStyle(color = Deck.colours.ink, fontSize = 30.sp, lineHeight = 36.sp, fontFamily = FontFamily.Serif)
    val heading: TextStyle @Composable get() =
        TextStyle(color = Deck.colours.ink, fontSize = 22.sp, lineHeight = 28.sp, fontFamily = FontFamily.Serif)
    val label: TextStyle @Composable get() = TextStyle(color = Deck.colours.ink, fontSize = 15.sp, fontWeight = FontWeight.Medium)
}

/** A report's inline text as styled text: bold, italic, code and links (which open in the browser). */
@Composable
fun spans(spans: List<Span>): AnnotatedString {
    val colours = Deck.colours
    return buildAnnotatedString {
        for (span in spans) {
            when (span) {
                is Span.Plain -> append(span.text)
                is Span.Bold -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(span.text) }
                is Span.Italic -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(span.text) }
                is Span.Code -> withStyle(SpanStyle(fontFamily = FontFamily.Monospace, background = colours.paper3, fontSize = 14.sp)) {
                    append(span.text)
                }
                is Span.Link -> withLink(
                    LinkAnnotation.Url(
                        span.url,
                        TextLinkStyles(SpanStyle(color = colours.accentText, textDecoration = TextDecoration.Underline)),
                    ),
                ) { append(span.text) }
            }
        }
    }
}
