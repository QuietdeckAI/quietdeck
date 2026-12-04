package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.Product
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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

/** The app's frame: the current tab's screen above a tab bar, inside the phone's safe areas. */
@Composable
fun Shell(start: Tab = Tab.Inbox) {
    val colours = Deck.colours
    var tab by rememberSaveable { mutableStateOf(start) }
    Column(Modifier.fillMaxSize().background(colours.paper)) {
        Box(
            Modifier.weight(1f).fillMaxWidth()
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)),
        ) {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 16.dp)) {
                BasicText(tab.title, style = TextStyle(color = colours.ink, fontSize = 28.sp, fontWeight = FontWeight.SemiBold))
                Spacer(Modifier.height(8.dp))
                BasicText("${Product.NAME} for your phone: this screen comes in the next stage.", style = TextStyle(color = colours.neutral, fontSize = 15.sp))
            }
        }
        TabBar(tab) { tab = it }
    }
}

@Composable
private fun TabBar(current: Tab, pick: (Tab) -> Unit) {
    val colours = Deck.colours
    Row(
        Modifier.fillMaxWidth().background(colours.paper2)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
            .height(52.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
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
