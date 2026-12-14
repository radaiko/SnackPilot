package dev.radaiko.gourmetclient.cmp.core

import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView
import uniffi.snackpilot_cmp_bridge.Bridge

/**
 * Android implementation. Identical to the desktop one on purpose: Android is a JVM and JNA
 * resolves `libsnackpilot_cmp_bridge.so` from the APK's jniLibs, so the only Android-specific
 * piece is getting the .so into the APK.
 */
actual fun createBridge(storageDir: String): AppBridge = JnaBridgeAndroid(Bridge(storageDir))

internal class JnaBridgeAndroid(private val bridge: Bridge) : AppBridge {
    override fun login(username: String, password: String) = bridge.login(username, password)

    override fun refreshMenus() = bridge.refreshMenus()

    override fun menusView(): MenusView = bridgeJson.decodeFromString(bridge.menusJson())

    override fun loginView(): LoginView = bridgeJson.decodeFromString(bridge.loginViewJson())

    override fun logout() = bridge.logout()

    override fun selectDay(day: String) = bridge.selectDay(day)

    override fun toggle(menuId: String, day: String) = bridge.toggle(menuId, day)

    override fun submit() = bridge.submit()

    override fun close() = bridge.close()
}
