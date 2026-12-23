package dev.radaiko.gourmetclient.cmp.app

import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import dev.radaiko.gourmetclient.cmp.app.BuildConfig
import dev.radaiko.gourmetclient.cmp.core.AndroidHostPlatform
import dev.radaiko.gourmetclient.cmp.core.createAndroidBridge
import dev.radaiko.gourmetclient.cmp.ui.App
import uniffi.snackpilot_cmp_bridge.bridgeSetPendingScreen
import java.io.File

/**
 * The port's Android host. Thin on purpose: it creates the bridge against app-private storage
 * and hands it to the shared Compose app. Everything that decides what is shown lives in Rust.
 *
 * `testTagsAsResourceId` exposes Compose test tags as resource ids so Maestro's `id:` selectors
 * resolve; without it the flows can only match on text.
 *
 * Edge-to-edge plus `LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS` are what make the punch hole real to
 * Compose: without the cutout mode the system letterboxes the window below the hole and reports
 * no cutout at all (the shipping app hit exactly this — `5317ec0`). The content insets are then
 * applied once by `App`, from `WindowInsets.safeDrawing`, which unions the status bar, the
 * navigation bar and the cutout.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            }
        }

        forwardNotificationScreen(intent)

        val storage = File(filesDir, "snackpilot").apply { mkdirs() }.absolutePath
        val bridge = createAndroidBridge(storage, this)

        setContent {
            App(
                bridge = bridge,
                modifier = Modifier
                    .fillMaxSize()
                    .testTag("app-root")
                    .semantics { testTagsAsResourceId = true },
                syntheticReminderTest = BuildConfig.DEBUG && BuildConfig.SYNTHETIC_REMINDER_TEST,
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        forwardNotificationScreen(intent)
    }

    /** A tapped notification carries `snackpilot.screen`; the Compose loop drains it. */
    private fun forwardNotificationScreen(intent: Intent?) {
        val screen = intent?.getStringExtra("snackpilot.screen")
        if (!screen.isNullOrEmpty()) {
            bridgeSetPendingScreen(screen)
            intent?.removeExtra("snackpilot.screen")
        }
    }

    // API < 34 delivers the result through the three-argument method.
    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        AndroidHostPlatform.PermissionRequest.resolve(requestCode, grantResults)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
        deviceId: Int,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults, deviceId)
        AndroidHostPlatform.PermissionRequest.resolve(requestCode, grantResults)
    }

    override fun onDestroy() {
        super.onDestroy()
    }
}
