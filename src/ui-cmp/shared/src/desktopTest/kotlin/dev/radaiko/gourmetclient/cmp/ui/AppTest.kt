package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenuDish
import dev.radaiko.gourmetclient.cmp.model.MenusView
import dev.radaiko.gourmetclient.cmp.model.OrdersView
import java.util.concurrent.CountDownLatch
import kotlin.test.Test
import kotlin.test.assertTrue

@OptIn(ExperimentalTestApi::class)
class AppTest {
    private val day = "2026-12-15"
    private val dish = MenuDish(
        id = "menu-1",
        day = day,
        title = "MENÜ I",
        subtitle = "Wiener Schnitzel",
        available = true,
        categoryLabel = "MENÜ I",
        price = "6,00 €",
    )
    private val cachedMenus = MenusView(
        items = listOf(dish),
        availableDates = listOf(day),
        selectedDay = day,
        loaded = true,
    )

    private fun unauthenticated() = LoginView(authenticated = false)

    @Test
    fun cached_menu_is_shown_while_deferred_launch_is_still_pending() = runComposeUiTest {
        val fake = FakeBridge().apply {
            settled = false
            login = unauthenticated()
            menus = cachedMenus
        }
        setContent { App(fake) }

        waitUntil(timeoutMillis = 3_000) {
            onAllNodesWithTag("menu-screen").fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("dish-${dish.id}").assertExists()
        onNodeWithTag("login-save").assertDoesNotExist()
        onNodeWithTag("menu-refreshing").assertExists()
    }

    @Test
    fun a_fresh_launch_shows_a_loading_indicator_instead_of_the_login_form() =
        runComposeUiTest {
            val fake = FakeBridge().apply {
                settled = false
                login = unauthenticated()
                menus = MenusView()
            }
            setContent { App(fake) }

            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("launch-loading").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithTag("login-save").assertDoesNotExist()
        }

    @Test
    fun a_restored_session_replaces_the_loading_indicator_with_the_menu() =
        runComposeUiTest {
            val fake = FakeBridge().apply {
                settled = false
                login = unauthenticated()
                menus = cachedMenus
            }
            setContent { App(fake) }

            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("menu-screen").fetchSemanticsNodes().isNotEmpty()
            }

            fake.settled = true
            fake.login = LoginView(authenticated = true)
            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("menu-screen").fetchSemanticsNodes().isNotEmpty() &&
                    fake.refreshMenusCalls > 0
            }
            onNodeWithTag("login-save").assertDoesNotExist()
        }

    @Test
    fun switching_tabs_does_not_wait_for_the_foreground_refresh_to_finish() =
        runComposeUiTest {
            val entered = CountDownLatch(1)
            val release = CountDownLatch(1)
            val fake = FakeBridge().apply {
                settled = true
                login = LoginView(authenticated = true)
                menus = cachedMenus
                orders = OrdersView(authenticated = true)
                refreshOrdersEntered = entered
                releaseRefreshOrders = release
            }
            setContent { App(fake) }

            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("menu-screen").fetchSemanticsNodes().isNotEmpty()
            }
            // Let the auth-driven startup refresh finish so its blocked call cannot be confused
            // with the tab refresh.
            fake.releaseRefreshMenus.countDown()
            onNodeWithTag("tab-orders").performClick()
            assertTrue(entered.await(2, java.util.concurrent.TimeUnit.SECONDS))

            // Orders' refresh is still blocked on its worker; the shell must still accept a tap.
            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("orders-loading").fetchSemanticsNodes().isNotEmpty() ||
                    onAllNodesWithTag("orders-screen").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithTag("tab-billing").performClick()
            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("billing-screen").fetchSemanticsNodes().isNotEmpty()
            }
            assertTrue(fake.reloadBillingCalls > 0, "entering Abrechnung runs its refresh")
            release.countDown()
            Thread.sleep(250)
        }

    @Test
    fun the_native_tab_host_tracks_selection_and_forwards_taps() = runComposeUiTest {
        val host = NativeTabHost()
        val fake = FakeBridge().apply {
            login = LoginView(authenticated = true)
            menus = cachedMenus
            orders = OrdersView(authenticated = true)
        }
        setContent { App(fake, nativeTabHost = host) }

        waitUntil(timeoutMillis = 3_000) {
            onAllNodesWithTag("menu-screen").fetchSemanticsNodes().isNotEmpty()
        }
        waitUntil(timeoutMillis = 3_000) { host.tabBarVisible && host.selectedTab == "menus" }
        host.selectTab("orders")
        waitUntil(timeoutMillis = 3_000) {
            onAllNodesWithTag("orders-screen").fetchSemanticsNodes().isNotEmpty()
        }
        waitUntil(timeoutMillis = 3_000) { host.selectedTab == "orders" }
    }

    @Test
    fun cancelling_a_cutoff_order_is_not_possible_from_the_orders_screen() =
        runComposeUiTest {
            val fake = FakeBridge().apply {
                login = LoginView(authenticated = true)
                menus = cachedMenus
                orders = OrdersView(
                    authenticated = true,
                    upcoming = listOf(
                        dev.radaiko.gourmetclient.cmp.model.OrderEntry(
                            positionId = "cut",
                            title = "MENÜ I",
                            subtitle = "Wiener Schnitzel",
                            cutoff = true,
                        ),
                    ),
                )
            }
            setContent { App(fake) }

            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("tab-orders").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithTag("tab-orders").performClick()
            waitUntil(timeoutMillis = 3_000) {
                onAllNodesWithTag("order-cut").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithTag("order-cancel-cut").assertExists().assertIsNotEnabled()
            onNodeWithTag("order-cancel-cut").performClick()
            onNodeWithTag("cancel-confirm").assertDoesNotExist()
            assertTrue(fake.cancelCalls.isEmpty())
        }
}
