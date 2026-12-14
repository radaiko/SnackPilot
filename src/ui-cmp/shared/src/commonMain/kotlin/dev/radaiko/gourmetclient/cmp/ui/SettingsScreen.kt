package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.radaiko.gourmetclient.cmp.model.SettingsView

/** Where an Einstellungen row pushes to (§3.4). */
enum class SettingsRoute(val title: String, val tag: String) {
    Kantine("Kantine-Zugangsdaten", "kantine"),
    Automaten("Automaten-Zugangsdaten", "automaten"),
    Appearance("Darstellung", "appearance"),
    Notifications("Benachrichtigungen", "notifications"),
}

/**
 * Einstellungen (`04-ui-ux.md` §3.4). The rows, their hints and their order are v1's; the hints
 * are built by the model. The Datenschutz link keeps v1's exact text.
 */
@Composable
fun SettingsScreen(
    view: SettingsView,
    onOpen: (SettingsRoute) -> Unit,
    modifier: Modifier = Modifier,
) {
    var privacyOpen by remember { mutableStateOf(false) }

    Surface(modifier = modifier.fillMaxSize().testTag("settings-screen")) {
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 20.dp),
        ) {
            SettingsRow(
                title = SettingsRoute.Kantine.title,
                hint = view.kantineHint,
                tag = "row-kantine",
            ) { onOpen(SettingsRoute.Kantine) }
            RowDivider()

            SettingsRow(
                title = SettingsRoute.Automaten.title,
                hint = view.automatenHint,
                tag = "row-automaten",
            ) { onOpen(SettingsRoute.Automaten) }
            RowDivider()

            SettingsRow(
                title = SettingsRoute.Appearance.title,
                hint = view.themeLabel,
                tag = "row-appearance",
            ) { onOpen(SettingsRoute.Appearance) }
            RowDivider()

            SettingsRow(
                title = SettingsRoute.Notifications.title,
                hint = "Erinnerungen und Standort-Benachrichtigungen",
                tag = "row-notifications",
            ) { onOpen(SettingsRoute.Notifications) }
            RowDivider()

            // Item 6: the Datenschutz link is centred text, not a row.
            Text(
                "Datenschutz",
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .clickable { privacyOpen = true }
                    .padding(vertical = 16.dp)
                    .testTag("privacy-link"),
            )
        }
    }

    if (privacyOpen) {
        // §4.1: title and message are v1's verbatim.
        AlertDialog(
            onDismissRequest = { privacyOpen = false },
            title = { Text("Datenschutz") },
            text = {
                Text(
                    "Diese App erfasst anonyme Nutzungsstatistiken zur Verbesserung der " +
                        "Benutzererfahrung. Die Analyse erfolgt über TelemetryDeck — einen " +
                        "datenschutzfreundlichen, cookielosen Dienst. Es werden keine " +
                        "persönlichen Daten, Passwörter, Menüauswahl oder Abrechnungsdaten " +
                        "erfasst.",
                    modifier = Modifier.testTag("privacy-message"),
                )
            },
            confirmButton = {
                TextButton(onClick = { privacyOpen = false }) { Text("OK") }
            },
        )
    }
}

@Composable
private fun RowDivider() {
    // §3.4: 1px divider with marginVertical 24 between mobile rows.
    HorizontalDivider(
        color = MaterialTheme.colorScheme.outlineVariant,
        modifier = Modifier.padding(vertical = 24.dp),
    )
}

@Composable
private fun SettingsRow(
    title: String,
    hint: String,
    tag: String,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onClick() }
            .padding(vertical = 8.dp)
            .testTag(tag),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
            Text(
                hint,
                fontSize = 13.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 2.dp).testTag("$tag-hint"),
            )
        }
        Icon(
            imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** Darstellung (§3.4 item 3, themes §1.2): System, Hell or Dunkel. */
@Composable
fun AppearanceScreen(
    theme: String,
    onSelect: (String) -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(modifier = modifier.fillMaxSize().testTag("appearance-screen")) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 12.dp),
        ) {
            TextButton(onClick = onBack, modifier = Modifier.testTag("appearance-back")) {
                Text("‹ Einstellungen", color = MaterialTheme.colorScheme.primary)
            }
            Text(
                "Darstellung",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.padding(top = 4.dp, bottom = 16.dp),
            )
            listOf("system" to "System", "light" to "Hell", "dark" to "Dunkel").forEach { (key, label) ->
                val active = theme == key
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onSelect(key) }
                        .padding(vertical = 14.dp)
                        .testTag("theme-$key"),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(label, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                    if (active) {
                        Text("✓", color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.Bold)
                    }
                }
            }
        }
    }
}
