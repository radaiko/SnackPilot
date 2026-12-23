package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.v2.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.core.createBridge
import dev.radaiko.gourmetclient.cmp.model.MenusView
import java.io.File
import java.nio.file.Files
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * The menus screen against the *real* model: the view comes from `snackpilot-model` through the
 * bridge, after a demo login through the core. A broken binding, a broken screen or a broken
 * model rule all fail here in seconds — no emulator, no simulator.
 */
@OptIn(ExperimentalTestApi::class)
class MenuScreenGoldenTest {

    private fun demoView(): MenusView {
        val storage = Files.createTempDirectory("cmp-menus").toString()
        val bridge = createBridge(storage)
        return try {
            bridge.login("demo", "demo1234!")
            bridge.menusView()
        } finally {
            bridge.close()
        }
    }

    @Test
    fun renders_a_real_demo_menu() = runComposeUiTest {
        val view = demoView()
        assertTrue(view.loaded, "the model produced a snapshot")
        assertTrue(view.items.isNotEmpty(), "demo menus arrive")
        assertTrue(view.demoMode, "magic credentials switch on demo mode")

        setContent {
            MenuScreen(view = view, onSelectDay = {}, onToggleItem = {}, onSubmit = {})
        }

        onNodeWithTag("menu-screen").assertExists()
        onNodeWithTag("demo-badge").assertExists()
        // v1 parity: no pending dishes, so no action bar at all (§6.4).
        onNodeWithTag("order-submit").assertDoesNotExist()
        onNodeWithTag("day-chip-${view.availableDates.first()}").assertExists()
        // The model selects today (device-local) once the local launch bootstrap has run, so the
        // first rendered dish is the one on the selected day, not the first of the week.
        val selectedDish = view.items.first { it.day == view.selectedDay }
        onNodeWithTag("dish-${selectedDish.id}").assertExists()

        val outDir = System.getProperty("cmp.golden.dir")?.let { File(it) }
            ?: File("build/goldens").absoluteFile
        val png = File(outDir, "menus-golden.png")
        png.parentFile.mkdirs()
        ImageIO.write(onNodeWithTag("menu-screen").captureToImage().toAwtImage(), "png", png)
        println("GOLDEN ${png.absolutePath} ${png.length()} bytes")
        assertTrue(png.length() > 1_000, "golden PNG should not be empty")
    }

    @Test
    fun nothing_is_pending_so_ordering_stays_impossible() = runComposeUiTest {
        val view = demoView()
        assertEquals(0, view.pendingCount)

        setContent {
            MenuScreen(view = view, onSelectDay = {}, onToggleItem = {}, onSubmit = {})
        }

        onNodeWithTag("order-submit").assertDoesNotExist()
    }

    @Test
    fun a_pending_dish_shows_the_models_fab_label() = runComposeUiTest {
        val base = demoView()
        val view = base.copy(pendingCount = 1, fabLabel = "Bestellen (1)")

        setContent {
            MenuScreen(view = view, onSelectDay = {}, onToggleItem = {}, onSubmit = {})
        }

        onNodeWithTag("fab-label", useUnmergedTree = true).assertTextEquals("Bestellen (1)")
    }

    @Test
    fun tapping_a_dish_reports_the_dish_and_day() = runComposeUiTest {
        val view = demoView().copy(cutoffSelected = false)
        val dish = view.items.first { it.day == view.selectedDay }
        var toggled: String? = null

        setContent {
            MenuScreen(
                view = view,
                onSelectDay = {},
                onToggleItem = { toggled = "${it.id}@${it.day}" },
                onSubmit = {},
            )
        }

        onNodeWithTag("dish-${dish.id}").performClick()
        assertEquals("${dish.id}@${dish.day}", toggled)
    }
}
