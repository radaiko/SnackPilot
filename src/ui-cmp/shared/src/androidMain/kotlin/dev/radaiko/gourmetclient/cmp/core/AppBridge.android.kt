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
import uniffi.snackpilot_cmp_bridge.Bridge

/**
 * Android implementation. Identical to the desktop one on purpose: Android is a JVM and JNA
 * resolves `libsnackpilot_cmp_bridge.so` from the APK's jniLibs, so the only Android-specific
 * piece is getting the .so into the APK.
 */
actual fun createBridge(storageDir: String): AppBridge =
    JnaBridgeAndroid(Bridge(storageDir).also { it.bootstrapDeferred() })

/**
 * The Android host's bridge: credentials live in the Keystore-backed store, so a saved login
 * survives a process restart and the model's launch auto-login restores the session.
 */
fun createAndroidBridge(storageDir: String, activity: android.app.Activity): AppBridge =
    JnaBridgeAndroid(
        Bridge.newWithCredentials(
            storageDir,
            AndroidHostPlatform(activity.applicationContext, activity),
        ).also { it.bootstrapDeferred() }
    )

internal class JnaBridgeAndroid(private val bridge: Bridge) : AppBridge {
    override fun bootstrapSettled(): Boolean = bridge.bootstrapSettled()

    override fun login(username: String, password: String) = bridge.login(username, password)

    override fun refreshMenus() = bridge.refreshMenus()

    override fun menusView(): MenusView = bridgeJson.decodeFromString(bridge.menusJson())

    override fun loginView(): LoginView = bridgeJson.decodeFromString(bridge.loginViewJson())

    override fun logout() = bridge.logout()

    override fun ordersView(): OrdersView = bridgeJson.decodeFromString(bridge.ordersViewJson())

    override fun refreshOrders() = bridge.refreshOrders()

    override fun selectOrdersSegment(past: Boolean) = bridge.setOrdersSegment(past)

    override fun confirmOrders() = bridge.confirmOrders()

    override fun notificationsView(): NotificationsView =
        bridgeJson.decodeFromString(bridge.notificationsViewJson())

    override fun takeAlert(): Alert? {
        val json: String = bridge.takeAlertJson() ?: return null
        return if (json == "null") null else bridgeJson.decodeFromString<Alert>(json)
    }

    override fun takePendingScreen(): String =
        uniffi.snackpilot_cmp_bridge.bridgeTakePendingScreen()

    override fun openScreen(screen: String): String = bridge.openScreen(screen)

    override fun setReminderEnabled(enabled: Boolean) = bridge.setReminderEnabled(enabled)
    override fun setReminderTime(hour: Int, minute: Int) =
        bridge.setReminderTime(hour.toUByte(), minute.toUByte())
    override fun setCompanyLocation() = bridge.setCompanyLocation()
    override fun clearCompanyLocation() = bridge.clearCompanyLocation()
    override fun activateLog(hours: Int) = bridge.activateLog(hours.toUInt())
    override fun clearLog() = bridge.clearLog()
    override fun refreshLog() = bridge.refreshLog()
    override fun sendLog() = bridge.sendLog()

    override fun appearanceView(): AppearanceView =
        bridgeJson.decodeFromString(bridge.appearanceViewJson())

    override fun setDarkPreset(id: String) = bridge.setDarkPreset(id)

    override fun setLightPreset(id: String) = bridge.setLightPreset(id)

    override fun automatenLoginView(): AutomatenLoginView =
        bridgeJson.decodeFromString(bridge.automatenLoginJson())

    override fun automatenLogin(username: String, password: String) =
        bridge.automatenLogin(username, password)

    override fun automatenLogout() = bridge.automatenLogout()

    override fun settingsView(): SettingsView =
        bridgeJson.decodeFromString(bridge.settingsViewJson())

    override fun setThemePreference(theme: String) = bridge.setThemePreferenceFrom(theme)

    override fun billingView(): BillingView =
        bridgeJson.decodeFromString(bridge.billingViewJson())

    override fun selectBillingMonth(offset: Int) = bridge.selectBillingMonth(offset.toUByte())

    override fun setBillingSource(source: String) = bridge.setBillingSourceFilter(source)

    override fun reloadBilling() = bridge.reloadBillingView()

    override fun cancelOrder(positionId: String) = bridge.cancelOrder(positionId)

    override fun selectDay(day: String) = bridge.selectDay(day)

    override fun toggle(menuId: String, day: String) = bridge.toggle(menuId, day)

    override fun submit() = bridge.submit()

    override fun close() = bridge.close()

    override fun syntheticReminderEvent(
        hour: Int,
        minute: Int,
        inside: Boolean,
        hasLocation: Boolean,
    ): String = bridge.syntheticReminderEvent(
        hour.toUByte(),
        minute.toUByte(),
        inside,
        hasLocation,
    )
}
