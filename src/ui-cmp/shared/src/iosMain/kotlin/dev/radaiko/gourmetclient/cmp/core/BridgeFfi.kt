@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)
package dev.radaiko.gourmetclient.cmp.core

import bridgeffi.ForeignBytes
import bridgeffi.RustBuffer
import bridgeffi.RustCallStatus
import bridgeffi.ffi_snackpilot_cmp_bridge_rustbuffer_free
import bridgeffi.ffi_snackpilot_cmp_bridge_rustbuffer_from_bytes
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_constructor_bridge_new
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_method_bridge_login
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_method_bridge_menus_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_method_bridge_refresh_menus
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_method_bridge_select_day
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_method_bridge_submit
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_method_bridge_toggle
import kotlinx.cinterop.CPointer
import kotlinx.cinterop.CValue
import kotlinx.cinterop.COpaquePointer
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.alloc
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.pointed
import kotlinx.cinterop.readValue
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.useContents
import kotlinx.cinterop.usePinned
import kotlinx.cinterop.value

/**
 * The raw-C-ABI wrapper around `snackpilot-cmp-bridge`, used by the Apple target.
 *
 * uniffi passes a top-level `String` as a `RustBuffer` holding plain UTF-8 (see
 * `uniffi_core::ffi_converter_impls`: `lower` is `RustBuffer::from_vec(bytes)`; the i32 length
 * prefix exists only inside serialized buffers). Errors arrive through `RustCallStatus`: code 1
 * carries a serialized `BridgeError`, code 2 is a panic.
 *
 * The C ABI exposes no `object_free` — `Arc<Bridge>` handles are released by the Swift bindings,
 * not through C — so the handle is deliberately alive for the process' lifetime.
 */
internal object BridgeFfi {
    fun new(storageDir: String): COpaquePointer = memScoped {
        val status = alloc<RustCallStatus>()
        val handle = uniffi_snackpilot_cmp_bridge_fn_constructor_bridge_new(
            rustBuffer(storageDir, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
        handle ?: error("bridge constructor returned null")
    }

    fun menusJson(handle: COpaquePointer): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_method_bridge_menus_json(handle, status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun login(handle: COpaquePointer, username: String, password: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_method_bridge_login(
            handle,
            rustBuffer(username, status.ptr),
            rustBuffer(password, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun refreshMenus(handle: COpaquePointer) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_method_bridge_refresh_menus(handle, status.ptr)
        checkStatus(status.ptr)
    }

    fun selectDay(handle: COpaquePointer, day: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_method_bridge_select_day(
            handle,
            rustBuffer(day, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun toggle(handle: COpaquePointer, menuId: String, day: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_method_bridge_toggle(
            handle,
            rustBuffer(menuId, status.ptr),
            rustBuffer(day, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun submit(handle: COpaquePointer) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_method_bridge_submit(handle, status.ptr)
        checkStatus(status.ptr)
    }

    /** Nothing to release through the C ABI; see the class comment. */
    fun free(@Suppress("UNUSED_PARAMETER") handle: COpaquePointer) = Unit

    // ---- buffer plumbing ----

    private fun rustBuffer(text: String, status: CPointer<RustCallStatus>): CValue<RustBuffer> {
        val bytes = text.encodeToByteArray()
        return bytes.usePinned { pinned ->
            memScoped {
                val foreign = alloc<ForeignBytes>()
                foreign.len = bytes.size
                foreign.data = pinned.addressOf(0).reinterpret()
                ffi_snackpilot_cmp_bridge_rustbuffer_from_bytes(foreign.readValue(), status)
            }
        }
    }

    private fun readString(buffer: CValue<RustBuffer>, status: CPointer<RustCallStatus>): String {
        val text = buffer.useContents {
            val view = data
            if (view == null || len == 0UL) "" else view.readBytes(len.toInt()).decodeToString()
        }
        ffi_snackpilot_cmp_bridge_rustbuffer_free(buffer, status)
        return text
    }

    private fun checkStatus(status: CPointer<RustCallStatus>) {
        val code = status.pointed.code
        if (code == 0.toByte()) return
        val kind = if (code == 1.toByte()) "bridge error" else "bridge panic"
        error("$kind (call status $code)")
    }
}
