package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.Outgoing
import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.app.Screen
import ai.quietdeck.mobile.core.Document
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlin.time.Clock
import kotlin.time.ExperimentalTime
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/** A tab at the bottom: one of the deck's documents (the Inbox, Work…), or Status, Focus or Sessions. */
sealed interface Tab {
    val title: String
    val symbol: ImageVector

    data class Doc(override val title: String, val slug: String) : Tab {
        override val symbol: ImageVector
            get() = when (slug) {
                AppModel.INBOX -> Symbols.inbox
                "work" -> Symbols.work
                else -> Symbols.document
            }
    }

    data object Status : Tab {
        override val title = "Status"
        override val symbol get() = Symbols.status
    }

    data object Focus : Tab {
        override val title = "Focus"
        override val symbol get() = Symbols.focus
    }

    data object Sessions : Tab {
        override val title = "Sessions"
        override val symbol get() = Symbols.sessions
    }

    companion object {
        /** Before the deck has said which documents it has: the two every deck starts with. */
        val DEFAULT_DOCS = listOf(Doc("Inbox", AppModel.INBOX), Doc("Work", "work"))

        /** The deck's documents' top-level tabs, each showing its first document, then Status, Focus and Sessions. */
        fun of(documents: List<Document>?): List<Tab> {
            val docs = documents?.sortedBy { it.position }?.groupBy { it.tab }?.map { (name, docs) -> Doc(name, docs.first().slug) }
            return docs.orEmpty().ifEmpty { DEFAULT_DOCS } + listOf(Status, Focus, Sessions)
        }
    }
}

/**
 * Taps on the top of the screen (where iOS scrolls a list to its top from the status bar, which Compose doesn't get),
 * or on the tab already chosen: each screen scrolls its list to the top when this counts up.
 */
val LocalScrollToTop = compositionLocalOf { 0 }

/**
 * The whole app's frame: signing in, or the deck's tabs, with Settings pushed over them from the menu. `open =
 * "settings"` opens on Settings (the screenshots).
 */
@Composable
fun Root(model: AppModel, start: String = "Inbox", open: String? = null) {
    val screen by model.screen.collectAsState()
    when (val s = screen) {
        is Screen.SignedOut -> SignInScreen(s, model::signIn, model::demo)
        is Screen.OnDeck -> {
            val navigator = rememberNavigator<Page>()
            LaunchedEffect(Unit) { if (open == "settings") navigator.push(Page.Settings) }
            NavigationStack(navigator, root = { Shell(model, s, start, openSettings = { navigator.push(Page.Settings) }) }) { page ->
                when (page) {
                    Page.Settings -> SettingsScreen(model, s, back = navigator::pop)
                }
            }
        }
    }
}

private val BAR_HEIGHT = 62.dp

/**
 * The current tab's screen under a floating tab bar (adapted from Fleetlayer's app: a capsule of glass that blurs what
 * scrolls under it, an icon over each label, the chosen tab on a pill of its own). The screens scroll under it; their
 * content is padded clear of it.
 */
@Composable
fun Shell(model: AppModel, deck: Screen.OnDeck, start: String = "Inbox", openSettings: () -> Unit = {}) {
    val colours = Deck.colours
    val haptics = LocalHapticFeedback.current
    var picked by rememberSaveable { mutableStateOf(start) }
    val documents by model.documents.collectAsState()
    // The toasts, the outbox and the loading spinner are read where they're shown, not here: each change of them
    // (the spinner turns on and off with every background refresh) would otherwise recompose the whole shell.
    val tabs = remember(documents.value) { Tab.of(documents.value) }
    // Read only by text that shows code (LocalSessionNames), never here, so a session list update leaves the shell be.
    val sessionNames = remember(model) {
        model.sessions.map { s -> s.value.orEmpty().mapNotNull { it.tab }.toSet() }.distinctUntilChanged()
    }.collectAsState(emptySet())
    val tab = tabs.firstOrNull { it.title == picked } ?: tabs.first()
    // Scroll-to-top taps, counted for each tab, so a tap reaches only the tab on screen.
    var toTop by remember { mutableStateOf(mapOf<String, Int>()) }
    val tapTop = { toTop = toTop + (tab.title to (toTop[tab.title] ?: 0) + 1) }
    val top = WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal).asPaddingValues()
    val bottomInset = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom).asPaddingValues().calculateBottomPadding()
    // The bar floats a little above the home indicator, as the system's does.
    val barBottom = maxOf(bottomInset - 13.dp, 12.dp)
    val direction = LocalLayoutDirection.current
    val backdrop = rememberGraphicsLayer()
    Box(Modifier.fillMaxSize().background(colours.paper)) {
        Box(
            Modifier.fillMaxSize().drawWithContent {
                backdrop.record { this@drawWithContent.drawContent() }
                drawLayer(backdrop)
            },
        ) {
            val padding = PaddingValues(
                start = top.calculateStartPadding(direction),
                end = top.calculateEndPadding(direction),
                top = top.calculateTopPadding() + 8.dp,
                bottom = BAR_HEIGHT + barBottom + 16.dp,
            )
            KeptTabs(tabs, tab) { each ->
                CompositionLocalProvider(LocalScrollToTop provides (toTop[each.title] ?: 0), LocalSessionNames provides sessionNames) {
                    when (each) {
                        is Tab.Doc -> ReportScreen(model, each.slug, padding)
                        Tab.Status -> StatusScreen(model, padding)
                        Tab.Focus -> FocusScreen(model, padding)
                        Tab.Sessions -> SessionsScreen(model, padding)
                    }
                }
            }
        }
        // The status bar's strip: a tap there scrolls the screen to its top.
        Box(
            Modifier.align(Alignment.TopStart).fillMaxWidth().height(top.calculateTopPadding() + 6.dp)
                .clickable(remember { MutableInteractionSource() }, indication = null) { tapTop() },
        )
        Row(
            Modifier.align(Alignment.TopEnd).padding(top).padding(end = 12.dp, top = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Waiting(model.outbox)
            Activity(model.busy)
            DeckMenu(deck, openSettings, model::signOut)
        }
        // What scrolls under the bar fades into the background around it, so the bar stands clear of it.
        Box(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(BAR_HEIGHT + barBottom + 24.dp)
                .background(Brush.verticalGradient(0f to colours.paper.copy(alpha = 0f), 0.45f to colours.paper.copy(alpha = 0.85f), 1f to colours.paper.copy(alpha = 0.95f))),
        )
        Column(Modifier.align(Alignment.BottomCenter).padding(bottom = BAR_HEIGHT + barBottom + 64.dp)) {
            Toasts(model)
        }
        TabBar(
            tabs = tabs,
            chosen = tab,
            choose = {
                haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                if (it == tab) tapTop() else picked = it.title
            },
            backdrop = backdrop,
            modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = barBottom),
        )
    }
}

/**
 * Every tab's screen, kept composed and laid out (its list, its scroll position, its parsed report), with only the
 * chosen one placed, so it's the only one drawn. Switching tabs then only places another screen that's ready: nothing
 * is built, fetched or parsed on the tap. Each screen keeps itself current from the model in the background.
 */
@Composable
private fun KeptTabs(tabs: List<Tab>, chosen: Tab, screen: @Composable (Tab) -> Unit) {
    Layout(content = { tabs.forEach { t -> key(t.title) { Box { screen(t) } } } }) { measurables, constraints ->
        val placeables = measurables.map { it.measure(constraints) }
        val shown = tabs.indexOf(chosen).coerceAtLeast(0)
        layout(constraints.maxWidth, constraints.maxHeight) { placeables.getOrNull(shown)?.place(0, 0) }
    }
}

private val spinning = MutableStateFlow(false)

/**
 * Whether the activity spinner is on screen, fading in or out included: the screenshots wait until it's gone (App.kt's
 * `drawn`). The model being quiet wasn't enough: on a slow runner the spinner was still fading out when the picture was
 * taken (sc-10691, ios/sessions on 8 Dec 2026).
 */
val activitySpinning: StateFlow<Boolean> = spinning.asStateFlow()

/**
 * The deck being asked something in the background: a small spinner beside the menu, shown for at least half a second
 * and faded out, so it never flickers.
 */
@OptIn(ExperimentalTime::class)
@Composable
private fun Activity(loading: StateFlow<Boolean>) {
    val busy by loading.collectAsState()
    // Its target is whether it's shown; it's on screen until its fade-out ends.
    val visible = remember { MutableTransitionState(false) }
    var since by remember { mutableLongStateOf(0L) }
    LaunchedEffect(busy) {
        if (busy) {
            // A quick answer shows nothing at all.
            delay(250)
            since = Clock.System.now().toEpochMilliseconds()
            visible.targetState = true
        } else if (visible.targetState) {
            delay((500 - (Clock.System.now().toEpochMilliseconds() - since)).coerceAtLeast(0))
            visible.targetState = false
        }
    }
    LaunchedEffect(visible) { snapshotFlow { visible.targetState || visible.currentState || !visible.isIdle }.collect { spinning.value = it } }
    // Gone from the screen mid-fade (another tab, signed out): not spinning, or every later screenshot waits its 20 s.
    DisposableEffect(Unit) { onDispose { spinning.value = false } }
    AnimatedVisibility(visible, enter = fadeIn(tween(200)), exit = fadeOut(tween(400))) {
        Spinner(size = 18.dp)
    }
}

/** What's in the outbox, waiting for the deck to answer: a quiet note beside the menu, gone once it's all sent. */
@Composable
private fun Waiting(outbox: StateFlow<List<Outgoing>>) {
    val count = outbox.collectAsState().value.size
    val colours = Deck.colours
    // The last count stays while it fades out.
    var shown by remember { mutableIntStateOf(count) }
    if (count > 0) shown = count
    AnimatedVisibility(count > 0, enter = fadeIn(tween(200)), exit = fadeOut(tween(400))) {
        BasicText(
            if (shown == 1) "1 to send" else "$shown to send",
            style = TextStyle(color = colours.muted, fontSize = 12.sp, fontFamily = Fonts.sans),
            modifier = Modifier.background(colours.paper2, RoundedCornerShape(50)).padding(horizontal = 10.dp, vertical = 5.dp),
        )
    }
}

/** The deck's address, Settings and Sign out, behind a button in the corner (the web app's header menu). */
@Composable
private fun DeckMenu(deck: Screen.OnDeck, settings: () -> Unit, signOut: () -> Unit) {
    val colours = Deck.colours
    var open by rememberSaveable { mutableStateOf(false) }
    Box {
        Box(
            Modifier.size(36.dp).background(colours.paper2, CircleShape).clickable { open = true },
            contentAlignment = Alignment.Center,
        ) {
            BasicText("•••", style = TextStyle(color = colours.muted, fontSize = 12.sp))
        }
        MaterialTheme(colorScheme = if (colours.dark) darkColorScheme(surface = colours.paper2, onSurface = colours.ink) else lightColorScheme(surface = colours.paper2, onSurface = colours.ink)) {
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                DropdownMenuItem(
                    text = { Text(if (deck.demo) "A demo deck" else deck.address.substringAfter("://"), color = colours.neutral) },
                    onClick = {},
                    enabled = false,
                )
                DropdownMenuItem(text = { Text("Settings") }, onClick = {
                    open = false
                    settings()
                })
                DropdownMenuItem(text = { Text(if (deck.demo) "Leave the demo" else "Sign out") }, onClick = {
                    open = false
                    signOut()
                })
            }
        }
    }
}

@Composable
private fun TabBar(tabs: List<Tab>, chosen: Tab, choose: (Tab) -> Unit, backdrop: GraphicsLayer, modifier: Modifier = Modifier) {
    val colours = Deck.colours
    val shape = RoundedCornerShape(50)
    var at by remember { mutableStateOf(Offset.Zero) }
    val blurred = rememberGraphicsLayer()
    val tint = colours.paper2.copy(alpha = if (colours.dark) 0.62f else 0.72f)
    val shadow = Color.Black.copy(alpha = if (colours.dark) 0.5f else 0.14f)
    Box(
        modifier
            .padding(horizontal = 16.dp)
            .fillMaxWidth()
            .height(BAR_HEIGHT)
            .onGloballyPositioned { at = it.positionInRoot() }
            .shadow(24.dp, shape, ambientColor = shadow, spotColor = shadow)
            .clip(shape)
            .drawBehind {
                // What's behind the bar, blurred: only the bar's own stretch of the screen is recorded, its edges
                // clamped, and the layer clips itself to the capsule (a parent's clip doesn't reach a layer's blur).
                val radius = 16.dp.toPx()
                blurred.renderEffect = BlurEffect(radius, radius, TileMode.Clamp)
                blurred.clip = true
                blurred.setRoundRectOutline(Offset.Zero, size, size.height / 2)
                blurred.record(IntSize(size.width.roundToInt(), size.height.roundToInt())) {
                    translate(-at.x, -at.y) { drawLayer(backdrop) }
                }
                drawLayer(blurred)
                drawRect(tint)
            }
            .border(1.dp / LocalDensity.current.density, colours.rule, shape)
            .padding(4.dp),
    ) {
        Layout(
            content = { tabs.forEach { tab -> TabButton(tab, tab == chosen) { choose(tab) } } },
        ) { measurables, constraints ->
            val n = measurables.size
            val inner = constraints.maxWidth
            // A little wider than an even share, so neighbouring pills overlap as the system's do.
            val pill = minOf(inner / n + 6.dp.roundToPx(), inner)
            val step = if (n > 1) (inner - pill) / (n - 1) else 0
            val placeables = measurables.map { it.measure(constraints.copy(minWidth = pill, maxWidth = pill)) }
            layout(inner, constraints.maxHeight) {
                placeables.forEachIndexed { i, p -> p.place(i * step, 0) }
            }
        }
    }
}

@Composable
private fun TabButton(tab: Tab, chosen: Boolean, choose: () -> Unit) {
    val colours = Deck.colours
    val ink = if (chosen) colours.accentText else colours.muted
    Box(
        Modifier
            .fillMaxSize()
            .background(if (chosen) colours.ink.copy(alpha = if (colours.dark) 0.1f else 0.07f) else Color.Transparent, RoundedCornerShape(50))
            .clickable(remember { MutableInteractionSource() }, indication = null, onClick = choose),
    ) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.padding(top = 6.dp).height(27.dp), contentAlignment = Alignment.Center) {
                Symbol(tab.symbol, ink, if (tab == Tab.Sessions) 23.dp else 22.dp)
            }
            BasicText(
                tab.title,
                style = TextStyle(color = ink, fontSize = 10.sp, lineHeight = 12.sp, fontFamily = Fonts.sans, fontWeight = FontWeight.Medium),
                modifier = Modifier.padding(top = 1.dp),
                maxLines = 1,
            )
        }
    }
}

/** What the outbox couldn't send, above the ordinary toast. */
@Composable
private fun Toasts(model: AppModel) {
    val notSent by model.notSent.collectAsState()
    val toast by model.toast.collectAsState()
    ToastView(notSent, model::dismiss)
    ToastView(toast, model::dismiss)
}
