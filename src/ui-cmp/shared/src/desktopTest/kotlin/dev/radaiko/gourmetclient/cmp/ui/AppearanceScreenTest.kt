package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.AppearanceView
import dev.radaiko.gourmetclient.cmp.model.Palette
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Darstellung (`01-screen-map.md` §7, `src/ui/app/src/screens/appearance.rs`): the three theme
 * choices and the two preset lists, the active appearance's list first.
 */
@OptIn(ExperimentalTestApi::class)
class AppearanceScreenTest {
    private val view = AppearanceView(
        theme = "dark",
        themeLabel = "Dunkel",
        lightTheme = "snackpilot",
        darkTheme = "one-dark",
        light = listOf(
            Palette(id = "snackpilot", label = "SnackPilot", selected = true),
            Palette(id = "one-light", label = "One Light", selected = false),
        ),
        dark = listOf(
            Palette(id = "snackpilot", label = "SnackPilot", selected = false),
            Palette(id = "one-dark", label = "One Dark", selected = true),
        ),
    )

    @Test
    fun the_three_choices_offer_only_the_three_theme_values() = runComposeUiTest {
        setContent {
            AppearanceScreen(view, darkResolved = true, onSelectTheme = {}, onSelectPreset = { _, _ -> }, onBack = {})
        }

        onNodeWithTag("theme-system").assertExists()
        onNodeWithTag("theme-light").assertExists()
        onNodeWithTag("theme-dark").assertExists()
        assertEquals(3, APPEARANCE_OPTIONS.size)
    }

    @Test
    fun choosing_a_theme_reports_its_value() = runComposeUiTest {
        var picked: String? = null
        setContent {
            AppearanceScreen(view, darkResolved = true, onSelectTheme = { picked = it }, onSelectPreset = { _, _ -> }, onBack = {})
        }

        onNodeWithTag("theme-light").performClick()
        assertEquals("light", picked)
    }

    @Test
    fun a_preset_row_reports_its_own_palette_and_appearance() = runComposeUiTest {
        var picked: Pair<Boolean, String>? = null
        setContent {
            AppearanceScreen(view, darkResolved = true, onSelectTheme = {}, onSelectPreset = { d, id -> picked = d to id }, onBack = {})
        }

        onNodeWithTag("preset-light-one-light").performClick()
        assertEquals(false to "one-light", picked)
        onNodeWithTag("preset-dark-snackpilot").performClick()
        assertEquals(true to "snackpilot", picked)
    }

    @Test
    fun the_active_appearance_list_comes_first() = runComposeUiTest {
        setContent {
            AppearanceScreen(view, darkResolved = true, onSelectTheme = {}, onSelectPreset = { _, _ -> }, onBack = {})
        }

        // Dark is resolved, so "Dunkles Farbschema" sits above "Helles Farbschema".
        val darkY = onNodeWithText("Dunkles Farbschema").fetchSemanticsNode().positionInRoot.y
        val lightY = onNodeWithText("Helles Farbschema").fetchSemanticsNode().positionInRoot.y
        kotlin.test.assertTrue(darkY < lightY, "dark list first when dark is resolved")
    }

    @Test
    fun the_light_resolution_reverses_the_lists() = runComposeUiTest {
        setContent {
            AppearanceScreen(view, darkResolved = false, onSelectTheme = {}, onSelectPreset = { _, _ -> }, onBack = {})
        }

        val darkY = onNodeWithText("Dunkles Farbschema").fetchSemanticsNode().positionInRoot.y
        val lightY = onNodeWithText("Helles Farbschema").fetchSemanticsNode().positionInRoot.y
        kotlin.test.assertTrue(lightY < darkY, "light list first when light is resolved")
    }
}
