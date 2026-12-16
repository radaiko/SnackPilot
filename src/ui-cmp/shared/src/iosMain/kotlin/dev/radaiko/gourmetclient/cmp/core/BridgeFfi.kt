@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)
package dev.radaiko.gourmetclient.cmp.core

import bridgeffi.ForeignBytes
import bridgeffi.RustBuffer
import bridgeffi.RustCallStatus
import bridgeffi.ffi_snackpilot_cmp_bridge_rustbuffer_free
import bridgeffi.ffi_snackpilot_cmp_bridge_rustbuffer_from_bytes
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_activate_log
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_appearance_view_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_clear_company_location
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_clear_log
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_notifications_view_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_refresh_log
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_send_log
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_company_location
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_reminder_enabled
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_reminder_time
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_take_alert_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_take_pending_screen
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_open_screen
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_automaten_login
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_automaten_login_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_automaten_logout
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_dark_preset
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_light_preset
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_billing_view_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_settings_view_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_theme_preference
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_cancel_order
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_reload_billing
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_select_billing_month
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_billing_source
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_confirm_orders
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_login
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_login_view_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_logout
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_menus_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_orders_view_json
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_refresh_menus
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_refresh_orders
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_select_day
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_orders_segment
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_start
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_bootstrap_deferred
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_bootstrap_settled
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_submit
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_synthetic_reminder_event
import bridgeffi.uniffi_snackpilot_cmp_bridge_fn_func_bridge_toggle
import kotlinx.cinterop.CPointer
import kotlinx.cinterop.CValue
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

/**
 * The raw-C-ABI wrapper around `snackpilot-cmp-bridge`, used by the Apple target.
 *
 * Every call goes through the bridge's **free functions**, not through an object handle: a raw
 * pointer held in Kotlin does not keep the Rust `Arc` alive, and the second call then runs on
 * freed memory (it died in a mutex lock with a faulting address that was UTF-16 text). Rust owns
 * the instance behind a `OnceLock`, so there is no lifetime for the shell to get wrong.
 *
 * uniffi passes a top-level `String` as a `RustBuffer` of plain UTF-8 (`uniffi_core`'s
 * `FfiConverterString::lower` is `RustBuffer::from_vec`; the i32 length prefix only exists inside
 * serialized buffers). Errors arrive through `RustCallStatus`: code 1 carries a serialized
 * `BridgeError`, code 2 is a panic.
 */
internal object BridgeFfi {
    fun start(storageDir: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_start(rustBuffer(storageDir, status.ptr), status.ptr)
        checkStatus(status.ptr)
    }

    fun bootstrapDeferred() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_bootstrap_deferred(status.ptr)
        checkStatus(status.ptr)
    }

    fun bootstrapSettled(): Boolean = memScoped {
        val status = alloc<RustCallStatus>()
        val settled = uniffi_snackpilot_cmp_bridge_fn_func_bridge_bootstrap_settled(status.ptr)
        checkStatus(status.ptr)
        settled != 0.toByte()
    }

    fun menusJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_menus_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun loginViewJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_login_view_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun ordersViewJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_orders_view_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun refreshOrders() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_refresh_orders(status.ptr)
        checkStatus(status.ptr)
    }

    fun setOrdersSegment(past: Boolean) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_orders_segment(if (past) 1 else 0, status.ptr)
        checkStatus(status.ptr)
    }

    fun confirmOrders() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_confirm_orders(status.ptr)
        checkStatus(status.ptr)
    }

    fun notificationsViewJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_notifications_view_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun takeAlertJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_take_alert_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun takePendingScreen(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_take_pending_screen(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun openScreen(screen: String): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_open_screen(
            rustBuffer(screen, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun setReminderEnabled(enabled: Boolean) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_reminder_enabled(
            if (enabled) 1.toByte() else 0.toByte(),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun setReminderTime(hour: UByte, minute: UByte) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_reminder_time(hour, minute, status.ptr)
        checkStatus(status.ptr)
    }

    fun setCompanyLocation() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_company_location(status.ptr)
        checkStatus(status.ptr)
    }

    fun clearCompanyLocation() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_clear_company_location(status.ptr)
        checkStatus(status.ptr)
    }

    fun activateLog(hours: UInt) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_activate_log(hours, status.ptr)
        checkStatus(status.ptr)
    }

    fun clearLog() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_clear_log(status.ptr)
        checkStatus(status.ptr)
    }

    fun refreshLog() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_refresh_log(status.ptr)
        checkStatus(status.ptr)
    }

    fun sendLog() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_send_log(status.ptr)
        checkStatus(status.ptr)
    }

    fun appearanceViewJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_appearance_view_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun setDarkPreset(id: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_dark_preset(
            rustBuffer(id, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun setLightPreset(id: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_light_preset(
            rustBuffer(id, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun automatenLoginJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_automaten_login_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun automatenLogin(username: String, password: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_automaten_login(
            rustBuffer(username, status.ptr),
            rustBuffer(password, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun automatenLogout() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_automaten_logout(status.ptr)
        checkStatus(status.ptr)
    }

    fun settingsViewJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_settings_view_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun setThemePreference(theme: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_theme_preference(
            rustBuffer(theme, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun billingViewJson(): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_billing_view_json(status.ptr)
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

    fun selectBillingMonth(offset: UByte) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_select_billing_month(offset, status.ptr)
        checkStatus(status.ptr)
    }

    fun setBillingSource(source: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_set_billing_source(
            rustBuffer(source, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun reloadBilling() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_reload_billing(status.ptr)
        checkStatus(status.ptr)
    }

    fun cancelOrder(positionId: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_cancel_order(
            rustBuffer(positionId, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun logout() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_logout(status.ptr)
        checkStatus(status.ptr)
    }

    fun login(username: String, password: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_login(
            rustBuffer(username, status.ptr),
            rustBuffer(password, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun refreshMenus() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_refresh_menus(status.ptr)
        checkStatus(status.ptr)
    }

    fun selectDay(day: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_select_day(rustBuffer(day, status.ptr), status.ptr)
        checkStatus(status.ptr)
    }

    fun toggle(menuId: String, day: String) = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_toggle(
            rustBuffer(menuId, status.ptr),
            rustBuffer(day, status.ptr),
            status.ptr,
        )
        checkStatus(status.ptr)
    }

    fun submit() = memScoped {
        val status = alloc<RustCallStatus>()
        uniffi_snackpilot_cmp_bridge_fn_func_bridge_submit(status.ptr)
        checkStatus(status.ptr)
    }

    fun syntheticReminderEvent(
        hour: Int,
        minute: Int,
        inside: Boolean,
        hasLocation: Boolean,
    ): String = memScoped {
        val status = alloc<RustCallStatus>()
        val buffer = uniffi_snackpilot_cmp_bridge_fn_func_bridge_synthetic_reminder_event(
            hour.toUByte(),
            minute.toUByte(),
            if (inside) 1.toByte() else 0.toByte(),
            if (hasLocation) 1.toByte() else 0.toByte(),
            status.ptr,
        )
        checkStatus(status.ptr)
        readString(buffer, status.ptr)
    }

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
        val code = status.pointed.code.toInt()
        if (code == 0) return
        if (code == 1) {
            val reason = errorReason(status)
            error(if (reason != null) "bridge error: $reason" else "bridge error (call status 1)")
        }
        val panic = errorReason(status)
        error(if (panic != null) "bridge panic: $panic" else "bridge panic (call status $code)")
    }

    /**
     * A `BridgeError` serializes as a big-endian i32 variant index followed by a big-endian
     * u32 length and the UTF-8 reason. The observed variant index was 1, so the reason is read
     * from offset 4 regardless of the index. The buffer is freed after copying its bytes.
     */
    private fun errorReason(status: CPointer<RustCallStatus>): String? = memScoped {
        val buf = status.pointed.errorBuf
        val len = buf.len.toInt()
        val view = buf.data
        if (view == null || len < 8) {
            ffi_snackpilot_cmp_bridge_rustbuffer_free(buf.readValue(), status)
            return@memScoped null
        }
        val bytes = view.readBytes(len)
        ffi_snackpilot_cmp_bridge_rustbuffer_free(buf.readValue(), status)
        fun be32(at: Int): Int =
            ((bytes[at].toInt() and 0xFF) shl 24) or
                ((bytes[at + 1].toInt() and 0xFF) shl 16) or
                ((bytes[at + 2].toInt() and 0xFF) shl 8) or
                (bytes[at + 3].toInt() and 0xFF)
        val strLen = be32(4)
        if (strLen < 0 || 8 + strLen > bytes.size) return@memScoped null
        bytes.decodeToString(8, 8 + strLen)
    }
}
