package dev.radaiko.gourmetclient.cmp.core

import dev.radaiko.gourmetclient.cmp.model.MenusView

/**
 * iOS implementation.
 *
 * Kotlin/Native cannot use the JVM-oriented UniFFI Kotlin bindings, so the Apple target reaches
 * the bridge through the generated C ABI (cinterop `bridgeffi`) and decodes the same JSON the
 * other platforms decode. Construction crosses as a pointer obtained on the Swift side, where
 * the typed bindings exist — uniffi passes a String argument as a RustBuffer, and hand-encoding
 * that in Kotlin/Native is not something to maintain by hand.
 */
private var attached: Long? = null

/** Called by the Swift host after it constructs the bridge. */
@Suppress("unused") // exported to Swift through the framework
fun attachBridge(handle: Long) {
    attached = handle
}

actual fun createBridge(storageDir: String): AppBridge =
    IosBridge(
        requireNotNull(attached) {
            "iOS bridge handle not attached; call attachBridge(handle) from Swift"
        }
    )

internal class IosBridge(private val handle: Long) : AppBridge {
    override fun login(username: String, password: String) = BridgeFfi.login(handle, username, password)

    override fun refreshMenus() = BridgeFfi.refreshMenus(handle)

    override fun menusView(): MenusView = bridgeJson.decodeFromString(BridgeFfi.menusJson(handle))

    override fun selectDay(day: String) = BridgeFfi.selectDay(handle, day)

    override fun toggle(menuId: String, day: String) = BridgeFfi.toggle(handle, menuId, day)

    override fun submit() = BridgeFfi.submit(handle)

    override fun close() = BridgeFfi.free(handle)
}
