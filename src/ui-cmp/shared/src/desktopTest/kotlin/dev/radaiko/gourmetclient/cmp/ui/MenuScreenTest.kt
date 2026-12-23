package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.runComposeUiTest
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.test.swipeUp
import dev.radaiko.gourmetclient.cmp.model.MenuDish
import dev.radaiko.gourmetclient.cmp.model.MenusView
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Menus shell rules (`04-ui-ux.md` §3.1, §4.5): cached dishes stay visible during a refresh,
 * and the cutoff makes new orders and new cancellations unavailable.
 */
@OptIn(ExperimentalTestApi::class)
class MenuScreenTest {
    private val day = "2026-12-15"

    private fun dish(
        id: String,
        ordered: Boolean = false,
        available: Boolean = true,
        pending: Boolean = false,
    ) = MenuDish(
        id = id,
        day = day,
        title = "MENÜ I",
        subtitle = "Wiener Schnitzel",
        available = available,
        ordered = ordered,
        pending = pending,
        categoryLabel = "MENÜ I",
        price = "6,00 €",
    )

    private fun view(
        cutoff: Boolean = false,
        busy: Boolean = false,
        loaded: Boolean = true,
        dishes: List<MenuDish> = listOf(dish("a")),
    ) = MenusView(
        items = dishes,
        availableDates = listOf(day),
        selectedDay = day,
        loaded = loaded,
        busy = busy,
        cutoffSelected = cutoff,
    )

    @Test
    fun a_closed_day_does_not_accept_a_new_order() = runComposeUiTest {
        var toggled: String? = null
        setContent {
            MenuScreen(
                view = view(cutoff = true),
                onSelectDay = {},
                onToggleItem = { toggled = it.id },
                onSubmit = {},
            )
        }

        onNodeWithTag("dish-a").performClick()
        assertEquals(null, toggled)
        onNodeWithText("Geschlossen").assertExists()
    }

    @Test
    fun a_closed_day_does_not_start_a_new_cancellation() = runComposeUiTest {
        var toggled: String? = null
        setContent {
            MenuScreen(
                view = view(cutoff = true, dishes = listOf(dish("ordered", ordered = true))),
                onSelectDay = {},
                onToggleItem = { toggled = it.id },
                onSubmit = {},
            )
        }

        onNodeWithTag("dish-ordered").performClick()
        assertEquals(null, toggled)
    }

    @Test
    fun a_pending_choice_made_before_the_cutoff_can_still_be_removed() = runComposeUiTest {
        var toggled: String? = null
        setContent {
            MenuScreen(
                view = view(cutoff = true, dishes = listOf(dish("pending", pending = true))),
                onSelectDay = {},
                onToggleItem = { toggled = it.id },
                onSubmit = {},
            )
        }

        onNodeWithTag("dish-pending").performClick()
        assertEquals("pending", toggled)
    }

    @Test
    fun an_unavailable_dish_cannot_be_ordered() = runComposeUiTest {
        var toggled: String? = null
        setContent {
            MenuScreen(
                view = view(dishes = listOf(dish("out", available = false))),
                onSelectDay = {},
                onToggleItem = { toggled = it.id },
                onSubmit = {},
            )
        }

        onNodeWithTag("dish-out").performClick()
        assertEquals(null, toggled)
    }

    @Test
    fun a_background_refresh_keeps_cached_dishes_and_shows_a_progress_banner() =
        runComposeUiTest {
            setContent {
                MenuScreen(
                    view = view(busy = true),
                    onSelectDay = {},
                    onToggleItem = {},
                    onSubmit = {},
                )
            }

            onNodeWithTag("dish-a").assertExists()
            onNodeWithTag("menu-refreshing").assertExists()
            onNodeWithText("Aktualisiere...").assertExists()
        }

    @Test
    fun an_order_in_progress_shows_its_phase_label() = runComposeUiTest {
        setContent {
            MenuScreen(
                view = view().copy(orderProgress = "adding"),
                onSelectDay = {},
                onToggleItem = {},
                onSubmit = {},
            )
        }

        onNodeWithTag("menu-order-progress").assertExists()
        onNodeWithText("Wird in den Warenkorb gelegt...").assertExists()
    }

    private val days = listOf("2026-12-14", "2026-12-15", "2026-12-16")

    private fun multiDayView(selected: String = days[1]) = MenusView(
        items = days.flatMap { d ->
            (1..12).map { n ->
                MenuDish(
                    id = "$d-$n",
                    day = d,
                    title = "MENÜ I",
                    subtitle = "Gericht $n",
                    available = true,
                    categoryLabel = "MENÜ I",
                    price = "6,00 €",
                )
            }
        },
        availableDates = days,
        selectedDay = selected,
        loaded = true,
    )

    @Test
    fun swiping_left_and_right_changes_the_day_by_one_and_locks_vertical_scroll() =
        runComposeUiTest {
            val selected = mutableListOf<String>()
            setContent {
                MenuScreen(
                    view = multiDayView(),
                    onSelectDay = { selected += it },
                    onToggleItem = {},
                    onSubmit = {},
                )
            }

            // A vertical drag across the list must scroll, never change the day.
            onNodeWithTag("day-pager").performTouchInput { swipeUp() }
            waitForIdle()
            assertEquals(emptyList(), selected)

            onNodeWithTag("day-pager").performTouchInput { swipeLeft() }
            waitUntil(timeoutMillis = 2_000) { selected.isNotEmpty() }
            assertEquals(listOf(days[2]), selected)

            onNodeWithTag("day-pager").performTouchInput { swipeRight() }
            waitUntil(timeoutMillis = 2_000) { selected.size == 2 }
            assertEquals(listOf(days[2], days[1]), selected)
        }

    @Test
    fun swiping_at_the_first_or_last_day_does_not_change_the_day() = runComposeUiTest {
        val selected = mutableListOf<String>()
        var current = days[0]
        setContent {
            MenuScreen(
                view = multiDayView(current),
                onSelectDay = { selected += it },
                onToggleItem = {},
                onSubmit = {},
            )
        }

        onNodeWithTag("day-pager").performTouchInput { swipeRight() }
        waitForIdle()
        assertEquals(emptyList(), selected)
    }
}
