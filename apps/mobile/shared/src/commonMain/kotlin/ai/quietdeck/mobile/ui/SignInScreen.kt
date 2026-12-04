package ai.quietdeck.mobile.ui

import ai.quietdeck.mobile.app.Screen
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/**
 * Signing in: the deck's address, then the deck's own sign-in page in the sign-in sheet (a passkey, or Fleetlayer's
 * sign-in), where one tap lets this phone in. Or a look around a made-up deck.
 */
@Composable
fun SignInScreen(state: Screen.SignedOut, signIn: (String) -> Unit, demo: () -> Unit) {
    val colours = Deck.colours
    var address by remember(state.address) { mutableStateOf(state.address) }
    Box(
        Modifier.fillMaxSize().background(colours.paper).windowInsetsPadding(WindowInsets.safeDrawing).imePadding(),
        contentAlignment = Alignment.Center,
    ) {
        Column(Modifier.widthIn(max = 420.dp).fillMaxWidth().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            BasicText("Quietdeck", style = Type.title)
            BasicText("Sign in to your deck. Your passkey, or Fleetlayer's sign-in, lets this phone in.", style = Type.body.copy(color = colours.muted))
            Spacer(Modifier.height(12.dp))
            BasicText("Your deck's address", style = Type.small)
            BasicTextField(
                value = address,
                onValueChange = { address = it },
                singleLine = true,
                textStyle = Type.body,
                cursorBrush = SolidColor(colours.accent),
                keyboardOptions = KeyboardOptions(
                    capitalization = KeyboardCapitalization.None,
                    autoCorrectEnabled = false,
                    keyboardType = KeyboardType.Uri,
                    imeAction = ImeAction.Go,
                ),
                keyboardActions = KeyboardActions(onGo = { signIn(address) }),
                decorationBox = { field ->
                    Box(
                        Modifier.fillMaxWidth().background(colours.paper2, RoundedCornerShape(10.dp))
                            .border(1.dp, colours.rule, RoundedCornerShape(10.dp)).padding(horizontal = 14.dp, vertical = 13.dp),
                    ) {
                        if (address.isEmpty()) BasicText("deck.example.com", style = Type.body.copy(color = colours.neutral))
                        field()
                    }
                },
            )
            state.problem?.let { BasicText(it, style = Type.small.copy(color = colours.danger)) }
            PrimaryButton(if (state.busy) "Signing in…" else "Sign in", enabled = !state.busy) { signIn(address) }
            Spacer(Modifier.height(8.dp))
            BasicText(
                "Look around a demo deck",
                style = Type.label.copy(color = colours.accentText, textAlign = TextAlign.Center),
                modifier = Modifier.fillMaxWidth().clickable(onClick = demo).padding(12.dp),
            )
        }
    }
}

@Composable
fun PrimaryButton(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    val colours = Deck.colours
    Box(
        Modifier.fillMaxWidth().height(48.dp)
            .background(if (enabled) colours.accent else colours.paper3, RoundedCornerShape(10.dp))
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(text, style = Type.label.copy(color = if (enabled) colours.accentInk else colours.neutral))
    }
}
