package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.core.ReportText
import ai.quietdeck.mobile.core.Span
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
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
import ai.quietdeck.mobile.resources.Res
import ai.quietdeck.mobile.resources.geist
import ai.quietdeck.mobile.resources.geist_mono
import ai.quietdeck.mobile.resources.newsreader
import org.jetbrains.compose.resources.Font

/** The web app's fonts (app.css): Newsreader for headings, Geist for text, Geist Mono for times and IDs. */
object Fonts {
    // Loaded once, at the theme's root (DeckTheme), and read from there: each read used to look its fonts up again, a
    // few milliseconds a frame while anything that styles text animated (Instruments, 6 Dec 2026).
    val display: FontFamily @Composable get() = LocalFonts.current.display
    val sans: FontFamily @Composable get() = LocalFonts.current.sans
    val mono: FontFamily @Composable get() = LocalFonts.current.mono
}

/** The app's three font families, made once. */
class FontFamilies(val display: FontFamily, val sans: FontFamily, val mono: FontFamily)

val LocalFonts = staticCompositionLocalOf { FontFamilies(FontFamily.Serif, FontFamily.SansSerif, FontFamily.Monospace) }

/** The web app's fonts, loaded once for the whole app. */
@Composable
fun rememberFonts(): FontFamilies {
    val display = listOf(
        Font(Res.font.newsreader, FontWeight.Normal),
        Font(Res.font.newsreader, FontWeight.Medium),
        Font(Res.font.newsreader, FontWeight.SemiBold),
    )
    val sans = listOf(Font(Res.font.geist, FontWeight.Normal), Font(Res.font.geist, FontWeight.Medium), Font(Res.font.geist, FontWeight.SemiBold))
    val mono = listOf(Font(Res.font.geist_mono, FontWeight.Normal), Font(Res.font.geist_mono, FontWeight.SemiBold))
    return remember(display, sans, mono) { FontFamilies(FontFamily(display), FontFamily(sans), FontFamily(mono)) }
}

/** The deck's type, at phone sizes: the web app's text-base is 15px, its headings are Newsreader at 500. */
object Type {
    val body: TextStyle @Composable get() = TextStyle(color = Deck.colours.ink, fontSize = 16.sp, lineHeight = 24.sp, fontFamily = Fonts.sans)
    val small: TextStyle @Composable get() = TextStyle(color = Deck.colours.neutral, fontSize = 13.sp, lineHeight = 18.sp, fontFamily = Fonts.sans)
    val title: TextStyle @Composable get() = TextStyle(
        color = Deck.colours.ink, fontSize = 30.sp, lineHeight = 36.sp, fontFamily = Fonts.display, fontWeight = FontWeight.Medium, letterSpacing = (-0.3).sp,
    )
    val heading: TextStyle @Composable get() = TextStyle(
        color = Deck.colours.ink, fontSize = 22.sp, lineHeight = 27.sp, fontFamily = Fonts.display, fontWeight = FontWeight.Medium, letterSpacing = (-0.2).sp,
    )
    val label: TextStyle @Composable get() = TextStyle(color = Deck.colours.ink, fontSize = 15.sp, fontWeight = FontWeight.Medium, fontFamily = Fonts.sans)
}

/**
 * The tabs of the sessions the deck knows, so code that names one reads as a session, in the link colour (the web app's
 * session-ref). A State, read only by the text that shows code, so a session list update recomposes nothing else.
 */
val LocalSessionNames = staticCompositionLocalOf<State<Set<String>>> { mutableStateOf(emptySet()) }

/** An agent's own words outside a report (a reply, a question, a status, a summary) with their inline Markdown. */
@Composable
fun inline(text: String): AnnotatedString = spans(remember(text) { ReportText.inline(text) })

/**
 * A report's inline text as styled text: bold, italic, code and links (which open in the browser). Code gets a thin
 * space each side inside its shading, the padding the web app's code has.
 */
@Composable
fun spans(spans: List<Span>): AnnotatedString {
    val colours = Deck.colours
    val sessions = if (spans.any { it is Span.Code }) LocalSessionNames.current.value else emptySet()
    val mono = Fonts.mono
    // Built once per text, theme and session list: a row redrawn for something else reuses it.
    return remember(spans, colours, sessions, mono) { styled(spans, colours, sessions, mono) }
}

private fun styled(spans: List<Span>, colours: Palette, sessions: Set<String>, mono: FontFamily): AnnotatedString =
    buildAnnotatedString {
        for (span in spans) {
            when (span) {
                is Span.Plain -> append(span.text)
                is Span.Bold -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(span.text) }
                is Span.Italic -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(span.text) }
                is Span.Code -> {
                    val session = span.text in sessions
                    val look = SpanStyle(fontFamily = mono, background = colours.paper3, fontSize = 14.sp)
                    withStyle(if (session) look.copy(color = colours.accentText) else look) { append("\u2009${span.text}\u2009") }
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
