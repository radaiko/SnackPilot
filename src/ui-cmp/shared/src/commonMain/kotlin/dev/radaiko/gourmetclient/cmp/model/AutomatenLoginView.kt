package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * The Automaten login screen's data (`04-ui-ux.md` §3.6). Same shape as the Kantine form minus
 * the username: the Ventopay store keeps no user info, so the session line is a fixed copy.
 */
@Serializable
data class AutomatenLoginView(
    val authenticated: Boolean = false,
    @SerialName("saved_username") val savedUsername: String = "",
    @SerialName("saved_password") val savedPassword: String = "",
    val busy: Boolean = false,
    @SerialName("error_text") val errorText: String? = null,
) {
    /** The shared form's data, since §3.6 renders §3.5's layout unchanged. */
    fun asLoginView(): LoginView = LoginView(
        authenticated = authenticated,
        // Ventopay shows no username; an empty one is what the session section must not print.
        username = "",
        savedUsername = savedUsername,
        savedPassword = savedPassword,
        demoMode = false,
        busy = busy,
        errorText = errorText,
    )
}
