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
import kotlinx.serialization.json.Json

/**
 * The seam between Compose and the Rust model.
 *
 * The protocol is JSON rather than UniFFI's typed records because the iOS shell reaches the
 * bridge over the raw C ABI, where the JVM-oriented Kotlin bindings do not apply. One protocol,
 * one parser, same bytes on both platforms — and serialization stays in Rust.
 */
interface AppBridge {
    /** Whether the deferred launch work (auto-login, broadcast, services) has settled. */
    fun bootstrapSettled(): Boolean

    /** Throws on a failed login, with the model's own message. */
    fun login(username: String, password: String)
    fun refreshMenus()
    fun menusView(): MenusView
    /** The Kantine login screen's state (`04-ui-ux.md` §3.5). */
    fun loginView(): LoginView
    /** Ends the Gourmet session but keeps the stored credentials (v1 parity). */
    fun logout()

    /** The Bestellungen tab (`04-ui-ux.md` §3.2). */
    fun ordersView(): OrdersView
    /** Refresh runs on every focus of that tab. */
    fun refreshOrders()
    fun selectOrdersSegment(past: Boolean)
    fun confirmOrders()
    fun cancelOrder(positionId: String)

    /** Benachrichtigungen (`04-ui-ux.md` §3.8). */
    fun notificationsView(): NotificationsView
    fun takeAlert(): Alert?
    /** Drain a notification tap's screen; empty when none is waiting. */
    fun takePendingScreen(): String
    /** Open a tapped notification's screen; returns the active tab key. */
    fun openScreen(screen: String): String
    fun setReminderEnabled(enabled: Boolean)
    fun setReminderTime(hour: Int, minute: Int)
    fun setCompanyLocation()
    fun clearCompanyLocation()
    fun activateLog(hours: Int)
    fun clearLog()
    fun refreshLog()
    fun sendLog()

    /** The Darstellung screen (`01-screen-map.md` §7): presets and resolved palettes. */
    fun appearanceView(): AppearanceView
    fun setDarkPreset(id: String)
    fun setLightPreset(id: String)

    /** The Automaten login screen (`04-ui-ux.md` §3.6). */
    fun automatenLoginView(): AutomatenLoginView
    fun automatenLogin(username: String, password: String)
    fun automatenLogout()

    /** The Einstellungen tab's row states (`04-ui-ux.md` §3.4). */
    fun settingsView(): SettingsView
    /** Darstellung: `system`, `light` or `dark`. */
    fun setThemePreference(theme: String)

    /** The Abrechnung tab (`04-ui-ux.md` §3.3). */
    fun billingView(): BillingView
    /** Selecting a month chip loads that month (cached months first). */
    fun selectBillingMonth(offset: Int)
    /** The Alle/Kantine/Automaten picker. */
    fun setBillingSource(source: String)
    fun reloadBilling()
    fun selectDay(day: String)
    fun toggle(menuId: String, day: String)
    fun submit()
    fun close()

    /** Test-only synthetic geofence reminder; only a test build's host shows the controls. */
    fun syntheticReminderEvent(hour: Int, minute: Int, inside: Boolean, hasLocation: Boolean): String
}

/** Decoder shared by every platform. */
internal val bridgeJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
}

expect fun createBridge(storageDir: String): AppBridge
