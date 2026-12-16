package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.OrderEntry
import dev.radaiko.gourmetclient.cmp.model.OrdersView
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Bestellungen (`04-ui-ux.md` §3.2) and the tab bar (§2). Each test names the rule it pins.
 */
@OptIn(ExperimentalTestApi::class)
class OrdersScreenTest {
    private fun order(id: String, approved: Boolean = true, cutoff: Boolean = false) = OrderEntry(
        positionId = id,
        title = "MENÜ I",
        subtitle = "Wiener Schnitzel",
        approved = approved,
        dateLabel = "Mo, 14. Dez.",
        cutoff = cutoff,
    )

    @Test
    fun the_segments_carry_the_v1_counts() = runComposeUiTest {
        setContent {
            OrdersScreen(
                view = OrdersView(authenticated = true, upcoming = listOf(order("a")), past = listOf(order("b"))),
                onSelectSegment = {},
                onConfirmAll = {},
                onCancelOrder = {},
            )
        }

        onNodeWithText("Kommende (1)").assertExists()
        onNodeWithText("Vergangene (1)").assertExists()
    }

    @Test
    fun the_empty_state_text_depends_on_the_segment() = runComposeUiTest {
        setContent {
            OrdersScreen(
                view = OrdersView(authenticated = true, pastSelected = true),
                onSelectSegment = {},
                onConfirmAll = {},
                onCancelOrder = {},
            )
        }

        onNodeWithText("Keine vergangenen Bestellungen").assertExists()
    }

    @Test
    fun the_confirm_banner_is_the_models_text_and_only_on_the_upcoming_segment() =
        runComposeUiTest {
            setContent {
                OrdersScreen(
                    view = OrdersView(
                        authenticated = true,
                        upcoming = listOf(order("a", approved = false)),
                        unconfirmedBanner = "1 unbestätigte Bestellung",
                    ),
                    onSelectSegment = {},
                    onConfirmAll = {},
                    onCancelOrder = {},
                )
            }

            onNodeWithTag("confirm-banner-text", useUnmergedTree = true)
                .assertTextEquals("1 unbestätigte Bestellung")
        }

    @Test
    fun the_banner_is_gone_on_the_past_segment() = runComposeUiTest {
        setContent {
            OrdersScreen(
                view = OrdersView(
                    authenticated = true,
                    pastSelected = true,
                    unconfirmedBanner = "1 unbestätigte Bestellung",
                ),
                onSelectSegment = {},
                onConfirmAll = {},
                onCancelOrder = {},
            )
        }

        onNodeWithTag("confirm-banner").assertDoesNotExist()
    }

    @Test
    fun a_cancel_asks_with_the_quoted_title_before_it_acts() = runComposeUiTest {
        var cancelled: String? = null
        setContent {
            OrdersScreen(
                view = OrdersView(authenticated = true, upcoming = listOf(order("a"))),
                onSelectSegment = {},
                onConfirmAll = {},
                onCancelOrder = { cancelled = it.positionId },
            )
        }

        onNodeWithTag("order-cancel-a").performClick()

        onNodeWithText("Bestellung stornieren").assertExists()
        onNodeWithText("\"MENÜ I\" stornieren?").assertExists()
        assertEquals(null, cancelled, "nothing happens before the confirmation")

        onNodeWithTag("cancel-confirm").performClick()
        assertEquals("a", cancelled)
    }

    @Test
    fun a_cutoff_order_shows_a_disabled_cancel_button() = runComposeUiTest {
        var cancelled: String? = null
        setContent {
            OrdersScreen(
                view = OrdersView(
                    authenticated = true,
                    upcoming = listOf(order("cut", cutoff = true)),
                ),
                onSelectSegment = {},
                onConfirmAll = {},
                onCancelOrder = { cancelled = it.positionId },
            )
        }

        onNodeWithTag("order-cancel-cut").assertExists().assertIsNotEnabled()
        onNodeWithTag("order-cancel-cut").performClick()
        onNodeWithText("Bestellung stornieren").assertDoesNotExist()
        assertEquals(null, cancelled)
    }

    @Test
    fun another_orders_cancel_button_is_hidden_while_one_cancellation_is_in_flight() =
        runComposeUiTest {
            setContent {
                OrdersScreen(
                    view = OrdersView(
                        authenticated = true,
                        upcoming = listOf(order("cut", cutoff = true), order("busy")),
                        cancelling = "busy",
                    ),
                    onSelectSegment = {},
                    onConfirmAll = {},
                    onCancelOrder = {},
                )
            }

            onNodeWithTag("order-cancel-cut").assertDoesNotExist()
            onNodeWithTag("order-cancel-busy").assertExists()
        }

    @Test
    fun a_cached_order_stays_visible_while_orders_refresh() = runComposeUiTest {
        setContent {
            OrdersScreen(
                view = OrdersView(
                    authenticated = true,
                    loading = true,
                    upcoming = listOf(order("a")),
                ),
                onSelectSegment = {},
                onConfirmAll = {},
                onCancelOrder = {},
            )
        }

        onNodeWithTag("order-a").assertExists()
        onNodeWithTag("orders-refreshing").assertExists()
    }

    @Test
    fun the_tab_bar_shows_all_four_v1_tabs() = runComposeUiTest {
        setContent { TabBar(selected = Tab.Menus, onSelect = {}) }

        Tab.entries.forEach { tab ->
            onNodeWithTag("tab-${tab.tag}").assertExists()
        }
        onNodeWithText("Bestellungen").assertExists()
    }
}
