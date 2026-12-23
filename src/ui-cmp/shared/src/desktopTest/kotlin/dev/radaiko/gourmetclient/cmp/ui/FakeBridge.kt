package dev.radaiko.gourmetclient.cmp.ui

import dev.radaiko.gourmetclient.cmp.core.AppBridge
import dev.radaiko.gourmetclient.cmp.model.Alert
import dev.radaiko.gourmetclient.cmp.model.AppearanceView
import dev.radaiko.gourmetclient.cmp.model.AutomatenLoginView
import dev.radaiko.gourmetclient.cmp.model.BillingView
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView
import dev.radaiko.gourmetclient.cmp.model.NotificationsView
import dev.radaiko.gourmetclient.cmp.model.OrdersView
import dev.radaiko.gourmetclient.cmp.model.SettingsView
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * A hand-driven bridge for the shell tests. Every view is mutable so a test can model the
 * deferred launch, a background refresh, or a cutoff transition without a real account.
 */
class FakeBridge : AppBridge {
    var settled: Boolean = true
    var login: LoginView = LoginView(authenticated = true)
    var menus: MenusView = MenusView()
    var orders: OrdersView = OrdersView(authenticated = true)
    var billing: BillingView = BillingView(authenticated = true)
    var settings: SettingsView = SettingsView()
    var appearance: AppearanceView = AppearanceView()
    var automaten: AutomatenLoginView = AutomatenLoginView()
    var notifications: NotificationsView = NotificationsView()

    var refreshMenusCalls: Int = 0
        private set
    var refreshOrdersCalls: Int = 0
        private set
    var reloadBillingCalls: Int = 0
        private set
    val cancelCalls = CopyOnWriteArrayList<String>()

    var refreshOrdersEntered: CountDownLatch = CountDownLatch(0)
    var releaseRefreshOrders: CountDownLatch = CountDownLatch(0)
    var refreshMenusEntered: CountDownLatch = CountDownLatch(0)
    var releaseRefreshMenus: CountDownLatch = CountDownLatch(0)
    var refreshOrdersThread: String? = null

    override fun bootstrapSettled(): Boolean = settled
    override fun login(username: String, password: String) {
        login = login.copy(authenticated = true, username = username)
    }

    override fun refreshMenus() {
        refreshMenusCalls++
        refreshMenusEntered.countDown()
        releaseRefreshMenus.await(5, TimeUnit.SECONDS)
    }

    override fun menusView(): MenusView = menus
    override fun loginView(): LoginView = login
    override fun logout() {
        login = login.copy(authenticated = false)
    }

    override fun ordersView(): OrdersView = orders
    override fun refreshOrders() {
        refreshOrdersCalls++
        refreshOrdersThread = Thread.currentThread().name
        refreshOrdersEntered.countDown()
        releaseRefreshOrders.await(5, TimeUnit.SECONDS)
    }

    override fun selectOrdersSegment(past: Boolean) {
        orders = orders.copy(pastSelected = past)
    }

    override fun confirmOrders() {}
    override fun cancelOrder(positionId: String) {
        cancelCalls.add(positionId)
    }

    override fun notificationsView(): NotificationsView = notifications
    override fun takeAlert(): Alert? = null
    override fun takePendingScreen(): String = ""
    override fun openScreen(screen: String): String = "menus"
    override fun setReminderEnabled(enabled: Boolean) {}
    override fun setReminderTime(hour: Int, minute: Int) {}
    override fun setCompanyLocation() {}
    override fun clearCompanyLocation() {}
    override fun activateLog(hours: Int) {}
    override fun clearLog() {}
    override fun refreshLog() {}
    override fun sendLog() {}
    override fun appearanceView(): AppearanceView = appearance
    override fun setDarkPreset(id: String) {}
    override fun setLightPreset(id: String) {}
    override fun automatenLoginView(): AutomatenLoginView = automaten
    override fun automatenLogin(username: String, password: String) {}
    override fun automatenLogout() {}
    override fun settingsView(): SettingsView = settings
    override fun setThemePreference(theme: String) {}
    override fun billingView(): BillingView = billing
    override fun selectBillingMonth(offset: Int) {}
    override fun setBillingSource(source: String) {}
    override fun reloadBilling() {
        reloadBillingCalls++
    }

    override fun selectDay(day: String) {
        menus = menus.copy(selectedDay = day)
    }

    override fun toggle(menuId: String, day: String) {}
    override fun submit() {}
    override fun close() {}
    override fun syntheticReminderEvent(
        hour: Int,
        minute: Int,
        inside: Boolean,
        hasLocation: Boolean,
    ): String = "synthetic"
}
