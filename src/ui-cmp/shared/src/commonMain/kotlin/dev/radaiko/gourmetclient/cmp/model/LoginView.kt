package dev.radaiko.gourmetclient.cmp.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * The Kantine login screen's data (`04-ui-ux.md` §3.5), built by the Rust model.
 *
 * `savedUsername`/`savedPassword` exist because v1 saves credentials before it validates them and
 * re-opens the form pre-filled: a failed attempt leaves the *entered* pair stored, so the screen
 * must read them back from the model rather than keep its own copy.
 */
@Serializable
data class LoginView(
    val authenticated: Boolean = false,
    val username: String = "",
    @SerialName("saved_username") val savedUsername: String = "",
    @SerialName("saved_password") val savedPassword: String = "",
    @SerialName("demo_mode") val demoMode: Boolean = false,
    val busy: Boolean = false,
    @SerialName("error_text") val errorText: String? = null,
)
