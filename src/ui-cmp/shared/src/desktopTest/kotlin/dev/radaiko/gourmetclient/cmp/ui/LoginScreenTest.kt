package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.LoginView
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Kantine login screen — `04-ui-ux.md` §3.5. Each test names the rule it pins.
 */
@OptIn(ExperimentalTestApi::class)
class LoginScreenTest {
    @Test
    fun the_title_and_both_fields_are_the_v1_copy() = runComposeUiTest {
        setContent { LoginScreen(view = LoginView(), notice = null, onSave = { _, _ -> }, onLogout = {}) }

        onNodeWithTag("login-username").assertIsDisplayed()
        onNodeWithTag("login-password").assertIsDisplayed()
        onNodeWithTag("login-save", useUnmergedTree = true).assertIsDisplayed()
        onNodeWithTag("login-back", useUnmergedTree = true).assertIsDisplayed()
    }

    @Test
    fun the_fields_open_prefilled_from_the_saved_credentials() = runComposeUiTest {
        setContent {
            LoginScreen(
                view = LoginView(savedUsername = "kantine", savedPassword = "geheim"),
                notice = null,
                onSave = { _, _ -> },
                onLogout = {},
            )
        }

        // The label sits outside the field, so the field's own text is the value only.
        onNodeWithTag("login-username").assertTextEquals("kantine")
        onNodeWithTag("login-password").assertTextEquals("••••••")
    }

    @Test
    fun an_empty_field_stops_the_save_with_the_v1_alert() = runComposeUiTest {
        var saved = 0
        setContent {
            LoginScreen(view = LoginView(), notice = null, onSave = { _, _ -> saved++ }, onLogout = {})
        }

        onNodeWithTag("login-save").performClick()

        onNodeWithTag("login-failure", useUnmergedTree = true).assertTextEquals("Fehler")
        onNodeWithTag("login-error-detail", useUnmergedTree = true)
            .assertTextEquals("Bitte Benutzername und Passwort eingeben")
        assertEquals(0, saved, "an empty form must not reach the model")
    }

    @Test
    fun a_typed_pair_is_handed_to_the_model() = runComposeUiTest {
        var seen: Pair<String, String>? = null
        setContent {
            LoginScreen(view = LoginView(), notice = null, onSave = { u, p -> seen = u to p }, onLogout = {})
        }

        onNodeWithTag("login-username").performTextInput("kantine")
        onNodeWithTag("login-password").performTextInput("geheim")
        onNodeWithTag("login-save").performClick()

        assertEquals("kantine" to "geheim", seen)
    }

    @Test
    fun a_failed_attempt_shows_the_models_own_message() = runComposeUiTest {
        setContent {
            LoginScreen(
                view = LoginView(errorText = "Zugangsdaten ungültig"),
                notice = null,
                onSave = { _, _ -> },
                onLogout = {},
            )
        }

        onNodeWithTag("login-failure", useUnmergedTree = true)
            .assertTextEquals("Login fehlgeschlagen")
        onNodeWithTag("login-error-detail", useUnmergedTree = true)
            .assertTextEquals("Zugangsdaten ungültig")
    }

    @Test
    fun a_session_shows_the_user_and_offers_logout() = runComposeUiTest {
        var loggedOut = false
        setContent {
            LoginScreen(
                view = LoginView(authenticated = true, username = "kantine"),
                notice = "Kantine-Zugangsdaten sicher gespeichert",
                onSave = { _, _ -> },
                onLogout = { loggedOut = true },
            )
        }

        onNodeWithTag("login-session", useUnmergedTree = true)
            .assertTextEquals("Angemeldet als: kantine")
        onNodeWithTag("login-notice", useUnmergedTree = true).assertTextEquals("Gespeichert")
        onNodeWithTag("login-logout").performClick()
        assertEquals(true, loggedOut)
    }
}
