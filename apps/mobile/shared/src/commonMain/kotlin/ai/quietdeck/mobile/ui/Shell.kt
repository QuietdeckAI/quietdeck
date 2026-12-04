package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.AppModel
import ai.quietdeck.mobile.app.Screen
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The deck's tabs on a phone, as the web app's phone layout has them. */
enum class Tab(val title: String) {
    Inbox("Inbox"),
    Work("Work"),
    Status("Status"),
    Sessions("Sessions"),
}

/** The whole app's frame: signing in, or the deck's tabs. */
@Composable
fun Root(model: AppModel, start: Tab = Tab.Inbox) {
    val screen by model.screen.collectAsState()
    when (val s = screen) {
        is Screen.SignedOut -> SignInScreen(s, model::signIn, model::demo)
        is Screen.OnDeck -> Shell(model, s, start)
    }
}

/** The current tab's screen above a tab bar, inside the phone's safe areas. */
@Composable
fun Shell(model: AppModel, deck: Screen.OnDeck, start: Tab = Tab.Inbox) {
    val colours = Deck.colours
    var tab by rememberSaveable { mutableStateOf(start) }
    val inbox by model.inbox.collectAsState()
    val top = WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal).asPaddingValues()
    val direction = LocalLayoutDirection.current
    Column(Modifier.fillMaxSize().background(colours.paper)) {
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val padding = PaddingValues(
                start = top.calculateStartPadding(direction),
                end = top.calculateEndPadding(direction),
                top = top.calculateTopPadding() + 8.dp,
            )
            when (tab) {
                Tab.Inbox -> InboxScreen(inbox, model::refresh, padding)
                else -> Box(Modifier.fillMaxSize().padding(padding).padding(horizontal = 20.dp)) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        BasicText(tab.title, style = Type.title)
                        BasicText("This screen comes in the next stage of the phone app.", style = Type.body.copy(color = colours.neutral))
                    }
                }
            }
            DeckMenu(deck, model::signOut, Modifier.align(Alignment.TopEnd).padding(top).padding(end = 12.dp, top = 6.dp))
        }
        TabBar(tab) { tab = it }
    }
}

/** The deck's address and Sign out, behind a button in the corner (the web app's header menu). */
@Composable
private fun DeckMenu(deck: Screen.OnDeck, signOut: () -> Unit, modifier: Modifier) {
    val colours = Deck.colours
    var open by rememberSaveable { mutableStateOf(false) }
    Box(modifier) {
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
                DropdownMenuItem(text = { Text(if (deck.demo) "Leave the demo" else "Sign out") }, onClick = {
                    open = false
                    signOut()
                })
            }
        }
    }
}

@Composable
private fun TabBar(current: Tab, pick: (Tab) -> Unit) {
    val colours = Deck.colours
    Column(Modifier.fillMaxWidth().background(colours.paper2)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(colours.rule))
        Row(
            Modifier.fillMaxWidth()
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                .height(52.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Tab.entries.forEach { tab ->
                val on = tab == current
                Box(
                    Modifier.weight(1f).fillMaxSize()
                        .clickable(interactionSource = MutableInteractionSource(), indication = null) { pick(tab) },
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        tab.title,
                        style = TextStyle(
                            color = if (on) colours.accentText else colours.neutral,
                            fontSize = 13.sp,
                            fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium,
                        ),
                    )
                }
            }
        }
    }
}
