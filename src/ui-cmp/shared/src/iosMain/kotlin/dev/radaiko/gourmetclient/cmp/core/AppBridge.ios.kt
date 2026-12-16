package dev.radaiko.gourmetclient.cmp.core

import dev.radaiko.gourmetclient.cmp.model.Alert
import dev.radaiko.gourmetclient.cmp.model.AppearanceView
import dev.radaiko.gourmetclient.cmp.model.NotificationsView
import dev.radaiko.gourmetclient.cmp.model.AutomatenLoginView
import dev.radaiko.gourmetclient.cmp.model.BillingView
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.SettingsView
import dev.radaiko.gourmetclient.cmp.model.MenusView
import dev.radaiko.gourmetclient.cmp.model.OrdersView

/**
 * iOS implementation.
 *
 * The Apple target cannot use the JVM-oriented UniFFI Kotlin bindings, so it talks to the same
 * bridge over the generated C ABI and decodes the same JSON the JVM does. The bridge instance
 * lives in Rust behind a `OnceLock` (see [BridgeFfi]) — there is no handle for Kotlin to own.
 */
actual fun createBridge(storageDir: String): AppBridge {
    BridgeFfi.start(storageDir)
    BridgeFfi.bootstrapDeferred()
    return IosBridge
}

internal object IosBridge : AppBridge {
    override fun bootstrapSettled(): Boolean = BridgeFfi.bootstrapSettled()

    override fun login(username: String, password: String) = BridgeFfi.login(username, password)

    override fun refreshMenus() = BridgeFfi.refreshMenus()

    override fun menusView(): MenusView = bridgeJson.decodeFromString(BridgeFfi.menusJson())

    override fun loginView(): LoginView = bridgeJson.decodeFromString(BridgeFfi.loginViewJson())

    override fun logout() = BridgeFfi.logout()

    override fun ordersView(): OrdersView = bridgeJson.decodeFromString(BridgeFfi.ordersViewJson())

    override fun refreshOrders() = BridgeFfi.refreshOrders()

    override fun selectOrdersSegment(past: Boolean) = BridgeFfi.setOrdersSegment(past)

    override fun confirmOrders() = BridgeFfi.confirmOrders()

    override fun notificationsView(): NotificationsView =
        bridgeJson.decodeFromString(BridgeFfi.notificationsViewJson())

    override fun takeAlert(): Alert? =
        BridgeFfi.takeAlertJson().let { if (it == "null") null else bridgeJson.decodeFromString<Alert>(it) }

    override fun takePendingScreen(): String = BridgeFfi.takePendingScreen()

    override fun openScreen(screen: String): String = BridgeFfi.openScreen(screen)

    override fun setReminderEnabled(enabled: Boolean) = BridgeFfi.setReminderEnabled(enabled)
    override fun setReminderTime(hour: Int, minute: Int) =
        BridgeFfi.setReminderTime(hour.toUByte(), minute.toUByte())
    override fun setCompanyLocation() = BridgeFfi.setCompanyLocation()
    override fun clearCompanyLocation() = BridgeFfi.clearCompanyLocation()
    override fun activateLog(hours: Int) = BridgeFfi.activateLog(hours.toUInt())
    override fun clearLog() = BridgeFfi.clearLog()
    override fun refreshLog() = BridgeFfi.refreshLog()
    override fun sendLog() = BridgeFfi.sendLog()

    override fun appearanceView(): AppearanceView =
        bridgeJson.decodeFromString(BridgeFfi.appearanceViewJson())

    override fun setDarkPreset(id: String) = BridgeFfi.setDarkPreset(id)

    override fun setLightPreset(id: String) = BridgeFfi.setLightPreset(id)

    override fun automatenLoginView(): AutomatenLoginView =
        bridgeJson.decodeFromString(BridgeFfi.automatenLoginJson())

    override fun automatenLogin(username: String, password: String) =
        BridgeFfi.automatenLogin(username, password)

    override fun automatenLogout() = BridgeFfi.automatenLogout()

    override fun settingsView(): SettingsView =
        bridgeJson.decodeFromString(BridgeFfi.settingsViewJson())

    override fun setThemePreference(theme: String) = BridgeFfi.setThemePreference(theme)

    override fun billingView(): BillingView =
        bridgeJson.decodeFromString(BridgeFfi.billingViewJson())

    override fun selectBillingMonth(offset: Int) = BridgeFfi.selectBillingMonth(offset.toUByte())

    override fun setBillingSource(source: String) = BridgeFfi.setBillingSource(source)

    override fun reloadBilling() = BridgeFfi.reloadBilling()

    override fun cancelOrder(positionId: String) = BridgeFfi.cancelOrder(positionId)

    override fun selectDay(day: String) = BridgeFfi.selectDay(day)

    override fun toggle(menuId: String, day: String) = BridgeFfi.toggle(menuId, day)

    override fun submit() = BridgeFfi.submit()

    /** Nothing to release: the instance is a process-wide Rust static. */
    override fun close() = Unit

    override fun syntheticReminderEvent(
        hour: Int,
        minute: Int,
        inside: Boolean,
        hasLocation: Boolean,
    ): String = BridgeFfi.syntheticReminderEvent(hour, minute, inside, hasLocation)
}
