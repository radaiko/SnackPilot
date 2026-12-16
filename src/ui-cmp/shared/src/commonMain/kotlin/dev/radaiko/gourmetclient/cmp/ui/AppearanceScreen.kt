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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.radaiko.gourmetclient.cmp.model.AppearanceView
import dev.radaiko.gourmetclient.cmp.model.Palette

/** `#RRGGBB` from the model's tokens to a Compose colour. */
fun colorFromHex(hex: String): Color {
    val value = hex.removePrefix("#").toLongOrNull(16) ?: return Color.Unspecified
    return if (hex.removePrefix("#").length <= 6) Color(0xFF000000L or value) else Color(value)
}

/** The three appearance choices, in the persisted order (`01-screen-map.md` §7). */
val APPEARANCE_OPTIONS = listOf("system" to "System", "light" to "Hell", "dark" to "Dunkel")

/**
 * Darstellung (`src/ui/app/src/screens/appearance.rs`, `01-screen-map.md` §7): the note, the
 * three choices, then the preset lists for the active appearance first. Each preset row paints
 * itself in its own palette; the model supplies every colour and says which row is selected.
 */
@Composable
fun AppearanceScreen(
    view: AppearanceView,
    darkResolved: Boolean,
    onSelectTheme: (String) -> Unit,
    onSelectPreset: (dark: Boolean, id: String) -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        color = MaterialTheme.colorScheme.background,
        modifier = modifier.fillMaxSize().testTag("appearance-screen")) {
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            TextButton(onClick = onBack, modifier = Modifier.testTag("appearance-back")) {
                Text("‹ Einstellungen", color = MaterialTheme.colorScheme.primary)
            }
            Text(
                "Darstellung",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
            )
            Text(
                "Die App folgt dem System oder bleibt immer hell beziehungsweise dunkel. " +
                    "Jede Helligkeit hat ihr eigenes Farbschema.",
                fontSize = 13.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            // Choice rows: surface, hairline border, 12 radius, 16 padding, accent check.
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                APPEARANCE_OPTIONS.forEach { (value, label) ->
                    val selected = view.theme == value
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = 56.dp)
                            .background(
                                if (selected) MaterialTheme.colorScheme.primaryContainer
                                else MaterialTheme.colorScheme.surface,
                                RoundedCornerShape(12.dp),
                            )
                            .border(
                                1.dp,
                                MaterialTheme.colorScheme.outlineVariant,
                                RoundedCornerShape(12.dp),
                            )
                            .clickable { onSelectTheme(value) }
                            .padding(horizontal = 16.dp)
                            .testTag("theme-$value"),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(label, fontSize = 16.sp)
                        if (selected) {
                            Icon(
                                Icons.Filled.Check,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
            }

            // The active appearance's list comes first, so a light theme does not sit behind
            // seven dark rows.
            val order = if (darkResolved) listOf(true to "Dunkles Farbschema", false to "Helles Farbschema")
            else listOf(false to "Helles Farbschema", true to "Dunkles Farbschema")
            order.forEach { (dark, caption) ->
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        caption,
                        fontSize = 13.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    (if (dark) view.dark else view.light).forEach { preset ->
                        PresetRow(preset, dark) { onSelectPreset(dark, preset.id) }
                    }
                }
            }
        }
    }
}

@Composable
private fun PresetRow(preset: Palette, dark: Boolean, onClick: () -> Unit) {
    val accent = colorFromHex(preset.accent)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(
                colorFromHex(if (preset.selected) preset.accentSurface else preset.surface),
                RoundedCornerShape(12.dp),
            )
            .border(1.dp, colorFromHex(preset.border), RoundedCornerShape(12.dp))
            .clickable { onClick() }
            .padding(horizontal = 16.dp)
            .testTag("preset-${if (dark) "dark" else "light"}-${preset.id}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // 24 px swatch: the preset's own background, its strong border, a dot in its accent.
        Box(
            Modifier
                .size(24.dp)
                .background(colorFromHex(preset.background), RoundedCornerShape(6.dp))
                .border(1.dp, colorFromHex(preset.borderStrong), RoundedCornerShape(6.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Box(Modifier.size(10.dp).background(accent, CircleShape))
        }
        Text(
            preset.label,
            color = colorFromHex(preset.text),
            fontSize = 15.sp,
            modifier = Modifier.weight(1f),
        )
        if (preset.selected) {
            Icon(
                Icons.Filled.Check,
                contentDescription = null,
                tint = accent,
                modifier = Modifier.size(20.dp),
            )
        }
    }
}
