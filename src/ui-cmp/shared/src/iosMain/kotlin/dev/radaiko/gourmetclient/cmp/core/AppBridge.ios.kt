package dev.radaiko.gourmetclient.cmp.core

import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView

/**
 * iOS implementation.
 *
 * The Apple target cannot use the JVM-oriented UniFFI Kotlin bindings, so it talks to the same
 * bridge over the generated C ABI and decodes the same JSON the JVM does. The bridge instance
 * lives in Rust behind a `OnceLock` (see [BridgeFfi]) — there is no handle for Kotlin to own.
 */
actual fun createBridge(storageDir: String): AppBridge {
    BridgeFfi.start(storageDir)
    return IosBridge
}

internal object IosBridge : AppBridge {
    override fun login(username: String, password: String) = BridgeFfi.login(username, password)

    override fun refreshMenus() = BridgeFfi.refreshMenus()

    override fun menusView(): MenusView = bridgeJson.decodeFromString(BridgeFfi.menusJson())

    override fun loginView(): LoginView = bridgeJson.decodeFromString(BridgeFfi.loginViewJson())

    override fun logout() = BridgeFfi.logout()

    override fun selectDay(day: String) = BridgeFfi.selectDay(day)

    override fun toggle(menuId: String, day: String) = BridgeFfi.toggle(menuId, day)

    override fun submit() = BridgeFfi.submit()

    /** Nothing to release: the instance is a process-wide Rust static. */
    override fun close() = Unit
}
