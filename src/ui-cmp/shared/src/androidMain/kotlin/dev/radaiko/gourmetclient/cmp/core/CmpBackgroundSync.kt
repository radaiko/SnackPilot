package dev.radaiko.gourmetclient.cmp.core

import android.content.Context
import android.util.Log
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import uniffi.snackpilot_cmp_bridge.Bridge
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * The OS background half of the notification pipeline (notifications-daily-reminder §2,
 * notifications-location §3): a 15-minute WorkManager task that re-evaluates the reminders from
 * the cached orders and runs the new-menu check. The decision stays in the Rust model; this only
 * builds a headless model over the same storage directory and calls it. It also handles a
 * geofence broadcast that starts a fresh process, where the activity's bridge does not exist.
 */
object CmpBackgroundSync {
    private const val PERIODIC = "snackpilot-background-sync"
    private const val ONCE = "snackpilot-background-sync-once"
    private const val TAG = "SnackpilotBackgroundSync"

    // Same directory the gpui app and v1 used, so the upgrade keeps session and caches.
    fun storageDir(context: Context): String =
        File(context.filesDir, "snackpilot").apply { mkdirs() }.absolutePath

    private fun headlessBridge(context: Context): Bridge =
        Bridge.newWithCredentials(
            storageDir(context.applicationContext),
            AndroidHostPlatform(context.applicationContext),
        )

    fun schedule(context: Context) {
        val request =
            PeriodicWorkRequestBuilder<CmpBackgroundSyncWorker>(15, TimeUnit.MINUTES).build()
        WorkManager.getInstance(context.applicationContext)
            .enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    /** Run once right now — the boot path, where alarms did not survive. */
    fun scheduleNow(context: Context) {
        WorkManager.getInstance(context.applicationContext).enqueueUniqueWork(
            ONCE,
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<CmpBackgroundSyncWorker>().build(),
        )
    }

    fun tick(context: Context) {
        val bridge = headlessBridge(context)
        try {
            bridge.runBackgroundChecks()
        } finally {
            bridge.close()
        }
    }

    fun geofence(context: Context, inside: Boolean) {
        val bridge = headlessBridge(context)
        try {
            bridge.onGeofenceEvent(inside)
        } finally {
            bridge.close()
        }
    }
}

/** WorkManager entry point; the work itself is the Rust model's. */
class CmpBackgroundSyncWorker(context: Context, params: WorkerParameters) :
    Worker(context, params) {
    override fun doWork(): Result = try {
        CmpBackgroundSync.tick(applicationContext)
        Result.success()
    } catch (e: Throwable) {
        Log.w(TAG, "background tick failed", e)
        Result.failure()
    }
}
