package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.SettingsView
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Einstellungen (`04-ui-ux.md` §3.4) and Darstellung (§1.2). The hints come from the model; these
 * pin the four rows, their order, the privacy dialog's exact copy and the theme picker's write.
 */
@OptIn(ExperimentalTestApi::class)
class SettingsScreenTest {
    private val view = SettingsView(
        gourmetAuthenticated = true,
        kantineHint = "Angemeldet als demo",
        ventopayAuthenticated = false,
        automatenHint = "Nicht angemeldet",
        theme = "system",
        themeLabel = "System",
    )

    @Test
    fun the_four_rows_open_their_screens() = runComposeUiTest {
        var opened: SettingsRoute? = null
        setContent { SettingsScreen(view = view, onOpen = { opened = it }) }

        SettingsRoute.entries.forEach { route ->
            onNodeWithTag("row-${route.tag}").performClick()
            assertEquals(route, opened)
        }
    }

    @Test
    fun the_rows_show_the_models_hints() = runComposeUiTest {
        setContent { SettingsScreen(view = view, onOpen = {}) }

        onNodeWithTag("row-kantine-hint", useUnmergedTree = true)
            .assertTextEquals("Angemeldet als demo")
        onNodeWithTag("row-automaten-hint", useUnmergedTree = true)
            .assertTextEquals("Nicht angemeldet")
        onNodeWithTag("row-appearance-hint", useUnmergedTree = true)
            .assertTextEquals("System")
        onNodeWithText("Erinnerungen und Standort-Benachrichtigungen").assertExists()
    }

    @Test
    fun the_privacy_link_opens_v1s_exact_message() = runComposeUiTest {
        setContent { SettingsScreen(view = view, onOpen = {}) }

        onNodeWithTag("privacy-link").performClick()
        // The title now appears twice: on the link and on the dialog.
        onNodeWithTag("privacy-message", useUnmergedTree = true).assertTextEquals(
            "Diese App erfasst anonyme Nutzungsstatistiken zur Verbesserung der " +
                "Benutzererfahrung. Die Analyse erfolgt über TelemetryDeck — einen " +
                "datenschutzfreundlichen, cookielosen Dienst. Es werden keine persönlichen " +
                "Daten, Passwörter, Menüauswahl oder Abrechnungsdaten erfasst.",
        )
    }

    @Test
    fun the_appearance_picker_offers_system_light_dark_and_reports_the_choice() =
        runComposeUiTest {
            var picked: String? = null
            setContent {
                AppearanceScreen(theme = "dark", onSelect = { picked = it }, onBack = {})
            }

            onNodeWithTag("theme-light").performClick()
            assertEquals("light", picked)
            // The active row is the one the model reports.
            onNodeWithText("✓").assertExists()
        }
}
