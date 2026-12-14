package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import dev.radaiko.gourmetclient.cmp.model.LoginView

/**
 * Kantine login screen — `04-ui-ux.md` §3.5.
 *
 * v1 parity carried over verbatim: the fields open pre-filled from storage, and the save button
 * writes credentials *before* the login is validated, so the stored pair is the entered one even
 * when the attempt fails. Both facts come from the model ([LoginView.savedUsername]) rather than
 * from local state, which is why a failed attempt re-opens with what the user typed.
 */
@Composable
fun LoginScreen(
    view: LoginView,
    notice: String?,
    onSave: (username: String, password: String) -> Unit,
    onLogout: () -> Unit,
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    // §3.6 reuses this layout for the Automaten form: only the title, the subtitle and the
    // session line differ.
    title: String = "Kantine-Zugangsdaten",
    subtitle: String? = null,
    sessionLabel: (String) -> String = { "Angemeldet als: $it" },
) {
    var username by remember(view.savedUsername) { mutableStateOf(view.savedUsername) }
    var password by remember(view.savedPassword) { mutableStateOf(view.savedPassword) }
    var complaint by remember { mutableStateOf<String?>(null) }
    var revealPassword by remember { mutableStateOf(false) }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 12.dp),
    ) {
        // Pushed from Einstellungen (§3.4 item 1). At the app root there is nothing to go back to,
        // so the affordance stays inert there.
        TextButton(onClick = { onBack?.invoke() }, modifier = Modifier.testTag("login-back")) {
            Text("‹ Einstellungen", color = MaterialTheme.colorScheme.primary)
        }

        Text(
            title,
            style = MaterialTheme.typography.headlineSmall,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(top = 4.dp, bottom = if (subtitle == null) 24.dp else 4.dp),
        )
        if (subtitle != null) {
            Text(
                subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(bottom = 24.dp).testTag("login-subtitle"),
            )
        }

        Text(
            "Benutzername",
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(bottom = 6.dp),
        )
        OutlinedTextField(
            value = username,
            onValueChange = { username = it },
            singleLine = true,
            placeholder = { Text("Benutzername eingeben") },
            keyboardOptions = KeyboardOptions(
                keyboardType = KeyboardType.Text,
                autoCorrectEnabled = false,
            ),
            modifier = Modifier.fillMaxWidth().testTag("login-username"),
        )

        Spacer(Modifier.height(16.dp))

        Text(
            "Passwort",
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(bottom = 6.dp),
        )
        OutlinedTextField(
            value = password,
            onValueChange = { password = it },
            singleLine = true,
            placeholder = { Text("Passwort eingeben") },
            visualTransformation = if (revealPassword) {
                androidx.compose.ui.text.input.VisualTransformation.None
            } else {
                PasswordVisualTransformation()
            },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
            modifier = Modifier.fillMaxWidth().testTag("login-password"),
        )
        // §3.5 names the action, never the field's content.
        TextButton(
            onClick = { revealPassword = !revealPassword },
            modifier = Modifier.testTag("login-reveal"),
        ) {
            Text(if (revealPassword) "Passwort verbergen" else "Passwort anzeigen")
        }

        Button(
            onClick = {
                complaint = null
                // §3.5: an empty field stops the save with this alert, nothing else happens.
                if (username.isBlank() || password.isEmpty()) {
                    complaint = "Bitte Benutzername und Passwort eingeben"
                } else {
                    onSave(username, password)
                }
            },
            enabled = !view.busy,
            colors = ButtonDefaults.buttonColors(),
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .testTag("login-save"),
        ) {
            Text(
                if (view.busy) "Speichern..." else "Speichern",
                fontWeight = FontWeight.Bold,
            )
        }

        Alerts(
            complaint = complaint,
            failure = view.errorText,
            notice = notice,
        )

        if (view.authenticated) {
            SessionSection(
                view = view,
                onLogout = onLogout,
                label = sessionLabel,
            )
        }
    }
}

@Composable
private fun Alerts(complaint: String?, failure: String?, notice: String?) {
    val error = complaint ?: failure
    if (error != null) {
        Text(
            // §3.5: an empty field answers "Fehler"; a failed attempt answers "Login
            // fehlgeschlagen" with the model's own message (or the fallback when it has none).
            if (complaint != null) "Fehler" else "Login fehlgeschlagen",
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.padding(top = 16.dp).testTag("login-failure"),
        )
        Text(
            error,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.padding(top = 4.dp).testTag("login-error-detail"),
        )
    }
    if (notice != null) {
        Column(Modifier.padding(top = 16.dp)) {
            Text(
                "Gespeichert",
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.testTag("login-notice"),
            )
            Text(
                notice,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
    }
}

@Composable
private fun SessionSection(view: LoginView, onLogout: () -> Unit, label: (String) -> String) {
    Column(Modifier.padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            label(view.username),
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.testTag("login-session"),
        )
        Button(
            onClick = onLogout,
            colors = ButtonDefaults.buttonColors(
                containerColor = MaterialTheme.colorScheme.error,
            ),
            modifier = Modifier.testTag("login-logout"),
        ) {
            Text("Abmelden", fontWeight = FontWeight.Bold)
        }
    }
}
