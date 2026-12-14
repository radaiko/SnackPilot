package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** One selectable palette on the Darstellung screen (`01-screen-map.md` §7). */
@Serializable
data class Palette(
    val id: String = "",
    val label: String = "",
    val background: String = "",
    val surface: String = "",
    val border: String = "",
    @SerialName("border_strong") val borderStrong: String = "",
    val text: String = "",
    val accent: String = "",
    @SerialName("accent_surface") val accentSurface: String = "",
    @SerialName("on_accent") val onAccent: String = "",
    @SerialName("surface_alt") val surfaceAlt: String = "",
    @SerialName("text_secondary") val textSecondary: String = "",
    @SerialName("text_tertiary") val textTertiary: String = "",
    val selected: Boolean = false,
)

/**
 * The Darstellung screen (`01-screen-map.md` §7): the theme choice, both preset lists and the
 * resolved palettes the app paints with. The model picks the presets; Compose only resolves
 * `system` against the OS appearance.
 */
@Serializable
data class AppearanceView(
    /** `system`, `light` or `dark`. */
    val theme: String = "system",
    @SerialName("theme_label") val themeLabel: String = "System",
    @SerialName("light_theme") val lightTheme: String = "",
    @SerialName("dark_theme") val darkTheme: String = "",
    val light: List<Palette> = emptyList(),
    val dark: List<Palette> = emptyList(),
    @SerialName("palette_light") val paletteLight: Palette = Palette(),
    @SerialName("palette_dark") val paletteDark: Palette = Palette(),
)
