package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** The Einstellungen tab's row states (`04-ui-ux.md` §3.4). Hints come from Rust. */
@Serializable
data class SettingsView(
    @SerialName("gourmet_authenticated") val gourmetAuthenticated: Boolean = false,
    @SerialName("kantine_hint") val kantineHint: String = "",
    @SerialName("ventopay_authenticated") val ventopayAuthenticated: Boolean = false,
    @SerialName("automaten_hint") val automatenHint: String = "",
    /** `system`, `light` or `dark`. */
    val theme: String = "system",
    /** `System`, `Hell` or `Dunkel`. */
    @SerialName("theme_label") val themeLabel: String = "",
)
