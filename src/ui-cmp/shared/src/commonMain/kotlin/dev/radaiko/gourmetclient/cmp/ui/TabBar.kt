package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Receipt
import androidx.compose.material.icons.filled.Restaurant
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Wallet
import androidx.compose.material.icons.outlined.Receipt
import androidx.compose.material.icons.outlined.Restaurant
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Wallet
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The four tab screens, in v1's order (`04-ui-ux.md` §2). */
enum class Tab(val title: String) {
    Menus("Menüs"),
    Orders("Bestellungen"),
    Billing("Abrechnung"),
    Settings("Einstellungen"),
    ;

    val tag: String get() = name.lowercase()

    /** §2's icon table: outline when inactive, filled when active. */
    @Composable
    fun icon(active: Boolean): ImageVector = when (this) {
        Menus -> if (active) Icons.Filled.Restaurant else Icons.Outlined.Restaurant
        Orders -> if (active) Icons.Filled.Receipt else Icons.Outlined.Receipt
        Billing -> if (active) Icons.Filled.Wallet else Icons.Outlined.Wallet
        Settings -> if (active) Icons.Filled.Settings else Icons.Outlined.Settings
    }
}

/**
 * The tab bar. iOS floats a glass pill with icons only (§2.1); Android shows the standard bar
 * with labels (§2.2). The pill is what the FAB has to clear, hence `fabBottomInset()`.
 */
@Composable
fun TabBar(selected: Tab, onSelect: (Tab) -> Unit, modifier: Modifier = Modifier) {
    if (usesPillTabBar()) {
        PillTabBar(selected = selected, onSelect = onSelect, modifier = modifier)
    } else {
        MaterialTabBar(selected = selected, onSelect = onSelect, modifier = modifier)
    }
}

@Composable
private fun PillTabBar(selected: Tab, onSelect: (Tab) -> Unit, modifier: Modifier = Modifier) {
    val dark = MaterialTheme.colorScheme.background.luminance() < 0.5f
    val shape = RoundedCornerShape(28.dp)
    val highlight = Color.White.copy(alpha = if (dark) 0.12f else 0.85f)
    val sheen = Color.White.copy(alpha = if (dark) 0.06f else 0.30f)
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.Center,
    ) {
        Surface(
            shape = shape,
            color = Color.Transparent,
            shadowElevation = 12.dp,
            modifier = Modifier
                .width(248.dp)
                .padding(bottom = 8.dp)
                .testTag("tab-bar"),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(56.dp)
                    .background(
                        Brush.verticalGradient(listOf(sheen, Color.Transparent), 0f, 1f),
                        shape,
                    )
                    .background(
                        MaterialTheme.colorScheme.surface.copy(alpha = if (dark) 0.72f else 0.70f),
                        shape,
                    )
                    .border(0.5.dp, highlight, shape),
            ) {
                Row(
                    modifier = Modifier.fillMaxSize(),
                    horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Tab.entries.forEach { tab ->
                        val active = tab == selected
                        Box(
                            modifier = Modifier
                                .size(44.dp)
                                .clip(CircleShape)
                                .clickable { onSelect(tab) }
                                .testTag("tab-${tab.tag}"),
                            contentAlignment = Alignment.Center,
                        ) {
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                Icon(
                                    imageVector = tab.icon(active),
                                    contentDescription = tab.title,
                                    tint = if (active) {
                                        MaterialTheme.colorScheme.primary
                                    } else {
                                        MaterialTheme.colorScheme.onSurfaceVariant
                                    },
                                    modifier = Modifier.size(26.dp),
                                )
                                // The active dot (§2.1) sits under the glyph.
                                Box(
                                    Modifier
                                        .padding(top = 2.dp)
                                        .size(5.dp)
                                        .clip(CircleShape)
                                        .background(
                                            if (active) {
                                                MaterialTheme.colorScheme.primary
                                            } else {
                                                Color.Transparent
                                            },
                                        ),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MaterialTabBar(selected: Tab, onSelect: (Tab) -> Unit, modifier: Modifier = Modifier) {
    Surface(
        color = MaterialTheme.colorScheme.surface,
        tonalElevation = 8.dp,
        modifier = modifier.fillMaxWidth().testTag("tab-bar"),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) {
            Tab.entries.forEach { tab ->
                val active = tab == selected
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier
                        .clip(RoundedCornerShape(12.dp))
                        .clickable { onSelect(tab) }
                        .padding(horizontal = 12.dp, vertical = 4.dp)
                        .testTag("tab-${tab.tag}"),
                ) {
                    Icon(
                        imageVector = tab.icon(active),
                        contentDescription = tab.title,
                        tint = if (active) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                        modifier = Modifier.size(24.dp),
                    )
                    Text(
                        text = tab.title,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (active) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                    )
                }
            }
        }
    }
}
