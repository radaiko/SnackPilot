package dev.radaiko.gourmetclient.cmp.core

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import com.google.android.gms.location.Geofence
import com.google.android.gms.location.GeofencingEvent

/**
 * Routes company-geofence Enter/Exit to the model (notifications-location §4). The receiver holds
 * no notification decision logic. When the broadcast starts a fresh process the bridge has not
 * been created yet; the event is logged and dropped, matching the shipping app's behaviour for a
 * process with no loaded bridge.
 */
class CompanyGeofenceReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val event = GeofencingEvent.fromIntent(intent) ?: return
        if (event.hasError()) return
        val entered = when (event.geofenceTransition) {
            Geofence.GEOFENCE_TRANSITION_ENTER -> true
            Geofence.GEOFENCE_TRANSITION_EXIT -> false
            else -> return
        }
        try {
            // A fresh process has no activity bridge yet; build a headless model over the same
            // storage so Enter/Exit still delivers the core's notification commands.
            CmpBackgroundSync.geofence(context.applicationContext, entered)
        } catch (e: Throwable) {
            Log.w(TAG, "geofence ${if (entered) "ENTER" else "EXIT"} dropped: ${e.message}")
        }
    }

    private companion object {
        const val TAG = "CmpGeofenceReceiver"
    }
}
