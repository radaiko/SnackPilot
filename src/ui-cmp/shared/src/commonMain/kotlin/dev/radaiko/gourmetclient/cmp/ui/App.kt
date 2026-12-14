package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import dev.radaiko.gourmetclient.cmp.core.AppBridge
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView

/**
 * App root: the login screen until the Gourmet session is up, the menus screen after it.
 *
 * Every action re-reads the model instead of patching local copies — the model owns state, the
 * shell renders it. The success notice is local because v1 shows it once, as an alert.
 */
@Composable
fun App(
    bridge: AppBridge,
    modifier: Modifier = Modifier,
) {
    var login: LoginView by remember { mutableStateOf(bridge.loginView()) }
    var menus: MenusView by remember { mutableStateOf(bridge.menusView()) }
    var notice: String? by remember { mutableStateOf(null) }
    var failure: String? by remember { mutableStateOf(null) }

    fun refresh() {
        login = bridge.loginView()
        menus = bridge.menusView()
    }

    MaterialTheme {
        if (!login.authenticated) {
            LoginScreen(
                view = login.copy(errorText = login.errorText ?: failure),
                notice = notice,
                modifier = modifier,
                onSave = { username, password ->
                    failure = null
                    notice = null
                    runCatching {
                        bridge.login(username, password)
                        // §3.5: success answers with this exact copy.
                        notice = "Kantine-Zugangsdaten sicher gespeichert"
                    }.onFailure { failure = it.message }
                    refresh()
                },
                onLogout = {
                    runCatching { bridge.logout() }.onFailure { failure = it.message }
                    notice = null
                    refresh()
                },
            )
        } else {
            MenuScreen(
                view = menus.copy(error = menus.error ?: failure),
                modifier = modifier,
                onSelectDay = { day ->
                    bridge.selectDay(day)
                    refresh()
                },
                onToggleItem = { dish ->
                    runCatching { bridge.toggle(dish.id, dish.day) }
                        .onFailure { failure = it.message }
                    refresh()
                },
                onSubmit = {
                    runCatching { bridge.submit() }.onFailure { failure = it.message }
                    refresh()
                },
            )
        }
    }
}
