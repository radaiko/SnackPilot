@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)
package dev.radaiko.gourmetclient.cmp

import androidx.compose.ui.window.ComposeUIViewController
import dev.radaiko.gourmetclient.cmp.core.createBridge
import dev.radaiko.gourmetclient.cmp.ui.App
import dev.radaiko.gourmetclient.cmp.ui.NativeTabHost
import platform.Foundation.NSDocumentDirectory
import platform.Foundation.NSSearchPathForDirectoriesInDomains
import platform.Foundation.NSUserDomainMask
import platform.UIKit.UIViewController

/**
 * The iOS entry point the Swift host mounts. Creates the bridge against the app's Documents
 * directory and hands it to the shared Compose app — the same app Android renders.
 *
 * Demo login is on because the login screen is not ported yet; it goes away with that port.
 */
fun MainViewController(syntheticReminderTest: Boolean): UIViewController {
    val documents = NSSearchPathForDirectoriesInDomains(
        NSDocumentDirectory,
        NSUserDomainMask,
        true,
    ).first() as String
    // Same directory the gpui app and v1 used (`Documents/snackpilot`), so an in-place update
    // keeps the session, settings and caches.
    val bridge = createBridge("$documents/snackpilot")
    return ComposeUIViewController {
        App(
            bridge = bridge,
            nativeTabHost = IosNativeTabBar.host,
            syntheticReminderTest = syntheticReminderTest,
        )
    }
}

/** Shared with the Swift host, which reads the selection and draws the native Liquid Glass bar. */
object IosNativeTabBar {
    val host = NativeTabHost()
}
