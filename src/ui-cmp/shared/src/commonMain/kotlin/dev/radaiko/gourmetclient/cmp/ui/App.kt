package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import dev.radaiko.gourmetclient.cmp.core.AppBridge
import dev.radaiko.gourmetclient.cmp.model.MenusView

/**
 * App root for the port's first stage: the menus screen, driven by the real model.
 *
 * `demoLogin` exists because the login screen is not ported yet — the host asks for a demo
 * session so the menus screen can be validated end to end. It goes away with the login port;
 * nothing else in this file assumes demo mode.
 */
@Composable
fun App(
    bridge: AppBridge,
    demoLogin: Boolean,
    modifier: Modifier = Modifier,
) {
    var view: MenusView by remember { mutableStateOf(bridge.menusView()) }
    var failure: String? by remember { mutableStateOf(null) }

    fun refresh() {
        view = bridge.menusView()
    }

    LaunchedEffect(demoLogin) {
        if (demoLogin) {
            runCatching { bridge.login("demo", "demo1234!") }
                .onFailure { failure = it.message }
            refresh()
        }
    }

    MaterialTheme {
        MenuScreen(
            view = view.copy(error = view.error ?: failure),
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
