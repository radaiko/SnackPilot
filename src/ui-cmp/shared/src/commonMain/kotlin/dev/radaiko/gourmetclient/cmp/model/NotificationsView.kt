package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class ReminderChip(
    val label: String = "",
    val hour: Int = 0,
    val minute: Int = 0,
    val selected: Boolean = false,
)

@Serializable
data class Alert(
    val title: String = "",
    val message: String = "",
)

/**
 * Benachrichtigungen (`04-ui-ux.md` §3.8, `01-screen-map.md` §8): the reminder, the location
 * switch and the diagnostic log. The model owns the states and the status text; the screen only
 * lays them out.
 */
@Serializable
data class NotificationsView(
    @SerialName("reminder_enabled") val reminderEnabled: Boolean = false,
    @SerialName("reminder_time") val reminderTime: String = "",
    val times: List<ReminderChip> = emptyList(),
    @SerialName("location_busy") val locationBusy: Boolean = false,
    @SerialName("company_location_set") val companyLocationSet: Boolean = false,
    @SerialName("log_active") val logActive: Boolean = false,
    @SerialName("log_expired") val logExpired: Boolean = false,
    @SerialName("log_status") val logStatus: String = "",
    val alert: Alert? = null,
)
