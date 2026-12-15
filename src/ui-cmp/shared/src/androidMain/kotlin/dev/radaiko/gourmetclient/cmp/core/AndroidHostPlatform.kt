package dev.radaiko.gourmetclient.cmp.core

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.Notification.Builder
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import uniffi.snackpilot_cmp_bridge.BridgeException
import uniffi.snackpilot_cmp_bridge.HostPlatform
import java.security.KeyStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The Android shell's host services (`HostPlatform`):
 *
 * - Credentials (REQ-PLT-01) use AES-GCM with a non-exportable Android Keystore key; only
 *   ciphertext (`iv || crypt`) reaches SharedPreferences. Same four slot names as shipping.
 * - Notifications (05-platform-services §3, §5.3) mirror the shipping channel ids, names,
 *   importance and vibration, the doze-safe alarm choice and the POST_NOTIFICATIONS gate. The
 *   wire form matches the shipping Rust bridge: kind 0 FireNow, 1 ScheduleAt, 2 CancelPending.
 */
class AndroidHostPlatform(context: Context, private val activity: Activity? = null) : HostPlatform {
    private val app = context.applicationContext
    private val prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private val manager = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    init {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_ORDER_REMINDERS,
                    CHANNEL_ORDER_REMINDERS_NAME,
                    NotificationManager.IMPORTANCE_HIGH,
                ).apply { vibrationPattern = longArrayOf(0, 250, 250, 250) }
            )
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_MENU_UPDATES,
                    CHANNEL_MENU_UPDATES_NAME,
                    NotificationManager.IMPORTANCE_DEFAULT,
                )
            )
        }
    }

    // ---- credentials ----

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (ks.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        gen.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    override fun getCredential(key: String): String? {
        val blob = prefs.getString(key, null) ?: return null
        val bytes = Base64.decode(blob, Base64.NO_WRAP)
        if (bytes.size <= IV_BYTES) return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES))
        return String(cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES), Charsets.UTF_8)
    }

    override fun saveCredential(key: String, value: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val crypt = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        prefs.edit().putString(key, Base64.encodeToString(cipher.iv + crypt, Base64.NO_WRAP)).commit()
    }

    override fun clearCredential(key: String) {
        prefs.edit().remove(key).commit()
    }

    // ---- notifications ----

    override fun supportsNotifications(): Boolean = true

    private fun granted(): Boolean =
        Build.VERSION.SDK_INT < 33 ||
            app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED

    override fun requestNotificationPermission(): Boolean {
        if (granted()) return true
        val act = activity ?: return false
        val req = PermissionRequest
        // Already being asked: answer from the standing grant instead of stacking dialogs.
        if (req.pending.get() != null) return granted()
        val onMain = Looper.myLooper() == Looper.getMainLooper()
        if (onMain) {
            act.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_CODE)
            return granted()
        }
        val latch = CountDownLatch(1)
        req.pending.set(latch)
        act.runOnUiThread {
            act.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_CODE)
        }
        val answered = latch.await(120, TimeUnit.SECONDS)
        req.pending.set(null)
        return answered && granted()
    }

    override fun notify(
        kind: UByte,
        id: String,
        title: String,
        body: String,
        channelId: String,
        fireAtEpochMs: Long,
        screen: String,
    ) {
        when (kind.toInt()) {
            KIND_FIRE_NOW ->
                deliver(app, id, title, body, channelId.ifEmpty { null }, screen.ifEmpty { null })
            KIND_SCHEDULE_AT ->
                schedule(app, id, title, body, channelId.ifEmpty { null }, fireAtEpochMs, screen.ifEmpty { null })
            KIND_CANCEL_PENDING -> {
                manager.cancel(id.hashCode())
                alarmPendingIntent(app, id)?.let {
                    (app.getSystemService(Context.ALARM_SERVICE) as AlarmManager).cancel(it)
                }
            }
            else -> throw BridgeException("unknown notification kind $kind")
        }
    }

    private companion object {
        const val PREFS = "snackpilot_cmp_credentials"
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "snackpilot_cmp_credentials_key"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        const val TAG_BITS = 128
    }

    object PermissionRequest {
        val pending = AtomicReference<CountDownLatch?>(null)

        /** Called from the Activity's `onRequestPermissionsResult` for [REQ_CODE]. */
        fun resolve(requestCode: Int, grantResults: IntArray) {
            if (requestCode != REQ_CODE) return
            pending.get()?.countDown()
        }
    }
}

internal const val REQ_CODE = 4107

internal const val CHANNEL_ORDER_REMINDERS = "order-reminders"
internal const val CHANNEL_MENU_UPDATES = "menu-updates"
internal const val CHANNEL_ORDER_REMINDERS_NAME = "Bestellungs-Erinnerungen"
internal const val CHANNEL_MENU_UPDATES_NAME = "Neue Menüs"
internal const val KIND_FIRE_NOW = 0
internal const val KIND_SCHEDULE_AT = 1
internal const val KIND_CANCEL_PENDING = 2

internal fun notificationsAllowed(context: Context): Boolean =
    Build.VERSION.SDK_INT < 33 ||
        context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
        PackageManager.PERMISSION_GRANTED

internal fun deliver(
    context: Context,
    id: String,
    title: String,
    body: String,
    channelId: String?,
    screen: String?,
) {
    if (!notificationsAllowed(context)) return
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val channel = channelId ?: CHANNEL_MENU_UPDATES
    val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: Intent()
    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    if (!screen.isNullOrEmpty()) launch.putExtra("snackpilot.screen", screen)
    val pending = PendingIntent.getActivity(
        context,
        id.hashCode(),
        launch,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        Builder(context, channel)
    } else {
        @Suppress("DEPRECATION")
        Builder(context).setPriority(NotificationManager.IMPORTANCE_HIGH)
    }
    val notification = builder
        .setSmallIcon(android.R.drawable.ic_dialog_info)
        .setContentTitle(title)
        .setContentText(body)
        .setStyle(android.app.Notification.BigTextStyle().bigText(body))
        .setContentIntent(pending)
        .setAutoCancel(true)
        .build()
    manager.notify(id.hashCode(), notification)
}

private fun schedule(
    context: Context,
    id: String,
    title: String,
    body: String,
    channelId: String?,
    fireAtEpochMs: Long,
    screen: String?,
) {
    val intent = Intent(context, SnackPilotAlarmReceiver::class.java).apply {
        putExtra(EXTRA_ID, id)
        putExtra(EXTRA_TITLE, title)
        putExtra(EXTRA_BODY, body)
        putExtra(EXTRA_CHANNEL, channelId)
        putExtra(EXTRA_SCREEN, screen)
    }
    val pending = PendingIntent.getBroadcast(
        context,
        id.hashCode(),
        intent,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val am = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
    val canExact = Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()
    if (canExact) {
        am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, fireAtEpochMs, pending)
    } else {
        am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, fireAtEpochMs, pending)
    }
}

private fun alarmPendingIntent(context: Context, id: String): PendingIntent? {
    val intent = Intent(context, SnackPilotAlarmReceiver::class.java)
    return PendingIntent.getBroadcast(
        context,
        id.hashCode(),
        intent,
        PendingIntent.FLAG_NO_CREATE or PendingIntent.FLAG_IMMUTABLE,
    )
}

private const val EXTRA_ID = "id"
private const val EXTRA_TITLE = "title"
private const val EXTRA_BODY = "body"
private const val EXTRA_CHANNEL = "channel"
private const val EXTRA_SCREEN = "screen"

/** Fires a scheduled notification when its AlarmManager alarm goes off. Registered in the app
 * manifest (`exported=false`, explicit broadcast only). */
class SnackPilotAlarmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.getStringExtra(EXTRA_ID) ?: return
        deliver(
            context,
            id,
            intent.getStringExtra(EXTRA_TITLE).orEmpty(),
            intent.getStringExtra(EXTRA_BODY).orEmpty(),
            intent.getStringExtra(EXTRA_CHANNEL),
            intent.getStringExtra(EXTRA_SCREEN),
        )
    }
}
