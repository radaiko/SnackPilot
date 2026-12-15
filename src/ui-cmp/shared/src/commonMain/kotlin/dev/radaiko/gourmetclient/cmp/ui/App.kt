package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.radaiko.gourmetclient.cmp.core.AppBridge
import dev.radaiko.gourmetclient.cmp.model.AppearanceView
import dev.radaiko.gourmetclient.cmp.model.AutomatenLoginView
import dev.radaiko.gourmetclient.cmp.model.NotificationsView
import dev.radaiko.gourmetclient.cmp.model.BillingView
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView
import dev.radaiko.gourmetclient.cmp.model.OrdersView
import dev.radaiko.gourmetclient.cmp.model.SettingsView

/**
 * App root: the Kantine login until the Gourmet session is up, then the four tabs and the screens
 * they push (`04-ui-ux.md` §2, §3).
 *
 * Every action re-reads the model instead of patching local copies — the model owns state, the
 * shell renders it. The success notice is local because v1 shows it once, as an alert.
 *
 * Refresh follows §3.1/§3.2: entering a tab runs that tab's pipeline, which the model exposes as
 * `refreshMenus`/`refreshOrders`.
 */
@Composable
fun App(
    bridge: AppBridge,
    modifier: Modifier = Modifier,
) {
    var login: LoginView by remember { mutableStateOf(bridge.loginView()) }
    var menus: MenusView by remember { mutableStateOf(bridge.menusView()) }
    var orders: OrdersView by remember { mutableStateOf(bridge.ordersView()) }
    var billing: BillingView by remember { mutableStateOf(bridge.billingView()) }
    var settings: SettingsView by remember { mutableStateOf(bridge.settingsView()) }
    var appearance: AppearanceView by remember { mutableStateOf(bridge.appearanceView()) }
    var automaten: AutomatenLoginView by remember { mutableStateOf(bridge.automatenLoginView()) }
    var notifications: NotificationsView by remember { mutableStateOf(bridge.notificationsView()) }
    var tab: Tab by remember { mutableStateOf(Tab.Menus) }
    var route: SettingsRoute? by remember { mutableStateOf(null) }
    var notice: String? by remember { mutableStateOf(null) }
    var automatenNotice: String? by remember { mutableStateOf(null) }
    var failure: String? by remember { mutableStateOf(null) }
    val scope = rememberCoroutineScope()

    fun refresh() {
        login = bridge.loginView()
        menus = bridge.menusView()
        orders = bridge.ordersView()
        billing = bridge.billingView()
        settings = bridge.settingsView()
        automaten = bridge.automatenLoginView()
        appearance = bridge.appearanceView()
        notifications = bridge.notificationsView()
    }

    // The deferred launch half (saved-credentials auto-login, broadcast, permission, geofence)
    // runs off the UI thread in the model; refresh as it settles so a restored session replaces
    // the login form and cached data fills in.
    LaunchedEffect(bridge) {
        while (true) {
            refresh()
            // A tapped notification stores its screen in the bridge (host delegate / intent);
            // apply it once the model is up, including a tap that cold-started the process.
            val pendingScreen = bridge.takePendingScreen()
            if (pendingScreen.isNotEmpty()) {
                tab = when (bridge.openScreen(pendingScreen)) {
                    "orders" -> Tab.Orders
                    "billing" -> Tab.Billing
                    "settings" -> Tab.Settings
                    else -> Tab.Menus
                }
                route = null
                refresh()
            }
            delay(200)
        }
    }

    // Darstellung (`01-screen-map.md` §7): the model owns the preference and the two presets;
    // Compose only resolves "system" against the OS appearance and paints the model's palette.
    val dark = when (appearance.theme) {
        "dark" -> true
        "light" -> false
        else -> isSystemInDarkTheme()
    }
    val palette = if (dark) appearance.paletteDark else appearance.paletteLight
    val base = if (dark) darkColorScheme() else lightColorScheme()
    val scheme = if (palette.accent.isEmpty()) base else base.copy(
        primary = colorFromHex(palette.accent),
        onPrimary = colorFromHex(palette.onAccent),
        primaryContainer = colorFromHex(palette.accentSurface),
        onPrimaryContainer = colorFromHex(palette.text),
        background = colorFromHex(palette.background),
        onBackground = colorFromHex(palette.text),
        surface = colorFromHex(palette.surface),
        onSurface = colorFromHex(palette.text),
        surfaceVariant = colorFromHex(palette.surfaceAlt),
        onSurfaceVariant = colorFromHex(palette.textSecondary),
        outline = colorFromHex(palette.borderStrong),
        outlineVariant = colorFromHex(palette.border),
    )

    MaterialTheme(colorScheme = scheme) {
        // The surface fills the window so the band under the status bar and the home indicator
        // takes the theme's background too; only the content is inset.
        Surface(color = MaterialTheme.colorScheme.background, modifier = Modifier.fillMaxSize()) {
        // The screens sit under the status bar by design (§3: no nav header), so the inset is
        // applied once here: safe drawing covers the status bar, the home indicator, the Android
        // navigation bar and any display cutout / punch hole.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .testTag("app-content"),
        ) {
            fun signIn(username: String, password: String) {
                failure = null
                notice = null
                runCatching {
                    bridge.login(username, password)
                    // §3.5: success answers with this exact copy.
                    notice = "Kantine-Zugangsdaten sicher gespeichert"
                }.onFailure { failure = it.message }
                refresh()
            }

            fun signOut() {
                runCatching { bridge.logout() }.onFailure { failure = it.message }
                notice = null
                refresh()
            }

            if (!login.authenticated && route == null) {
                LoginScreen(
                    view = login.copy(errorText = login.errorText ?: failure),
                    notice = notice,
                    modifier = modifier,
                    onSave = { username, password -> signIn(username, password) },
                    onLogout = { signOut() },
                )
            } else if (route != null) {
                // A pushed screen covers the tabs, as v1's stack does.
                val open = route!!
                when (open) {
                    SettingsRoute.Kantine -> LoginScreen(
                        view = login.copy(errorText = login.errorText ?: failure),
                        notice = notice,
                        modifier = modifier,
                        onSave = { username, password -> signIn(username, password) },
                        onLogout = { signOut() },
                        onBack = { route = null },
                    )

                    SettingsRoute.Appearance -> AppearanceScreen(
                        view = appearance,
                        darkResolved = dark,
                        onSelectTheme = { theme ->
                            runCatching { bridge.setThemePreference(theme) }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        onSelectPreset = { isDark, id ->
                            runCatching {
                                if (isDark) bridge.setDarkPreset(id) else bridge.setLightPreset(id)
                            }.onFailure { failure = it.message }
                            refresh()
                        },
                        onBack = { route = null },
                        modifier = modifier,
                    )

                    // §3.6: the same form as the Kantine login, minus the username section's
                    // copy — the Ventopay store keeps no user info, so the session line is fixed.
                    SettingsRoute.Automaten -> LoginScreen(
                        view = automaten.asLoginView().copy(
                            errorText = automaten.errorText ?: failure,
                        ),
                        notice = automatenNotice,
                        modifier = modifier,
                        title = "Automaten-Zugangsdaten",
                        subtitle = "Für Automaten und Kassenabrechnungen",
                        sessionLabel = { "Automaten-Sitzung aktiv" },
                        onSave = { username, password ->
                            automatenNotice = null
                            failure = null
                            runCatching {
                                bridge.automatenLogin(username, password)
                                // §3.6: success answers with this exact copy.
                                automatenNotice = "Automaten-Zugangsdaten sicher gespeichert"
                            }.onFailure { failure = it.message }
                            refresh()
                        },
                        onLogout = {
                            runCatching { bridge.automatenLogout() }
                                .onFailure { failure = it.message }
                            automatenNotice = null
                            refresh()
                        },
                        onBack = { route = null; automatenNotice = null },
                    )

                    // §3.8: three sections; the screen presents the model's states and alerts.
                    SettingsRoute.Notifications -> NotificationsScreen(
                        view = notifications,
                        isAndroid = isAndroidPlatform(),
                        onToggleReminder = { enabled ->
                            runCatching { bridge.setReminderEnabled(enabled) }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        onSelectTime = { hour, minute ->
                            runCatching { bridge.setReminderTime(hour, minute) }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        onSetLocation = {
                            // Permission dialogs and the GPS fix block until the user answers:
                            // keep them off Compose's main thread.
                            scope.launch {
                                val result = withContext(Dispatchers.Default) {
                                    runCatching { bridge.setCompanyLocation() }
                                }
                                result.onFailure { failure = it.message }
                                refresh()
                            }
                        },
                        onClearLocation = {
                            runCatching { bridge.clearCompanyLocation() }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        onActivateLog = { hours ->
                            runCatching { bridge.activateLog(hours) }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        onSendLog = {
                            runCatching { bridge.sendLog() }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        onDiscardLog = {
                            runCatching { bridge.clearLog() }
                                .onFailure { failure = it.message }
                            refresh()
                        },
                        // §3.8's banner opens the system app settings; the port's bridge has no
                        // platform service for that yet (FakePlatform), so this is inert.
                        onOpenAppSettings = {},
                        onAcknowledgeAlert = {
                            runCatching { bridge.takeAlert() }
                            refresh()
                        },
                        onBack = { route = null },
                    )
                }
            } else {
                Column(Modifier.fillMaxSize()) {
                    Box(Modifier.weight(1f)) {
                        when (tab) {
                            Tab.Menus -> MenuScreen(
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
                                    runCatching { bridge.submit() }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                            )

                            Tab.Orders -> OrdersScreen(
                                view = orders.copy(error = orders.error ?: failure),
                                modifier = modifier,
                                onSelectSegment = { past ->
                                    bridge.selectOrdersSegment(past)
                                    refresh()
                                },
                                onConfirmAll = {
                                    runCatching { bridge.confirmOrders() }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                                onCancelOrder = { order ->
                                    runCatching { bridge.cancelOrder(order.positionId) }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                            )

                            Tab.Billing -> BillingScreen(
                                view = billing.copy(error = billing.error ?: failure),
                                modifier = modifier,
                                onSelectMonth = { offset ->
                                    bridge.selectBillingMonth(offset)
                                    refresh()
                                },
                                onSelectSource = { source ->
                                    bridge.setBillingSource(source)
                                    refresh()
                                },
                                onRefresh = {
                                    runCatching { bridge.reloadBilling() }
                                        .onFailure { failure = it.message }
                                    refresh()
                                },
                            )

                            Tab.Settings -> SettingsScreen(
                                view = settings,
                                modifier = modifier,
                                onOpen = {
                                    route = it
                                    // §3.8: the log state reloads on every screen focus.
                                    if (it == SettingsRoute.Notifications) {
                                        runCatching { bridge.refreshLog() }
                                        refresh()
                                    }
                                },
                            )
                        }
                    }
                    TabBar(selected = tab, onSelect = { selected ->
                        tab = selected
                        when (selected) {
                            Tab.Menus -> bridge.refreshMenus()
                            Tab.Orders -> bridge.refreshOrders()
                            else -> Unit
                        }
                        refresh()
                    })
                }
            }
        }
        }
    }

    // §3.1: the menus pipeline also runs when the session becomes authenticated.
    LaunchedEffect(login.authenticated) {
        if (login.authenticated) {
            bridge.refreshMenus()
            refresh()
        }
    }
}
