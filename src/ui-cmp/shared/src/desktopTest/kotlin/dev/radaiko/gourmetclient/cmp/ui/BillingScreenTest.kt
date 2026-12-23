package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.runComposeUiTest
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import dev.radaiko.gourmetclient.cmp.model.BillingEntry
import dev.radaiko.gourmetclient.cmp.model.BillingLine
import dev.radaiko.gourmetclient.cmp.model.BillingMonth
import dev.radaiko.gourmetclient.cmp.model.BillingPage
import dev.radaiko.gourmetclient.cmp.model.BillingView
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Abrechnung (`04-ui-ux.md` §3.3) and `BillCard` (§4.7). The numbers and the subsidy gate come
 * from Rust; these tests pin that the shell renders them and nothing else.
 */
@OptIn(ExperimentalTestApi::class)
class BillingScreenTest {
    private val month = BillingMonth(offset = 0, label = "Dezember 2026")

    private fun gourmet() = BillingEntry(
        id = "g-1",
        dateLabel = "Mo., 10. Feb. 2026",
        timeLabel = "12:31",
        source = "Kantine",
        amountLabel = "€ 6,00",
        items = listOf(BillingLine(count = 1, description = "Wiener Schnitzel", totalLabel = "€ 6,00")),
    )

    private fun ventopay() = BillingEntry(
        id = "v-1",
        dateLabel = "Di., 11. Feb. 2026",
        timeLabel = "09:12",
        source = "Automaten",
        description = "Automatenhalle 2",
        amountLabel = "€ 1,80",
    )

    @Test
    fun without_a_session_it_asks_for_a_login() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(authenticated = false),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithText("Anmeldung erforderlich").assertExists()
    }

    @Test
    fun the_month_arrows_and_the_source_chips_reach_the_model() = runComposeUiTest {
        var monthTapped: Int? = null
        var sourceTapped: String? = null
        setContent {
            BillingScreen(
                view = BillingView(
                    authenticated = true,
                    months = listOf(
                        BillingMonth(offset = 0, label = "Dezember 2026"),
                        BillingMonth(offset = 1, label = "November 2026"),
                        BillingMonth(offset = 2, label = "Oktober 2026"),
                    ),
                    selectedOffset = 1,
                ),
                onSelectMonth = { monthTapped = it },
                onSelectSource = { sourceTapped = it },
                onRefresh = {},
            )
        }

        onNodeWithTag("billing-month-label").assertTextEquals("November 2026")
        onNodeWithTag("month-older").performClick()
        assertEquals(2, monthTapped)
        onNodeWithTag("month-newer").performClick()
        assertEquals(0, monthTapped)
        onNodeWithTag("source-kantine").performClick()
        assertEquals("kantine", sourceTapped)
    }

    @Test
    fun swiping_steers_the_month_pager_and_paints_the_neighbouring_cached_rows() =
        runComposeUiTest {
            val selected = mutableListOf<Int>()
            var selectedOffset by mutableStateOf(0)
            val months = listOf(
                BillingMonth(offset = 0, label = "Dezember 2026"),
                BillingMonth(offset = 1, label = "November 2026"),
                BillingMonth(offset = 2, label = "Oktober 2026"),
            )
            fun entry(id: String) = BillingEntry(
                id = id,
                dateLabel = "Mo., 10. Nov. 2026",
                timeLabel = "12:31",
                source = "Kantine",
                amountLabel = "€ 6,00",
            )
            setContent {
                BillingScreen(
                    view = BillingView(
                        authenticated = true,
                        months = months,
                        selectedOffset = selectedOffset,
                        entries = listOf(entry("g-$selectedOffset")),
                        pages = months.map { m ->
                            BillingPage(
                                offset = m.offset,
                                gesamtLabel = "€ 6,00",
                                belege = 1,
                                entries = listOf(entry("g-${m.offset}")),
                            )
                        },
                    ),
                    onSelectMonth = {
                        selected += it
                        selectedOffset = it
                    },
                    onSelectSource = {},
                    onRefresh = {},
                )
            }

            // The next month's rows are already in the model snapshot, before any select call.
            onNodeWithTag("billing-pager").performTouchInput { swipeLeft() }
            waitUntil(timeoutMillis = 2_000) { selected.isNotEmpty() }
            assertEquals(listOf(1), selected)
            onNodeWithTag("bill-g-1").assertExists()

            onNodeWithTag("billing-pager").performTouchInput { swipeRight() }
            waitUntil(timeoutMillis = 2_000) { selected.size == 2 }
            assertEquals(listOf(1, 0), selected)
        }

    @Test
    fun the_summary_bar_carries_the_models_labels() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(
                    authenticated = true,
                    months = listOf(month),
                    gesamtLabel = "€ 12,34",
                    belege = 2,
                    zuschussLabel = "€ 3,00",
                    showZuschuss = true,
                    entries = listOf(gourmet(), ventopay()),
                ),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithText("€ 12,34").assertExists()
        onNodeWithText("2").assertExists()
        onNodeWithText("€ 3,00").assertExists()
    }

    @Test
    fun the_subsidy_column_follows_the_models_gate() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(
                    authenticated = true,
                    zuschussLabel = "€ 3,00",
                    showZuschuss = false,
                    entries = listOf(gourmet()),
                ),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithText("Zuschuss").assertDoesNotExist()
        onNodeWithText("€ 3,00").assertDoesNotExist()
    }

    @Test
    fun a_ventopay_card_shows_the_restaurant_but_never_its_items() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(
                    authenticated = true,
                    months = listOf(month),
                    gesamtLabel = "€ 1,80",
                    belege = 1,
                    entries = listOf(ventopay()),
                ),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithText("Automatenhalle 2").assertExists()
        onNodeWithTag("bill-v-1").assertExists()
    }

    @Test
    fun a_gourmet_card_opens_its_item_rows_on_tap() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(
                    authenticated = true,
                    months = listOf(month),
                    gesamtLabel = "€ 6,00",
                    belege = 1,
                    entries = listOf(gourmet()),
                ),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithText("Wiener Schnitzel").assertDoesNotExist()
        onNodeWithTag("bill-g-1").performClick()
        onNodeWithText("Wiener Schnitzel").assertExists()
    }

    @Test
    fun cached_bills_stay_visible_while_the_month_refreshes() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(
                    authenticated = true,
                    loading = true,
                    months = listOf(month),
                    gesamtLabel = "€ 6,00",
                    belege = 1,
                    entries = listOf(gourmet()),
                ),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithTag("bill-g-1").assertExists()
        onNodeWithTag("billing-refreshing").assertExists()
    }

    @Test
    fun the_empty_state_is_v1s_copy() = runComposeUiTest {
        setContent {
            BillingScreen(
                view = BillingView(authenticated = true, months = listOf(month)),
                onSelectMonth = {},
                onSelectSource = {},
                onRefresh = {},
            )
        }

        onNodeWithText("Keine Abrechnungsdaten für diesen Monat").assertExists()
    }
}
