package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The desktop window is a development shell; it has no tab bar to clear. */
actual fun fabBottomInset(): Dp = 24.dp

/** See [usesPillTabBar]. */
actual fun usesPillTabBar(): Boolean = false

actual fun usesNativeTabBar(): Boolean = false

actual fun isAndroidPlatform(): Boolean = false
