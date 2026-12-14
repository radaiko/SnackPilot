@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)
package dev.radaiko.gourmetclient.cmp.core

import dev.radaiko.gourmetclient.cmp.model.MenusView
import kotlinx.cinterop.COpaquePointer

/**
 * iOS implementation.
 *
 * The Apple target cannot use the JVM-oriented UniFFI Kotlin bindings, so it talks to the same
 * bridge over the generated C ABI and decodes the same JSON the JVM does. The bridge is
 * constructed here, in Kotlin, so the Swift host only has to show the Compose controller.
 */
actual fun createBridge(storageDir: String): AppBridge = IosBridge(BridgeFfi.new(storageDir))

internal class IosBridge(private val handle: COpaquePointer) : AppBridge {
    override fun login(username: String, password: String) =
        BridgeFfi.login(handle, username, password)

    override fun refreshMenus() = BridgeFfi.refreshMenus(handle)

    override fun menusView(): MenusView = bridgeJson.decodeFromString(BridgeFfi.menusJson(handle))

    override fun selectDay(day: String) = BridgeFfi.selectDay(handle, day)

    override fun toggle(menuId: String, day: String) = BridgeFfi.toggle(handle, menuId, day)

    override fun submit() = BridgeFfi.submit(handle)

    override fun close() = BridgeFfi.free(handle)
}
