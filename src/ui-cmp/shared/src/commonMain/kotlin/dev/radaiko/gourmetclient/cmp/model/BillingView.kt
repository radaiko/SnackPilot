package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** A Gourmet bill's item row (`04-ui-ux.md` §4.7). */
@Serializable
data class BillingLine(
    val count: Long = 0,
    val description: String = "",
    @SerialName("total_label") val totalLabel: String = "",
)

/** One Abrechnung card (`04-ui-ux.md` §4.7). */
@Serializable
data class BillingEntry(
    val id: String = "",
    @SerialName("date_label") val dateLabel: String = "",
    @SerialName("time_label") val timeLabel: String = "",
    val source: String = "",
    val description: String = "",
    @SerialName("amount_label") val amountLabel: String = "",
    val items: List<BillingLine> = emptyList(),
) {
    /** `Kantine` and `Automaten` are the two badges; they also pick the card's body variant. */
    val isGourmet: Boolean get() = source == "Kantine"
}

/** One month chip (§3.3 item 1). */
@Serializable
data class BillingMonth(
    val offset: Int = 0,
    val label: String = "",
)

/**
 * One month's already-computed Abrechnung content, so the pager can paint the neighbouring
 * months (from cache) while the finger is still moving.
 */
@Serializable
data class BillingPage(
    val offset: Int = 0,
    @SerialName("gesamt_label") val gesamtLabel: String = "",
    val belege: Long = 0,
    @SerialName("zuschuss_label") val zuschussLabel: String = "",
    @SerialName("show_zuschuss") val showZuschuss: Boolean = false,
    val entries: List<BillingEntry> = emptyList(),
)

/**
 * The Abrechnung tab (§3.3). Totals already respect the source filter and the subsidy column is
 * already gated, both in Rust — the shell prints them.
 */
@Serializable
data class BillingView(
    val authenticated: Boolean = false,
    val loading: Boolean = false,
    val error: String? = null,
    val months: List<BillingMonth> = emptyList(),
    @SerialName("selected_offset") val selectedOffset: Int = 0,
    /** `alle`, `kantine` or `automaten`. */
    val source: String = "alle",
    @SerialName("gesamt_label") val gesamtLabel: String = "",
    val belege: Long = 0,
    @SerialName("zuschuss_label") val zuschussLabel: String = "",
    @SerialName("show_zuschuss") val showZuschuss: Boolean = false,
    val entries: List<BillingEntry> = emptyList(),
    /** Every offered month's content, filled from the model/cache without network access. */
    val pages: List<BillingPage> = emptyList(),
)
