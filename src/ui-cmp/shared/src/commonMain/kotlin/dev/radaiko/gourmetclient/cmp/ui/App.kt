package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.radaiko.gourmetclient.cmp.core.AppBridge
import dev.radaiko.gourmetclient.cmp.model.AppearanceView
import dev.radaiko.gourmetclient.cmp.model.AutomatenLoginView
import dev.radaiko.gourmetclient.cmp.model.BillingView
import dev.radaiko.gourmetclient.cmp.model.LoginView
import dev.radaiko.gourmetclient.cmp.model.MenusView
import dev.radaiko.gourmetclient.cmp.model.NotificationsView
import dev.radaiko.gourmetclient.cmp.model.OrdersView
import dev.radaiko.gourmetclient.cmp.model.SettingsView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private data class AppViews(
    val login: LoginView,
    val menus: MenusView,
    val orders: OrdersView,
    val billing: BillingView,
    val settings: SettingsView,
    val appearance: AppearanceView,
    val automaten: AutomatenLoginView,
    val notifications: NotificationsView,
    val bootstrapped: Boolean,
)

/**
 * App root: the Kantine login until the Gourmet session is up, then the four tabs and the screens
 * they push (`04-ui-ux.md` §2, §3).
 *
 * The model owns state and the bridge is synchronous, so every bridge call — including the view
 * reads — runs off Compose's main thread. The shell paints the last known views while a refresh,
 * the deferred launch or a tab's background fetch is in flight; it never blocks a tap on the
 * network.
 */
@Composable
fun App(
    bridge: AppBridge,
    modifier: Modifier = Modifier,
    nativeTabHost: NativeTabHost? = null,
    syntheticReminderTest: Boolean = false,
) {
    var login by remember { mutableStateOf(LoginView()) }
    var menus by remember { mutableStateOf(MenusView()) }
    var orders by remember { mutableStateOf(OrdersView()) }
    var billing by remember { mutableStateOf(BillingView()) }
    var settings by remember { mutableStateOf(SettingsView()) }
    var appearance by remember { mutableStateOf(AppearanceView()) }
    var automaten by remember { mutableStateOf(AutomatenLoginView()) }
    var notifications by remember { mutableStateOf(NotificationsView()) }
    var bootstrapped by remember { mutableStateOf(false) }
    var tab by remember { mutableStateOf(Tab.Menus) }
    var route by remember { mutableStateOf<SettingsRoute?>(null) }
    var notice by remember { mutableStateOf<String?>(null) }
    var automatenNotice by remember { mutableStateOf<String?>(null) }
    var failure by remember { mutableStateOf<String?>(null) }
    var refreshCounts by remember { mutableStateOf(mapOf<Tab, Int>()) }
    var syntheticResult by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()

    suspend fun readViews(): AppViews = withContext(Dispatchers.Default) {
        AppViews(
            login = bridge.loginView(),
            menus = bridge.menusView(),
            orders = bridge.ordersView(),
            billing = bridge.billingView(),
            settings = bridge.settingsView(),
            appearance = bridge.appearanceView(),
            automaten = bridge.automatenLoginView(),
            notifications = bridge.notificationsView(),
            bootstrapped = bridge.bootstrapSettled(),
        )
    }

    fun applyViews(views: AppViews) {
        login = views.login
        menus = views.menus
        orders = views.orders
        billing = views.billing
        settings = views.settings
        appearance = views.appearance
        automaten = views.automaten
        notifications = views.notifications
        bootstrapped = views.bootstrapped
    }

    suspend fun refresh() {
        applyViews(readViews())
    }

    /** Runs a bridge mutation on a worker and re-reads the model afterwards on the main thread. */
    fun runAction(onSuccess: (() -> Unit)? = null, block: () -> Unit) {
        failure = null
        scope.launch {
            val result = withContext(Dispatchers.Default) { runCatching(block) }
            result.onFailure { failure = it.message }
            result.onSuccess { onSuccess?.invoke() }
            refresh()
        }
    }

    /** A tab's focus refresh is tracked separately so its progress banner can paint at once. */
    fun refreshTab(target: Tab, block: () -> Unit) {
        refreshCounts = refreshCounts + (target to ((refreshCounts[target] ?: 0) + 1))
        scope.launch {
            val result = withContext(Dispatchers.Default) { runCatching(block) }
            result.onFailure { failure = it.message }
            val remaining = (refreshCounts[target] ?: 1) - 1
            refreshCounts = if (remaining <= 0) {
                refreshCounts - target
            } else {
                refreshCounts + (target to remaining)
            }
            refresh()
        }
    }

    fun selectTab(selected: Tab) {
        if (selected == tab) return
        tab = selected
        when (selected) {
            Tab.Menus -> refreshTab(Tab.Menus) { bridge.refreshMenus() }
            Tab.Orders -> refreshTab(Tab.Orders) { bridge.refreshOrders() }
            Tab.Billing -> refreshTab(Tab.Billing) { bridge.reloadBilling() }
            Tab.Settings -> Unit
        }
    }

    val isRefreshing: (Tab) -> Boolean = { target -> (refreshCounts[target] ?: 0) > 0 }
    val authPending = !bootstrapped && !login.authenticated

    DisposableEffect(nativeTabHost) {
        nativeTabHost?.onSelect = { tag ->
            Tab.entries.firstOrNull { it.tag == tag }?.let(::selectTab)
        }
        onDispose { nativeTabHost?.onSelect = null }
    }
    val nativeTabVisible = route == null && !authPending && login.authenticated
    nativeTabHost?.sync(tab.tag, nativeTabVisible)

    // The deferred launch half (saved-credentials auto-login, broadcast, permission, geofence)
    // runs off the UI thread in the model. Reading all views is also a background operation, so
    // the first frame is a loading screen and later polls never compete with a tap.
    LaunchedEffect(bridge) {
        while (true) {
            applyViews(readViews())
            val pendingScreen = withContext(Dispatchers.Default) { bridge.takePendingScreen() }
            if (pendingScreen.isNotEmpty()) {
                val open = withContext(Dispatchers.Default) { bridge.openScreen(pendingScreen) }
                tab = when (open) {
                    "orders" -> Tab.Orders
                    "billing" -> Tab.Billing
                    "settings" -> Tab.Settings
                    else -> Tab.Menus
                }
                route = null
                refresh()
            }
            delay(if (bootstrapped) 200 else 100)
        }
    }

    // §3.1: entering Menus also runs the pipeline when a restored session becomes authenticated.
    LaunchedEffect(login.authenticated) {
        if (login.authenticated) {
            refreshTab(Tab.Menus) { bridge.refreshMenus() }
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

    fun signIn(username: String, password: String) {
        notice = null
        runAction(onSuccess = { notice = "Kantine-Zugangsdaten sicher gespeichert" }) {
            bridge.login(username, password)
        }
    }

    fun signOut() {
        notice = null
        runAction { bridge.logout() }
    }

    MaterialTheme(colorScheme = scheme) {
        // The surface fills the window so the band under the status bar and the home indicator
        // takes the theme's background too; only the content is inset.
        Surface(color = MaterialTheme.colorScheme.background, modifier = modifier.fillMaxSize()) {
            // The screens sit under the status bar by design (§3: no nav header), so the inset is
            // applied once here: safe drawing covers the status bar, the home indicator, the Android
            // navigation bar and any display cutout / punch hole.
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.safeDrawing)
                    .testTag("app-content"),
            ) {
                if (route != null) {
                    // A pushed screen covers the tabs, as v1's stack does.
                    val open = route!!
                    when (open) {
                        SettingsRoute.Kantine -> LoginScreen(
                            view = login.copy(errorText = login.errorText ?: failure),
                            notice = notice,
                            onSave = { username, password -> signIn(username, password) },
                            onLogout = { signOut() },
                            onBack = { route = null },
                        )

                        SettingsRoute.Appearance -> AppearanceScreen(
                            view = appearance,
                            darkResolved = dark,
                            onSelectTheme = { theme ->
                                runAction { bridge.setThemePreference(theme) }
                            },
                            onSelectPreset = { isDark, id ->
                                runAction {
                                    if (isDark) bridge.setDarkPreset(id) else bridge.setLightPreset(id)
                                }
                            },
                            onBack = { route = null },
                        )

                        // §3.6: the same form as the Kantine login, minus the username section's
                        // copy — the Ventopay store keeps no user info, so the session line is fixed.
                        SettingsRoute.Automaten -> LoginScreen(
                            view = automaten.asLoginView().copy(
                                errorText = automaten.errorText ?: failure,
                            ),
                            notice = automatenNotice,
                            title = "Automaten-Zugangsdaten",
                            subtitle = "Für Automaten und Kassenabrechnungen",
                            sessionLabel = { "Automaten-Sitzung aktiv" },
                            onSave = { username, password ->
                                automatenNotice = null
                                runAction(onSuccess = {
                                    automatenNotice = "Automaten-Zugangsdaten sicher gespeichert"
                                }) {
                                    bridge.automatenLogin(username, password)
                                }
                            },
                            onLogout = {
                                automatenNotice = null
                                runAction { bridge.automatenLogout() }
                            },
                            onBack = { route = null; automatenNotice = null },
                        )

                        // §3.8: three sections; the screen presents the model's states and alerts.
                        SettingsRoute.Notifications -> NotificationsScreen(
                            view = notifications,
                            isAndroid = isAndroidPlatform(),
                            onToggleReminder = { enabled ->
                                runAction { bridge.setReminderEnabled(enabled) }
                            },
                            onSelectTime = { hour, minute ->
                                runAction { bridge.setReminderTime(hour, minute) }
                            },
                            onSetLocation = {
                                // Permission dialogs and the GPS fix block until the user answers:
                                // keep them off Compose's main thread.
                                runAction { bridge.setCompanyLocation() }
                            },
                            onClearLocation = {
                                runAction { bridge.clearCompanyLocation() }
                            },
                            onActivateLog = { hours ->
                                runAction { bridge.activateLog(hours) }
                            },
                            onSendLog = {
                                runAction { bridge.sendLog() }
                            },
                            onDiscardLog = {
                                runAction { bridge.clearLog() }
                            },
                            // §3.8's banner opens the system app settings; the port's bridge has no
                            // platform service for that yet (FakePlatform), so this is inert.
                            onOpenAppSettings = {},
                            onAcknowledgeAlert = {
                                runAction { bridge.takeAlert() }
                            },
                            syntheticReminderTest = syntheticReminderTest,
                            syntheticResult = syntheticResult,
                            onSyntheticReminder = { hour, minute, inside, hasLocation ->
                                scope.launch {
                                    syntheticResult = withContext(Dispatchers.Default) {
                                        runCatching {
                                            bridge.syntheticReminderEvent(
                                                hour,
                                                minute,
                                                inside,
                                                hasLocation,
                                            )
                                        }.getOrElse { it.message ?: "Test fehlgeschlagen" }
                                    }
                                }
                            },
                            onBack = { route = null },
                        )
                    }
                } else if (authPending && !menus.loaded) {
                    LaunchLoadingScreen()
                } else if (!login.authenticated && !authPending) {
                    if (syntheticReminderTest) {
                        // A clean device has no session; the harness needs no credentials.
                        SyntheticReminderScreen(
                            result = syntheticResult,
                            onSyntheticReminder = { hour, minute, inside, hasLocation ->
                                scope.launch {
                                    syntheticResult = withContext(Dispatchers.Default) {
                                        runCatching {
                                            bridge.syntheticReminderEvent(
                                                hour,
                                                minute,
                                                inside,
                                                hasLocation,
                                            )
                                        }.getOrElse { it.message ?: "Test fehlgeschlagen" }
                                    }
                                }
                            },
                        )
                    } else {
                        LoginScreen(
                            view = login.copy(errorText = login.errorText ?: failure),
                            notice = notice,
                            onSave = { username, password -> signIn(username, password) },
                            onLogout = { signOut() },
                        )
                    }
                } else {
                    val menuView = menus.copy(
                        busy = menus.busy || authPending || isRefreshing(Tab.Menus),
                        error = menus.error ?: failure,
                    )
                    val ordersView = orders.copy(
                        loading = orders.loading || isRefreshing(Tab.Orders),
                        error = orders.error ?: failure,
                    )
                    val billingView = billing.copy(
                        loading = billing.loading || isRefreshing(Tab.Billing),
                        error = billing.error ?: failure,
                    )

                    val tabContent: @Composable () -> Unit = {
                        when (tab) {
                            Tab.Menus -> MenuScreen(
                                view = menuView,
                                onSelectDay = { day ->
                                    runAction { bridge.selectDay(day) }
                                },
                                onToggleItem = { dish ->
                                    if (!menus.cutoffSelected || dish.pending) {
                                        runAction { bridge.toggle(dish.id, dish.day) }
                                    }
                                },
                                onSubmit = {
                                    runAction { bridge.submit() }
                                },
                            )

                            Tab.Orders -> OrdersScreen(
                                view = ordersView,
                                onSelectSegment = { past ->
                                    runAction { bridge.selectOrdersSegment(past) }
                                },
                                onConfirmAll = {
                                    runAction { bridge.confirmOrders() }
                                },
                                onCancelOrder = { order ->
                                    if (!order.cutoff) {
                                        runAction { bridge.cancelOrder(order.positionId) }
                                    }
                                },
                            )

                            Tab.Billing -> BillingScreen(
                                view = billingView,
                                onSelectMonth = { offset ->
                                    runAction { bridge.selectBillingMonth(offset) }
                                },
                                onSelectSource = { source ->
                                    runAction { bridge.setBillingSource(source) }
                                },
                                onRefresh = {
                                    runAction { bridge.reloadBilling() }
                                },
                            )

                            Tab.Settings -> SettingsScreen(
                                view = settings,
                                onOpen = {
                                    route = it
                                    // §3.8: the log state reloads on every screen focus.
                                    if (it == SettingsRoute.Notifications) {
                                        runAction { bridge.refreshLog() }
                                    }
                                },
                            )
                        }
                    }

                    if (usesNativeTabBar()) {
                        // iOS: the Swift host draws the Liquid Glass bar over this content.
                        Box(Modifier.fillMaxSize()) { tabContent() }
                    } else if (usesPillTabBar()) {
                        // iOS floats the glass pill over the tab content so the content reaches
                        // behind it instead of leaving an un-themed strip at the bottom.
                        Box(Modifier.fillMaxSize()) {
                            Box(Modifier.fillMaxSize()) { tabContent() }
                            TabBar(
                                selected = tab,
                                onSelect = { selectTab(it) },
                                modifier = Modifier.align(Alignment.BottomCenter),
                            )
                        }
                    } else {
                        Column(Modifier.fillMaxSize()) {
                            Box(Modifier.weight(1f)) { tabContent() }
                            TabBar(
                                selected = tab,
                                onSelect = { selectTab(it) },
                            )
                        }
                    }
                }
            }
        }
    }
}
