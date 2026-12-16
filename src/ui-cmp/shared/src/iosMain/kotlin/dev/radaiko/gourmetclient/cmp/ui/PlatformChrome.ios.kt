package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** iOS: the pill tab bar floats in this band (`04-ui-ux.md` §3.1). */
actual fun fabBottomInset(): Dp = 80.dp

/** Kept for the iOS glass dialect on content controls; the tab bar itself is native. */
actual fun usesPillTabBar(): Boolean = true

actual fun usesNativeTabBar(): Boolean = true

actual fun isAndroidPlatform(): Boolean = false
