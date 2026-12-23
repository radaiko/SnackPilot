# 01 — Screen map: the nine gpui screens, for the Compose port

Scope: `src/ui/app/src/screens/*.rs` (8 files + `mod.rs`), the shell that hosts them
(`src/ui/app/src/app.rs`), the view model they read (`src/ui/model/src`), the local widget
library (`src/ui/app/src/components`), and the host services the screens reach
(`src/ui/{ios,android}`). Branch `feat/cmp-port`. Nothing in this document is a code change:
it is a measurement of what has to be rebuilt, where it lives today, and what the model
already guarantees so the port cannot drift.

Read for this map: `screens/*.rs` in full, `app.rs` (4,114 lines), `lib.rs`, `mobile.rs`,
`components/*.rs` headers and signatures, `model/src/*.rs` API surface, `model/tests/*.rs`
`@req` tags, `ios/Shims/*.swift`, `android/app/src/main/java/dev/radaiko/snackpilot/*.kt`.

## 0. Figures — measured, not quoted

`docs/port/00-port-plan.md:16,26` reports "35 files / ~5.8k lines with 167 tests" for the model
and "28,384 lines … (9 files)" for the screens. The tree does not match that:

| Claim in 00-port-plan | Measured on `feat/cmp-port` |
| --- | --- |
| model: 35 files | 20 files (`src/ui/model/src/*.rs`) |
| model: ~5.8k lines | 5,823 lines — the line count is right |
| model: 167 tests | 164 `#[test]` fns (156 in `model/tests/`, 8 inline in `model/src/`) |
| screens: 28,384 lines, 9 files | 7,164 lines, 8 screen files + `mod.rs` (11 lines) |
| — | shell `app.rs` 4,114; components 8,810; whole `src/ui` Rust 42,033 |

Use the measured numbers for sizing. The screens are large but not 4× this size; the mass is in
`components/` (8,810) and `app.rs` (4,114), both of which the port must also re-express.

## 1. What is shared by every screen (port this once, before any screen)

| Today | Where | Compose consequence |
| --- | --- | --- |
| `AppShell` — the single root view and shell state | `app.rs:669-776` | one `SnackPilotApp()` composable + an `AppShellState` holder; every field below either moves into the facade snapshot or becomes `remember` |
| Screen dispatch by `nav.top()` | `app.rs:1722-1927` (`screen()`), placeholders `app.rs:1648` | `when (nav.screen)` inside `Scaffold` content |
| 4 tabs + push/pop stack | `model/src/navigation.rs:8-185` | unchanged, model-owned; Compose only renders `navigation()` |
| Tab re-tap = hidden refresh | `app.rs:2091-2095` → `refresh_open_view` `app.rs:1194` → `force_refresh_intent` `app.rs:194` | `NavigationBarItem onClick` must distinguish same-tab (`refresh_open_view`) from other-tab (`select_tab`) |
| `Detail` (6 pushed settings screens) ↔ `SettingsDetail` (5 model sections) | `app.rs:55-89`, `model/src/navigation.rs:37` | one bidirectional mapping function; keep it in the facade, not the UI |
| Dialog system (`Dialog::Alert` / `Dialog::Confirm`, one visible, resolve-once) | `components/dialog.rs:26-45`, `app.rs:1314-1362` | see §11 item 2 |
| Toast phase machine (In→Hold→Out→gone, timers) | `app.rs:1150-1177`, `components/toast.rs` | `AnimatedVisibility` + `LaunchedEffect`; never dismissible |
| Busy/progress bar and the `set_animating` flag | `app.rs:2022-2032`, `components/refresh_bar.rs` | Compose animates natively; the flag exists only for the iOS display-link workaround and can be deleted |
| Timers: 50 ms state poll, 15 min `AUTO_REFRESH`, 1 h `UPDATE_TICK`, 30 s cutoff repaint | `app.rs:891`, `:907`, `:920`, `:933`; `app.rs:582-586` | the 50 ms poll is a gpui workaround for `Send + Sync` subscribers — replace with a real state-flow subscription; keep the other three cadences verbatim |
| `MutationGate` (one in-flight mutation claim before the spawn) | `app.rs:362-390`; used in `menus.rs:701`, `orders.rs:497`, `login.rs:480` | must be reproduced; the model's `busy` arrives *after* the spawn, so without the synchronous claim a double tap submits twice |
| `run_blocking` — every blocking model flow off the render thread | `app.rs:266-270`; `billing.rs:758` (`dispatch_billing_action`) | Rust model calls block on the model's own runtime → keep them on `Dispatchers.Default` and publish snapshots to the UI |
| Safe area / cutout / compact column (`min(viewport−32, 560)`, 16/104 gutter, 440 form cap) | `app.rs:421-464`, `:532-556`, `lib.rs:551-556`, `model/src/tokens.rs::geometry` | Compose: `WindowInsets` + one shared `ColumnWidth` from the model geometry; do **not** re-derive gutters in Kotlin |
| Layout breakpoint 720 (Desktop Ledger vs Day Tray) | `model/src/desktop.rs:401-425` (`layout_mode`, `settings_contained`) | the breakpoint is model state; Compose only reads `layout_mode()` |
| Back / Esc precedence (modal → batch → preview → settings detail → nothing) | `app.rs:1520-1538` → `model/src/desktop.rs:593-613` | `BackHandler` must call `model.escape()` and only leave the app on `EscapeAction::Nothing` (Android: `mobile.rs::leave_app`, `app.rs:1530-1533`) |
| Platform trait (credentials, notify, location, geofence, background sync, email, app settings) | `model/src/platform.rs:81-145` | stays Rust-side; the Kotlin/Swift bridges in §1.1 keep working behind it |

### 1.1 Platform services and the files that already own them

| Service | Rust side | Android (keep) | iOS (keep) |
| --- | --- | --- | --- |
| Secure storage (4 credential slots) | `platform.rs:86-88`, `session.rs:146-148,229-231` | `SecureCredentialStore.kt` via `PlatformBridge.kt:147-160` | `KeychainStore.swift` via `PlatformBridge.swift:34-44` |
| Notifications + permission | `platform.rs:90-91` | `NotificationService.kt`, `AlarmReceiver.kt` | `NotificationService.swift` |
| Location + geofence | `platform.rs:93-101` | `LocationService.kt`, `GeofenceBroadcastReceiver.kt` | `LocationService.swift` |
| Background sync | `platform.rs:107-109`; armed at `lifecycle.rs:288` | `BackgroundSync.kt`, `BootReceiver.kt` | `BackgroundSync.swift` |
| App settings / email | `platform.rs:113-114` | `PlatformBridge.kt:344,353` | `PlatformBridge.swift` (`cOpenSettings`, `cOpenEmail`) |
| Screen routing from a notification tap | `model/src/desktop.rs:471-487` (`open_screen`) | `PlatformBridge.kt:97-110` (`nativeOpenScreen`) | `NotificationService.swift` → `CommandData.screen` |
| JNI / C-shim marshalling | `app/src/platform/android.rs` (2,035), `platform/ios.rs` (1,784) | — | `ios/Host/PlatformShims.h` (function table) |

**No screen touches these files directly.** Screens call model methods; the model calls
`Platform`. The port keeps the nine Kotlin services and the Swift shims untouched and only
replaces the Rust UI→Compose surface.

---

## 2. Menüs (`screens/menus.rs`, 1,557 lines)

**State:** all reads from `State` (`model/src/state.rs:135`) — `menu_snapshot`, `selected_day`,
`visited_days`, `pending_orders`/`pending_cancellations` (on `MenuSnapshot`), `order_progress`,
`busy`, `error_text`, `host_kind`, `preview`, `content_width`. View-local state lives on
`AppShell`, not the screen: `strip_aligned`, `strip: StripScroll`, `days_page: Carousel`
(`app.rs:684-689`), `menus_scroll: ScrollHandle` (`app.rs:702`). **The screen struct has no
state of its own** — `menus_tab` is a pure function of `(state, model, theme, page, offsets)`.

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | Day chip tap | `day_select_handler` `menus.rs:244` | `select_day` `model/menus.rs:241` |
| 2 | Swipe content → previous/next day | `swipe_release` `menus.rs:793-835` | `prev_day` `:255` / `next_day` `:274` |
| 3 | Day-strip drag + settle | `strip_handlers` `menus.rs:847` (no model call — local `strip.base`) | — |
| 4 | Menu row tap (phone) | `tap_handler` `menus.rs:729` | `toggle` `model/menus.rs:217` |
| 5 | Inline error `Erneut versuchen` | `retry_handler` `menus.rs:677` | `refresh_menus` `:170` (via `run_blocking`) |
| 6 | Dock submit (`Änderungen bestätigen (n)`) | `submit_handler` `menus.rs:693` | `submit_orders` `:322` under `MutationGate` |
| 7 | Dock discard (queue closed) | `discard_handler` `menus.rs:717` | `clear_pending` `:226` |
| 8 | Wide prev/next/today arrows | shell `app.rs:1814-1833` | `prev_day`/`next_day`/`go_to_today` `:299` |
| 9 | Wide row preview | `desktop_preview_handler` `menus.rs:1397` | `open_preview` + `set_cursor` (`model/desktop.rs:496,514`) |
| 10 | Wide detail action | `desktop_toggle_handler` `menus.rs:1412` | `toggle` |
| 11 | Wide submit strip | `desktop_submit_handler` `menus.rs:1435` | `submit_orders` |
| 12 | Wide list keyboard (Up/Down/Home/End/Enter) | `on_key` `menus.rs:1084-1097` | `open_preview` + `set_cursor` |

Reads: `is_ordered` `:370`, `is_cutoff` `:314`, `categories_for_day` `:389`, `dish` `:357`,
`fab_label` `:398`, `desktop_geometry` `desktop.rs:408`.

**Widgets** (zero `gpui_kit::` imports in this file — everything is local + raw `div`)

| Widget | File | Material3 equivalent? |
| --- | --- | --- |
| `mobile_day_strip`, `DayFacts`, `StripScroll`, `strip_snap`, `strip_reveal` | `components/day_navigator.rs` (741) | **Rebuild** — a custom 64 px chip strip with its own travel/snap; maps to `LazyRow` + `animateScrollToItem`, but the pixel-snap and edge damping are hand-written |
| `day_navigator` (wide arrows + `{i}/{n}`) | `day_navigator.rs` | rebuild from `IconButton` + `Text` |
| `menu_card`, `mobile_menu_tappable`, `dish_label` | `components/menu_card.rs` (653) | rebuild (M3 `ListItem`/`Card` don't carry the "struck-through pending cancel" + status word + price cell) |
| `mobile_dock`, `dock_height`, `dock_state`, `DockState` | `components/fab.rs` (260) | **Rebuild** — the dock spans the column and its height is measured; `FloatingActionButton` is the wrong shape |
| `refresh_bar` | `components/refresh_bar.rs` (88) | close to an indeterminate `LinearProgressIndicator`, but the sweeping segment is custom |
| `spinner` | `components/spinner.rs` (36) | `CircularProgressIndicator` (direct) |
| `swipe_surface`, `SwipeHandlers`, `swipe_day` | `components/swipe.rs` (210) | **Rebuild/omit** — it exists because gpui delivers a finger drag as `ScrollWheel`; in Compose this is `Modifier.draggable` + `HorizontalPager` |
| `Carousel`, `page_fade`, `painted_travel`, `settle_after` | `components/carousel.rs` (327) | `HorizontalPager` covers the paging; the cross-fade and 3-page percentage layout must be re-expressed as a `PagerState` + `graphicsLayer` |
| `record_row_focusable`, `record_status_cell`, `record_cell_right`, `RecordListFocus` | `components/record_table.rs` (676) | rebuild (no M3 table; `LazyColumn` of `Row`s) |
| `split_workspace_scrolled`, `action_strip`, `state_message`, `section_label`, `detail_prompt` | `components/workspace.rs` (261) | rebuild — `Row` + `VerticalDivider`, widths from `DesktopGeometry` |

**Compose sketch**
```kotlin
@Composable fun MenusScreen(state: AppState, actions: Actions, model: MenusModel)
// state.menuSnapshot, state.selectedDay, state.pendingKeys, state.orderProgress
// LazyRow(DayStrip) · ErrorBanner · HorizontalPager(3 panes, one per day: LazyColumn of MenuCard)
// · PendingDock(measured height, submit | discard) · wide: Row(Master LazyColumn, DetailPane)
```

**Platform services:** none directly. Order submission/refresh reach the network through the
core; the queue state comes from `MenuSnapshot.pending_*`. (The Menüs dock's label is
`fab_label()` `model/menus.rs:398` — the count string is model-owned, never composed in the UI.)

**Tests covering this screen:** `model/tests/menus.rs` — 18 tests, 15 tagged `@req REQ-SCR-01`
(`login_publishes_menus_and_syncs_selected_day:64`, `menus_are_cached_to_disk_and_served_without_a_session:80`,
`a_shown_day_is_remembered_once_and_survives_a_restart:104`, `day_navigation_walks_and_clamps:136`,
`toggle_tracks_pending_and_clear_pending_resets:178`, `fab_label_follows_the_pending_queues:211`,
`categories_are_ordered_and_soup_heading_suppressed:245`, `submit_reports_progress_and_orders_the_item:279`,
`is_ordered_cross_references_the_orders_list:326`, `cutoff_is_true_only_past_the_day:358`,
`progress_labels_are_the_pinned_german_strings:370`, `preview_and_pending_are_separate_sets:391`,
`desktop_menu_preview_is_read_only:441`, `desktop_menu_explicit_toggle_matches_mobile:514`,
`desktop_submit_includes_pending_other_days:562`, `mobile_mixed_pending_submit_includes_other_days:597`,
`bootstrap_local_selects_a_cached_day_so_the_week_paints:720`) plus the location-reminder test `:685`.
App-side: `menus.rs:1460-1557` — `empty_and_auth_states_state_fact_then_next_step:1467`,
`a_queue_of_closed_days_can_only_be_discarded:1493`, `the_carousel_pages_between_published_days_only:1514`,
`a_launch_shows_the_cached_week_while_it_signs_in:1542`.

---

## 3. Bestellungen (`screens/orders.rs`, 1,319 lines)

**State:** `State.orders_split` (`OrdersSplit{upcoming,past}`), `orders_past`, `orders_error`,
`orders_loading`, `order_progress`, `cancelling_id`, `order_selection_mode`,
`selected_order_ids`, `order_preview`, `busy`, `gourmet_authenticated`. View-local:
`orders_scroll` (`app.rs:703`), `order_list: RecordListFocus` (`app.rs:758`),
`segment_group: FocusHandle` (`app.rs:771`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | Segment tab (Kommend/Vergangen) | `orders.rs:83-88` | `set_orders_segment` `model/orders.rs:157` |
| 2 | `Bestätigen` (unconfirmed banner) | `confirm_handler` `:489` / `desktop_confirm_handler` `:516` | `confirm_orders` `:49` |
| 3 | Row cancel → dialog confirm | `cancel_handler` `:546` → `cancel_dialog` `:429` | `cancel_order` `:70` |
| 4 | Selection checkbox (phone) | `toggle_selection_handler` `:568` | `toggle_order_selection` `:104` |
| 5 | `Auswählen` | `begin_selection_handler` `:580` | `begin_order_selection` `:96` |
| 6 | `Fertig` | `end_selection_handler` `:592` | `end_order_selection` `:116` |
| 7 | `Stornieren (n)` batch | `cancel_selected_handler` `:606` | `cancel_selected_orders` `:128` |
| 8 | Wide row preview | `desktop_preview_handler` `:917` | `open_preview`+`set_cursor` |
| 9 | Wide check column | `desktop_check_handler` `:930` | `toggle_order_selection` (only if `desktop_check_effect` = `ToggleCheck`, `app.rs:311`) |
| 10 | Wide `Auswählen` | `desktop_begin_selection_handler` `:946` | `begin_order_selection` |
| 11 | Wide detail `Stornieren` | `desktop_cancel_handler` `:969` → `cancel_dialog` | `cancel_order` |
| 12 | Wide batch `Stornieren` | `desktop_cancel_selected_handler` `:1020` | `cancel_selected_orders` |
| 13 | Wide list keyboard | `:770-786` | `open_preview`+`set_cursor` |
| — | 30 s cutoff repaint (timer, not a tap) | `cutoff_repaint_due:726`, shell `app.rs:933-957` | — |

Reads: `unconfirmed_banner_text` `:43`, `is_cancellation_cutoff` `:91`, `dish` `menus.rs:357`,
`desktop_geometry`.

**Widgets** (also zero `gpui_kit::` imports)

| Widget | File | Material3? |
| --- | --- | --- |
| `segment_tabs`, `desktop_segment_toolbar`, `Segment` | `components/segment_tabs.rs` (383) | `SegmentedButton`/`TabRow` exist; the 3 px reserved accent rule + counts must be re-drawn |
| `order_item` (card), `order_description` | `components/order_item.rs` (764) | rebuild — approval badge + cancel affordance + cutoff state in one row |
| `desktop_order_row`, `desktop_order_detail`, `desktop_order_header` | `order_item.rs` | rebuild |
| `Dialog::Confirm` (cancel) | `components/dialog.rs` | see §11 |
| `mobile_action`, `mobile_action_action`, `desktop_action_state`, `ButtonKind` | `components/button.rs` (277) | `Button`/`FilledTonalButton`/`TextButton` cover the four kinds; the 48/44 px floors and hover recipes are the app's, not M3's |
| `working_button` (grey + sweeping band) | `components/working.rs` (67) | rebuild — M3 has no "running" button |
| `spinner` | `spinner.rs` | `CircularProgressIndicator` |
| `action_strip`, `state_message`, `split_workspace_scrolled`, `detail_prompt` | `workspace.rs` | rebuild |

**Compose sketch**
```kotlin
@Composable fun OrdersScreen(state: AppState, actions: Actions)
// SegmentedButtons(upcoming/past with counts) · ConfirmBanner(model text + Bestätigen)
// · LazyColumn of OrderCard(cancel → ConfirmDialog) · SelectionBar / Auswählen
// · wide: Row(CustomerTable with check column, OrderDetail(cancel state))
```

**Platform services:** none. Cancellation/confirmation are core flows; nothing touches
notifications or storage here.

**Tests:** `model/tests/orders.rs` — 15 tests, all `@req REQ-SCR-02`:
`confirm_orders_approves_and_never_leaves_busy:261`, `cancel_order_removes_it_and_tracks_once:314`,
`cancel_is_single_flight:338`, `batch_cancel_emits_one_track_with_the_selection_count:389`,
`batch_cancel_covers_zero_one_and_many_checks:424`, `selection_toggles_add_and_remove:466`,
`cancel_selected_with_empty_selection_is_a_noop:482`, `cancellation_cutoff_follows_the_order_day:496`,
`banner_text_counts_unconfirmed_orders:537`, `cancel_rejects_concurrent_tap_then_allows_retry:565`,
`cancel_clears_single_flight_marker_when_the_flow_panics:617`, `past_segment_exits_batch_without_cancel:647`,
`order_preview_does_not_cancel_or_check:689`, `checkbox_toggles_once_without_preview_change:734`.
App-side: `orders.rs:1092-1319` — `empty_segments_state_fact_then_next_step:1156`,
`mobile_select_entry_is_a_48px_control:1177`, `mobile_confirm_and_batch_strip_wrap_without_dual_dispatch:1191`,
`mobile_order_description_and_exact_cancel_dialog:1260`, `cutoff_repaint_runs_only_on_desktop_cadence:1301`.

---

## 4. Abrechnung (`screens/billing.rs`, 1,193 lines)

**State:** `month_options: Vec<MonthOption>`, `selected_offset: u8`, `billing_source:
BillingSource` (`state.rs:282`), `billing_loading`, `gourmet_month`, `ventopay_month`,
`receipt_preview`, `content_width`. View-local: `months_page: Carousel` (`app.rs:692`),
`billing_scroll` (`app.rs:704`), `receipt_list: RecordListFocus` (`app.rs:759`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | Month `‹` / `›` | `arrow` `billing.rs:454-486` → `month_select` `:661` | `select_month` `model/billing.rs:45` (`dispatch_billing_action` `:758`) |
| 2 | Month swipe | `month_release` `:265-313` | `select_month` |
| 3 | Source segments (Alle/Kantine/Automaten) | `source_select` `:673` | `set_billing_source` `:75` |
| 4 | Wide source chips | `desktop_chips_row` `:708-749` | `set_billing_source` |
| 5 | Wide receipt row preview | `desktop_receipt_preview_handler` `:981` | `open_preview`+`set_cursor` |
| 6 | Wide list keyboard | `:920-936` | `open_preview`+`set_cursor` |

Reads: `merged_entries` `:95`, `billing_entries_for` `:107`, `billing_totals` `:119`,
`billing_totals_for` `:129`, `billing_error` `:86`, `format_eur` (`model/src/format.rs:17`, de-AT).
Refresh on this tab is shell-owned: `force_refresh_intent(Tab::Billing)` → `reload_billing`
(`app.rs:194-207`).

**Widgets**

| Widget | File | Material3? |
| --- | --- | --- |
| `Icon` (ChevronLeft/Right) | `gpui_kit::component::Icon` | `Icon` with a `painterResource` from the Lucide set — direct |
| `segment_options` | `components/segment_tabs.rs` | `SegmentedButton`; same caveat as §3 |
| `desktop_chip` | `components/chip.rs` (169) | `FilterChip`/`AssistChip` — direct shape, custom colours |
| `bill_list`, `desktop_bill_row/header/detail` | `components/bill_card.rs` (596) | rebuild — one shared card with hairline-separated two-line rows |
| `mobile_summary_surface` | `billing.rs:612` (in-screen) | rebuild: one `Card("Gesamt" …)` |
| `page_fade`, `painted_travel`, `settle_after` | `components/carousel.rs` | `HorizontalPager` |
| `swipe_surface` | `components/swipe.rs` | replace with pager |
| `spinner`, `state_message`, `detail_prompt`, `split_workspace_scrolled` | as above | as above |

**Compose sketch**
```kotlin
@Composable fun BillingScreen(state: AppState, actions: Actions)
// MonthRow(‹ Month ›) · SourceSegments(Alle/Kantine/Automaten) · SummaryCard(Gesamt, Belege, Zuschuss)
// · HorizontalPager(one page per month: LazyColumn of BillRow) · wide: Row(ReceiptTable, BillDetail)
```

**Platform services:** none.

**Tests:** `model/tests/billing.rs` — 13 tests, all `@req REQ-SCR-03` (context guard, month
switch, source filter, totals/subsidy). App-side: `billing.rs:994-1193` —
`mobile_billing_controls_survive_loading_and_context_change:1026`,
`month_chips_use_single_line_short_labels:1126`,
`mobile_billing_controls_are_compact_and_share_one_summary_card:1158`,
`empty_billing_states_fact_then_next_step:1184`.

---

## 5. Login — Kantine / Automaten (`screens/login.rs`, 658 lines)

**State:** `State.gourmet_authenticated`, `ventopay_authenticated`, `user_info`, `busy`,
`ventopay_busy`, `error_text`, `ventopay_error`. **Input entities live on the shell**:
`login_user`, `login_pass: Option<Entity<InputState>>` (`app.rs:708-709`), `login_attempted`
(`app.rs:712`). One screen, two kinds: `LoginKind::{Kantine, Automaten}` (`login.rs:32-35`).
Save order is v1 parity: persist **before** validate (`session.rs:127-148`, `:229-231`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | `Speichern` | `save_handler` `:435` | `login(user,pass)` `session.rs:130` / `ventopay_login(user,pass,true)` `:195` |
| 2 | Return in a field (desktop) | `submit_on_enter` `:199-210` | same as #1 |
| 3 | Password reveal (eye) | `reveal_toggle` `:352-386` (`InputState::toggle_masked`) | — (view-local) |
| 4 | `Abmelden` | `logout_handler` `:546` | `gourmet_logout` `:266` / `ventopay_logout` `:283` |
| 5 | Back affordance | `back_handler` `:426` | `close_settings_detail` `desktop.rs:576` |

Empty-field path: `missing_messages` `:51`, shown only after an attempt (`REQ-SCR-05`).
Result alert: `login_result` `:525` (`Gespeichert` / `Login fehlgeschlagen`).

**Widgets**

| Widget | File | Material3? |
| --- | --- | --- |
| `InputState`, `Input` (masked, placeholder, `toggle_masked`) | `gpui_kit::component::input` | `OutlinedTextField` + `PasswordVisualTransformation` — direct |
| `Tooltip` | `gpui_kit::component::tooltip` | `TooltipBox` (M3 1.3+) or `PlainTooltip`; the reveal button's tooltip is the only use |
| `Icon` (Eye/EyeOff) | `gpui_kit::component::Icon` | direct |
| `field_slot`, `desktop_field_slot` | `components/text_field.rs` (125) | rebuild wrapper: 48 px, 10 radius, 2 px focus ring at 2 px — M3 `OutlinedTextField` differs in every metric |
| `mobile_action_action`, `mobile_action_metrics` | `components/button.rs` | `Button` |
| `Dialog::Alert` (success/failure) | `components/dialog.rs` | see §11 |
| `spinner` | `spinner.rs` | `CircularProgressIndicator` inside a 48 px frame (`LOGIN_SPINNER = 20`, `login.rs:60`) |
| `back_affordance` | `navigation.rs` (75) | `TopAppBar(navigationIcon)` or an explicit row; the app draws its own chevron + destination title |

**Compose sketch**
```kotlin
@Composable fun LoginScreen(kind: LoginKind, state: AppState, actions: Actions)
// BackAffordance("Einstellungen") · Title/Subtitle · LabeledField(Benutzername)
// · LabeledField(Passwort + reveal IconButton) · inline error · Speichern/busy
// · session line + Abmelden  (contained variant: no back row, max 440 dp, pad 24/16)
```

**Platform services:** **secure storage** — the model writes all four slots through
`Platform::save_credential`; Android `SecureCredentialStore.kt`, iOS `KeychainStore.swift`.
Pre-fill reads the same slots (`saved_credentials` `session.rs:311`, called at `app.rs:1275`).
Nothing in the screen touches the keychain directly.

**Tests:** `model/tests/session.rs` — `login_saves_credentials_before_validating:143` (`@req REQ-PLT-01`),
`logout_keeps_credentials:313`, `failing_platform_returns_typed_error_without_panicking:388`
(`@req REQ-SCR-05/06`, `REQ-PLT-06`). App-side: `login.rs:561-658` —
`credential_fields_mask_the_password:575` (`REQ-SCR-05`, `REQ-UI-11`),
`login_inline_error_and_busy_spinner_are_kind_specific:597`, `failure_alert_copy_matches_spec:622`,
`missing_messages_follow_attempt_and_empty_fields:634`, `password_reveal_copy_follows_masking:654`.

---

## 6. Einstellungen (`screens/settings.rs`, 568 lines)

**State:** `State.user_info`, `gourmet_authenticated`, `ventopay_authenticated`, `theme`;
`model.settings_detail()` (`desktop.rs:586`), `model.update_supported()`
(`update.rs:186`), `update_view().row_hint` (`update.rs:539`). Two projections of one screen:
`settings_tab` (pushed / narrow, `:51`) and `desktop_settings_tab` (contained master+detail,
`:195`). Focus handles on the shell: `settings_rows[4]`, `settings_master`,
`appearance_design` (`app.rs:753-772`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | Row tap (5 rows incl. Datenschutz) | `settings.rs:156-159` → `open_detail` `app.rs:1242` | `open_settings_detail` `desktop.rs:565` / `push_screen` `:550`; prefill `saved_credentials` |
| 2 | `Datenschutz` alert | `:162-175` | — (`Dialog::Alert`, copy from `desktop::PRIVACY_PARAGRAPH`) |
| 3 | Wide master keyboard (Up/Down/Home/End) | `:288-311` | — (focus only) |
| 4 | Wide row tap | `:333-338` | `open_settings_detail` |

Rows are `Detail::{LoginKantine, LoginAutomaten, Appearance, Notifications, Updates}`; the
Benachrichtigungen row is compile-time hidden off mobile (`:142-146`) and the Updates row appears
only when `update_supported()` (`:108-116`, `:316-324`).

**Widgets**

| Widget | File | Material3? |
| --- | --- | --- |
| `settings_row` (56 px, icon, title, hint, chevron) | `components/settings_row.rs` (196) | `ListItem` — near-direct, custom metrics |
| `settings_row_desktop` (selected tint, focus handle) | `settings_row.rs` | `NavigationDrawerItem`/`ListItem` with selected colours; the reserved accent rule is custom |
| `split_workspace`, `detail_prompt` | `components/workspace.rs` | rebuild `Row` + divider |
| `Icon` (Utensils/CreditCard/Palette/Bell/RefreshCw/Shield) | `gpui_kit::component::Icon` | direct |

**Compose sketch**
```kotlin
@Composable fun SettingsScreen(state: AppState, actions: Actions, selected: SettingsDetail?)
// Column: section "Konto" · ListItem(Kantine-Zugangsdaten, hint) · ListItem(Automaten…)
// · section "App" · ListItem(Darstellung) · [ListItem(Benachrichtigungen) mobile only]
// · [ListItem(Updates) when supported] · ListItem(Datenschutz → AlertDialog)
// wide (>=720): Row(master=this list, detail=one of the four contained screens)
```

**Platform services:** none directly. `update_supported()` is the platform gate
(`Platform::update_target`, `platform.rs:122`); on the phones it is always `false`, on desktop
`macos-arm64`/`windows-x64`.

**Tests:** App-side `settings.rs:476-568` — `datenschutz_mentions_github_check_only_when_supported:502`
(`REQ-UPD-20`), `mobile_datenschutz_text_unchanged:519`, `notifications_row_hint_stays_on_one_line:531`
(`REQ-UI-15`, `REQ-SCR-04`), `datenschutz_alert_uses_the_approved_aptabase_copy:544`.
Model-side: `model/tests/desktop.rs` — `settings_containment_covers_compact_and_never_duplicates:824`,
`settings_containment_never_pushes_twice_or_mutates:875`, `resize_preserves_settings_projection:762`,
`escape_precedence_preserves_pending:930` (all `@req REQ-SCR-04` / `REQ-UI-10/11`).

---

## 7. Darstellung (`screens/appearance.rs`, 369 lines)

**State:** `State.theme: ThemePreference` (`state.rs:86`), `dark_theme`, `light_theme`
(preset ids); presets from `model/src/tokens.rs::presets(dark)`. No local state; one focus
handle (`appearance_design`, `app.rs:772`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | System / Hell / Dunkel row | `:195-211` | `set_theme_preference` `prefs.rs:53` |
| 2 | Keyboard Left/Right/Up/Down/Home/End | `:184-190` via `step_preference:25` | `set_theme_preference` |
| 3 | Dark preset row | `:250-259` | `set_dark_theme` `prefs.rs:60` |
| 4 | Light preset row | `:250-259` | `set_light_theme` `prefs.rs:68` |
| 5 | Back | `:167-172` | `close_settings_detail` |

**Widgets** (no `crate::components::` imports at all — raw `div` + `gpui_kit::Icon`)

| Widget | File | Material3? |
| --- | --- | --- |
| `appearance_row` (56 px, tint, accent check) | `appearance.rs:56-94` | `RadioButton` + `ListItem`, or `SegmentedButton`; the row tint + check is custom |
| `preset_row` (painted in the preset's own palette + swatch dot) | `appearance.rs:100-155` | **rebuild** — no M3 equivalent for a self-previewing palette row |
| `Icon` (Check) | `gpui_kit::component::Icon` | direct |

**Compose sketch**
```kotlin
@Composable fun AppearanceScreen(state: AppState, actions: Actions)
// [Back] · three ThemeOptionRow(System/Hell/Dunkel, selected check)
// · caption "Dunkles/Helles Farbschema" · PresetRow per preset (swatch + label + check)
```

**Platform services:** none here — but note the theme drives `AppTheme::resolve_presets`
(`theme.rs`) and the iOS/Android OS-appearance reads (`app.rs:1970-1978`:
`platform/ios.rs::is_dark`, `platform/android.rs::is_dark`). In Compose, `isSystemInDarkTheme()`
replaces those two shims.

**Tests:** `model/tests/prefs.rs` — `defaults_are_system_reminder_off_with_no_stored_time:52`,
`theme_round_trips_independently:75` (`@req REQ-UI-05`, `REQ-SCR-07`). App-side
`appearance.rs:320-369` — `selected_row_tints_like_every_other_selected_surface:322`
(`REQ-SCR-07`, `REQ-UI-15`), `appearance_offers_only_the_three_theme_choices:333`,
`option_group_steps_without_wrapping:348`.

---

## 8. Benachrichtigungen (`screens/notifications.rs`, 660 lines)

**State:** `daily_reminder_enabled`, `reminder_time: Option<ReminderTime>`,
`company_location: Option<CompanyLocation>`, `location_busy`, `location_reminder_time`
(06:00–08:45, step 15 min, `notifications.rs:73-76`), `is_at_company`, `log_active`,
`log_expired`, `log_status`, `location_alert` (consumed by the shell at `app.rs:1953-1959`).
Desktop renders a truthful "not available" page instead (`:228-263`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | `Aktiviert` switch | `:268-277` | `set_daily_reminder_enabled` `prefs.rs:107` |
| 2 | Time chip (12 × 15 min, 11:00–13:45) | `:307-312` | `set_daily_reminder_time` `prefs.rs:163` |
| 3 | Android background hint → app settings | `:326-331` | `open_app_settings` `session.rs:295` |
| 4 | `Erinnert um ‹ ›` | `reminder_time_row:127-133` | `set_location_reminder_time` `diagnostics.rs:77` |
| 5 | `Standort setzen` | `:405-409` | `set_company_location_from_current_position` `flows.rs:15` |
| 6 | `Standort entfernen` | `:370-375` | `clear_company_location` `flows.rs:85` |
| 7 | Log 12 h / 24 h | `:519-526` | `activate_diagnostic_log(hours)` `diagnostics.rs:15` |
| 8 | `Log per E-Mail senden` | `:451-467` | `send_diagnostic_log` `diagnostics.rs:173` |
| 9 | `Log verwerfen` | `:470-475` | `clear_diagnostic_log` `diagnostics.rs:21` |
| 10 | Back | `:217-222` | `close_settings_detail` |

The screen also *reads* `refresh_diagnostic_log` indirectly — the shell calls it when the detail
opens (`app.rs:1265-1269`).

**Widgets**

| Widget | File | Material3? |
| --- | --- | --- |
| `Switch` | `gpui_kit::component::switch::Switch` | `Switch` — direct |
| `Icon` (ChevronLeft/Right, Info) | `gpui_kit::component::Icon` | direct |
| `time_chips` (12 chips, scrollbar-free) | `components/time_chips.rs` (100) | `LazyRow` of `FilterChip` — near-direct |
| `segment_options` (12/24 h) | `components/segment_tabs.rs` | `SegmentedButton` |
| `mobile_action_action`, `mobile_action` | `components/button.rs` | `Button` / disabled variant |
| in-screen `section`, `reminder_time_row`, stepper arrows | `notifications.rs:47-181` | rebuild: `ListItem` + custom stepper (`IconButton` ×2 + `Text`) |

**Compose sketch**
```kotlin
@Composable fun NotificationsScreen(state: AppState, actions: Actions)
// [Back] · "Benachrichtigungen"
// section(Bestell-Erinnerung): Switch · LazyRow(TimeChips) · [Android only: hint row]
// section(Standort-Benachrichtigungen): Stepper(Erinnert um 08:45) · Standort setzen | entfernen
// section(Benachrichtigungs-Log): status | Segments(12/24 h) | senden · verwerfen
```

**Platform services — the heaviest screen for this**

| Service | Model entry | Android | iOS |
| --- | --- | --- | --- |
| notification permission + schedule | `prefs.rs:107-235`, `Platform::notify`/`request_notification_permission` | `NotificationService.kt`, `AlarmReceiver.kt` | `NotificationService.swift` |
| location authorisation + one-shot fix + geofence arm/disarm | `flows.rs:15-103`, `Platform::{request_location_authorisation, current_location, start_geofence, stop_geofence, is_geofence_monitoring}` | `LocationService.kt`, `GeofenceBroadcastReceiver.kt` | `LocationService.swift` |
| background reminder evaluation | `lifecycle.rs:288` (`register_background_sync`) | `BackgroundSync.kt`, `BootReceiver.kt` | `BackgroundSync.swift` |
| email export | `diagnostics.rs:173` → `Platform::compose_email` | `PlatformBridge.kt:353` | `PlatformBridge.swift` |
| app settings | `session.rs:295` | `PlatformBridge.kt:344` | `PlatformBridge.swift` |

The 200-entry log cap lives in the core (`src/core/src/notify/log.rs:10,192`) — untouched by the
port; the screen only shows `log_status`.

**Tests:** `model/tests/flows.rs` — `location_flow_aborts_without_always_authorisation:68`,
`location_flow_aborts_when_notifications_are_denied:94`,
`location_flow_saves_the_fix_and_starts_the_geofence:114`,
`location_flow_alerts_fehler_when_the_fix_fails:148`,
`clear_company_location_stops_geofence_and_clears_core:165`,
`geofence_exit_runs_core_decisions_and_updates_the_flag:199`,
`reminder_toggle_denied_leaves_switch_off_with_berechtigung_fehlt:253`,
`enabling_schedules_the_reminder_and_disabling_cancels_the_same_id:292`,
`reminder_time_persists_under_its_own_keys_and_in_core:357`,
`out_of_range_reminder_times_are_rejected:402`, `diagnostic_log_state_machine:476`,
`permission_answers_are_reported_with_their_kind:604` — 17 tests, `@req REQ-PLT-02/03/04/06`,
`REQ-SCR-08`. App-side `notifications.rs:592-660` — `notification_actions_use_the_shared_hierarchy:609`,
`notifications_keep_pinned_times_and_action_floor:630`,
`log_duration_segment_marks_only_the_current_choice:644`.

---

## 9. Updates (`screens/updates.rs`, 829 lines) — desktop only

**State:** the model's projection pair: `model.update_state()` (`update.rs:191`) and
`model.update_view()` (`:539`); `UpdateState` (15 variants, `GALLERY_STATES`
`updates.rs:457-473`), `UpdateView` (`installed`, `state_line`, `notes`, `progress`, `actions`,
`actions_disabled`, `switch_on`). Shell keeps `last_update_state` (`app.rs:775`) so the Windows
handoff quits on the transition only (`quit_after_handoff:183`, `app.rs:2000-2002`).

**Actions**

| # | Action | Handler | Model call |
| --- | --- | --- | --- |
| 1 | Auto-check switch | `:259-266` | `set_auto_update_check` `update.rs:206` |
| 2 | Action button (Check/Download/Skip/Install+Quit/Reveal) | `:420-434` → `action_dispatch:130` → `dispatch_update:171` | `check_for_update` `:220` / `start_update_download` `:271` / `skip_update` `:354` / `hand_off_update` `:370` |
| 3 | Back | `:252-257` | `close_settings_detail` |
| 4 | Launch check (once, after bootstrap) | `launch_update:203` ← `app.rs:1138` | `check_for_update(UpdateTrigger::Launch)` |
| 5 | Hourly check | `tick_update:196` ← `app.rs:920-929` | `check_for_update(Periodic)` |
| 6 | Handoff quit | `quit_after_handoff:183` ← `app.rs:2000` | `cx.quit()` / Compose: finish activity |

**Widgets**

| Widget | File | Material3? |
| --- | --- | --- |
| `Switch` | `gpui_kit::component::switch::Switch` | `Switch` — direct |
| `desktop_action_state` | `components/button.rs` | `Button` with `enabled = !actions_disabled` |
| progress bar (6 px, `progress/100`) | `updates.rs:356-377` | `LinearProgressIndicator(progress)` — direct |
| paragraphs / hairlines | `updates.rs:221-237` | `Text` + `HorizontalDivider` |

**Compose sketch**
```kotlin
@Composable fun UpdatesScreen(state: AppState, actions: Actions)
// [Back] · "Updates" · Installierte Version / view.installed · divider
// · Switch(Automatisch nach Updates suchen) · view.stateLine · notes + GitHub link
// · progress bar · Button row from view.actions (disabled while running)
```

**Platform services:** the updater itself. `Platform::{update_target, update_staging_dir,
verify_update_artifact, hand_off_update}` (`platform.rs:122-144`) — desktop host only
(`app/src/desktop/update.rs`, `desktop/macos.rs`). On the phones `update_supported()` is false and
this screen is unreachable; **if the port is phones-only this whole screen can ship later**.

**Tests:** `model/tests/update.rs` — 19 tests (`REQ-UPD-07/10/11/12/13/15/16`):
`launch_checks_once_when_switch_on:408`, `launch_does_nothing_when_switch_off:437`,
`manual_check_ignores_switch_and_clears_skip:505`, `periodic_check_while_ready_makes_no_core_call:535`,
`second_request_while_running_makes_no_core_call:593`, `available_then_download_then_ready_on_windows_target:694`,
`macos_target_verifies_before_ready:731`, `skip_hides_version_from_automatic_checks_only:819`,
`unsupported_host_and_evidence_mode_make_no_request:856`, `failed_automatic_check_is_state_only:894`,
`handoff_quit_and_reveal_never_claim_installed:937`, `switch_and_last_check_persist_across_models:1049`,
`update_view_copy_matches_design_table:1100`, `row_hint_reports_available_version:1276`.
App-side `updates.rs:648-829` — `updates_detail_renders_the_model_view:679`,
`buttons_disable_while_running:710`, `gallery_lists_every_detail_state:744`,
`only_the_installer_handoff_quits:766`, `failure_rows_are_distinguished:812`.

---

## 10. Effort sizing

| Screen | Lines | Widget types (local + kit) | Distinct user actions | Model fns reached | Platform services | Model tests touching it |
| --- | --- | --- | --- | --- | --- | --- |
| Menüs | 1,557 | 10 + 0 | 12 | 11 | — | 18 + 4 app |
| Bestellungen | 1,319 | 8 + 0 | 13 (+1 timer) | 10 | — | 15 + 5 app |
| Abrechnung | 1,193 | 8 + 1 | 6 | 7 | — | 13 + 4 app |
| Login | 658 | 4 + 3 | 5 | 3 | secure storage | 3 + 5 app |
| Einstellungen | 568 | 3 + 1 | 4 | 4 | (update gate) | 4 app + 4 model |
| Darstellung | 369 | 2 + 1 | 5 | 3 | — | 2 + 3 app |
| Benachrichtigungen | 660 | 4 + 2 | 10 | 9 | notify, location, geofence, background sync, email, app settings | 17 + 3 app |
| Updates | 829 | 2 + 1 | 6 | 4 | desktop updater | 19 + 6 app |
| **Shell (`app.rs`)** | **4,114** | tabs/rail, dialog, toast, banner, loading overlay, day navigator | navigation, refresh, escape, commands | 20+ | — | navigation 9, desktop 22, lifecycle 10 |
| **Components (`components/`)** | **8,810** | 24 modules | — | — | — | inline unit tests per module |

Ordering by risk, not by size: Benachrichtigungen (services) → Menüs (gesture math) →
shell/dialog/focus → Bestellungen → Abrechnung → Login → Einstellungen → Darstellung → Updates.

## 11. Navigation graph

```
NavigationBar / NavigationRail  (Tab::ALL, model/src/navigation.rs:75)
├── Menüs ──────────── root Screen::Menus          (no push)
├── Bestellungen ───── root Screen::Orders         (no push)
├── Abrechnung ─────── root Screen::Billing        (no push)
└── Einstellungen ──── root Screen::Settings
        └── push Screen::SettingsDetail  (only pushable screen, navigation.rs:18-24)
                ├── SettingsDetail::Profile       → LoginKantine    (login.rs)
                ├── SettingsDetail::Security      → LoginAutomaten  (login.rs)
                ├── SettingsDetail::Data          → Appearance      (appearance.rs)
                ├── SettingsDetail::Notifications → Notifications   (notifications.rs, mobile only)
                └── SettingsDetail::Advanced      → Updates         (updates.rs, desktop only)
```

- Tab tap on another tab: stack resets to that tab's root, departing preview/cursor and
  `settings_detail` cleared (`desktop.rs:454-466`). Re-tap on the active tab: strict no-op in the
  model; the shell turns it into a hidden refresh (`app.rs:2091`).
- ≥720 px desktop: `settings_contained()` is true, so Settings + detail render **side by side**
  and nothing is pushed (`app.rs:1738-1756`, `settings.rs:195`); <720 and every phone: the detail
  is a pushed screen with a back affordance (`navigation.rs::back_affordance`).
- Back/Esc: modal → batch selection → preview → settings detail → nothing
  (`desktop.rs:593-613`); on Android `Nothing` leaves the app (`app.rs:1530`).
- Notification tap: core route string → `open_screen` (`desktop.rs:471-487`) → `select_tab`.
- Overlays are not screens: `Dialog` (`dialog.rs:26`), `Toast` (`toast.rs`),
  `broadcast_banner` (`app.rs:2102-2118`), `loading_overlay` (desktop), the Menüs pending dock.

## 12. Top 10 hardest to port (grounded)

1. **The day strip and the day carousel.** `components/day_navigator.rs` (741 lines) plus
   `components/carousel.rs` (327) implement travel, rubber-band damping at the ends, chip-boundary
   snapping (`strip_snap`, `strip_reveal`), momentum-tail suppression (`menus.rs:873-885`), and a
   3-page percentage layout with per-page cross-fade (`menus.rs:148-181`). `HorizontalPager` gives
   paging, but the snap-to-chip, the 30 % edge damping and the "release starts from the painted
   pixel" rule (`menus.rs:803-809`) are hand-written and tested only through behaviour.
2. **The dialog system.** `components/dialog.rs` (639) is not a platform alert: one visible
   dialog, a `DialogResolution` that guarantees one resolution per open (`dialog.rs:80-100`,
   `app.rs:1342-1362`), a focus trap across two buttons, and — on a confirmed delete — focus
   restore to the *nearest surviving row* of the model's reconciled cursor (`app.rs:1459-1513`,
   `FocusRestore` `app.rs:227-258`). `AlertDialog` gives none of that.
3. **Model-owned master/detail geometry.** `DesktopGeometry` (`desktop.rs:408`), the 720 px
   `layout_mode` (`:401`), the 56/44 split and the rail width (`components/desktop_navigation.rs`)
   are the single source of column widths; `app.rs:532-556` derives the compact column from the
   same tokens. Compose `WindowSizeClass` is a *different* breakpoint model — adopt the model's
   numbers or the 719↔720 containment test (`desktop.rs:824`) breaks.
4. **Measured dock height reservation.** The Menüs dock's height is measured at the current text
   metrics and reserved by the shell *before* painting (`menus.rs:316-326`, `app.rs:2142-2176`);
   the last list row must clear it. Compose needs `SubcomposeLayout`/`onTextLayout` to keep the
   same reservation instead of a hard-coded spacer.
5. **Single-flight mutation guarding.** `MutationGate` (`app.rs:362-390`) is claimed
   synchronously before the model's `busy` can arrive; every submit/cancel/batch path depends on
   it (`menus.rs:701`, `orders.rs:497,614`, `login.rs:480`). The model's own guards
   (`model/tests/orders.rs:338,565`) cover the flow, not the pre-spawn window. Losing this
   reintroduces double submits.
6. **Every blocking flow must stay off the UI thread.** `run_blocking` (`app.rs:266`) and
   `dispatch_billing_action` (`billing.rs:758`) exist because model calls block on the model's
   runtime; `app.rs:262-265` records that inline submit froze the screen. Over FFI this becomes
   the main design constraint: commands on `Dispatchers.Default`, immutable state snapshots to
   the UI, no model call on the composition thread.
7. **Keyboard/focus parity.** Roving list cursors (`RecordListFocus`, `record_table.rs`),
   per-screen `on_key_down` maps (`menus.rs:1084`, `orders.rs:770`, `billing.rs:920`,
   `settings.rs:288`, `appearance.rs:184`), scoped shortcut dispatch
   (`desktop.rs:428-437,627`) and Esc precedence (`desktop.rs:593`). Compose has
   `FocusRequester`/`onKeyEvent`, but the *scope contract* (modal > text-input > workspace) has
   to be re-implemented and re-tested; the model tests (`desktop.rs:992`) assume the shell reports
   `set_modal_open` / `set_text_input_focused` (`desktop.rs:440-448`).
8. **Text-input identity across reprojection.** One `InputState` per entry, kept across the
   719↔720 containment flip, pre-filled from secure storage only on entry
   (`app.rs:215-218,1242-1289`; test `app.rs:3722`). In Compose the field state must be hoisted
   with `remember(detail)` *outside* the layout branch, or a resize wipes typed credentials.
   (The Android `InputConnection` hack — `lib.rs:452-509`, `app.rs:98-142` — disappears and is a
   genuine win.)
9. **Benachrichtigungen' four-service fan-out.** One screen drives notification permission,
   geofence arm/disarm, one-shot location, background-sync registration, email export and app
   settings — each with a typed failure that becomes a specific `Alert`
   (`state.rs:16-66`; `flows.rs:68-165`). The screen (`notifications.rs:210-590`) also has to
   render the *desktop* "not available" truthfully instead of dead controls (`:228-263`), a
   compile-time `cfg!` that must become a capability check.
10. **Compile-time platform branching inside screens.** Four screens branch on
    `cfg!(target_os = ...)` (`settings.rs:143`, `notifications.rs:228,323`, `app.rs:1793`
    Updates-detail), and two read OS appearance through shims (`app.rs:1970-1978`). Compose
    Multiplatform has `expect/actual` and one shared UI — every one of these branches has to be
    re-decided once (capability from `Platform::capabilities`, `platform.rs:116`) or the iOS build
    will show a row the platform cannot honour.

Adjacent, lower risk but easy to get wrong: de-AT money/date formatting is already Rust
(`model/src/format.rs:1-121`, `€ 12,34`); if Compose re-formats with `LocalizedString`, the two
apps diverge. Keep every string from the model or the Rust `format_*` helpers.

## 13. Parity rules from `AGENTS.md` — where each one lives today

| Rule | Enforced at | Port must |
| --- | --- | --- |
| persist-before-validate | `session.rs:127-148`, `:229-231`; test `session.rs:143` | keep model call order, never add a Kotlin-side pre-validation |
| logout keeps credentials | `session.rs:266-294` (`clear_credential` is never called); test `session.rs:313` | do not "clean up" keychain on logout |
| cookies retained across logout | core-side (`src/core`), model only clears state (`session.rs:270-283`) | no change |
| device-local midnight for upcoming/past | `src/core/src/features/orders.rs:206` (`split`); separately, menu `today_key` uses Europe/Vienna (`model/src/format.rs:106`) | preserve the core split; do not substitute the menu day key |
| de-AT formatting | `model/src/format.rs:17` (`format_eur`), used at `billing.rs:596-659` | format in Rust only |
| 200-entry notification log cap | `src/core/src/notify/log.rs:10,192` | untouched |
