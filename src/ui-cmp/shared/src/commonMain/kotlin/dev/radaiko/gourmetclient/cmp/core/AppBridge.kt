package dev.radaiko.gourmetclient.cmp.core

import dev.radaiko.gourmetclient.cmp.model.MenusView
import kotlinx.serialization.json.Json

/**
 * The seam between Compose and the Rust model.
 *
 * The protocol is JSON rather than UniFFI's typed records because the iOS shell reaches the
 * bridge over the raw C ABI, where the JVM-oriented Kotlin bindings do not apply. One protocol,
 * one parser, same bytes on both platforms — and serialization stays in Rust.
 */
interface AppBridge {
    /** Throws on a failed login, with the model's own message. */
    fun login(username: String, password: String)
    fun refreshMenus()
    fun menusView(): MenusView
    fun selectDay(day: String)
    fun toggle(menuId: String, day: String)
    fun submit()
    fun close()
}

/** Decoder shared by every platform. */
internal val bridgeJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
}

expect fun createBridge(storageDir: String): AppBridge
