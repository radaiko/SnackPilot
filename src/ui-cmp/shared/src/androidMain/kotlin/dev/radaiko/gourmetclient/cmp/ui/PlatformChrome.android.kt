package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Android: the tab bar owns its own band, so the FAB only needs the usual margin. */
actual fun fabBottomInset(): Dp = 24.dp

/** See [usesPillTabBar]. */
actual fun usesPillTabBar(): Boolean = false

actual fun usesNativeTabBar(): Boolean = false

actual fun isAndroidPlatform(): Boolean = true
