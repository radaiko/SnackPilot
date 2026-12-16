package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.radaiko.gourmetclient.cmp.model.NotificationsView

/**
 * Benachrichtigungen (`04-ui-ux.md` §3.8, `01-screen-map.md` §8). Three sections: the daily
 * reminder, the location reminder and the diagnostic log. All state and the log's status text
 * are the model's; this screen only presents them and hands every tap to the bridge.
 *
 * The Android-only background-activity banner is `showBackgroundHint`, which the host sets from
 * its platform (the port's desktop window is not Android).
 */
@Composable
fun NotificationsScreen(
    view: NotificationsView,
    isAndroid: Boolean,
    onToggleReminder: (Boolean) -> Unit,
    onSelectTime: (hour: Int, minute: Int) -> Unit,
    onSetLocation: () -> Unit,
    onClearLocation: () -> Unit,
    onActivateLog: (hours: Int) -> Unit,
    onSendLog: () -> Unit,
    onDiscardLog: () -> Unit,
    onOpenAppSettings: () -> Unit,
    onAcknowledgeAlert: () -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    syntheticReminderTest: Boolean = false,
    syntheticResult: String? = null,
    onSyntheticReminder: (hour: Int, minute: Int, inside: Boolean, hasLocation: Boolean) -> Unit = { _, _, _, _ -> },
) {
    Surface(
        color = MaterialTheme.colorScheme.background,
        modifier = modifier.fillMaxSize().testTag("notifications-screen")) {
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 12.dp),
        ) {
            TextButton(onClick = onBack, modifier = Modifier.testTag("notifications-back")) {
                Text("‹ Einstellungen", color = MaterialTheme.colorScheme.primary)
            }
            Text(
                "Benachrichtigungen",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.padding(top = 4.dp, bottom = 16.dp),
            )

            // Section 1 — Bestell-Erinnerung.
            SectionTitle("Bestell-Erinnerung")
            SectionHint("Tägliche Erinnerung an deine Bestellung")
            Row(
                Modifier.fillMaxWidth().padding(top = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Aktiviert", fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
                Switch(
                    checked = view.reminderEnabled,
                    onCheckedChange = onToggleReminder,
                    modifier = Modifier.testTag("reminder-toggle"),
                )
            }
            if (view.reminderEnabled) {
                Text(
                    "Uhrzeit",
                    fontSize = 13.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 12.dp, bottom = 8.dp),
                )
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    view.times.forEach { chip ->
                        val selected = chip.selected
                        Box(
                            Modifier
                                .background(
                                    if (selected) MaterialTheme.colorScheme.primaryContainer
                                    else MaterialTheme.colorScheme.surfaceVariant,
                                    RoundedCornerShape(10.dp),
                                )
                                .border(
                                    1.dp,
                                    if (selected) MaterialTheme.colorScheme.primary
                                    else MaterialTheme.colorScheme.outlineVariant,
                                    RoundedCornerShape(10.dp),
                                )
                                .clickable { onSelectTime(chip.hour, chip.minute) }
                                .padding(horizontal = 14.dp, vertical = 10.dp)
                                .testTag("time-${chip.label}"),
                        ) {
                            Text(
                                chip.label,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = if (selected) MaterialTheme.colorScheme.primary
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                if (isAndroid) {
                    // §3.8: Android only — the OS needs background activity for reliable reminders.
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(top = 12.dp)
                            .background(
                                MaterialTheme.colorScheme.surfaceVariant,
                                RoundedCornerShape(10.dp),
                            )
                            .clickable { onOpenAppSettings() }
                            .padding(12.dp)
                            .testTag("background-hint"),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            "Damit Erinnerungen zuverlässig funktionieren, muss die " +
                                "Hintergrundaktivität für diese App erlaubt sein. ",
                            fontSize = 13.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            "App-Einstellungen öffnen",
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
            }

            SectionDivider()

            // Section 2 — Standort-Benachrichtigungen.
            SectionTitle("Standort-Benachrichtigungen")
            SectionHint("Erinnerung um 8:45 basierend auf deinem Standort")
            if (view.companyLocationSet) {
                Text(
                    "Firmenstandort gesetzt",
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 4.dp, bottom = 12.dp).testTag("location-status"),
                )
                Button(
                    onClick = onClearLocation,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                    ),
                    modifier = Modifier.testTag("location-clear"),
                ) { Text("Standort entfernen", fontWeight = FontWeight.Bold) }
            } else {
                Button(
                    onClick = onSetLocation,
                    enabled = !view.locationBusy,
                    modifier = Modifier.padding(top = 4.dp).testTag("location-set"),
                ) {
                    Text(
                        if (view.locationBusy) "Standort wird ermittelt..."
                        else "Aktuellen Standort als Firmenstandort setzen",
                        fontWeight = FontWeight.Bold,
                    )
                }
            }

            SectionDivider()

            // Section 3 — Benachrichtigungs-Log: three mutually exclusive states.
            SectionTitle("Benachrichtigungs-Log")
            SectionHint(
                "Zeichnet 24 Stunden lang Diagnose-Daten auf, um Probleme mit " +
                    "Benachrichtigungen zu analysieren.",
            )
            when {
                view.logActive -> Text(
                    view.logStatus,
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.testTag("log-status"),
                )

                view.logExpired -> Column(
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.padding(top = 4.dp),
                ) {
                    Text(
                        view.logStatus,
                        fontSize = 14.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.testTag("log-status"),
                    )
                    Button(
                        onClick = onSendLog,
                        modifier = Modifier.testTag("log-send"),
                    ) { Text("Log per E-Mail senden", fontWeight = FontWeight.Bold) }
                    TextButton(
                        onClick = onDiscardLog,
                        modifier = Modifier.testTag("log-discard"),
                    ) {
                        Text(
                            "Log verwerfen",
                            fontSize = 14.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }

                else -> Row(
                    Modifier.fillMaxWidth().padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Button(
                        onClick = { onActivateLog(12) },
                        modifier = Modifier.weight(1f).testTag("log-12"),
                    ) { Text("12 Stunden", fontWeight = FontWeight.Bold) }
                    Button(
                        onClick = { onActivateLog(24) },
                        modifier = Modifier.weight(1f).testTag("log-24"),
                    ) { Text("24 Stunden", fontWeight = FontWeight.Bold) }
                }
            }

            if (syntheticReminderTest) {
                SectionDivider()
                SyntheticReminderPanel(
                    result = syntheticResult,
                    onSyntheticReminder = onSyntheticReminder,
                )
            }
        }
    }

    // Model alerts (§3.8): title and message are the model's exact copy; OK takes it once.
    view.alert?.let { alert ->
        AlertDialog(
            onDismissRequest = onAcknowledgeAlert,
            title = { Text(alert.title, modifier = Modifier.testTag("alert-title")) },
            text = { Text(alert.message, modifier = Modifier.testTag("alert-message")) },
            confirmButton = {
                TextButton(onClick = onAcknowledgeAlert) { Text("OK") }
            },
        )
    }
}

/**
 * Test-only controls: drive the production geofence decision against fixed Vienna times without
 * touching credentials, saved location or orders. Hidden unless the build opts in.
 */
@Composable
fun SyntheticReminderScreen(
    result: String?,
    onSyntheticReminder: (hour: Int, minute: Int, inside: Boolean, hasLocation: Boolean) -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.background,
        modifier = Modifier.fillMaxSize().testTag("synthetic-screen"),
    ) {
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            SyntheticReminderPanel(
                result = result,
                onSyntheticReminder = onSyntheticReminder,
            )
        }
    }
}

@Composable
private fun SyntheticReminderPanel(
    result: String?,
    onSyntheticReminder: (hour: Int, minute: Int, inside: Boolean, hasLocation: Boolean) -> Unit,
) {
    SectionTitle("Synthetischer Erinnerungstest")
    SectionHint(
        "Test-Build: prüft die echte Standort-Entscheidung mit fixer Wiener Uhrzeit. " +
            "Geplante Hinweise werden zur Beobachtung nach 10 Sekunden zugestellt.",
    )
    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Button(
            onClick = { onSyntheticReminder(8, 45, true, false) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-no-location-0845"),
        ) { Text("Kein Standort · 08:45 → kein Hinweis", fontWeight = FontWeight.Bold) }
        Button(
            onClick = { onSyntheticReminder(8, 39, true, true) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-location-0839"),
        ) { Text("Standort · 08:39 → kein Hinweis", fontWeight = FontWeight.Bold) }
        Button(
            onClick = { onSyntheticReminder(8, 40, true, true) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-location-0840"),
        ) { Text("Standort · 08:40 → geplant für 08:45", fontWeight = FontWeight.Bold) }
        Button(
            onClick = { onSyntheticReminder(8, 45, true, true) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-location-0845"),
        ) { Text("Standort · 08:45 → sofort", fontWeight = FontWeight.Bold) }
        Button(
            onClick = { onSyntheticReminder(8, 50, true, true) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-location-0850"),
        ) { Text("Standort · 08:50 → sofort (Fensterende)", fontWeight = FontWeight.Bold) }
        Button(
            onClick = { onSyntheticReminder(8, 51, true, true) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-location-0851"),
        ) { Text("Standort · 08:51 → kein Hinweis", fontWeight = FontWeight.Bold) }
        TextButton(
            onClick = { onSyntheticReminder(8, 40, true, false) },
            modifier = Modifier.fillMaxWidth().testTag("synthetic-clear"),
        ) { Text("Test-Hinweise löschen") }
    }
    result?.let { text ->
        Text(
            text,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier
                .padding(top = 12.dp)
                .testTag("synthetic-result"),
        )
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(text, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
}

@Composable
private fun SectionHint(text: String) {
    Text(
        text,
        fontSize = 13.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 4.dp, bottom = 12.dp),
    )
}

@Composable
private fun SectionDivider() {
    HorizontalDivider(
        color = MaterialTheme.colorScheme.outlineVariant,
        modifier = Modifier.padding(vertical = 24.dp),
    )
}
