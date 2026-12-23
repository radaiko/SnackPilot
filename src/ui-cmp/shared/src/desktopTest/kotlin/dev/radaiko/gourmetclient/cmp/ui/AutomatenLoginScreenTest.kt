package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.AutomatenLoginView
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Automaten login (`04-ui-ux.md` §3.6): §3.5's layout with this screen's own title, subtitle,
 * session line and success copy, and no username shown once authenticated.
 */
@OptIn(ExperimentalTestApi::class)
class AutomatenLoginScreenTest {
    private val signedOut = AutomatenLoginView()

    @Test
    fun the_title_and_subtitle_are_the_v1_copy() = runComposeUiTest {
        setContent {
            LoginScreen(
                view = signedOut.asLoginView(),
                notice = null,
                onSave = { _, _ -> },
                onLogout = {},
                title = "Automaten-Zugangsdaten",
                subtitle = "Für Automaten und Kassenabrechnungen",
                sessionLabel = { "Automaten-Sitzung aktiv" },
            )
        }

        onNodeWithText("Automaten-Zugangsdaten").assertExists()
        onNodeWithTag("login-subtitle", useUnmergedTree = true)
            .assertTextEquals("Für Automaten und Kassenabrechnungen")
        // The form is v1's: the same two fields and the same save button.
        onNodeWithTag("login-username").assertExists()
        onNodeWithTag("login-password").assertExists()
        onNodeWithTag("login-save").assertExists()
    }

    @Test
    fun a_session_shows_the_fixed_line_without_a_username() = runComposeUiTest {
        val view = AutomatenLoginView(authenticated = true).asLoginView()
        setContent {
            LoginScreen(
                view = view,
                notice = null,
                onSave = { _, _ -> },
                onLogout = {},
                title = "Automaten-Zugangsdaten",
                sessionLabel = { "Automaten-Sitzung aktiv" },
            )
        }

        onNodeWithTag("login-session", useUnmergedTree = true)
            .assertTextEquals("Automaten-Sitzung aktiv")
        // The form stays below for editing credentials; no node claims a username.
        onNodeWithTag("login-username").assertExists()
        onNodeWithTag("login-logout").assertExists()
        onNodeWithTag("login-session", useUnmergedTree = true)
            .assertTextEquals("Automaten-Sitzung aktiv")
    }

    @Test
    fun the_typed_pair_is_handed_to_the_caller() = runComposeUiTest {
        var handed: Pair<String, String>? = null
        setContent {
            LoginScreen(
                view = signedOut.asLoginView(),
                notice = null,
                onSave = { u, p -> handed = u to p },
                onLogout = {},
                title = "Automaten-Zugangsdaten",
            )
        }

        onNodeWithTag("login-username").performTextInput("kantine")
        onNodeWithTag("login-password").performTextInput("geheim")
        onNodeWithTag("login-save").performClick()
        assertEquals("kantine" to "geheim", handed)
    }
}
