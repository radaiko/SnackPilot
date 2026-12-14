package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.unit.Dp

/**
 * How far the menus FAB clears the bottom edge (`04-ui-ux.md` §3.1 item 4).
 *
 * iOS 80: the floating pill tab bar sits there and the button must not land on it. Android 24:
 * the standard tab bar is out of the content area already.
 */
expect fun fabBottomInset(): Dp
