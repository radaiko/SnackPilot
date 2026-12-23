package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.unit.Dp

/**
 * How far the menus FAB clears the bottom edge (`04-ui-ux.md` §3.1 item 4).
 *
 * iOS 80: the floating pill tab bar sits there and the button must not land on it. Android 24:
 * the standard tab bar is out of the content area already.
 */
expect fun fabBottomInset(): Dp

/**
 * iOS floats a glass pill with icons only (`04-ui-ux.md` §2.1); Android shows the standard
 * Material bar with labels (§2.2).
 */
expect fun usesPillTabBar(): Boolean

/** iOS draws the tab bar natively with Liquid Glass; Compose does not paint its own bar. */
expect fun usesNativeTabBar(): Boolean

/** Whether the host is Android, where §3.8 adds the background-activity hint. */
expect fun isAndroidPlatform(): Boolean
