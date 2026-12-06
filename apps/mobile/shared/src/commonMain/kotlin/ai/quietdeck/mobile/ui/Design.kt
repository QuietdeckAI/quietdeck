package ai.quietdeck.mobile.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

/**
 * The deck's colours (web/src/app.css: "still water at dusk"), dark by default and light, converted from its OKLCH
 * values to sRGB. The accent is the DocSpring logo's blue, the owner's colour; on light paper accent text takes a
 * deeper shade of it, as on the web.
 */
@Immutable
data class Palette(
    val paper: Color,
    val paper2: Color,
    val paper3: Color,
    val rule: Color,
    val neutral: Color,
    val muted: Color,
    val ink: Color,
    val accent: Color,
    val accentText: Color,
    val accentInk: Color,
    val danger: Color,
    val ok: Color,
    val busy: Color,
    val dark: Boolean,
)

val DarkPalette = Palette(
    paper = Color(0xFF090E12),
    paper2 = Color(0xFF10151B),
    paper3 = Color(0xFF171E24),
    rule = Color(0xFF282F36),
    neutral = Color(0xFF868D95),
    muted = Color(0xFFAFB5BC),
    ink = Color(0xFFE7ECF0),
    accent = Color(0xFF3B8EE0),
    accentText = Color(0xFF3B8EE0),
    accentInk = Color(0xFFFCFDFE),
    danger = Color(0xFFEB8376),
    ok = Color(0xFF62C37A),
    busy = Color(0xFFEEC651),
    dark = true,
)

val LightPalette = Palette(
    paper = Color(0xFFFBFCFD),
    paper2 = Color(0xFFF4F6F8),
    paper3 = Color(0xFFEAEDF1),
    rule = Color(0xFFDEE2E6),
    neutral = Color(0xFF666D74),
    muted = Color(0xFF454B52),
    ink = Color(0xFF181E23),
    accent = Color(0xFF3B8EE0),
    accentText = Color(0xFF1A76CB),
    accentInk = Color(0xFFFCFDFE),
    danger = Color(0xFFBA2C25),
    ok = Color(0xFF25984D),
    busy = Color(0xFFD59800),
    dark = false,
)

val LocalPalette = staticCompositionLocalOf { DarkPalette }

object Deck {
    val colours: Palette @Composable get() = LocalPalette.current
}

@Composable
fun DeckTheme(dark: Boolean, content: @Composable () -> Unit) {
    CompositionLocalProvider(
        LocalPalette provides if (dark) DarkPalette else LightPalette,
        LocalFonts provides rememberFonts(),
        content = content,
    )
}
