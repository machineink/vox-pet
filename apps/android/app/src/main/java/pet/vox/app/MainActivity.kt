package pet.vox.app

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.browser.customtabs.CustomTabsIntent

class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) callback(intent)
        setContent {
            VoxPetTheme {
                App(model, signIn = { CustomTabsIntent.Builder().build().launchUrl(this, Uri.parse(model.beginSignIn())) })
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        callback(intent)
    }

    /** The browser's redirect back: `pet.vox:/oauth/callback?code=…&state=…`. */
    private fun callback(intent: Intent?) {
        val uri = intent?.data ?: return
        if (uri.scheme != "pet.vox" || uri.path != "/oauth/callback") return
        model.finishSignIn(uri.queryParameterNames.associateWith { uri.getQueryParameter(it) })
    }
}
