package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * One Bestellungen card (`04-ui-ux.md` §4.6). `dateLabel` is formatted in Rust; `cutoff` says the
 * cancellation window closed for this order's day, so the shell never re-derives the rule.
 */
@Serializable
data class OrderEntry(
    @SerialName("position_id") val positionId: String = "",
    val title: String = "",
    val subtitle: String = "",
    val approved: Boolean = false,
    @SerialName("date_label") val dateLabel: String = "",
    val cutoff: Boolean = false,
)

/** The Bestellungen tab (`04-ui-ux.md` §3.2). Both segments are always present. */
@Serializable
data class OrdersView(
    val authenticated: Boolean = false,
    val loading: Boolean = false,
    val error: String? = null,
    val upcoming: List<OrderEntry> = emptyList(),
    val past: List<OrderEntry> = emptyList(),
    @SerialName("unconfirmed_banner") val unconfirmedBanner: String? = null,
    @SerialName("past_selected") val pastSelected: Boolean = false,
    val cancelling: String? = null,
) {
    fun segmentOrders(): List<OrderEntry> = if (pastSelected) past else upcoming
}
