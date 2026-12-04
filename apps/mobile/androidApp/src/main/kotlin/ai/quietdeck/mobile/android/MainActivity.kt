package ai.quietdeck.mobile.android

import ai.quietdeck.mobile.App
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity

/** A FragmentActivity, which BiometricPrompt will need for the lock (as in Fleetlayer's app). */
class MainActivity : FragmentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        // Launch arguments, from `adb shell am start -n ai.quietdeck.app/ai.quietdeck.mobile.android.MainActivity --es args "-demo"`.
        val arguments = intent.getStringExtra("args")?.split(' ')?.filter { it.isNotEmpty() }.orEmpty()
        setContent { App(arguments) }
    }
}
