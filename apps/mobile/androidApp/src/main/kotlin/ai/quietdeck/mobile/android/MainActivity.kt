package ai.quietdeck.mobile.android

import ai.quietdeck.mobile.App
import ai.quietdeck.mobile.app.AndroidPhone
import ai.quietdeck.mobile.app.Foreground
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity

/** A FragmentActivity: the sign-in sheet's address comes back to it ([Foreground]), and BiometricPrompt will need it. */
class MainActivity : FragmentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        // Launch arguments, from `adb shell am start -n ai.quietdeck.app/ai.quietdeck.mobile.android.MainActivity --es args "-demo"`.
        val arguments = intent.getStringExtra("args")?.split(' ')?.filter { it.isNotEmpty() }.orEmpty()
        Foreground.attach(this)
        val phone = AndroidPhone(applicationContext)
        setContent { App(arguments, phone) }
    }
}
