package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.radaiko.gourmetclient.cmp.core.AppBridge
import dev.radaiko.gourmetclient.cmp.model.BillingView
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView
import dev.radaiko.gourmetclient.cmp.model.OrdersView

/**
 * App root: the Kantine login until the Gourmet session is up, then the four tabs.
 *
 * Every action re-reads the model instead of patching local copies — the model owns state, the
 * shell renders it. The success notice is local because v1 shows it once, as an alert.
 *
 * Refresh follows §3.1/§3.2: entering a tab runs that tab's pipeline, which the model exposes as
 * `refreshMenus`/`refreshOrders`.
 */
@Composable
fun App(
    bridge: AppBridge,
    modifier: Modifier = Modifier,
) {
    var login: LoginView by remember { mutableStateOf(bridge.loginView()) }
    var menus: MenusView by remember { mutableStateOf(bridge.menusView()) }
    var orders: OrdersView by remember { mutableStateOf(bridge.ordersView()) }
    var billing: BillingView by remember { mutableStateOf(bridge.billingView()) }
    var tab: Tab by remember { mutableStateOf(Tab.Menus) }
    var notice: String? by remember { mutableStateOf(null) }
    var failure: String? by remember { mutableStateOf(null) }

    fun refresh() {
        login = bridge.loginView()
        menus = bridge.menusView()
        orders = bridge.ordersView()
        billing = bridge.billingView()
    }

    MaterialTheme {
        // The screens sit under the status bar by design (§3: no nav header), so the inset is
        // applied once here: safe drawing covers the status bar, the home indicator, the Android
        // navigation bar and any display cutout / punch hole.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .testTag("app-content"),
        ) {
            if (!login.authenticated) {
                LoginScreen(
                    view = login.copy(errorText = login.errorText ?: failure),
                    notice = notice,
                    modifier = modifier,
                    onSave = { username, password ->
                        failure = null
                        notice = null
                        runCatching {
                            bridge.login(username, password)
                            // §3.5: success answers with this exact copy.
                            notice = "Kantine-Zugangsdaten sicher gespeichert"
                        }.onFailure { failure = it.message }
                        refresh()
                    },
                    onLogout = {
                        runCatching { bridge.logout() }.onFailure { failure = it.message }
                        notice = null
                        refresh()
                    },
                )
            } else {
                Column(Modifier.fillMaxSize()) {
                    Box(Modifier.weight(1f)) {
                        when (tab) {
                            Tab.Menus -> MenuScreen(
                                view = menus.copy(error = menus.error ?: failure),
                                modifier = modifier,
                                onSelectDay = { day ->
                                    bridge.selectDay(day)
                                    refresh()
                                },
                                onToggleItem = { dish ->
                                    runCatching { bridge.toggle(dish.id, dish.day) }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                                onSubmit = {
                                    runCatching { bridge.submit() }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                            )

                            Tab.Orders -> OrdersScreen(
                                view = orders.copy(error = orders.error ?: failure),
                                modifier = modifier,
                                onSelectSegment = { past ->
                                    bridge.selectOrdersSegment(past)
                                    refresh()
                                },
                                onConfirmAll = {
                                    runCatching { bridge.confirmOrders() }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                                onCancelOrder = { order ->
                                    runCatching { bridge.cancelOrder(order.positionId) }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                            )

                            Tab.Billing -> BillingScreen(
                                view = billing.copy(error = billing.error ?: failure),
                                modifier = modifier,
                                onSelectMonth = { offset ->
                                    bridge.selectBillingMonth(offset)
                                    refresh()
                                },
                                onSelectSource = { source ->
                                    bridge.setBillingSource(source)
                                    refresh()
                                },
                                onRefresh = {
                                    runCatching { bridge.reloadBilling() }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                            )

                            // Settings is not ported yet; it says so rather than pretending to be
                            // an empty state.
                            Tab.Settings -> NotPorted(tab)
                        }
                    }
                    TabBar(selected = tab, onSelect = { selected ->
                        tab = selected
                        when (selected) {
                            Tab.Menus -> bridge.refreshMenus()
                            Tab.Orders -> bridge.refreshOrders()
                            else -> Unit
                        }
                        refresh()
                    })
                }
            }
        }
    }

    // §3.1: the menus pipeline also runs when the session becomes authenticated.
    LaunchedEffect(login.authenticated) {
        if (login.authenticated) {
            bridge.refreshMenus()
            refresh()
        }
    }
}

@Composable
private fun NotPorted(tab: Tab) {
    Box(
        modifier = Modifier.fillMaxWidth().fillMaxSize().testTag("tab-placeholder"),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = "${tab.title} ist noch nicht portiert",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
