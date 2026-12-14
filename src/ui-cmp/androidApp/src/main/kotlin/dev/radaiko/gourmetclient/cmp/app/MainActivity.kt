package dev.radaiko.gourmetclient.cmp.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import dev.radaiko.gourmetclient.cmp.core.createBridge
import dev.radaiko.gourmetclient.cmp.ui.App
import java.io.File

/**
 * The port's Android host. Thin on purpose: it creates the bridge against app-private storage
 * and hands it to the shared Compose app. Everything that decides what is shown lives in Rust.
 *
 * `testTagsAsResourceId` exposes Compose test tags as resource ids so Maestro's `id:` selectors
 * resolve; without it the flows can only match on text.
 *
 * Demo login is on because the login screen is not ported yet — it goes away with that port.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val storage = File(filesDir, "cmp").apply { mkdirs() }.absolutePath
        val bridge = createBridge(storage)

        setContent {
            App(
                bridge = bridge,
                demoLogin = true,
                modifier = Modifier
                    .fillMaxSize()
                    .testTag("app-root")
                    .semantics { testTagsAsResourceId = true },
            )
        }
    }

    override fun onDestroy() {
        super.onDestroy()
    }
}
