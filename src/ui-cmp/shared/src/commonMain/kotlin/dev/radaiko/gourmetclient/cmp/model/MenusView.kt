package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * The menus view, decoded from the bridge's JSON. The bridge owns every decision embedded here —
 * which days exist, which dishes are pending, whether the day is past its cutoff — so the shell
 * renders and reports taps, nothing more.
 *
 * `ignoreUnknownKeys` in the decoder: the bridge may grow fields, and a shell that crashes on a
 * new one would break on a version skew it could have survived.
 */
@Serializable
data class MenusView(
    val items: List<MenuDish> = emptyList(),
    @SerialName("available_dates") val availableDates: List<String> = emptyList(),
    @SerialName("selected_day") val selectedDay: String? = null,
    @SerialName("demo_mode") val demoMode: Boolean = false,
    val busy: Boolean = false,
    val error: String? = null,
    @SerialName("cutoff_selected") val cutoffSelected: Boolean = false,
    @SerialName("order_progress") val orderProgress: String? = null,
    @SerialName("pending_count") val pendingCount: Int = 0,
    /** v1 action-button label, built by the model (`03-features/menus.md` §6.4). */
    @SerialName("fab_label") val fabLabel: String = "",
    /** False until the first snapshot arrives, so an empty menu is not mistaken for "nothing". */
    val loaded: Boolean = false,
) {
    /** Dishes of one day, in the core's order (category rank, not alphabetical). */
    fun dishesFor(day: String): List<MenuDish> = items.filter { it.day == day }
}

@Serializable
data class MenuDish(
    val id: String,
    val day: String,
    val title: String,
    val subtitle: String,
    val allergens: List<String> = emptyList(),
    val available: Boolean = true,
    val ordered: Boolean = false,
    /** Enum variant name (`Menu1`, `SoupAndSalad`) — stable, unlike the label. */
    val category: String = "",
    /** The core's user-visible heading (`MENÜ I`), printed verbatim. */
    @SerialName("category_label") val categoryLabel: String = "",
    /** Already formatted by the core in `de-AT` (`6,00 €`). */
    val price: String = "",
    val pending: Boolean = false,
)
