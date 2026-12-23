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
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.provider.Settings
import android.net.Uri
import android.os.Build
import android.os.Looper
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import com.google.android.gms.location.Geofence
import com.google.android.gms.location.GeofencingClient
import com.google.android.gms.location.GeofencingRequest
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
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
 * - Credentials (REQ-PLT-01) reproduce the v1/Expo `SecureStore` on-disk format exactly: the
 *   `SecureStore` SharedPreferences file with `key_v1-<slot>` entries holding an AES-256-GCM JSON
 *   envelope, keyed by the AndroidKeyStore alias `AES/GCM/NoPadding:key_v1:keystoreUnauthenticated`.
 *   Because the app ships under the same package and signature, an in-place update reads the
 *   credentials v1 and the gpui app left behind.
 * - Notifications (05-platform-services §3, §5.3) mirror the shipping channel ids, names,
 *   importance and vibration, the doze-safe alarm choice and the POST_NOTIFICATIONS gate. The
 *   wire form matches the shipping Rust bridge: kind 0 FireNow, 1 ScheduleAt, 2 CancelPending.
 */
class AndroidHostPlatform(context: Context, private val activity: Activity? = null) : HostPlatform {
    private val app = context.applicationContext
    private val prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private val manager = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    private val geofencing: GeofencingClient = LocationServices.getGeofencingClient(app)
    private val fused = LocationServices.getFusedLocationProviderClient(app)

    @Volatile
    private var geofenceActive = false

    // `createIfNeeded` before the channel existed is API 26+; minSdk is 29, so no guard.
    init {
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
                .setUserAuthenticationRequired(false)
                .build()
        )
        return gen.generateKey()
    }

    private fun entryKey(key: String) = "$KEYSTORE_SUFFIX_ALIAS-$key"

    override fun getCredential(key: String): String? {
        val raw = prefs.getString(entryKey(key), null) ?: return null
        return try {
            val json = JSONObject(raw)
            val ct = Base64.decode(json.getString("ct"), Base64.NO_WRAP)
            val iv = Base64.decode(json.getString("iv"), Base64.NO_WRAP)
            val tlen = json.optInt("tlen", 128)
            if (tlen < 96) return null // v1's reject rule
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(tlen, iv))
            String(cipher.doFinal(ct), Charsets.UTF_8)
        } catch (_: Exception) {
            null
        }
    }

    override fun saveCredential(key: String, value: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val ct = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val json = JSONObject().apply {
            put("ct", Base64.encodeToString(ct, Base64.NO_WRAP))
            put("iv", Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
            put("tlen", 128)
            put("scheme", "aes")
            put("usesKeystoreSuffix", true)
            put("keystoreAlias", KEYSTORE_SUFFIX_ALIAS)
            put("requireAuthentication", false)
        }
        prefs.edit().putString(entryKey(key), json.toString()).apply()
    }

    override fun clearCredential(key: String) {
        prefs.edit().remove(entryKey(key)).apply()
    }

    // ---- location and geofence (REQ-PLT-03, REQ-PLT-04) ----

    private fun granted(permission: String): Boolean =
        app.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    /** Runs one permission dialog from the host's worker thread and waits for the answer. */
    private fun askBlocking(act: Activity, permissions: Array<String>): Boolean {
        val req = PermissionRequest
        if (req.pending.get() != null) return false
        val latch = CountDownLatch(1)
        req.pending.set(latch)
        act.runOnUiThread { act.requestPermissions(permissions, REQ_CODE) }
        val answered = latch.await(120, TimeUnit.SECONDS)
        req.pending.set(null)
        return answered
    }

    override fun requestLocationAuthorisation(): Boolean {
        val fine = granted(Manifest.permission.ACCESS_FINE_LOCATION)
        val needsBackground = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            !granted(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
        if (fine && !needsBackground) return true
        val act = activity ?: return false
        if (!fine) {
            if (!askBlocking(act, arrayOf(
                    Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION,
                ))) return false
            if (!granted(Manifest.permission.ACCESS_FINE_LOCATION)) return false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            !granted(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
        ) {
            // Android only shows the "Allow all the time" dialog after foreground access exists.
            if (!askBlocking(act, arrayOf(Manifest.permission.ACCESS_BACKGROUND_LOCATION))) {
                return false
            }
        }
        return granted(Manifest.permission.ACCESS_FINE_LOCATION) &&
            (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q ||
                granted(Manifest.permission.ACCESS_BACKGROUND_LOCATION))
    }

    override fun currentLocation(): String {
        if (!granted(Manifest.permission.ACCESS_FINE_LOCATION)) return ""
        val latch = CountDownLatch(1)
        val result = AtomicReference<String>("")
        try {
            fused.getCurrentLocation(Priority.PRIORITY_HIGH_ACCURACY, null)
                .addOnSuccessListener { location ->
                    if (location != null) {
                        result.set("${location.latitude},${location.longitude}")
                    }
                    latch.countDown()
                }
                .addOnFailureListener { latch.countDown() }
        } catch (_: SecurityException) {
            return ""
        }
        if (!latch.await(30, TimeUnit.SECONDS)) return ""
        return result.get()
    }

    override fun startGeofence(
        latitude: Double,
        longitude: Double,
        triggerOnEntry: Boolean,
    ): Boolean {
        val geofence = Geofence.Builder()
            .setRequestId(GEOFENCE_ID)
            .setCircularRegion(latitude, longitude, GEOFENCE_RADIUS_M)
            .setExpirationDuration(Geofence.NEVER_EXPIRE)
            .setTransitionTypes(
                Geofence.GEOFENCE_TRANSITION_ENTER or Geofence.GEOFENCE_TRANSITION_EXIT
            )
            .build()
        val request = GeofencingRequest.Builder()
            .setInitialTrigger(if (triggerOnEntry) GeofencingRequest.INITIAL_TRIGGER_ENTER else 0)
            .addGeofence(geofence)
            .build()
        val pendingIntent = PendingIntent.getBroadcast(
            app,
            0,
            Intent(app, CompanyGeofenceReceiver::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
        )
        val latch = CountDownLatch(1)
        val armed = AtomicReference(false)
        geofencing.addGeofences(request, pendingIntent)
            .addOnSuccessListener {
                armed.set(true)
                geofenceActive = true
                latch.countDown()
            }
            .addOnFailureListener { latch.countDown() }
        if (!latch.await(20, TimeUnit.SECONDS)) return false
        return armed.get()
    }

    override fun stopGeofence() {
        val latch = CountDownLatch(1)
        geofencing.removeGeofences(listOf(GEOFENCE_ID))
            .addOnSuccessListener { latch.countDown() }
            .addOnFailureListener { latch.countDown() }
        latch.await(10, TimeUnit.SECONDS)
        geofenceActive = false
    }

    override fun isGeofenceMonitoring(): Boolean = geofenceActive

    // ---- system (REQ-PLT-05) ----

    override fun composeEmail(to: String, subject: String, body: String) {
        val intent = Intent(Intent.ACTION_SENDTO).apply {
            data = Uri.parse("mailto:")
            putExtra(Intent.EXTRA_EMAIL, arrayOf(to))
            putExtra(Intent.EXTRA_SUBJECT, subject)
            putExtra(Intent.EXTRA_TEXT, body)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        app.startActivity(intent)
    }

    override fun openAppSettings() {
        val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
            data = Uri.fromParts("package", app.packageName, null)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        app.startActivity(intent)
    }

    override fun registerBackgroundSync() {
        CmpBackgroundSync.schedule(app)
    }

    // ---- analytics (self-hosted Aptabase, anonymous, fire-and-forget) ----

    /** Same app key and host as the shipping app; the key ships in the binary, never a secret. */
    private val analyticsSessionId: String by lazy {
        val epochSeconds = System.currentTimeMillis() / 1000
        val random = (0..99_999_999).random().toString().padStart(8, '0')
        "$epochSeconds$random"
    }

    override fun track(event: String, propsJson: String) {
        if (event.isEmpty()) return
        val context = app.applicationContext
        val systemProps = JSONObject().apply {
            put("locale", Locale.getDefault().toLanguageTag())
            put("osName", "Android")
            put("osVersion", Build.VERSION.RELEASE ?: "")
            put("deviceModel", Build.MODEL ?: "")
            put(
                "isDebug",
                (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0,
            )
            put(
                "appVersion",
                context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "0",
            )
            put("sdkVersion", "snackpilot-cmp@1.0.0")
        }
        val props = try {
            JSONObject(propsJson)
        } catch (_: Throwable) {
            JSONObject()
        }
        val body = JSONArray().put(
            JSONObject().apply {
                put("timestamp", isoUtcNow())
                put("sessionId", analyticsSessionId)
                put("eventName", event)
                put("systemProps", systemProps)
                put("props", props)
            }
        ).toString()
        Thread {
            var connection: HttpURLConnection? = null
            try {
                connection = URL("https://hetzner-server-1.ibex-dory.ts.net/api/v0/events")
                    .openConnection() as HttpURLConnection
                connection.requestMethod = "POST"
                connection.connectTimeout = 5000
                connection.readTimeout = 5000
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", "application/json")
                connection.setRequestProperty("App-Key", "A-SH-1116712922")
                connection.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                connection.responseCode
            } catch (_: Throwable) {
                // Analytics is strictly fire-and-forget and must never block or crash the app.
            } finally {
                connection?.disconnect()
            }
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun isoUtcNow(): String =
        SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.US).apply {
            timeZone = TimeZone.getTimeZone("UTC")
        }.format(Date())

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
            else -> throw IllegalArgumentException("unknown notification kind $kind")
        }
    }

    private companion object {
        const val PREFS = "SecureStore"
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        // Expo SecureStore's two aliases: the envelope's `keystoreAlias` / entry-key prefix, and
        // the AndroidKeyStore entry that actually holds the AES key.
        const val KEYSTORE_SUFFIX_ALIAS = "key_v1"
        const val ALIAS = "AES/GCM/NoPadding:key_v1:keystoreUnauthenticated"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val GEOFENCE_ID = "company"
        const val GEOFENCE_RADIUS_M = 500f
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
    // The tap target is the launcher entry, with the screen the reminder is about; under
    // launchMode=singleTask the activity receives it through onNewIntent. No launcher intent
    // means no tap target, so drop the notification instead of posting a dead one.
    val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    if (!screen.isNullOrEmpty()) launch.putExtra("snackpilot.screen", screen)
    val pending = PendingIntent.getActivity(
        context,
        id.hashCode(),
        launch,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val notification = Builder(context, channel)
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
