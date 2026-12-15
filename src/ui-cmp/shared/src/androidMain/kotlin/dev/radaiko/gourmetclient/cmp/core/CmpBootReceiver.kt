package dev.radaiko.gourmetclient.cmp.core

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Re-arms the reminder pipeline after a reboot (notifications-location §3, §9.3): Android drops
 * AlarmManager alarms and periodic work when the device restarts.
 */
class CmpBootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED &&
            intent.action != "android.intent.action.QUICKBOOT_POWERON"
        ) {
            return
        }
        CmpBackgroundSync.schedule(context)
        CmpBackgroundSync.scheduleNow(context)
    }
}
