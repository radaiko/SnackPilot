//! App shell — docs/requirements/04-ui-ux.md §2 (tab bar), §3.4 (settings),
//! §3.5 (back affordance), §4.1 (dialogs), §4.2 (loading), §4.8 (toast).
//!
//! One `Root` (mounted by `crate::mount`) hosts this view: the four-tab shell
//! over a push/pop stack from [`snackpilot_model::navigation`], with the
//! overlays painted last (gpui has no `z_index`). Safe-area insets come from
//! the host (gpui-mobile), the desktop has none.
//! @req REQ-UI-03 @req REQ-UI-04 @req REQ-UI-07

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
#[cfg(any(target_os = "ios", target_os = "android"))]
use gpui_kit::component::WindowExt;
use gpui_kit::component::{Icon, Sizable, Theme, ThemeMode};
use snackpilot_model::desktop::{HostKind, LayoutMode};
use snackpilot_model::navigation::{
    ListKind, Navigation, Screen, SettingsDetail as ModelSettingsDetail, Tab,
};
use snackpilot_model::{format_day_short, AppModel, LaunchStage, State};

use crate::components::broadcast_banner::broadcast_banner;
use crate::components::carousel::Carousel;
use crate::components::day_navigator::day_navigator;
use crate::components::desktop_navigation::desktop_rail;
use crate::components::dialog::{
    dialog_key, dialog_move, dialog_overlay, Dialog, DialogKey, DialogResolution,
};
use crate::components::loading_overlay::desktop_loading_overlay;
use crate::components::record_table::RecordListFocus;
use crate::components::refresh_bar::refresh_bar;
use crate::components::tab_bar::{tab_bar, TabSelect, BAR_HEIGHT};
use crate::components::toast::{
    desktop_toast, toast_overlay_for, Toast, ToastPhase, HOLD_DURATION, SLIDE_DURATION,
};
use crate::components::workspace::workspace_header;
use crate::navigation::ClickHandler;
use crate::screens::appearance::appearance_screen;
use crate::screens::billing::{billing_tab, desktop_billing_tab};
use crate::screens::login::{login_screen, LoginKind};
use crate::screens::menus::{desktop_menus_tab, menus_dock, menus_dock_height, menus_tab};
use crate::screens::notifications::notifications_screen;
use crate::screens::orders::{cutoff_repaint_due, desktop_orders_tab, orders_tab};
use crate::screens::settings::{desktop_settings_tab, placeholder_detail, settings_tab};
use crate::theme::{self, AppTheme};

/// The pushed settings screens (one detail at a time under
/// `Screen::SettingsDetail`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Detail {
    Settings,
    LoginKantine,
    LoginAutomaten,
    Appearance,
    Notifications,
    Updates,
}

/// App screen → the model-owned settings-detail kind. The model is
/// authoritative (REQ-UI-10); this is the presentation name of the same
/// section, not a second source of truth.
fn model_settings_detail(detail: Detail) -> Option<ModelSettingsDetail> {
    match detail {
        Detail::Settings => None,
        Detail::LoginKantine => Some(ModelSettingsDetail::Profile),
        Detail::LoginAutomaten => Some(ModelSettingsDetail::Security),
        Detail::Appearance => Some(ModelSettingsDetail::Data),
        Detail::Notifications => Some(ModelSettingsDetail::Notifications),
        // D7: the Updates detail is the settings' Advanced section.
        Detail::Updates => Some(ModelSettingsDetail::Advanced),
    }
}

/// Model-owned settings-detail kind → the app screen that renders it.
fn detail_from_model(detail: Option<ModelSettingsDetail>) -> Detail {
    match detail {
        Some(ModelSettingsDetail::Profile) => Detail::LoginKantine,
        Some(ModelSettingsDetail::Security) => Detail::LoginAutomaten,
        Some(ModelSettingsDetail::Data) => Detail::Appearance,
        Some(ModelSettingsDetail::Notifications) => Detail::Notifications,
        Some(ModelSettingsDetail::Advanced) => Detail::Updates,
        None => Detail::Settings,
    }
}

/// Mobile keyboard driver decision: `Some(true)` show, `Some(false)` hide,
/// `None` no change (§3.6 typing proof, task 5.4).
#[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
fn keyboard_action(up: bool, focused: bool) -> Option<bool> {
    (focused != up).then_some(focused)
}

// The field the Android text router lands characters in. `sync_keyboard` swaps
// it whenever focus moves; the router reads it on each chunk. A thread-local
// rather than shell state because the router is a process-wide callback with no
// handle back into the view (REQ-SCR-05/06).
#[cfg(target_os = "android")]
thread_local! {
    static TEXT_INPUT_FIELD: std::cell::RefCell<Option<Entity<InputState>>> =
        const { std::cell::RefCell::new(None) };
}

/// Turn one text-input chunk from the Android host into the focused field's
/// next value (REQ-SCR-05/06). `\x08` is the host's backspace and the escape
/// sequences are its caret nudges; every other character is appended. Returns
/// `None` when nothing changes, so a key the field cannot use does not repaint.
///
/// The Android host has no `InputConnection`: a `NativeActivity` cannot own
/// one, and the pinned `gpui-mobile` stores the field's input handler without
/// ever invoking it. It therefore reports each character through
/// `dispatch_text_input` and this applies it, which is the same edit the
/// `PlatformInputHandler` performs on the other hosts.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(crate) fn apply_text_input(value: &str, text: &str) -> Option<String> {
    let mut chars: Vec<char> = value.chars().collect();
    let mut changed = false;
    // The host reports its caret nudges as the escape sequences it uses for
    // arrow/Home/End. They carry no text, and this path rewrites the whole
    // value, so a sequence is consumed and skipped where it appears.
    const NUDGES: [&str; 4] = ["\x1b[D", "\x1b[C", "\x1b[H", "\x1b[F"];
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(nudge) = NUDGES.iter().find(|n| rest.starts_with(*n)) {
            rest = &rest[nudge.len()..];
            continue;
        }
        let c = rest.chars().next().expect("non-empty");
        rest = &rest[c.len_utf8()..];
        if c == '\x08' {
            changed |= chars.pop().is_some();
        } else {
            chars.push(c);
            changed = true;
        }
    }
    changed.then(|| chars.into_iter().collect())
}

/// Debug knob (`--log-kb`): appends keyboard-driver transitions to the app's
/// temp dir so the UI test can tell whether the driver or UIKit dropped the
/// keyboard (§3.6 typing proof, task 5.4). Read on the host via
/// `xcrun simctl get_app_container <udid> <bundle> data`/tmp/sp54-kb.log.
pub(crate) fn kb_log(line: &str) {
    #[cfg(target_os = "ios")]
    if std::env::args().any(|a| a == "--log-kb") {
        use std::io::Write;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(std::env::temp_dir().join("sp54-kb.log"))
        {
            let _ = writeln!(f, "{stamp} {line}");
        }
    }
    #[cfg(not(target_os = "ios"))]
    let _ = line;
}

/// The workspace header's refresh action, one per tab (brief "Workspace
/// header": Menüs, Bestellungen and Abrechnung have one, Einstellungen none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefreshIntent {
    Menus,
    Orders,
    Billing,
}

/// Which refresh the active tab dispatches; `None` means no header action.
///
/// Abrechnung has none: the 15-minute tick, a foreground return and every month
/// switch already fetch it, so a manual refresh there was a button that only
/// repeated work the app does itself.
pub(crate) fn refresh_intent(tab: Tab) -> Option<RefreshIntent> {
    match tab {
        Tab::Menus => Some(RefreshIntent::Menus),
        Tab::Orders => Some(RefreshIntent::Orders),
        Tab::Billing | Tab::Settings => None,
    }
}

/// What a second tap on the tab that is already open refetches — the hidden
/// refresh. It covers Abrechnung too, which has no header action because it
/// refreshes itself on every tick and month switch; a person asking for it by
/// hand is a different thing. Einstellungen fetches nothing, so it has none.
pub(crate) fn force_refresh_intent(tab: Tab) -> Option<RefreshIntent> {
    match tab {
        Tab::Billing => Some(RefreshIntent::Billing),
        other => refresh_intent(other),
    }
}

/// Run one existing model refresh. These APIs block on the model's own
/// runtime, so the desktop shell calls them off the render thread.
fn run_refresh(model: &AppModel, intent: RefreshIntent) {
    match intent {
        RefreshIntent::Menus => model.refresh_menus(),
        RefreshIntent::Orders => model.refresh_orders(),
        RefreshIntent::Billing => model.reload_billing(),
    }
}

/// Whether entering `requested` must create fresh credential inputs. Re-entering
/// the same open form, or crossing 719↔720 while it is open, keeps the one
/// instance and its unsaved text (REQ-UI-10); leaving and returning creates a
/// fresh prefill.
pub(crate) fn should_create_inputs(current: Detail, requested: Detail, has_inputs: bool) -> bool {
    matches!(requested, Detail::LoginKantine | Detail::LoginAutomaten)
        && (current != requested || !has_inputs)
}

/// Where a closing dialog hands focus back (REQ-UI-14). The captured control is
/// exact while the record it belonged to still exists. A confirmed flow that
/// deleted that record also unmounts the control, so the wide workspace hands
/// focus to the nearest surviving row of the same list — the identity the
/// model reconciled its cursor to — and only falls back to the screen heading
/// when no row survives at all. The narrow shell keeps the incumbent restore
/// because it renders no persistent heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusRestore {
    Origin,
    Nearest,
    Heading,
}

/// Which row a closing dialog may hand focus to: the model reconciled cursor,
/// but only while this render shows that row. A refresh, filter or segment
/// change can leave the cursor naming an unmounted record whose handle the
/// list has pruned; the restore then falls back instead of focusing a dead
/// handle (REQ-UI-14).
pub(crate) fn nearest_restore_cursor<'a>(
    cursor: Option<&'a str>,
    rendered: &[String],
) -> Option<&'a str> {
    cursor.filter(|id| rendered.iter().any(|visible| visible == id))
}

pub(crate) fn focus_restore(
    desktop: bool,
    origin_record_survives: bool,
    nearest_row_survives: bool,
) -> FocusRestore {
    if !desktop || origin_record_survives {
        FocusRestore::Origin
    } else if nearest_row_survives {
        FocusRestore::Nearest
    } else {
        FocusRestore::Heading
    }
}

/// Run one blocking model flow off the UI thread.
///
/// Every host does this: inline, a submit or cancel froze the screen until the
/// store answered, so the button that was meant to show its own progress could
/// not even paint it. The model's flows block on its own runtime, not on the
/// render thread, and the hub notifies the shell when each phase lands.
pub(crate) fn run_blocking(_host: HostKind, cx: &mut App, action: impl FnOnce() + Send + 'static) {
    cx.background_executor()
        .spawn(async move { action() })
        .detach();
}

/// How one Menüs row activation behaves per host (task 1.3): the phone shell
/// keeps the incumbent card/FAB toggle, while the desktop shell only previews,
/// so selecting a row can never add or remove a pending change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuRowAction {
    Toggle,
    Preview,
}

/// The Menüs workspace the shell renders: the desktop split (preview only) on
/// every desktop layout, the incumbent mobile tab on the phone shell.
fn menu_row_action(layout: LayoutMode) -> MenuRowAction {
    if layout == LayoutMode::Phone {
        MenuRowAction::Toggle
    } else {
        MenuRowAction::Preview
    }
}

/// How one Bestellungen row activation behaves on the desktop shell (task
/// 1.4): the 44 px batch-check column toggles that one ID, while the row body
/// only previews, so activating a row can never approve, cancel or check it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrderRowEffect {
    Preview,
    ToggleCheck,
}

pub(crate) fn order_row_effect(on_checkbox: bool, selection_mode: bool) -> OrderRowEffect {
    if on_checkbox && selection_mode {
        OrderRowEffect::ToggleCheck
    } else {
        OrderRowEffect::Preview
    }
}

/// The batch-check column's handler decision, extracted so the click wiring
/// and its test share one rule: a check toggles its one ID only while the
/// selection mode is active; everywhere else it previews.
pub(crate) fn desktop_check_effect(selection_mode: bool) -> OrderRowEffect {
    order_row_effect(true, selection_mode)
}

/// The desktop detail's explicit cancel action (task 1.4): past orders offer
/// none, the affected order shows `Wird storniert`, the cutoff keeps the
/// action visible but disabled with its own notice, and any other blocking
/// dispatch leaves it inert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrderCancelState {
    Hidden,
    InFlight,
    Cutoff,
    Busy,
    Ready,
}

pub(crate) fn order_cancel_state(
    past: bool,
    cancelling_this: bool,
    cutoff: bool,
    blocked: bool,
) -> OrderCancelState {
    if past {
        OrderCancelState::Hidden
    } else if cancelling_this {
        OrderCancelState::InFlight
    } else if cutoff {
        OrderCancelState::Cutoff
    } else if blocked {
        OrderCancelState::Busy
    } else {
        OrderCancelState::Ready
    }
}

/// Whether a desktop mutation entry point must no-op: a submit or another
/// blocking operation is already dispatched, so a double activation cannot
/// toggle again or order twice (task 1.3 acceptance).
pub(crate) fn desktop_mutation_blocked(busy: bool, order_progress: bool) -> bool {
    busy || order_progress
}

/// The shell's in-flight claim for a dispatched menu mutation (task 1.3):
/// the model marks `busy` only after `submit_orders` is spawned, so the shell
/// claims synchronously before the spawn. The claim lives on the shell so the
/// blocked visual state covers the whole workspace, and it is released by the
/// ticket when the dispatch ends.
#[derive(Clone, Default)]
pub(crate) struct MutationGate(Arc<AtomicBool>);

impl MutationGate {
    /// Whether a dispatched mutation still holds the gate.
    pub(crate) fn is_claimed(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Claim the gate for one dispatch. `None` while a blocking operation
    /// runs or another dispatch still holds the claim, so a double activation
    /// cannot reach the core twice.
    pub(crate) fn claim(&self, busy: bool, order_progress: bool) -> Option<MutationTicket> {
        if desktop_mutation_blocked(busy, order_progress) {
            return None;
        }
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| MutationTicket(Arc::clone(&self.0)))
    }
}

/// Releases its [`MutationGate`] when the dispatched mutation ends, including
/// on an unwind (the model's `ClearClaim` has the same shape).
pub(crate) struct MutationTicket(Arc<AtomicBool>);

impl Drop for MutationTicket {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Dispatch a refresh at the shared intent boundary: the blocking model call
/// moves to the background executor, so the cached content keeps painting while
/// the existing flow runs. Nothing extra is requested — the same model methods
/// run, and their state notifications repaint the shell.
pub(crate) fn dispatch_refresh(model: &Arc<AppModel>, intent: RefreshIntent, cx: &mut App) {
    // A refresh is a network fetch on every host. Inline, it froze the phone
    // for as long as the store took to answer, so the user saw a dead screen
    // instead of the progress the model reports.
    let model = Arc::clone(model);
    cx.background_executor()
        .spawn(async move { run_refresh(&model, intent) })
        .detach();
}

/// Safe-area insets (top, bottom, left, right) in logical px, read from the
/// host platform. Android asks the live window, and takes the larger of its
/// content-rect and system-bar bottom insets: gesture navigation's transparent
/// bar can leave the content rect at 0 while the gesture indicator still
/// overlays the window (SPI-2). The top takes the larger of the content rect
/// and the live display-cutout bottom edge, so the whole punch hole is always
/// reserved (REQ-UI-15). iOS reads the inset of the GPUI view itself,
/// which is the inset that is *left* for the content: the host anchors that
/// view inside a UIKit view (`Host/App.swift`: `safeAreaLayoutGuide.topAnchor`
/// and the keyboard layout guide), so the view's own `safeAreaInsets` is 0 once
/// the status band and home indicator are already outside it, and the real
/// notch value when it spans the screen. Desktop has none. Never add a device
/// fallback on top of that measurement: assuming the 59/34 iPhone insets for an
/// embedded view applies the status band a second time (task 1.3 review — the
/// captured dead band under the status bar).
fn safe_area() -> (f32, f32, f32, f32) {
    #[cfg(target_os = "android")]
    {
        let measured = {
            if let Some(platform) = gpui_mobile::android::jni::platform() {
                if let Some(window) = platform.primary_window() {
                    let insets = window.safe_area_insets_logical();
                    (insets.top, insets.bottom, insets.left, insets.right)
                } else {
                    gpui_mobile::safe_area_insets()
                }
            } else {
                gpui_mobile::safe_area_insets()
            }
        };
        let (top, bottom, left, right) = measured;
        return (
            crate::platform::android::top_inset(
                top,
                crate::platform::android::window_cutout().map(|c| c.safe_top.max(c.hole_bottom)),
            ),
            crate::platform::android::bottom_inset(
                bottom,
                crate::platform::android::window_bottom_inset(),
            ),
            left,
            right,
        );
    }
    #[cfg(not(target_os = "android"))]
    {
        gpui_mobile::safe_area_insets()
    }
}

/// The live display cutout, read once per frame by the shell. Android is the
/// only host with a punch hole; every other host reports none.
#[cfg(target_os = "android")]
fn cutout() -> crate::platform::android::Cutout {
    crate::platform::android::window_cutout().unwrap_or_default()
}

#[cfg(not(target_os = "android"))]
fn cutout() -> crate::platform::android::Cutout {
    crate::platform::android::Cutout::default()
}

/// Breathing room between the measured safe-area top and the compact screen's
/// own first row. There is no page title: the tab bar below already names the
/// destination, and the 64 px a title row cost were list height.
pub(crate) const CONTENT_TOP: f32 = 8.;
/// Scroll-end breathing room between the content and the navigation.
pub(crate) const SCROLL_END_GAP: f32 = 8.;

/// The measured bottom obstruction a scrolled compact surface must clear
/// (REQ-UI-15/REQ-UI-16): the Menüs dock's band when it is present, plus the
/// 8 px scroll-end gap.
///
/// The navigation bar and its safe-area strip are painted *in flow* below the
/// content, so they already shorten it; subtracting [`reserved_height`] again
/// here cost every compact surface 90 px of list (the Abrechnung capture showed
/// the receipts clipped one row short with dead space under the card). Only the
/// dock is an overlay, and it sits [`crate::components::fab::DOCK_GAP`] above
/// the bar, so its band is what has to be reserved.
pub(crate) fn obstruction_reservation(_safe_bottom: f32, dock_height: f32) -> f32 {
    dock_height + SCROLL_END_GAP
}

/// The top edge of the platform navigation above the window bottom: the
/// in-flow bar's own height plus its safe-area strip on Android, the floating
/// iOS pill's bottom inset plus its 56 px height. A compact surface's dock sits
/// [`crate::components::fab::DOCK_GAP`] above this line.
pub(crate) fn navigation_top(safe_bottom: f32) -> f32 {
    BAR_HEIGHT + safe_bottom
}

/// The compact column's one bottom inset: the navigation height plus the 8 px
/// scroll-end gap, plus the dock's measured band when the Menüs dock is
/// present. No screen paints a second bottom inset of its own.
pub(crate) fn compact_content_bottom(plan: &CompactShellPlan) -> f32 {
    plan.reservation
}

/// The compact frame `render` paints: the one measured safe-area top, outside
/// the centred column, and the screen's own small offset inside it. Returned as
/// data so a test asserts the composed distance instead of the plan's
/// constants.
/// The two page carousels the compact shell owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CarouselPage {
    Days,
    Months,
    Strip,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CompactFrame {
    /// Top padding above the screen's first row.
    pub top: f32,
}

/// Compose the measured inset with the content's own offset. The screen's first
/// row is the top of the page: no title row repeats the tab's name.
pub(crate) fn compact_frame(plan: &CompactShellPlan) -> CompactFrame {
    CompactFrame {
        top: plan.safe_top + CONTENT_TOP,
    }
}

/// One compact-shell presentation plan: exactly one heading, one centred
/// content frame, one navigation surface and the incumbent active-tab identity,
/// with the safe-area top applied once and a measured obstruction reservation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CompactShellPlan {
    /// `min(viewport − 32, 560)`, or the 440 px form cap on a credential form.
    pub content_width: f32,
    /// Measured clearance the scrolled content keeps free at its end.
    pub reservation: f32,
    /// The platform navigation stays visible on pushed screens too.
    pub bar_visible: bool,
    /// A push never changes which destination is active.
    pub active: Tab,
    /// The shell applies the safe-area top once, outside the column.
    pub safe_top: f32,
}

/// Build the compact plan for one frame (REQ-UI-03/REQ-UI-04/REQ-UI-15). The
/// model still owns navigation, selection and identity; this only projects the
/// compact geometry the design fixes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compact_shell_plan(
    host: HostKind,
    reported_width: f32,
    viewport_width: f32,
    tab: Tab,
    form: bool,
    safe_top: f32,
    safe_bottom: f32,
    dock_height: f32,
) -> CompactShellPlan {
    let width = crate::compact_width(reported_width, viewport_width);
    let geometry = crate::compact_column(host, width);
    CompactShellPlan {
        // A credential form keeps the 440 px cap inside the same column; the
        // shell owns the cap so no screen derives its own.
        content_width: geometry
            .map(|g| if form { g.form } else { g.content })
            .unwrap_or(width),
        reservation: obstruction_reservation(safe_bottom, dock_height),
        bar_visible: true,
        active: tab,
        safe_top,
    }
}

/// The launch mark's minimum stay: shorter and it reads as a flicker instead of
/// a start.
const LAUNCH_MIN: Duration = Duration::from_millis(500);
/// How long a refresh stays fresh. The 15-minute tick and a foreground return
/// both go through [`AppShell::auto_refresh`]; a return inside the window costs
/// no request, which is what keeps the phone from reloading on every glance.
pub const AUTO_REFRESH: Duration = Duration::from_secs(15 * 60);

/// The host's update tick (REQ-UPD-11): one ask per hour. The model's own
/// cadence rule decides whether the switch and the 24 hours allow a check.
pub const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);

/// Whether an automatic refresh is due: nothing has been refreshed yet, or the
/// last one is at least [`AUTO_REFRESH`] old. The single rule behind both the
/// tick and the foreground return.
pub fn refresh_due(last_refresh: Option<Instant>) -> bool {
    last_refresh.is_none_or(|at| at.elapsed() >= AUTO_REFRESH)
}

/// The mark's own bound is [`LAUNCH_MIN`] and nothing else: past it the shell
/// paints what it has — the cached week, or the credential gate — while the
/// launch order keeps signing in behind it. Holding the mark until the network
/// answered meant a slow sign-in showed a start screen and then a spinner.

/// Whether the launch mark still covers the shell: from the first frame for
/// exactly [`LAUNCH_MIN`]. The launch order is not waited for — its sign-in is
/// background work and the shell has cached data to paint meanwhile.
fn launch_visible(elapsed: Duration) -> bool {
    elapsed < LAUNCH_MIN
}

/// The status line under the start mark: what the launch order is doing, in
/// the app's own words, so a cold launch explains itself.
fn launch_status(stage: LaunchStage) -> &'static str {
    match stage {
        LaunchStage::Preparing => "Oberfläche wird vorbereitet",
        LaunchStage::Connecting => "Verbindung wird hergestellt",
        LaunchStage::SigningIn => "Anmeldung wird wiederhergestellt",
        LaunchStage::Loading => "Daten werden geladen",
    }
}

/// The start mark: the product's own surface from the first frame — brand mark,
/// wordmark, one spinner and the current launch step on the theme background —
/// instead of the empty credential gate, then an empty list, then the menus.
fn launch_screen(stage: LaunchStage, theme: &AppTheme) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.scale.space_4))
        .bg(theme.background)
        .child(
            div()
                .w(px(64.))
                .h(px(64.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(theme.scale.radius_card))
                .bg(theme.accent_surface)
                .child(
                    Icon::new(IconName::Utensils)
                        .with_size(px(32.))
                        .text_color(theme.accent),
                ),
        )
        .child(
            div()
                .text_size(px(theme.scale.title))
                .line_height(px(theme.scale.title_line))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("SnackPilot"),
        )
        .child(crate::components::spinner::spinner(
            theme.text_secondary,
            20.,
        ))
        .child(
            div()
                .text_size(px(theme.scale.meta))
                .line_height(px(theme.scale.meta_line))
                .text_color(theme.text_secondary)
                .child(launch_status(stage)),
        )
}

/// The single root view: four tabs, one push/pop stack, dialogs, loading
/// overlay and the new-menu toast.
/// @req REQ-UI-04
pub struct AppShell {
    /// Fallback navigation for a host that installed no model. With a model
    /// present the model's `Navigation` is the only authority and this mirror
    /// is unused.
    nav: Navigation,
    dialog: Option<Dialog>,
    toast: Option<Toast>,
    pub(crate) model: Option<Arc<AppModel>>,
    /// In-flight claim for a dispatched menu mutation (task 1.3): taken
    /// synchronously before the spawn, so a double activation is inert even
    /// before the model reports `busy`.
    pub(crate) mutation_gate: MutationGate,
    /// The day the strip was last scrolled to. The strip aligns itself only
    /// when this differs from the selection: aligning on every frame pulled
    /// the row back under the finger that was swiping it.
    pub(crate) strip_aligned: Option<String>,
    /// The day strip's own gesture and settle: it owns its travel instead of
    /// the platform scroller, so a release always comes to rest on a chip.
    pub(crate) strip: crate::components::day_navigator::StripScroll,
    /// The day carousel's gesture and page finish.
    pub(crate) days_page: Carousel,
    /// The billing month carousel's gesture and page finish: the same swipe,
    /// one page per month.
    pub(crate) months_page: Carousel,
    /// Applied once, on the first frame that has a menu snapshot, so a capture
    /// can show the order dock (taps cannot be injected).
    pub(crate) pending_knob: bool,
    /// When the last refresh was dispatched. A double tap cannot hammer the
    /// store with a request that would only repeat the first, and the 15-minute
    /// tick and a foreground return measure their staleness against it.
    pub(crate) last_refresh: Option<Instant>,
    /// One handle per scrollable tab list, kept here so the shell can scroll
    /// and measure them.
    pub(crate) menus_scroll: ScrollHandle,
    pub(crate) orders_scroll: ScrollHandle,
    pub(crate) billing_scroll: ScrollHandle,
    /// Which pushed settings screen is shown.
    pub(crate) detail: Detail,
    /// Login form fields, created on push so typing survives re-renders.
    login_user: Option<Entity<InputState>>,
    login_pass: Option<Entity<InputState>>,
    /// A credential save found an empty field: the form shows its inline
    /// errors until the next entry or a save that runs (REQ-SCR-05).
    pub(crate) login_attempted: bool,
    /// The kit theme last applied (light/dark). The app's own tokens switch
    /// per render, but gpui-kit's components (text inputs, their placeholder
    /// and caret) read the kit global — left on Light, an entered credential
    /// was drawn near-black on the dark surface.
    kit_dark: Option<bool>,
    /// When this shell mounted: the launch mark covers the first frame and the
    /// launch order, so no empty credential gate or empty list is shown.
    launch_started: Instant,
    /// The one-shot repaint that ends the launch mark's minimum stay.
    launch_timer: bool,
    /// Window activation watcher: a false→true transition is a foreground
    /// return and drives `AppModel::on_foreground` on every host (5.7).
    was_active: bool,
    seen_frame: bool,
    /// Debug knob (`--detail=login|automaten`): opens that credential screen
    /// on the first frame so a UI test can reach it without navigation.
    pending_detail: Option<Detail>,
    /// The soft keyboard is currently shown (§3.6, task 5.4).
    #[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
    keyboard_up: bool,
    /// The field the Android text router lands characters in — the focused
    /// input, or none. Kept beside `keyboard_up` so the router can be a plain
    /// closure over a thread-local instead of a handle back into the shell.
    #[cfg(target_os = "android")]
    keyboard_target: Option<Entity<InputState>>,
    /// The action row of the open dialog owns keyboard focus; the index moves
    /// only inside the row (REQ-UI-14).
    pub(crate) dialog_focus: usize,
    pub(crate) dialog_handles: [FocusHandle; 2],
    /// One resolution per open dialog, so a click, Return and backdrop never
    /// run the destructive closure twice.
    pub(crate) dialog_resolution: DialogResolution,
    /// Focus restored after the dialog closes, plus the record whose control
    /// held it: a flow that deletes that record also unmounts its handle
    /// (REQ-UI-14).
    dialog_origin: Option<FocusHandle>,
    dialog_origin_record: Option<(ListKind, String)>,
    dialog_open: bool,
    /// Roving focus inside the desktop settings master and the two appearance
    /// option groups (REQ-UI-11).
    pub(crate) settings_rows: [FocusHandle; 4],
    /// One tab stop and per-row handles for each wide record list (REQ-UI-11):
    /// Up/Down/Home/End move the list cursor, and a deleted origin row hands
    /// focus to its nearest surviving neighbour.
    pub(crate) menu_list: RecordListFocus,
    pub(crate) order_list: RecordListFocus,
    pub(crate) receipt_list: RecordListFocus,
    pub(crate) rail_rows: [FocusHandle; 4],
    /// Screen heading focus target for a changed destination (REQ-UI-11).
    heading_focus: FocusHandle,
    /// The shell root's focus target. Key bindings dispatch from the focused
    /// node; with no focus only the tree root is on that path, below the shell.
    /// The mobile host focuses this at mount so Back/Esc reach the shell
    /// (SPI-3).
    shell_focus: FocusHandle,
    pub(crate) settings_master: FocusHandle,
    /// One tab stop for the Bestellungen segment group: Left/Right select the
    /// neighbouring segment without wrapping (REQ-UI-11).
    pub(crate) segment_group: FocusHandle,
    pub(crate) appearance_design: FocusHandle,
    /// The update state the shell last saw (REQ-UPD-07/08): the Windows
    /// handoff quits on the transition into `HandedOff`, not on every paint.
    pub(crate) last_update_state: snackpilot_model::UpdateState,
}

impl AppShell {
    /// The focus target the mobile host sets at mount so key bindings reach
    /// the shell before any dialog has taken focus (SPI-3).
    pub(crate) fn shell_focus(&self) -> FocusHandle {
        self.shell_focus.clone()
    }

    /// The carousel a gesture belongs to.
    pub(crate) fn carousel(&mut self, page: CarouselPage) -> &mut Carousel {
        match page {
            CarouselPage::Days => &mut self.days_page,
            CarouselPage::Months => &mut self.months_page,
            CarouselPage::Strip => &mut self.strip.page,
        }
    }

    /// Ease a page finish to rest. The carousel has no physics to model, only a
    /// page that has to arrive, so a few frames of multiplication are plenty.
    pub(crate) fn ease_page(&mut self, page: CarouselPage, cx: &mut Context<Self>) {
        let shell = cx.entity().clone();
        cx.spawn(
            async move |_: WeakEntity<AppShell>, cx: &mut AsyncApp| loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let more = shell.update(cx, |s, cx| {
                    let carousel = s.carousel(page);
                    carousel.settle *= 0.68;
                    if carousel.settle.abs() < 0.5 {
                        carousel.settle = 0.;
                        false
                    } else {
                        cx.notify();
                        true
                    }
                });
                if !more {
                    break;
                }
            },
        )
        .detach();
    }

    /// Bring the day strip to the selected day when the selection moved, and
    /// only then. Aligning on every frame made the strip unswipeable: the row
    /// snapped back to the selected day under the finger.
    fn align_day_strip(&mut self, state: &State, viewport: f32, theme: &AppTheme) {
        if self.strip_aligned == state.selected_day {
            return;
        }
        let Some(day) = state.selected_day.as_deref() else {
            return;
        };
        let Some(dates) = state
            .menu_snapshot
            .as_ref()
            .map(|snapshot| &snapshot.available_dates)
        else {
            return;
        };
        let Some(index) = dates.iter().position(|d| d == day) else {
            return;
        };
        self.strip_aligned = state.selected_day.clone();
        // Only enough to show the day: a chip already in view does not move
        // the row, so tapping a visible day never jumps the strip.
        self.strip.base = crate::components::day_navigator::strip_reveal(
            self.strip.base,
            index,
            dates.len(),
            viewport,
            theme,
        );
        self.strip.page = Carousel::default();
    }

    /// Refresh menus, orders and billing in the background when the data is
    /// older than [`AUTO_REFRESH`] — the 15-minute tick and a foreground return
    /// both call this. Off the render thread on every host: a phone that came
    /// back to the foreground used to freeze while the store answered.
    fn auto_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        if !refresh_due(self.last_refresh) || !model.state().launch_settled {
            return;
        }
        self.last_refresh = Some(Instant::now());
        let model = Arc::clone(model);
        log::info!("refresh: automatic, the last one is 15 minutes old");
        cx.background_executor()
            .spawn(async move {
                model.refresh_menus_caused_by("auto");
                // Orders and billing plus the broadcast check: the same work a
                // foreground return used to do on every single return.
                model.on_foreground();
            })
            .detach();
    }

    /// Wrap the model (or nothing, when a host installed none) and subscribe
    /// to state changes: each notification wakes the 50 ms poll loop, which
    /// repaints the shell.
    pub fn new(model: Option<Arc<AppModel>>, cx: &mut Context<Self>) -> Self {
        if let Some(model) = model.as_ref() {
            // The subscriber must be Send + Sync, so it only flips a flag;
            // a 50 ms foreground poll repaints when it is set.
            let dirty = Arc::new(AtomicBool::new(false));
            model.subscribe(Box::new({
                let dirty = Arc::clone(&dirty);
                move |_| dirty.store(true, Ordering::Release)
            }));
            cx.spawn(
                async move |this: WeakEntity<AppShell>, cx: &mut AsyncApp| loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    if dirty.swap(false, Ordering::AcqRel)
                        && this.update(cx, |_, cx| cx.notify()).is_err()
                    {
                        break;
                    }
                },
            )
            .detach();
            // The 15-minute refresh: menus, orders and billing are pulled
            // again in the background while the app stays open, so the user
            // never waits on a refresh and never has to ask for one.
            cx.spawn(
                async move |this: WeakEntity<AppShell>, cx: &mut AsyncApp| loop {
                    cx.background_executor().timer(AUTO_REFRESH).await;
                    if this.update(cx, |shell, cx| shell.auto_refresh(cx)).is_err() {
                        break;
                    }
                },
            )
            .detach();
            // The hourly update tick (REQ-UPD-11): the model's cadence rule
            // decides whether the switch and the 24 hours allow a check, so
            // this timer only asks. A failed check stays in the detail.
            let tick_model = Arc::clone(model);
            cx.spawn(
                async move |_: WeakEntity<AppShell>, cx: &mut AsyncApp| loop {
                    cx.background_executor().timer(UPDATE_TICK).await;
                    crate::screens::updates::tick_update(
                        Some(&tick_model),
                        crate::screens::updates::now_ms(),
                    );
                },
            )
            .detach();
            // Cutoff cadence (task 1.4): the desktop workspace re-evaluates
            // order eligibility every 30 s, so a disabled `Stornieren` flips
            // without waiting for pointer movement. Phone never repaints.
            cx.spawn(async move |this: WeakEntity<AppShell>, cx: &mut AsyncApp| {
                let mut last_check = Instant::now();
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(30))
                        .await;
                    let elapsed = last_check.elapsed();
                    last_check = Instant::now();
                    if this
                        .update(cx, |shell, cx| {
                            let layout = shell
                                .model
                                .as_ref()
                                .map(|model| model.layout_mode())
                                .unwrap_or(LayoutMode::Phone);
                            if cutoff_repaint_due(layout, elapsed) {
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        // `mut` is only used by the debug-only evidence knobs below.
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut shell = AppShell {
            nav: Navigation::new(),
            dialog: None,
            toast: None,
            model,
            mutation_gate: MutationGate::default(),
            strip_aligned: None,
            strip: crate::components::day_navigator::StripScroll::default(),
            days_page: Carousel::default(),
            months_page: Carousel::default(),
            pending_knob: false,
            last_refresh: None,
            menus_scroll: ScrollHandle::new(),
            orders_scroll: ScrollHandle::new(),
            billing_scroll: ScrollHandle::new(),
            detail: Detail::Settings,
            login_user: None,
            login_pass: None,
            login_attempted: false,
            kit_dark: None,
            launch_started: Instant::now(),
            launch_timer: false,
            was_active: true,
            seen_frame: false,
            pending_detail: None,
            keyboard_up: false,
            #[cfg(target_os = "android")]
            keyboard_target: None,
            dialog_focus: 0,
            dialog_handles: [cx.focus_handle(), cx.focus_handle()],
            dialog_resolution: DialogResolution::default(),
            dialog_origin: None,
            dialog_origin_record: None,
            dialog_open: false,
            settings_rows: [
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
            ],
            rail_rows: [
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
            ],
            heading_focus: cx.focus_handle(),
            shell_focus: cx.focus_handle(),
            settings_master: cx.focus_handle(),
            segment_group: cx.focus_handle(),
            appearance_design: cx.focus_handle(),
            last_update_state: snackpilot_model::UpdateState::Idle,
            menu_list: RecordListFocus::new(cx.focus_handle(), cx.focus_handle()),
            order_list: RecordListFocus::new(cx.focus_handle(), cx.focus_handle()),
            receipt_list: RecordListFocus::new(cx.focus_handle(), cx.focus_handle()),
        };
        // Evidence knobs (debug builds only, same entry as 4.1's --gallery):
        // `--dialog` opens a §4.1 confirm, `--toast` shows the §4.8 toast,
        // `--tab=N` selects a tab (simulator captures cannot tap).
        #[cfg(debug_assertions)]
        {
            // `--demo` signs in with the product's magic demo credentials so
            // simulator captures show the real screens offline (task 5.1
            // evidence; the login UI itself is 5.4).
            if std::env::args().any(|a| a == "--demo") {
                if let Some(model) = &shell.model {
                    let result = model.login("demo", "demo1234!");
                    log::info!("[5.1] demo login: {result:?}");
                }
            }
            let tab = std::env::args().find_map(|a| {
                let rest = a.strip_prefix("--tab=")?;
                rest.parse::<usize>().ok()
            });
            if let Some(n) = tab.filter(|n| *n < Tab::ALL.len()) {
                shell.select_tab(Tab::ALL[n]);
            }
            // `--day=YYYY-MM-DD` selects a menu day (captures cannot tap).
            if let Some(day) =
                std::env::args().find_map(|a| a.strip_prefix("--day=").map(str::to_string))
            {
                if let Some(model) = &shell.model {
                    model.select_day(&day);
                }
            }
            // `--swipe=<px>` holds the day carousel at a drag offset, for
            // captures: a finger cannot be injected into the simulator.
            if let Some(px) = std::env::args()
                .find_map(|a| a.strip_prefix("--swipe=").map(str::to_owned))
                .and_then(|v| v.parse::<f32>().ok())
            {
                shell.days_page.settle = px;
            }
            // `--month-swipe=<px>` does the same for the billing carousel.
            if let Some(px) = std::env::args()
                .find_map(|a| a.strip_prefix("--month-swipe=").map(str::to_owned))
                .and_then(|v| v.parse::<f32>().ok())
            {
                shell.months_page.settle = px;
            }
            // `--theme=<id>` selects a dark preset and `--light-theme=<id>` a
            // light one, each switching the preference to that appearance:
            // a capture cannot open Darstellung and tap the row.
            if let Some(model) = &shell.model {
                let arg = |flag: &str| {
                    std::env::args().find_map(|a| a.strip_prefix(flag).map(str::to_owned))
                };
                if let Some(preset) = arg("--theme=")
                    .and_then(|id| snackpilot_model::tokens::presets(true).find(|p| p.id == id))
                {
                    model.set_dark_theme(preset.id);
                    model.set_theme_preference(snackpilot_model::ThemePreference::Dark);
                }
                if let Some(preset) = arg("--light-theme=")
                    .and_then(|id| snackpilot_model::tokens::presets(false).find(|p| p.id == id))
                {
                    model.set_light_theme(preset.id);
                    model.set_theme_preference(snackpilot_model::ThemePreference::Light);
                }
            }
            // `--detail=login|automaten` opens a credential screen directly.
            shell.pending_detail = std::env::args().find_map(|a| {
                let rest = a.strip_prefix("--detail=")?;
                Some(match rest {
                    "login" => Detail::LoginKantine,
                    "automaten" => Detail::LoginAutomaten,
                    "appearance" => Detail::Appearance,
                    "notifications" => Detail::Notifications,
                    "updates" => Detail::Updates,
                    _ => return None,
                })
            });
            // `--update-state=<row>` selects one offline Updates detail state
            // (design D7) for a capture: the model is evidence-mode, so no
            // entry point reaches the network.
            if let Some(name) =
                std::env::args().find_map(|a| a.strip_prefix("--update-state=").map(str::to_owned))
            {
                if let Some(state) = crate::screens::updates::gallery_state(&name) {
                    if let Some(model) = &shell.model {
                        model.set_update_state(state);
                    }
                    shell.pending_detail = Some(Detail::Updates);
                }
            }
            if std::env::args().any(|a| a == "--dialog") {
                shell.set_dialog(
                    Dialog::Confirm {
                        title: "Abmelden?".into(),
                        message: "Möchtest du dich wirklich abmelden?".into(),
                        confirm_label: None,
                        cancel_label: None,
                        on_confirm: Rc::new(|_, _| {}),
                    },
                    cx,
                );
            }
            if std::env::args().any(|a| a == "--toast") {
                shell.show_toast(cx);
            }
        }
        // Evidence fixture selection (debug only, desktop entry): the host
        // bootstrap already ran, so the chosen synthetic scenario is applied
        // here on an isolated store. A phone capture selects and applies it
        // in `mobile.rs` before/after bootstrap respectively; a release build
        // has neither the knob nor the model entry.
        #[cfg(all(debug_assertions, not(any(target_os = "ios", target_os = "android"))))]
        if let Some(model) = shell.model.as_ref() {
            if let Some(scenario) = crate::evidence::scenario() {
                crate::evidence::apply_scenario(model, &scenario);
            }
        }
        // The launch update check (REQ-UPD-11), once: the host bootstrap has
        // run, and the model refuses on an unsupported host, in evidence mode,
        // with the switch off or while an operation runs.
        let now = crate::screens::updates::now_ms();
        crate::screens::updates::launch_update(shell.model.as_ref(), now);
        shell.last_update_state = shell
            .model
            .as_ref()
            .map(|model| model.update_state())
            .unwrap_or(snackpilot_model::UpdateState::Idle);
        shell
    }

    /// Show the §4.8 new-menu toast; the phase state machine
    /// (In → Hold → Out → gone) runs on chained background timers.
    /// The menus task wires the trigger once new-menu detection lands.
    pub fn show_toast(&mut self, cx: &mut Context<Self>) {
        self.toast = Some(Toast {
            message: crate::components::toast::NEW_MENU_MESSAGE.into(),
            phase: ToastPhase::In,
        });
        cx.notify();
        cx.spawn(async move |this: WeakEntity<AppShell>, cx: &mut AsyncApp| {
            for phase in [ToastPhase::Hold, ToastPhase::Out] {
                let duration = match phase {
                    ToastPhase::Hold => SLIDE_DURATION,
                    _ => HOLD_DURATION,
                };
                cx.background_executor().timer(duration).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(toast) = this.toast.as_mut() {
                        toast.phase = phase;
                    }
                    cx.notify();
                });
            }
            cx.background_executor().timer(SLIDE_DURATION).await;
            let _ = this.update(cx, |this, cx| {
                this.toast = None;
                cx.notify();
            });
        })
        .detach();
    }

    /// The navigation the shell renders: the model's when a model is
    /// installed (the shared Root never keeps a second authoritative stack),
    /// otherwise the host's local mirror.
    fn navigation(&self) -> Navigation {
        self.model
            .as_ref()
            .map(|model| model.navigation())
            .unwrap_or_else(|| self.nav.clone())
    }

    /// Switch tabs through the model so the active tab, stack reset and
    /// preview cleanup are one model update (REQ-UI-04).
    /// A second tap on the open tab: refetch it in the background. The cached
    /// content stays on screen and the slim bar shows the work, so nothing
    /// jumps and no button is needed.
    fn refresh_open_view(&mut self, tab: Tab, cx: &mut Context<AppShell>) {
        let Some(intent) = force_refresh_intent(tab) else {
            return;
        };
        let Some(model) = self.model.as_ref() else {
            return;
        };
        // Restart the 15-minute clock: a fetch the person asked for must not
        // be repeated by the tick minutes later.
        self.last_refresh = Some(Instant::now());
        let model = Arc::clone(model);
        dispatch_refresh(&model, intent, cx);
    }

    fn select_tab(&mut self, tab: Tab) {
        if let Some(model) = &self.model {
            model.select_tab(tab);
        } else {
            self.nav.select_tab(tab);
        }
    }

    /// The pushed settings screen shown: derived from the model's
    /// `settings_detail` so the model is the only authority. The local
    /// fallback only serves a host that installed no model.
    fn current_detail(&self) -> Detail {
        match &self.model {
            Some(model) => detail_from_model(model.settings_detail()),
            None => self.detail,
        }
    }

    /// Empty the credential fields and flag a save attempt, so a capture run
    /// can photograph the form's inline error state (debug builds only).
    #[cfg(debug_assertions)]
    pub(crate) fn evidence_attempt_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in [&self.login_user, &self.login_pass]
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
        {
            field.update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.login_attempted = true;
    }

    /// Push a settings detail screen; login details create fresh inputs.
    pub(crate) fn open_detail(
        &mut self,
        detail: Detail,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One input instance per entry (REQ-UI-10/REQ-SCR-04): re-selecting
        // the open detail, or the 719→720→719 reprojection, must not recreate
        // the fields or re-prefill them from secure storage.
        let current = self.current_detail();
        let create_inputs = should_create_inputs(
            current,
            detail,
            self.login_user.is_some() && self.login_pass.is_some(),
        );
        if !create_inputs && current == detail {
            return;
        }
        self.detail = detail;
        // A freshly entered credential screen starts without inline errors.
        if matches!(detail, Detail::LoginKantine | Detail::LoginAutomaten) {
            self.login_attempted = false;
        }
        if detail == Detail::Notifications {
            if let Some(model) = &self.model {
                model.refresh_diagnostic_log();
            }
        }
        if create_inputs {
            // §3.5: both fields pre-fill from the stored credentials.
            let (username, password) = self
                .model
                .as_ref()
                .map(|m| m.saved_credentials(detail == Detail::LoginAutomaten))
                .unwrap_or_default();
            self.login_user = Some(cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Benutzername eingeben")
                    .default_value(username.unwrap_or_default())
            }));
            self.login_pass = Some(cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Passwort eingeben")
                    // §3.6 secure entry: the field renders dots, never the text.
                    .masked(true)
                    .default_value(password.unwrap_or_default())
            }));
        }
        if let Some(model) = &self.model {
            // One model update owns both the detail identity and the narrow
            // projection's push (REQ-UI-10), so the view cannot disagree.
            match model_settings_detail(detail) {
                Some(model_detail) => model.open_settings_detail(model_detail),
                None => model.push_screen(Screen::SettingsDetail),
            }
        } else {
            self.nav.push(Screen::SettingsDetail);
        }
        cx.notify();
    }

    /// Pop back to the settings root.
    pub(crate) fn pop_detail(&mut self, cx: &mut Context<Self>) {
        if let Some(model) = &self.model {
            model.close_settings_detail();
        } else {
            self.nav.pop();
        }
        self.detail = Detail::Settings;
        cx.notify();
    }

    pub(crate) fn set_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.dialog_focus = dialog.initial_focus();
        self.dialog_resolution.reset();
        self.dialog = Some(dialog);
        // A dialog must not sit behind the soft keyboard (§4.1).
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            kb_log("set_dialog hides keyboard");
            gpui_mobile::hide_keyboard();
            self.keyboard_up = false;
        }
        cx.notify();
    }

    /// The roving list that owns `kind`'s rows, so a closing dialog can hand
    /// focus back to a surviving row of the same list (REQ-UI-14).
    pub(crate) fn list_focus(&self, kind: ListKind) -> &RecordListFocus {
        match kind {
            ListKind::Menus => &self.menu_list,
            ListKind::Orders => &self.order_list,
            ListKind::Receipts => &self.receipt_list,
        }
    }

    /// Resolve the open dialog at `index` exactly once. Pointer, Return,
    /// Space and backdrop all come through here, so the destructive closure
    /// runs at most once even if the click lands twice before the repaint
    /// (REQ-UI-14).
    pub(crate) fn resolve_dialog(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let count = dialog.button_count();
        if self.dialog_resolution.begin(index, count).is_none() {
            self.dialog = Some(dialog);
            return;
        }
        if let Dialog::Confirm { on_confirm, .. } = &dialog {
            if index == 1 {
                on_confirm(window, cx);
            }
        }
        cx.notify();
    }

    /// Run one guarded desktop command from a shortcut or a native menu item
    /// (REQ-UI-11/14). Rejections are silent: the same eligibility the
    /// on-screen control uses decides.
    pub(crate) fn run_command(
        &mut self,
        command: snackpilot_model::desktop::DesktopCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self
            .model
            .as_ref()
            .map(|model| model.state().navigation.active_tab());
        // One policy, and it lives in the model: the navigation chords are app
        // chords that work while a text field has focus and only a modal takes
        // them away, every other command keeps the guarded scope/claim path,
        // and native editing keys are never captured. The shell adds no
        // eligibility of its own; the only thing it adds is the thread: the
        // refresh flow blocks, so it moves off the render thread.
        let dispatched = match command {
            snackpilot_model::desktop::DesktopCommand::Refresh
            | snackpilot_model::desktop::DesktopCommand::Retry => {
                self.dispatch_refresh_command(command, cx)
            }
            _ => self
                .model
                .as_ref()
                .is_some_and(|model| model.handle_command(command)),
        };
        let after = self
            .model
            .as_ref()
            .map(|model| model.state().navigation.active_tab());
        // A changed destination moves focus to the new screen heading, never
        // to a destructive action; an active-tab no-op keeps focus (REQ-UI-11).
        if dispatched
            && before != after
            && matches!(
                command,
                snackpilot_model::desktop::DesktopCommand::OpenMenus
                    | snackpilot_model::desktop::DesktopCommand::OpenOrders
                    | snackpilot_model::desktop::DesktopCommand::OpenBilling
                    | snackpilot_model::desktop::DesktopCommand::OpenSettings
            )
        {
            let heading = self.heading_focus.clone();
            window.focus(&heading, cx);
        }
        cx.notify();
    }

    /// Cmd+R and the native Aktualisieren item: the model keeps the scope
    /// eligibility, the busy guard and the command claim, the shell takes its
    /// mutation gate for the pre-spawn window and moves the blocking flow to
    /// the host's thread (REQ-UI-07/REQ-UI-11). A phone or tablet host runs it
    /// inline like every other mobile flow.
    fn dispatch_refresh_command(
        &mut self,
        command: snackpilot_model::desktop::DesktopCommand,
        cx: &mut App,
    ) -> bool {
        let Some(model) = self.model.clone() else {
            return false;
        };
        let state = model.state();
        let Some(ticket) = self
            .mutation_gate
            .claim(state.busy, state.order_progress.is_some())
        else {
            return false;
        };
        let Some(claim) = model.begin_command(command) else {
            return false;
        };
        let Some(intent) = refresh_intent(state.navigation.active_tab()) else {
            return false;
        };
        // A manual refresh restarts the 15-minute clock, so the tick cannot
        // fire again on top of one the user just asked for.
        self.last_refresh = Some(Instant::now());
        let host = state.host_kind;
        run_blocking(host, cx, move || {
            let _claim = claim;
            let _ticket = ticket;
            run_refresh(&model, intent);
        });
        true
    }

    /// Capture focus on dialog open and restore the originating control when
    /// it closes. A confirmed flow can delete the record whose control held
    /// focus, unmounting that handle: the wide workspace then restores the
    /// nearest surviving row (the model's reconciled cursor) and only falls
    /// back to the screen heading when no row survives; the narrow shell keeps
    /// the incumbent restore (REQ-UI-14).
    fn sync_dialog_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() && !self.dialog_open {
            self.dialog_origin = window.focused(cx);
            self.dialog_origin_record = self.model.as_ref().and_then(|model| {
                ListKind::for_tab(model.state().navigation.active_tab())
                    .and_then(|kind| model.preview(kind).map(|id| (kind, id)))
            });
            self.dialog_open = true;
            let index = self.dialog_focus.min(1);
            let handle = self.dialog_handles[index].clone();
            window.focus(&handle, cx);
        } else if self.dialog.is_none() && self.dialog_open {
            self.dialog_open = false;
            let origin_record = self.dialog_origin_record.take();
            let Some(origin) = self.dialog_origin.take() else {
                return;
            };
            // The preview of a deleted record is cleared by the model's
            // reconciliation, so its presence is the survival check.
            let survives = match &origin_record {
                None => true,
                Some((kind, id)) => self
                    .model
                    .as_ref()
                    .is_some_and(|model| model.preview(*kind).as_deref() == Some(id.as_str())),
            };
            // The reconciliation also moved the list cursor to the nearest
            // surviving row; that row can take the focus the deleted control
            // gave up, and the heading is only the last resort.
            let nearest = origin_record.as_ref().and_then(|(kind, _)| {
                let cursor = self.model.as_ref().and_then(|model| model.cursor(*kind));
                let rendered = self.list_focus(*kind).rendered_ids();
                nearest_restore_cursor(cursor.as_deref(), &rendered)
                    .map(|id| (*kind, id.to_string()))
            });
            let nearest_available = nearest.is_some();
            let desktop = self
                .model
                .as_ref()
                .is_some_and(|model| model.layout_mode() != LayoutMode::Phone);
            match focus_restore(desktop, survives, nearest_available) {
                FocusRestore::Origin => window.focus(&origin, cx),
                FocusRestore::Nearest => {
                    let (kind, id) = nearest.expect("a nearest row was found");
                    if !self.list_focus(kind).focus(&id, window, cx) {
                        let heading = self.heading_focus.clone();
                        window.focus(&heading, cx);
                    }
                }
                FocusRestore::Heading => {
                    let heading = self.heading_focus.clone();
                    window.focus(&heading, cx);
                }
            }
        }
    }

    /// Back/Esc: close the dialog first, otherwise let the model unwind one
    /// layer (batch, preview, settings detail), never pending menu changes
    /// (REQ-UI-11). On Android a root-level Back leaves the app instead of the
    /// desktop Esc no-op (SPI-3).
    pub(crate) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.resolve_dialog(0, window, cx);
            return;
        }
        if let Some(model) = &self.model {
            let action = model.escape();
            // A root screen has nothing left to unwind: on Android the system
            // Back then leaves the app, which the opt-out of predictive back
            // makes the shell's job (SPI-3).
            #[cfg(target_os = "android")]
            if action == snackpilot_model::desktop::EscapeAction::Nothing {
                crate::mobile::leave_app();
            }
            #[cfg(not(target_os = "android"))]
            let _ = action;
        }
        cx.notify();
    }

    /// Whether one of the credential fields currently owns native text focus.
    /// Workspace shortcuts stay inert while it does (REQ-UI-11).
    fn text_input_focused(&self, window: &Window, cx: &App) -> bool {
        [self.login_user.as_ref(), self.login_pass.as_ref()]
            .into_iter()
            .flatten()
            .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    /// The dialog's keyboard traversal: arrows and Tab cycle inside the action
    /// row, Enter/Space use the focused action, Esc resolves index 0 and
    /// repeats are ignored (REQ-UI-14).
    fn dialog_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let count = dialog.button_count();
        let action = dialog_key(
            event.keystroke.key.as_str(),
            event.keystroke.modifiers.shift,
            event.is_held,
            self.dialog_focus,
            count,
        );
        match action {
            DialogKey::Ignore => {}
            DialogKey::Previous | DialogKey::Next => {
                self.dialog_focus =
                    dialog_move(self.dialog_focus, count, action == DialogKey::Next);
                if let Some(handle) = self.dialog_handles.get(self.dialog_focus).cloned() {
                    window.focus(&handle, cx);
                }
            }
            DialogKey::Activate(index) => self.resolve_dialog(index, window, cx),
            DialogKey::Dismiss => self.resolve_dialog(0, window, cx),
        }
        cx.stop_propagation();
    }

    /// Mobile soft-keyboard driver (§3.6, task 5.4): gpui-mobile creates the
    /// native text input view hidden, so nothing raises the keyboard on its
    /// own. gpui re-runs `render` on every repaint, so polling the focused
    /// input here reacts to a tap-to-focus (focus change ⇒ repaint) and keeps
    /// the keyboard in sync without patching the library.
    ///
    /// Android needs it too: a `NativeActivity` never attaches an input
    /// connection by itself, so without an IME the app receives no key events
    /// at all — not from the soft keyboard and not from `adb` injection.
    fn sync_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self.dialog.is_none() {
            let focused = window.has_focused_input(cx);
            if let Some(show) = keyboard_action(self.keyboard_up, focused) {
                kb_log(&format!(
                    "driver {} (focused={focused} was_up={})",
                    if show { "show" } else { "hide" },
                    self.keyboard_up
                ));
                self.keyboard_up = show;
                if show {
                    gpui_mobile::show_keyboard();
                } else {
                    gpui_mobile::hide_keyboard();
                }
            }
        }
        // The Android text router follows the focused field independently of
        // the keyboard transition: the target changes on every focus move, the
        // keyboard only on show/hide.
        #[cfg(target_os = "android")]
        {
            let target = window
                .focused_input(cx)
                .and_then(|any| any.as_input().cloned());
            if self.keyboard_target.as_ref() != target.as_ref() {
                self.keyboard_target = target.clone();
                TEXT_INPUT_FIELD.with(|slot| *slot.borrow_mut() = target);
            }
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let _ = (&self, window, cx);
        }
    }

    /// Apply one text chunk the Android host reported to the field that owns
    /// focus (REQ-SCR-05/06). Runs the same edit a native input handler would,
    /// so a typed credential lands exactly where a tap put the caret.
    #[cfg(target_os = "android")]
    pub(crate) fn apply_android_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(entity) = TEXT_INPUT_FIELD.with(|slot| slot.borrow().clone()) else {
            return;
        };
        let Some(next) = apply_text_input(&entity.read(cx).value(), text) else {
            return;
        };
        // `set_value` needs the window the field is laid out in; `with_window`
        // is the app's own lookup for it, and `cx` there is the `App` itself.
        let edited = cx.with_window(entity.entity_id(), |window, cx| {
            cx.update_entity(&entity, |state, cx| {
                state.set_value(next, window, cx);
            });
            true
        });
        if edited.is_some() {
            let _ = cx.update_entity(&entity, |_, cx| cx.notify());
        }
    }
    fn placeholder(
        &self,
        nav: &Navigation,
        state: &State,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, hint): (&str, String) = match nav.top() {
            Screen::Menus => match &state.menu_snapshot {
                Some(snapshot) if !snapshot.available_dates.is_empty() => {
                    let day = state
                        .selected_day
                        .as_deref()
                        .or(snapshot.available_dates.first().map(String::as_str))
                        .map(format_day_short)
                        .unwrap_or_default();
                    (
                        "Menüs",
                        format!("{} Menüs am {}", snapshot.items.len(), day),
                    )
                }
                _ => ("Menüs", "Keine Menüs verfügbar".to_string()),
            },
            Screen::Orders => match &state.orders_split {
                Some(split) => (
                    "Bestellungen",
                    format!(
                        "{} bevorstehende, {} vergangene Bestellungen",
                        split.upcoming.len(),
                        split.past.len()
                    ),
                ),
                None => ("Bestellungen", "Keine Bestellungen".to_string()),
            },
            Screen::Billing => {
                if state.billing_loading {
                    ("Abrechnung", "Wird geladen…".to_string())
                } else if state.gourmet_month.is_some() || state.ventopay_month.is_some() {
                    ("Abrechnung", "Daten verfügbar".to_string())
                } else {
                    ("Abrechnung", "Keine Abrechnungsdaten".to_string())
                }
            }
            Screen::Settings => return settings_tab(state, self.model.as_ref(), theme, cx),
            Screen::SettingsDetail => unreachable!("handled before placeholders"),
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(theme.scale.title))
                    .line_height(px(theme.scale.title_line))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_size(px(theme.scale.meta))
                    .line_height(px(theme.scale.meta_line))
                    .text_color(theme.text_secondary)
                    .child(hint),
            )
            .into_any_element()
    }

    /// Content of the active screen, including the §4.4 day navigator on the
    /// Menus tab and the §3.5 back affordance on pushed screens.
    #[allow(clippy::too_many_arguments)]
    fn screen(
        &mut self,
        nav: &Navigation,
        state: &State,
        theme: &AppTheme,
        layout: LayoutMode,
        // The compact column the screens are laid out in. The phone host never
        // reports a content width, so this is the only measured page width a
        // screen can page by.
        page_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Desktop containment (REQ-SCR-04): the model owns the projection, so
        // compact and expanded desktop render the settings master beside the
        // selected form, and only the phone projection is the incumbent
        // pushed screen with its back affordance.
        if matches!(nav.top(), Screen::Settings | Screen::SettingsDetail)
            && self
                .model
                .as_ref()
                .is_some_and(|model| model.settings_contained())
        {
            return desktop_settings_tab(
                state,
                self.model.as_ref(),
                &self.login_user,
                &self.login_pass,
                &self.settings_rows,
                &self.settings_master,
                &self.appearance_design,
                self.login_attempted,
                theme,
                cx,
            );
        }
        if nav.top() == Screen::SettingsDetail {
            return match (self.current_detail(), &self.login_user, &self.login_pass) {
                (Detail::LoginKantine, Some(user), Some(pass)) => login_screen(
                    LoginKind::Kantine,
                    state,
                    self.model.as_ref(),
                    user,
                    pass,
                    theme,
                    None,
                    self.login_attempted,
                    cx,
                ),
                (Detail::LoginAutomaten, Some(user), Some(pass)) => login_screen(
                    LoginKind::Automaten,
                    state,
                    self.model.as_ref(),
                    user,
                    pass,
                    theme,
                    None,
                    self.login_attempted,
                    cx,
                ),
                (Detail::Appearance, _, _) => appearance_screen(
                    state,
                    self.model.as_ref(),
                    theme,
                    None,
                    &self.appearance_design,
                    cx,
                ),
                (Detail::Notifications, _, _) => {
                    notifications_screen(state, self.model.as_ref(), theme, None, cx)
                }
                // D7: the Updates detail is desktop only (REQ-UPD-14).
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                (Detail::Updates, _, _) => {
                    crate::screens::updates::updates_screen(self.model.as_ref(), theme, None, cx)
                }
                (detail, _, _) => placeholder_detail(detail, theme, cx),
            };
        }

        let mut column = div().flex_1().flex().flex_col().overflow_hidden();
        // The compact Day Tray draws its own 48 px navigator inside the Menüs
        // screen (task 1.3); the wide Ledger keeps this incumbent toolbar.
        if nav.top() == Screen::Menus && menu_row_action(layout) == MenuRowAction::Preview {
            if let (Some(model), Some(snapshot)) = (&self.model, &state.menu_snapshot) {
                if !snapshot.available_dates.is_empty() {
                    let (prev, next, today) =
                        (Arc::clone(model), Arc::clone(model), Arc::clone(model));
                    let (entity_p, entity_n, entity_t) = (
                        cx.entity().clone(),
                        cx.entity().clone(),
                        cx.entity().clone(),
                    );
                    let on_prev = Rc::new(move |_w: &mut Window, cx: &mut App| {
                        prev.prev_day();
                        entity_p.update(cx, |_, cx| cx.notify());
                    });
                    let on_next = Rc::new(move |_w: &mut Window, cx: &mut App| {
                        next.next_day();
                        entity_n.update(cx, |_, cx| cx.notify());
                    });
                    let on_today = Rc::new(move |_w: &mut Window, cx: &mut App| {
                        today.go_to_today();
                        entity_t.update(cx, |_, cx| cx.notify());
                    });
                    column = column.child(day_navigator(
                        &snapshot.available_dates,
                        state.selected_day.as_deref(),
                        theme,
                        on_prev,
                        on_next,
                        on_today,
                    ));
                }
            }
        }
        column
            .child(match nav.top() {
                Screen::Menus => match menu_row_action(layout) {
                    MenuRowAction::Preview => desktop_menus_tab(
                        state,
                        self.model.as_ref(),
                        self.mutation_gate.is_claimed(),
                        &self.menu_list,
                        theme,
                        cx,
                    ),
                    MenuRowAction::Toggle => {
                        // A top-left punch hole pushes the day strip's first
                        // chip past the hole's right edge, narrowing the row
                        // the gesture and the paint both reason about
                        // (REQ-UI-15). The row's own gutter still applies
                        // inside the inset, so it gives that gutter back.
                        let lead_in = cutout().strip_lead_in(page_width, theme.scale.space_4);
                        let viewport = (page_width - lead_in).max(1.);
                        self.align_day_strip(state, viewport, theme);
                        let days = state
                            .menu_snapshot
                            .as_ref()
                            .map(|snapshot| snapshot.available_dates.len())
                            .unwrap_or(0);
                        let strip_offset = self.strip.painted(days, viewport, theme);
                        menus_tab(
                            state,
                            self.model.as_ref(),
                            theme,
                            self.days_page,
                            strip_offset,
                            // The phone host reports no content width, so the
                            // page width comes from the column the shell laid
                            // out — the same number the screen is drawn at.
                            page_width,
                            lead_in,
                            &self.menus_scroll,
                            cx,
                        )
                    }
                },
                Screen::Orders => {
                    if layout == LayoutMode::Phone {
                        orders_tab(
                            state,
                            self.model.as_ref(),
                            state.orders_past,
                            theme,
                            &self.orders_scroll,
                            cx,
                        )
                    } else {
                        desktop_orders_tab(
                            state,
                            self.model.as_ref(),
                            layout,
                            self.mutation_gate.is_claimed(),
                            &self.order_list,
                            &self.segment_group,
                            theme,
                            cx,
                        )
                    }
                }
                Screen::Billing => {
                    if layout == LayoutMode::Phone {
                        billing_tab(
                            state,
                            self.model.as_ref(),
                            theme,
                            self.months_page,
                            page_width,
                            &self.billing_scroll,
                            cx,
                        )
                    } else {
                        desktop_billing_tab(
                            state,
                            self.model.as_ref(),
                            layout,
                            &self.receipt_list,
                            theme,
                            cx,
                        )
                    }
                }
                _ => self.placeholder(nav, state, theme, cx),
            })
            .into_any_element()
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(detail) = self.pending_detail.take() {
            self.open_detail(detail, window, cx);
        }
        let active = window.is_window_active();
        // The foreground refresh waits for the launch order: on a cold start it
        // used to fire while `bootstrap_deferred` was still logging in, so two
        // requests raced on one cookie jar and the older one surfaced the
        // store's own login page as "Session expired".
        let launched = self
            .model
            .as_ref()
            .is_none_or(|model| model.state().launch_settled);
        if self.seen_frame && active && !self.was_active && launched {
            // A foreground return is not a user action: its fetch must never
            // hold the frame, on any host. It also only runs when the data is
            // stale, so coming back a minute later reloads nothing.
            self.auto_refresh(cx);
        }
        self.was_active = active;
        self.seen_frame = true;
        self.sync_keyboard(window, cx);
        if self.dialog.is_none() {
            if let Some(alert) = self.model.as_ref().and_then(|m| m.take_location_alert()) {
                self.dialog = Some(Dialog::Alert {
                    title: alert.title.into(),
                    message: Some(alert.message.into()),
                });
            }
        }
        let state = self
            .model
            .as_ref()
            .map(|model| model.state())
            .unwrap_or_default();
        // The OS appearance: iOS reads the live UIKit trait and Android its
        // live `uiMode` through their shims (the pinned gpui-mobile layer never
        // reflects it in `window.appearance()`, so System always rendered light
        // there); desktop keeps GPUI's value (REQ-UI-05).
        #[cfg(target_os = "ios")]
        let os_dark = crate::platform::ios::is_dark();
        #[cfg(target_os = "android")]
        let os_dark = crate::platform::android::is_dark();
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let os_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = crate::theme::prefers_dark(state.theme, os_dark);
        if self.kit_dark != Some(dark) {
            Theme::change(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(window),
                cx,
            );
            self.kit_dark = Some(dark);
        }
        let theme =
            AppTheme::resolve_presets(state.theme, os_dark, state.dark_theme, state.light_theme);
        // Touch hosts draw no keyboard focus ring: after a tap it stayed on the
        // row and read as a selection border.
        crate::theme::set_focus_ring(state.host_kind != HostKind::Phone);
        // The Windows update handoff ends the app (REQ-UPD-07/08): on the
        // change into `HandedOff(QuitRequested)` only, decided by the model
        // state the shell stores rather than on every frame.
        if crate::screens::updates::quit_after_handoff(&self.last_update_state, &state.update) {
            cx.quit();
        }
        self.last_update_state = state.update.clone();
        // Startup presentation: the launch mark owns the first frames, so the
        // shell never paints its empty credential gate and empty list on the
        // way to the cached data.
        if launch_visible(self.launch_started.elapsed()) {
            crate::set_animating(true);
            if !self.launch_timer {
                self.launch_timer = true;
                cx.spawn(async move |this: WeakEntity<AppShell>, cx: &mut AsyncApp| {
                    cx.background_executor().timer(LAUNCH_MIN).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            return launch_screen(state.launch_stage, &theme);
        }
        let (safe_top, safe_bottom, _, _) = safe_area();
        // The iOS host only repaints every tick while something animates; a
        // spinner or a dialog has to keep it doing so.
        crate::set_animating(
            state.busy
                || state.ventopay_busy
                || state.billing_loading
                || state
                    .menu_snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.refreshing)
                || self.dialog.is_some()
                || self.toast.is_some(),
        );
        if self.kit_dark.is_none() && std::env::args().any(|a| a == "--perf") {
            log::info!("shell: safe_area top={safe_top} bottom={safe_bottom}");
        }
        // `--pending=<n>` marks the first n orderable dishes of the first open
        // day, once the menus are in: a capture needs the dock, a finger cannot
        // be injected into the simulator.
        if !self.pending_knob {
            let requested = std::env::args()
                .find_map(|a| a.strip_prefix("--pending=").map(str::to_owned))
                .and_then(|v| v.parse::<usize>().ok());
            if let (Some(count), Some(model)) = (requested, self.model.clone()) {
                let open_day = model.state().menu_snapshot.as_ref().and_then(|snapshot| {
                    snapshot
                        .available_dates
                        .iter()
                        .find(|day| !model.is_cutoff(day))
                        .cloned()
                });
                if let Some(day) = open_day {
                    self.pending_knob = true;
                    model.select_day(&day);
                    let items: Vec<_> = model
                        .categories_for_day(&day)
                        .into_iter()
                        .flat_map(|(_, items)| items)
                        .filter(|item| item.available)
                        .take(count)
                        .collect();
                    for item in &items {
                        model.toggle(item);
                    }
                }
            }
        }
        // Host-gated layout (task 1.2, REQ-UI-07): only a Desktop host past
        // the 720 px breakpoint leaves the phone shell, so iOS and Android
        // keep their exact appearance at every width.
        let layout = self
            .model
            .as_ref()
            .map(|model| model.layout_mode())
            .unwrap_or(LayoutMode::Phone);
        let desktop = layout != LayoutMode::Phone;
        let nav = self.navigation();
        // Host focus facts and the native menu enablement follow the same
        // model state every repaint (REQ-UI-11/14).
        let text_focused = self.text_input_focused(window, cx);
        crate::desktop::report_scope(self.model.as_deref(), self.dialog.is_some(), text_focused);
        crate::desktop::sync_menus(cx, self.model.as_deref());
        self.sync_dialog_focus(window, cx);

        let entity = cx.entity().clone();
        let open_tab = nav.active_tab();
        let on_select: TabSelect = Rc::new(move |tab: Tab, _window: &mut Window, cx: &mut App| {
            log::info!("[4.2] tab selected: {tab:?}");
            entity.update(cx, |this, cx| {
                // The tab that is already open has no navigation left to do,
                // so the tap refetches it: the hidden refresh.
                if tab == open_tab {
                    this.refresh_open_view(tab, cx);
                } else {
                    this.select_tab(tab);
                }
                cx.notify();
            });
        });
        let rail_select = Rc::clone(&on_select);
        let bar = tab_bar(&theme, nav.active_tab(), safe_bottom, on_select);

        let mut banner = None;
        if let Some(message) = state
            .broadcast
            .as_ref()
            .filter(|_| !state.broadcast_dismissed)
        {
            let entity = cx.entity().clone();
            let dismiss = Rc::new(move |_w: &mut Window, cx: &mut App| {
                let _ = entity.update(cx, |this, cx| {
                    if let Some(model) = &this.model {
                        model.dismiss_broadcast();
                    }
                    cx.notify();
                });
            });
            banner = Some(broadcast_banner(message, dismiss, &theme));
        }
        // The compact screens measure their own column from the same live
        // viewport the shell centres; the wide Ledger never reads it.
        let viewport_width = f32::from(window.viewport_size().width);
        let page_width = {
            let column = crate::compact_width(state.content_width, viewport_width);
            crate::compact_column(state.host_kind, column)
                .map(|geometry| geometry.content)
                .unwrap_or(column)
        };
        let screen_content = self.screen(&nav, &state, &theme, layout, page_width, cx);
        // Compact Day Tray shell plan (REQ-UI-03/04/15/16): one heading, one
        // centred column of min(viewport − 32, 560), the safe-area top applied
        // exactly once outside the column and a measured obstruction below the
        // scrolled content. The wide Ledger never reads this plan.
        let credential_form = nav.top() == Screen::SettingsDetail
            && matches!(
                self.current_detail(),
                Detail::LoginKantine | Detail::LoginAutomaten
            );
        // The compact Menüs dock's measured height feeds the one obstruction
        // reservation below (task 1.3); every other surface has none. The label
        // is shaped at the current text metrics, so the reservation and the
        // painted dock come from one measurement.
        let column_width = crate::compact_width(state.content_width, viewport_width);
        let menu_dock_height = if nav.top() == Screen::Menus {
            let width = crate::compact_column(state.host_kind, column_width)
                .map(|geometry| geometry.content)
                .unwrap_or(column_width);
            menus_dock_height(
                &state,
                self.model.as_ref(),
                width,
                &theme,
                window.text_system(),
            )
        } else {
            0.
        };
        // Every compact background task — a sign-in, a refresh, a billing load —
        // is the same thin bar and never a layer over the data.
        let background_work = state.launch_settled
            && (state.busy
                || state.ventopay_busy
                || state.orders_loading
                || state.billing_loading
                || state
                    .menu_snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.refreshing));
        let plan = compact_shell_plan(
            state.host_kind,
            state.content_width,
            viewport_width,
            nav.active_tab(),
            credential_form,
            safe_top,
            safe_bottom,
            menu_dock_height,
        );
        let action_shell = cx.entity().clone();
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.shell_focus)
            .bg(theme.background);
        // The compact Menüs dock, painted above the busy scrim once built; the
        // wide Ledger keeps its own pending strip and never sets this.
        let mut compact_dock: Option<AnyElement> = None;
        // Every native menu command lands here; on-screen buttons call the
        // same model intents directly.
        {
            use crate::desktop::macos::*;
            use snackpilot_model::desktop::DesktopCommand;
            macro_rules! menu_command {
                ($action:ty, $cmd:expr) => {{
                    let shell = action_shell.clone();
                    root = root.on_action(move |_: &$action, window: &mut Window, cx: &mut App| {
                        let shell = shell.clone();
                        let _ = shell.update(cx, |this, cx| {
                            this.run_command($cmd, window, cx);
                        });
                    });
                }};
            }
            menu_command!(MenuOpenMenus, DesktopCommand::OpenMenus);
            menu_command!(MenuOpenOrders, DesktopCommand::OpenOrders);
            menu_command!(MenuOpenBilling, DesktopCommand::OpenBilling);
            menu_command!(MenuOpenSettings, DesktopCommand::OpenSettings);
            menu_command!(MenuRefresh, DesktopCommand::Refresh);
            {
                let shell = action_shell.clone();
                root = root.on_action(move |_: &MenuBack, window: &mut Window, cx: &mut App| {
                    let shell = shell.clone();
                    let _ = shell.update(cx, |this, cx| this.back(window, cx));
                });
            }
            {
                let shell = action_shell.clone();
                root = root.on_action(move |_: &MenuAbout, _window, cx: &mut App| {
                    let shell = shell.clone();
                    let message = crate::desktop::about_message(
                        &crate::desktop::product_version(),
                        &crate::desktop::product_build(),
                    );
                    let _ = shell.update(cx, |this, cx| {
                        this.set_dialog(
                            Dialog::Alert {
                                title: "Über SnackPilot".into(),
                                message: Some(message.into()),
                            },
                            cx,
                        );
                    });
                });
            }
        }
        {
            let shell = action_shell.clone();
            root = root.on_key_down(move |event: &KeyDownEvent, window, cx| {
                let _ = shell.update(cx, |this, cx| this.dialog_key(event, window, cx));
            });
        }
        if layout != LayoutMode::Phone {
            // Desktop shell: a 240 px rail on `BG`, then the workspace on
            // `SURFACE`. Every width comes from the model's geometry, so no
            // screen derives a tile itself.
            let geometry = self
                .model
                .as_ref()
                .map(|model| model.desktop_geometry())
                .unwrap_or_else(|| {
                    snackpilot_model::desktop::desktop_geometry(HostKind::Desktop, 0.)
                });
            let tab = nav.active_tab();
            // Menüs/Bestellungen/Abrechnung carry the refresh action;
            // Einstellungen has none.
            let on_refresh: Option<ClickHandler> = match (refresh_intent(tab), self.model.as_ref())
            {
                (Some(intent), Some(model)) => {
                    let model = Arc::clone(model);
                    let shell = cx.entity().clone();
                    Some(Rc::new(move |_w: &mut Window, cx: &mut App| {
                        // Restart the 15-minute clock: a fetch the user asked
                        // for must not be repeated by the tick minutes later.
                        let _ = shell.update(cx, |s, _| s.last_refresh = Some(Instant::now()));
                        dispatch_refresh(&model, intent, cx);
                    }) as ClickHandler)
                }
                _ => None,
            };
            let content = div()
                .w(px(geometry.workspace_width))
                .h_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .tab_index(0)
                        .track_focus(&self.heading_focus)
                        .focus(theme::desktop_focus(theme.accent))
                        .child(workspace_header(tab.title(), on_refresh, &theme)),
                )
                .child(
                    banner
                        .map(|banner| {
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .pt(px(plan.safe_top))
                                .child(banner)
                        })
                        .unwrap_or_else(|| {
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .pt(px(plan.safe_top))
                        })
                        .child(screen_content),
                );
            // The desktop toast paints over the workspace only, never the
            // rail, so it lives inside the main region.
            let mut main_region = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .relative()
                .justify_center()
                // The page is the page: the rail, the header and the rows all
                // sit on `background`, as on iOS. Painting the main region
                // `surface` made the desktop look like a white sheet beside a
                // grey rail.
                .bg(theme.background)
                .child(content);
            if let Some(toast) = &self.toast {
                main_region = main_region.child(desktop_toast(toast, safe_top + 8., &theme));
            }
            root = root
                .flex_row()
                .child(desktop_rail(
                    tab,
                    geometry.rail_width,
                    Some(&self.rail_rows),
                    &theme,
                    rail_select,
                ))
                .child(main_region);
        } else {
            // Compact Day Tray: the screen's own first row at the top of the
            // column, with the measured safe-area top applied once outside it.
            // No title row: the tab bar already names the destination.
            let frame = compact_frame(&plan);
            let mut column = div()
                .w(px(plan.content_width))
                .flex_1()
                .flex()
                .flex_col()
                .min_h(px(0.));
            // A top-left punch hole narrows the day strip itself
            // (`menus_tab`), so the shell adds no spacer here: the column lays
            // out vertically, and a sibling above the row could never shift it
            // sideways (REQ-UI-15).
            if let Some(banner) = banner {
                column = column.child(banner);
            }
            let bottom = compact_content_bottom(&plan);
            let content = div()
                .w_full()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .overflow_hidden()
                .pt(px(frame.top))
                .pb(px(bottom))
                .child(column.child(screen_content));
            // Background work never takes the screen: the cached values stay
            // readable and one 2 px accent segment sweeps the column width
            // while something runs. This is the phone shell's only progress
            // for a sign-in, a refresh or a billing load.
            let content = if background_work {
                content.relative().child(
                    div()
                        .absolute()
                        .top(px(frame.top))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w(px(plan.content_width))
                                .child(refresh_bar(&theme, "shell-busy-bar")),
                        ),
                )
            } else {
                content
            };
            // The measured Menüs dock occupies the band the reservation above
            // includes, so the last card is scrollable fully above it.
            // No submit while the launch sign-in is still running: the cached
            // week is on screen for reading, and a batch would only fail with
            // "Nicht angemeldet".
            compact_dock = if nav.top() == Screen::Menus && state.gourmet_authenticated {
                menus_dock(
                    &state,
                    self.model.as_ref(),
                    plan.content_width,
                    menu_dock_height,
                    navigation_top(safe_bottom),
                    &theme,
                    cx,
                )
            } else {
                None
            };
            // One bottom bar in flow, with the safe-area strip below it.
            root = root.child(content).child(
                div()
                    .w_full()
                    .bg(theme.surface)
                    .pb(px(safe_bottom))
                    .child(bar),
            );
        }

        // Overlays stack by paint order (gpui has no z-index): loading, then
        // toast, then dialog on top. Desktop uses the opaque panel variants
        // whenever the desktop shell is shown; the phone shell keeps the
        // incumbent mobile recipes on every host (REQ-UI-07/13).
        // The Menüs cached refresh keeps its cards: the neutral row is the only
        // progress feedback on nonempty content, so the blocking overlay only
        // covers an initial load (compact Day Tray; the wide Ledger keeps its
        // incumbent overlay).
        // The blocking layer is the wide Ledger's: on a phone the cached
        // values stay on screen and the slim bar above is the progress. A
        // sign-in, a refresh or a billing load is background work — a card over
        // the list only hid the data the user opened the app for.
        if desktop
            && (state.busy || state.ventopay_busy || state.billing_loading)
            && state.launch_settled
        {
            root = root.child(desktop_loading_overlay(&theme));
        }
        // The dock paints above the busy scrim: its own exact phase stays
        // readable in the dock region while an order operation runs.
        if let Some(dock) = compact_dock {
            root = root.child(dock);
        }
        if let Some(toast) = &self.toast {
            if !desktop {
                root = root.child(toast_overlay_for(
                    toast,
                    safe_top,
                    cx.reduce_motion(),
                    &theme,
                ));
            }
        }
        if let Some(dialog) = &self.dialog {
            let entity = cx.entity().clone();
            let on_activate: crate::components::dialog::DialogActivate =
                Rc::new(move |index, window: &mut Window, cx: &mut App| {
                    entity.update(cx, |this, cx| this.resolve_dialog(index, window, cx));
                });
            root = root.child(dialog_overlay(
                dialog,
                !desktop,
                &theme,
                self.dialog_focus,
                &self.dialog_handles,
                on_activate,
            ));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_text_input, compact_content_bottom, compact_frame, compact_shell_plan,
        desktop_check_effect, desktop_mutation_blocked, detail_from_model, focus_restore,
        force_refresh_intent, keyboard_action, launch_visible, menu_row_action,
        model_settings_detail, navigation_top, nearest_restore_cursor, obstruction_reservation,
        order_cancel_state, order_row_effect, refresh_due, refresh_intent, safe_area,
        should_create_inputs, Detail, FocusRestore, MenuRowAction, MutationGate, OrderCancelState,
        OrderRowEffect, RefreshIntent, AUTO_REFRESH, CONTENT_TOP, LAUNCH_MIN, SCROLL_END_GAP,
        UPDATE_TICK,
    };
    use crate::components::fab::{dock_bottom, dock_height_for_lines, dock_state, DOCK_GAP};
    use snackpilot_model::desktop::HostKind;
    use snackpilot_model::desktop::LayoutMode;
    use snackpilot_model::navigation::{ListKind, SettingsDetail, Tab};
    use snackpilot_model::{AppModel, FakePlatform};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crate::screens::orders::{
        desktop_cancel_basis, desktop_cancel_dispatch, desktop_cancel_selected_dispatch,
        desktop_confirm_dispatch,
    };

    /// A fixed instant for the update cadence: the de-AT date of `UpToDate`.
    const NOW: i64 = 1_770_000_000_000;

    /// Whether Einstellungen shows the Updates entry for `model` (REQ-UPD-14).
    fn updates_row_visible(model: Option<&Arc<AppModel>>) -> bool {
        model.is_some_and(|model| model.update_supported())
    }

    /// The published release list URL, for the discovery assertions.
    const RELEASES_URL: &str =
        "https://api.github.com/repos/radaiko/SnackPilot/releases?per_page=100";

    /// A signed-in demo model over the fake platform with scripted update
    /// services, so a cadence test is offline, deterministic and finishes
    /// whatever else the suite loads the shared model runtime with.
    #[allow(clippy::type_complexity)]
    fn cadence_model(
        tag: &str,
    ) -> (
        Arc<AppModel>,
        Arc<FakePlatform>,
        crate::screens::updates::ScriptedUpdateServices,
    ) {
        let dir = std::env::temp_dir().join(format!("snackpilot-app-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let platform = Arc::new(FakePlatform::new());
        platform.set_update_host(Some(crate::screens::updates::test_host()));
        let services = crate::screens::updates::ScriptedUpdateServices::new();
        let model =
            AppModel::with_updates(dir, platform.clone(), Arc::new(services.clone())).unwrap();
        model.login("demo", "demo1234!").unwrap();
        (Arc::new(model), platform, services)
    }

    /// A signed-in demo model over a fake platform: no network, no live host.
    fn claim_demo_model(tag: &str) -> (Arc<AppModel>, Arc<FakePlatform>) {
        let dir = std::env::temp_dir().join(format!("snackpilot-app-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let platform = Arc::new(FakePlatform::new());
        let model = AppModel::new(dir, platform.clone()).unwrap();
        model.login("demo", "demo1234!").unwrap();
        (Arc::new(model), platform)
    }

    /// Place two demo orders in one submit so the batch paths have a real
    /// two-row selection.
    fn place_two_orders(model: &AppModel) -> Vec<snackpilot_core::domain::OrderedMenu> {
        let items: Vec<_> = model
            .state()
            .menu_snapshot
            .expect("demo menus load at login")
            .items
            .into_iter()
            .filter(|item| {
                item.available
                    && !item.ordered
                    && !model.core().is_ordering_cutoff(item.day.clone())
            })
            .take(2)
            .collect();
        assert_eq!(items.len(), 2, "demo menus offer two orderable items");
        for item in &items {
            model.toggle(item);
        }
        model.submit_orders();
        let orders = model
            .state()
            .orders_split
            .expect("orders loaded after submit")
            .upcoming;
        assert_eq!(orders.len(), 2, "the submit placed two orders");
        orders
    }

    /// The soft keyboard follows focus changes and stays put otherwise
    /// (§3.6 typing proof; the iOS side is proven by the XCUITest run, the
    /// Android side by the emulator run in the cutout evaluation).
    /// @req REQ-SCR-06
    #[test]
    fn keyboard_follows_focus_changes() {
        assert_eq!(keyboard_action(false, true), Some(true)); // tap focuses a field
        assert_eq!(keyboard_action(true, false), Some(false)); // focus lost
        assert_eq!(keyboard_action(true, true), None); // unchanged
        assert_eq!(keyboard_action(false, false), None); // unchanged
    }

    /// The Android host has no `InputConnection`, so it reports text through
    /// `dispatch_text_input`; `apply_text_input` is what turns that into the
    /// field's new value. Typing, backspace and the caret nudges behave like
    /// the native handler on the other hosts (REQ-SCR-05/06).
    /// @req REQ-SCR-05 @req REQ-SCR-06
    #[test]
    fn android_text_input_edits_the_field_value() {
        // Typing appends at the caret.
        assert_eq!(apply_text_input("", "d"), Some("d".into()));
        assert_eq!(apply_text_input("de", "mo"), Some("demo".into()));
        // A burst arrives as one joined chunk and keeps its order.
        assert_eq!(apply_text_input("", "demo"), Some("demo".into()));
        // Backspace deletes the last character and never underflows.
        assert_eq!(apply_text_input("demo", "\x08"), Some("dem".into()));
        assert_eq!(apply_text_input("", "\x08"), None);
        // The caret nudges move the caret only, so the value is unchanged.
        assert_eq!(apply_text_input("demo", "\x1b[D"), None);
        assert_eq!(apply_text_input("demo", "\x1b[C"), None);
        // A nudge inside a chunk is consumed where it appears, not swallowed
        // with the text around it.
        assert_eq!(apply_text_input("", "ab\x1b[Dc"), Some("abc".into()));
        assert_eq!(apply_text_input("abc", "d\x08\x08e"), Some("abe".into()));
        // A typed character after a caret nudge still lands.
        assert_eq!(apply_text_input("ab", "c"), Some("abc".into()));
    }

    /// Every mobile host drives the soft keyboard, Android included. The driver
    /// is compiled for `ios` and `android`; on Android a `NativeActivity` never
    /// attaches an input connection by itself, so a driver that ran on iOS only
    /// left the app unable to receive *any* key event — the soft keyboard's and
    /// `adb` injection's alike.
    #[test]
    #[cfg(any(target_os = "ios", target_os = "android"))]
    fn keyboard_driver_runs_on_every_mobile_host() {
        assert_eq!(keyboard_action(false, true), Some(true));
    }

    /// The compact shell keeps one root, one navigation and one content frame
    /// (REQ-UI-03/REQ-UI-04): no page title repeats the tab bar's own label, the
    /// platform bar stays visible on pushes, the active tab identity never
    /// changes, the measured safe-area top is the only top inset, and the
    /// bottom reservation is measured — never the old blind 100 px, never a
    /// second copy of an in-flow bar.
    /// @req REQ-UI-03 @req REQ-UI-04
    #[test]
    fn mobile_shell_preserves_navigation_and_single_root() {
        use snackpilot_model::desktop::HostKind;
        use snackpilot_model::navigation::Tab;

        // The screen's first row starts 8 px below the measured inset: the
        // 64 px title row the shell used to paint is list height now.
        assert_eq!(CONTENT_TOP, 8.);

        // The compact plan at the accepted widths: one centred column, the bar
        // always visible and the identity kept. The iOS host anchors the view
        // below the status band, so its measured top inset is 0 (see
        // `mobile_heading_is_inset_once_below_the_measured_safe_top`).
        for (width, content) in [(360., 328.), (390., 358.), (768., 560.), (1280., 560.)] {
            let plan =
                compact_shell_plan(HostKind::Phone, width, width, Tab::Menus, false, 0., 0., 0.);
            assert_eq!(plan.content_width, content, "centred column at {width}");
            assert_eq!(plan.safe_top, 0., "only the measured inset is applied");
            assert!(plan.bar_visible, "the platform bar stays visible");
            assert_eq!(plan.active, Tab::Menus);
            // One measured inset: the 8 px scroll-end gap alone while no dock
            // paints, never the navigation bar (it is in flow) and never a
            // blind 100 px padding.
            assert_eq!(compact_content_bottom(&plan), SCROLL_END_GAP);
            assert_eq!(SCROLL_END_GAP, 8.);
            assert_ne!(plan.reservation, 100., "no blind 100 px padding");
        }

        // A push keeps the navigation topology and the active destination.
        let pushed = compact_shell_plan(
            HostKind::Phone,
            390.,
            390.,
            Tab::Settings,
            false,
            0.,
            0.,
            0.,
        );
        assert_eq!(
            pushed.active,
            Tab::Settings,
            "the active tab identity stays"
        );
        assert!(
            pushed.bar_visible,
            "changing bar visibility on a push is out of scope"
        );
        assert_eq!(pushed.content_width, 358.);

        // A credential form keeps the 440 px cap inside the column at 768/1280.
        for width in [360., 390., 768., 1280.] {
            let form = compact_shell_plan(
                HostKind::Phone,
                width,
                width,
                Tab::Settings,
                true,
                0.,
                0.,
                0.,
            );
            let expected = if width >= 768. { 440. } else { width - 32. };
            assert_eq!(form.content_width, expected, "form cap at {width}");
            assert!(form.content_width <= 440., "never wider than the form cap");
        }

        // Reservation arithmetic: the in-flow bar costs nothing, the overlaid
        // dock costs its whole band above the bar.
        assert_eq!(
            obstruction_reservation(34., 0.),
            SCROLL_END_GAP,
            "no dock: the bar is in flow, only the scroll-end gap is reserved"
        );
        assert_eq!(
            obstruction_reservation(34., 56.),
            56. + SCROLL_END_GAP,
            "the dock reserves its own band and the gap above the bar, nothing more"
        );
    }

    /// The compact content starts one measured safe-area inset plus its own
    /// 8 px below the window top (REQ-UI-03/REQ-UI-15). The iOS host anchors the
    /// GPUI view below the status band, so that view reports no *remaining* top
    /// inset and the shell must apply exactly what it measured: the old 59 px
    /// device fallback stacked a second status band under it, which is the dead
    /// band the simulator capture showed.
    /// @req REQ-UI-03 @req REQ-UI-15
    #[test]
    fn mobile_content_is_inset_once_below_the_measured_safe_top() {
        use snackpilot_model::desktop::HostKind;
        use snackpilot_model::navigation::Tab;

        // The shell contributes no inset of its own on this host: it applies
        // the measured view inset verbatim, never a device fallback.
        assert_eq!(
            safe_area(),
            gpui_mobile::safe_area_insets(),
            "the shell applies exactly the measured view inset"
        );

        // An embedded host (0 — UIKit already applied the status band) and a
        // full-bleed host (62 / 34) each get their inset exactly once.
        for (top, bottom) in [(0., 0.), (62., 34.)] {
            let plan = compact_shell_plan(
                HostKind::Phone,
                390.,
                402.,
                Tab::Menus,
                false,
                top,
                bottom,
                0.,
            );
            let frame = compact_frame(&plan);
            assert_eq!(
                frame.top,
                top + CONTENT_TOP,
                "one measured safe top plus the content's own offset"
            );
            assert!(
                frame.top <= plan.safe_top + CONTENT_TOP,
                "the content is never a second safe area down"
            );
        }

        // The embedded iOS case the capture showed: the first row is 8 px below
        // the content origin, not 59 + 8 below it.
        let embedded =
            compact_shell_plan(HostKind::Phone, 390., 402., Tab::Menus, false, 0., 0., 0.);
        assert_eq!(compact_frame(&embedded).top, CONTENT_TOP);
        // A pushed screen uses the same frame: its own back row is its first row.
        let pushed = compact_shell_plan(
            HostKind::Phone,
            390.,
            402.,
            Tab::Settings,
            false,
            62.,
            34.,
            0.,
        );
        assert_eq!(compact_frame(&pushed).top, 62. + CONTENT_TOP);
    }

    /// The compact column owns one bottom inset (REQ-UI-03/15): the 8 px
    /// scroll-end gap while no dock paints, once, and no screen adds a second
    /// inset of its own. The in-flow bar is not part of it.
    /// @req REQ-UI-03 @req REQ-UI-15
    #[test]
    fn compact_shell_owns_the_only_bottom_inset() {
        use snackpilot_model::desktop::HostKind;
        use snackpilot_model::navigation::{Screen, Tab};

        for width in [360., 390., 768., 1280.] {
            let plan =
                compact_shell_plan(HostKind::Phone, width, width, Tab::Menus, false, 0., 0., 0.);
            assert_eq!(
                compact_content_bottom(&plan),
                SCROLL_END_GAP,
                "the 8 px scroll-end gap alone at {width}, the bar is in flow"
            );
            assert_ne!(plan.reservation, 100., "no blind 100 px padding");
            for top in [
                Screen::Menus,
                Screen::Orders,
                Screen::Billing,
                Screen::Settings,
                Screen::SettingsDetail,
            ] {
                let plan = compact_shell_plan(
                    HostKind::Phone,
                    width,
                    width,
                    Tab::Menus,
                    false,
                    0.,
                    0.,
                    0.,
                );
                assert_eq!(
                    compact_content_bottom(&plan),
                    plan.reservation,
                    "{top:?} gets exactly the shell's one inset"
                );
            }
        }
    }

    /// The compact pending dock (REQ-SCR-01/REQ-UI-15): it carries exactly the
    /// model's `fab_label()`, its measured height enters the one obstruction
    /// reservation, it sits 8 px above platform navigation, and the shell's
    /// clearance leaves the last card fully above the dock on both navigation
    /// dialects. The painted band and the content's clearance have separate
    /// owners, so a dock that outgrows its reservation shows up here as a
    /// clipped last card. No current-day count or total is invented.
    /// @req REQ-SCR-01 @req REQ-UI-15
    #[test]
    fn mobile_pending_dock_reserves_the_band_it_paints() {
        let (model, _fake) = claim_demo_model("dock-measure");
        let mut state = model.state();
        let theme = crate::theme::AppTheme::build(false);

        // Queue the first orderable dish: the dock is exactly the model label.
        let item = state
            .menu_snapshot
            .as_ref()
            .expect("demo menus")
            .items
            .iter()
            .find(|item| item.available && !item.ordered && !model.is_cutoff(&item.day))
            .cloned()
            .expect("an orderable demo dish");
        model.toggle(&item);
        state = model.state();
        let label = model.fab_label();
        assert_eq!(label, "Bestellen (1)");
        let dock = dock_state(1, state.order_progress.as_deref(), label.clone()).unwrap();
        assert_eq!(dock.action(), Some(label.as_str()));

        // One measured body line is the 48 px action floor, which is what the
        // dock paints for its own short label.
        assert_eq!(dock_height_for_lines(1, &theme), 48.);

        // The dock's bottom edge sits 8 px above the navigation's top edge.
        for safe_bottom in [0., 34.] {
            let nav = navigation_top(safe_bottom);
            assert_eq!(dock_bottom(nav), nav + DOCK_GAP);
        }

        // The reservation clears the dock for every line count it can measure
        // to. The content's inner bottom sits the 8 px scroll-end remainder
        // above the dock's top edge on both dialects, so losing the dock's
        // height — or leaving only the 16 px scroll-end gap for a bar in flow,
        // which is what the review caught on the Android dialect — fails here.
        for safe_bottom in [0., 34.] {
            {
                let nav = navigation_top(safe_bottom);
                for lines in 1..=3 {
                    let painted = dock_height_for_lines(lines, &theme);
                    let plan = compact_shell_plan(
                        HostKind::Phone,
                        390.,
                        402.,
                        Tab::Menus,
                        false,
                        0.,
                        safe_bottom,
                        painted,
                    );
                    // Where the content box ends above the window bottom: the
                    // window itself under a floating pill, the bar's own top
                    // edge when the bar is in flow.
                    let content_inner_bottom = compact_content_bottom(&plan);
                    let dock_top = dock_bottom(nav) + painted;
                    assert_eq!(
                        content_inner_bottom - dock_top,
                        SCROLL_END_GAP - DOCK_GAP,
                        "{lines} measured lines, the content ends at the dock band"
                    );
                    assert!(
                        content_inner_bottom >= dock_top,
                        "{lines} measured lines, nothing is clipped by the dock"
                    );
                }
            }
        }

        // During an operation the same band keeps the exact phase and offers no
        // repeat action; a long phase still reserves at least the action floor.
        let progress = dock_state(1, Some("Bestellung wird bestätigt..."), label.clone()).unwrap();
        assert_eq!(progress.text(), "Bestellung wird bestätigt...");
        assert_eq!(progress.action(), None);
        assert!(dock_height_for_lines(1, &theme) >= 48.);
    }

    /// One dock activation dispatches the existing all-days submit once
    /// (REQ-UI-08/16): the shell's synchronous gate claims before the model
    /// reports busy, a second activation is inert, and the projection itself
    /// requests nothing — the one submit places exactly one order per pending
    /// dish and no extra fetch happens on render.
    /// @req REQ-UI-08 @req REQ-UI-16
    #[test]
    fn mobile_menu_action_dispatches_once_without_extra_fetch() {
        let (model, fake) = claim_demo_model("dock-once");
        let item = model
            .state()
            .menu_snapshot
            .as_ref()
            .expect("demo menus")
            .items
            .iter()
            .find(|item| item.available && !item.ordered && !model.is_cutoff(&item.day))
            .cloned()
            .expect("an orderable demo dish");
        model.toggle(&item);

        // Building the dock's content and height is presentation only: it
        // issues no platform call and no request.
        let calls_before = fake.calls();
        let state = model.state();
        let dock = dock_state(
            state
                .menu_snapshot
                .as_ref()
                .map(|s| s.pending_orders.len() + s.pending_cancellations.len())
                .unwrap_or(0),
            state.order_progress.as_deref(),
            model.fab_label(),
        )
        .expect("a pending set shows the dock");
        assert_eq!(dock.action(), Some("Bestellen (1)"));
        assert_eq!(
            fake.calls(),
            calls_before,
            "projecting the dock makes no platform call"
        );

        // The one gate that guards the dock action: the first activation
        // claims, a repeated tap while it is claimed is inert, and the claim
        // releases when the dispatch ends.
        let gate = MutationGate::default();
        let first = gate.claim(false, false);
        assert!(first.is_some(), "the first dock activation is accepted");
        assert!(
            gate.claim(false, false).is_none(),
            "a repeated tap cannot submit twice"
        );
        assert!(
            gate.claim(false, true).is_none(),
            "a running op blocks it too"
        );
        drop(first);
        assert!(gate.claim(false, false).is_some(), "the gate is released");

        // One submit places exactly one order; the pending set is consumed and
        // nothing extra is fetched afterwards.
        model.submit_orders();
        let split = model.state().orders_split.expect("orders loaded");
        assert_eq!(split.upcoming.len(), 1, "exactly one order was placed");
        assert!(
            !model.has_pending_changes(),
            "the one dispatch consumed the whole pending set"
        );
        assert!(
            model.state().selected_day.is_some(),
            "the submit kept the incumbent post-submit state"
        );
    }

    /// The workspace header dispatches the active tab's existing refresh and
    /// shows no action on Einstellungen (brief "Workspace header").
    /// @req REQ-UI-07
    #[test]
    fn refresh_intent_follows_the_active_tab() {
        assert_eq!(refresh_intent(Tab::Menus), Some(RefreshIntent::Menus));
        assert_eq!(refresh_intent(Tab::Orders), Some(RefreshIntent::Orders));
        assert_eq!(
            refresh_intent(Tab::Billing),
            None,
            "Abrechnung refreshes itself: no header action"
        );
        assert_eq!(refresh_intent(Tab::Settings), None);

        // The hidden refresh — a second tap on the open tab — covers every
        // view that fetches anything, Abrechnung included.
        assert_eq!(force_refresh_intent(Tab::Menus), Some(RefreshIntent::Menus));
        assert_eq!(
            force_refresh_intent(Tab::Orders),
            Some(RefreshIntent::Orders)
        );
        assert_eq!(
            force_refresh_intent(Tab::Billing),
            Some(RefreshIntent::Billing)
        );
        assert_eq!(
            force_refresh_intent(Tab::Settings),
            None,
            "Einstellungen fetches nothing"
        );
    }

    /// Selecting a Menüs row previews on every desktop layout and keeps the
    /// incumbent mobile toggle on the phone shell: row activation alone never
    /// changes a pending selection (task 1.3).
    /// @req REQ-SCR-01
    #[test]
    fn menus_rows_preview_on_desktop_and_toggle_on_phone() {
        assert_eq!(menu_row_action(LayoutMode::Phone), MenuRowAction::Toggle);
        for layout in [LayoutMode::DesktopCompact, LayoutMode::DesktopExpanded] {
            assert_eq!(
                menu_row_action(layout),
                MenuRowAction::Preview,
                "{layout:?} must preview instead of toggling"
            );
        }
    }

    /// Every desktop mutation entry point is inert while a submit or another
    /// blocking operation runs, so a duplicate activation cannot dispatch.
    /// @req REQ-UI-12
    #[test]
    fn desktop_mutations_block_while_dispatched() {
        assert!(!desktop_mutation_blocked(false, false));
        assert!(desktop_mutation_blocked(true, false));
        assert!(desktop_mutation_blocked(false, true));
        assert!(desktop_mutation_blocked(true, true));
    }

    /// A Bestellungen row body only previews while the batch check column
    /// toggles that one ID, so previewing a row never approves, cancels or
    /// checks it and a check never changes the preview (task 1.4).
    /// @req REQ-SCR-02
    #[test]
    fn order_row_effect_separates_body_and_checkbox() {
        assert_eq!(order_row_effect(false, false), OrderRowEffect::Preview);
        assert_eq!(order_row_effect(false, true), OrderRowEffect::Preview);
        assert_eq!(order_row_effect(true, false), OrderRowEffect::Preview);
        assert_eq!(order_row_effect(true, true), OrderRowEffect::ToggleCheck);
        assert_eq!(
            desktop_check_effect(false),
            OrderRowEffect::Preview,
            "a check outside the selection mode never toggles"
        );
        assert_eq!(
            desktop_check_effect(true),
            OrderRowEffect::ToggleCheck,
            "the check column toggles exactly while selecting"
        );
    }

    /// The desktop cancel action keeps the brief's precedence (task 1.4):
    /// past hides it, the affected in-flight order replaces its label, the
    /// cutoff disables it with its own notice, and another dispatch keeps it
    /// inert before an eligible order offers the ready action.
    /// @req REQ-SCR-02
    #[test]
    fn order_cancel_state_precedence() {
        assert_eq!(
            order_cancel_state(true, true, false, false),
            OrderCancelState::Hidden,
            "a past order never offers cancel, even while another cancel runs"
        );
        assert_eq!(
            order_cancel_state(false, true, true, true),
            OrderCancelState::InFlight,
            "the affected order shows its in-flight label"
        );
        assert_eq!(
            order_cancel_state(false, false, true, true),
            OrderCancelState::Cutoff,
            "the cutoff notice wins over a blocked workspace"
        );
        assert_eq!(
            order_cancel_state(false, false, false, true),
            OrderCancelState::Busy
        );
        assert_eq!(
            order_cancel_state(false, false, false, false),
            OrderCancelState::Ready
        );
    }

    /// A desktop single cancel claims the shell gate before spawning and
    /// releases it after: a second activation while it runs cannot claim, so
    /// exactly one cancel reaches the core (one `order.cancelled`).
    /// @req REQ-UI-12
    #[test]
    fn desktop_cancel_claims_once_and_dispatches_one_cancel() {
        let (model, platform) = claim_demo_model("cancel-once");
        let item = model
            .state()
            .menu_snapshot
            .expect("demo menus load at login")
            .items
            .into_iter()
            .find(|item| {
                item.available
                    && !item.ordered
                    && !model.core().is_ordering_cutoff(item.day.clone())
            })
            .expect("demo menus have an orderable item past the cutoff");
        model.toggle(&item);
        model.submit_orders();

        let order = model
            .state()
            .orders_split
            .expect("orders loaded after submit")
            .upcoming
            .into_iter()
            .next()
            .expect("the submitted order is upcoming");
        assert!(
            !model.is_cancellation_cutoff(&order),
            "the demo order is still cancellable"
        );

        let gate = MutationGate::default();
        let ticket = gate
            .claim(false, false)
            .expect("the first activation claims the gate");
        assert!(gate.is_claimed(), "the dispatch holds the claim");
        assert!(
            gate.claim(false, false).is_none(),
            "a double activation cannot claim the gate again"
        );

        let worker = Arc::clone(&model);
        let position_id = order.position_id.clone();
        std::thread::spawn(move || {
            let _ticket = ticket;
            desktop_cancel_dispatch(&worker, &position_id);
        })
        .join()
        .unwrap();

        assert!(
            !gate.is_claimed(),
            "the claim is released when the dispatch ends"
        );
        let cancels = platform
            .tracks()
            .into_iter()
            .filter(|(event, _)| event == "order.cancelled")
            .count();
        assert_eq!(cancels, 1, "one dispatched cancel runs the core once");
        assert!(
            model
                .state()
                .orders_split
                .expect("orders still loaded")
                .upcoming
                .iter()
                .all(|o| o.position_id != order.position_id),
            "the cancelled order is gone"
        );
    }

    /// The submit's shell claim is taken synchronously before the spawn and
    /// held until the dispatch ends: a second activation is rejected, and the
    /// one dispatch runs the core submit exactly once (`order.submitted` is
    /// the core's analytics event for one submit pipeline).
    /// @req REQ-UI-12
    #[test]
    fn desktop_submit_claims_once_and_dispatches_one_submit() {
        let (model, platform) = claim_demo_model("submit-once");
        let item = model
            .state()
            .menu_snapshot
            .expect("demo menus load at login")
            .items
            .into_iter()
            .find(|item| {
                item.available
                    && !item.ordered
                    && !model.core().is_ordering_cutoff(item.day.clone())
            })
            .expect("demo menus have an orderable item past the cutoff");
        model.toggle(&item);
        assert!(model.has_pending_changes(), "the submit has work to send");

        let gate = MutationGate::default();
        assert!(
            gate.claim(true, false).is_none(),
            "a running blocking operation rejects a claim"
        );
        let ticket = gate
            .claim(false, false)
            .expect("the first activation claims the gate");
        assert!(gate.is_claimed(), "the dispatch holds the claim");
        assert!(
            gate.claim(false, false).is_none(),
            "a double activation cannot claim the gate again"
        );

        let worker = Arc::clone(&model);
        std::thread::spawn(move || {
            let _ticket = ticket;
            worker.submit_orders();
        })
        .join()
        .unwrap();

        assert!(
            !gate.is_claimed(),
            "the claim is released when the dispatch ends"
        );
        let submits = platform
            .tracks()
            .into_iter()
            .filter(|(event, _)| event == "order.submitted")
            .count();
        assert_eq!(
            submits, 1,
            "one dispatched submit runs the core pipeline once"
        );
    }

    /// The extracted batch dispatch the click handler runs: the shell claims
    /// the gate synchronously, a second activation cannot claim, and the one
    /// dispatch reaches the core as a single batch (`order.cancelled` count=2).
    /// @req REQ-SCR-02 @req REQ-UI-12
    #[test]
    fn desktop_batch_cancel_claims_once_and_dispatches_one_batch() {
        let (model, platform) = claim_demo_model("batch-once");
        let orders = place_two_orders(&model);
        model.begin_order_selection();
        for order in &orders {
            model.toggle_order_selection(&order.position_id);
        }

        let gate = MutationGate::default();
        let ticket = gate
            .claim(false, false)
            .expect("the first activation claims the gate");
        assert!(
            gate.claim(false, false).is_none(),
            "a double activation cannot claim the gate again"
        );

        let worker = Arc::clone(&model);
        std::thread::spawn(move || {
            let _ticket = ticket;
            desktop_cancel_selected_dispatch(&worker);
        })
        .join()
        .unwrap();

        assert!(!gate.is_claimed(), "the claim is released when it ends");
        let batches: Vec<String> = platform
            .tracks()
            .into_iter()
            .filter(|(event, _)| event == "order.cancelled")
            .map(|(_, props)| props.get("count").cloned().unwrap_or_default())
            .collect();
        assert_eq!(
            batches,
            vec!["2".to_string()],
            "one dispatched batch cancels both selected orders in one core call"
        );
        assert!(
            model
                .state()
                .orders_split
                .expect("orders still loaded")
                .upcoming
                .is_empty(),
            "the batch removed both orders"
        );
    }

    /// The confirmation body the desktop banner spawns runs the real model
    /// flow under the same gate, so one activation can reach `confirm_orders`
    /// only once and always leaves the busy flag clear.
    /// @req REQ-SCR-02 @req REQ-UI-12
    #[test]
    fn desktop_confirm_dispatch_claims_once_and_clears_busy() {
        let (model, _platform) = claim_demo_model("confirm-once");
        place_two_orders(&model);
        let busy_log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = Arc::clone(&busy_log);
        model.subscribe(Box::new(move |s: &snackpilot_model::State| {
            log.lock().unwrap().push(s.busy);
        }));

        let gate = MutationGate::default();
        let ticket = gate
            .claim(false, false)
            .expect("the first activation claims the gate");
        assert!(
            gate.claim(false, false).is_none(),
            "a double activation cannot claim the gate again"
        );

        let worker = Arc::clone(&model);
        std::thread::spawn(move || {
            let _ticket = ticket;
            desktop_confirm_dispatch(&worker);
        })
        .join()
        .unwrap();

        assert!(!gate.is_claimed(), "the claim is released when it ends");
        let log = busy_log.lock().unwrap();
        assert!(
            log.contains(&true),
            "the confirm flow ran and published its busy state"
        );
        assert_eq!(
            log.last().copied(),
            Some(false),
            "the confirm flow ended and cleared busy"
        );
    }

    /// The reconciliation basis is read when the dispatch runs (dialog
    /// confirm), not when the dialog opened: a refresh that changed rows in
    /// between is reflected instead of leaving a stale cursor basis.
    /// @req REQ-SCR-02
    #[test]
    fn cancel_basis_is_read_at_dispatch_time() {
        let (model, _platform) = claim_demo_model("cancel-basis");
        let upcoming = place_two_orders(&model);
        let at_open = desktop_cancel_basis(&model);
        assert_eq!(at_open.len(), upcoming.len(), "the upcoming basis");

        // A refresh/switching segment while the dialog is open changes the
        // live rows; the basis read now must not be the one from open time.
        model.set_orders_segment(true);
        let at_confirm = desktop_cancel_basis(&model);
        assert_ne!(
            at_open, at_confirm,
            "the confirm-time basis follows the current segment, not the dialog opening"
        );
    }

    /// Settings containment is model-owned from the desktop 720 breakpoint on:
    /// the shell asks `settings_contained()` instead of deriving a layout rule
    /// of its own, and the one input instance survives the 719→720→719
    /// crossing (REQ-UI-10, REQ-SCR-04).
    /// @req REQ-UI-10 @req REQ-SCR-04
    #[test]
    fn settings_containment_is_model_owned_at_720() {
        use snackpilot_model::desktop::{HostKind, LayoutMode};

        let (model, _platform) = claim_demo_model("containment-projection");
        model.set_host_kind(HostKind::Desktop);
        for (width, layout, contained) in [
            (719., LayoutMode::Phone, false),
            (720., LayoutMode::DesktopCompact, true),
            (768., LayoutMode::DesktopCompact, true),
            (1280., LayoutMode::DesktopExpanded, true),
        ] {
            model.set_content_width(width);
            assert_eq!(model.layout_mode(), layout, "layout at {width}");
            assert_eq!(
                model.settings_contained(),
                contained,
                "containment at {width} is the model's decision"
            );
        }
        model.set_host_kind(HostKind::Phone);
        assert!(
            !model.settings_contained(),
            "a phone host never gets the desktop containment by width alone"
        );

        // Re-entering the same open form keeps its one input instance;
        // crossing the breakpoint does not request new inputs either; a fresh
        // entry after another detail does.
        assert!(!should_create_inputs(
            Detail::LoginKantine,
            Detail::LoginKantine,
            true
        ));
        assert!(should_create_inputs(
            Detail::LoginKantine,
            Detail::LoginAutomaten,
            true
        ));
        assert!(should_create_inputs(
            Detail::LoginKantine,
            Detail::LoginKantine,
            false
        ));
        assert!(!should_create_inputs(
            Detail::Appearance,
            Detail::Appearance,
            false
        ));
    }

    /// The settings detail shown is derived from the model-owned kind, so
    /// the view cannot disagree with the model (REQ-UI-10).
    /// @req REQ-UI-10
    #[test]
    fn settings_detail_round_trips_through_the_model() {
        for detail in [
            Detail::LoginKantine,
            Detail::LoginAutomaten,
            Detail::Appearance,
            Detail::Notifications,
            Detail::Updates,
        ] {
            assert_eq!(
                detail_from_model(model_settings_detail(detail)),
                detail,
                "{detail:?} must round-trip through the model identity"
            );
        }
        assert_eq!(detail_from_model(None), Detail::Settings);
        assert_eq!(
            detail_from_model(Some(SettingsDetail::Advanced)),
            Detail::Updates,
            "Advanced is the Updates detail (design D7)"
        );
    }

    /// D7: the Updates detail and the settings' Advanced section are one
    /// identity in both directions (REQ-UPD-14).
    /// @req REQ-UPD-14
    #[test]
    fn updates_detail_round_trips_through_the_model() {
        assert_eq!(
            model_settings_detail(Detail::Updates),
            Some(SettingsDetail::Advanced)
        );
        assert_eq!(
            detail_from_model(Some(SettingsDetail::Advanced)),
            Detail::Updates
        );
        assert_ne!(detail_from_model(None), Detail::Updates);
    }

    /// Over the offline fake platform, the app-crate checks of this task are
    /// the model's: an unsupported host has no live updater.
    /// @req REQ-UPD-14
    #[test]
    fn updates_row_hidden_when_unsupported() {
        let (model, platform) = claim_demo_model("updates-row");
        assert!(!model.update_supported(), "the fake reports no update host");
        assert!(!updates_row_visible(Some(&model)));

        platform.set_update_host(Some(crate::screens::updates::test_host()));
        assert!(model.update_supported());
        assert!(updates_row_visible(Some(&model)));
        assert!(!updates_row_visible(None), "no model, no updater");
    }

    /// The launch check is the host's one call after the bootstrap (REQ-UPD-11).
    /// @req REQ-UPD-11
    #[test]
    fn launch_check_runs_once_after_bootstrap() {
        let (model, platform, services) = cadence_model("updates-launch");
        model.bootstrap();
        model.bootstrap();
        crate::screens::updates::launch_update(Some(&model), NOW);

        // The launch call and every later bootstrap together make one
        // discovery: the release list, then the manifest that does not exist.
        let deadline = Instant::now() + Duration::from_secs(20);
        while services.requests().len() < 1 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        while model.update_state() == snackpilot_model::UpdateState::Checking
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            services.requests().len(),
            1,
            "one discovery for the launch, whatever the later bootstraps"
        );
        assert_eq!(services.requests()[0].url, RELEASES_URL);
        assert_eq!(model.update_last_check(), Some(NOW));
        // `update_supported()` and the check each look at the host target.
        assert_eq!(
            platform
                .calls()
                .iter()
                .filter(|call| *call == "update_target")
                .count(),
            2,
            "one host look per gate, and no second discovery"
        );
        // A failure of the check stays inside the state machine.
        assert!(
            matches!(
                model.update_state(),
                snackpilot_model::UpdateState::Failed { .. }
            ),
            "one check, contained: {:?}",
            model.update_state()
        );
        assert!(!model.state().busy);
        assert!(model.state().error_text.is_none());
        assert!(model.state().location_alert.is_none());
    }

    /// The hourly tick asks the model for one periodic check; its cadence rule
    /// then keeps the neighbours within 24 h silent (REQ-UPD-11).
    /// @req REQ-UPD-11
    #[test]
    fn hourly_tick_requests_periodic_check() {
        let hour = 60 * 60 * 1000;
        let (model, _platform, services) = cadence_model("updates-tick");

        // The first tick has no last attempt and runs exactly one check.
        crate::screens::updates::tick_update(Some(&model), NOW);
        let deadline = Instant::now() + Duration::from_secs(20);
        while services.requests().len() < 1 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        while model.update_state() == snackpilot_model::UpdateState::Checking
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(services.requests().len(), 1, "the first tick checks");
        assert_eq!(model.update_last_check(), Some(NOW));

        // The hourly neighbours stay silent: 23:59 after the attempt is not due.
        crate::screens::updates::tick_update(Some(&model), NOW + 24 * hour - 60 * 1000);
        assert_eq!(
            model.update_last_check(),
            Some(NOW),
            "23 h 59 min after a check the tick makes no request"
        );
        assert_eq!(services.requests().len(), 1);

        // A tick after 24 h is due again and runs one more check.
        crate::screens::updates::tick_update(Some(&model), NOW + 24 * hour + 1);
        while services.requests().len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            services.requests().len(),
            2,
            "the tick after 24 h runs one more check"
        );
        assert_eq!(model.update_last_check(), Some(NOW + 24 * hour + 1));
        assert!(!model.state().busy);
        assert!(model.state().error_text.is_none());
    }

    /// Every detail button is one model call, and every button is inert while
    /// an operation runs (REQ-UPD-16).
    /// @req REQ-UPD-16
    #[test]
    fn buttons_dispatch_once_and_disable_while_running() {
        use crate::screens::updates::{
            action_dispatch, dispatch_update, gallery_state, UpdateDispatch,
        };
        use snackpilot_model::{UpdateAction, UpdateState};

        // One "pressure" on a rendered button: what the click closure does —
        // the view and state it reads, the action it was built for, and the
        // dispatch it then hands the model exactly once.
        fn press(
            model: &AppModel,
            action: UpdateAction,
        ) -> Option<crate::screens::updates::UpdateDispatch> {
            let dispatch = action_dispatch(action, &model.update_view(), &model.update_state());
            if let Some(dispatch) = dispatch {
                dispatch_update(model, dispatch, NOW);
            }
            dispatch
        }

        // Every row of the D7 table, with what each of its buttons must do.
        let rows: [(
            &str,
            Vec<(UpdateAction, crate::screens::updates::UpdateDispatch)>,
        ); 8] = [
            (
                "idle",
                vec![(UpdateAction::Check, UpdateDispatch::ManualCheck)],
            ),
            (
                "available",
                vec![
                    (UpdateAction::Download, UpdateDispatch::Download),
                    (UpdateAction::Skip, UpdateDispatch::Skip),
                    (UpdateAction::Check, UpdateDispatch::ManualCheck),
                ],
            ),
            (
                "skipped",
                vec![(UpdateAction::Check, UpdateDispatch::ManualCheck)],
            ),
            (
                "ready-windows",
                vec![(
                    UpdateAction::InstallAndQuit,
                    UpdateDispatch::Handoff(snackpilot_model::HandoffOutcome::QuitRequested),
                )],
            ),
            (
                "ready-macos",
                vec![(
                    UpdateAction::RevealInFinder,
                    UpdateDispatch::Handoff(snackpilot_model::HandoffOutcome::Revealed),
                )],
            ),
            // The row whose second button used to be inert: "Im Finder zeigen"
            // starts the reveal, "Jetzt prüfen" next to it must still check.
            (
                "handed-off-macos",
                vec![
                    (
                        UpdateAction::RevealInFinder,
                        UpdateDispatch::Handoff(snackpilot_model::HandoffOutcome::Revealed),
                    ),
                    (UpdateAction::Check, UpdateDispatch::ManualCheck),
                ],
            ),
            (
                "failed-download",
                vec![(UpdateAction::Download, UpdateDispatch::Download)],
            ),
            (
                "failed-check",
                vec![(UpdateAction::Check, UpdateDispatch::ManualCheck)],
            ),
        ];
        for (row, buttons) in rows {
            for (index, (action, expected)) in buttons.iter().enumerate() {
                let (model, _platform) = claim_demo_model(&format!("updates-{row}-{index}"));
                model.set_update_state(gallery_state(row).expect("a D7 row"));
                let view = model.update_view();
                assert_eq!(
                    view.actions.first(),
                    Some(&buttons[0].0),
                    "{row}: the table's primary comes first"
                );
                assert!(
                    view.actions.contains(action),
                    "{row}: {action:?} is offered"
                );
                // The first press dispatches exactly the clicked button's
                // action — whichever button of the row it is.
                assert_eq!(press(&model, *action), Some(*expected), "{row}: {action:?}");
            }
        }

        // A second press while the operation runs dispatches nothing, whichever
        // button of the row it is.
        let (model, _platform) = claim_demo_model("updates-run");
        for state in [
            UpdateState::Downloading {
                candidate: crate::screens::updates::gallery_candidate(),
                done: 60,
                total: Some(100),
            },
            UpdateState::Verifying {
                candidate: crate::screens::updates::gallery_candidate(),
            },
        ] {
            model.set_update_state(state.clone());
            let view = model.update_view();
            assert!(view.actions.is_empty(), "the running row drops its actions");
            for action in [
                UpdateAction::Download,
                UpdateAction::Skip,
                UpdateAction::Check,
                UpdateAction::InstallAndQuit,
            ] {
                assert_eq!(
                    press(&model, action),
                    None,
                    "{action:?} dispatch while {state:?}"
                );
            }
            assert_eq!(model.update_state(), state, "no model call was made");
        }

        // A stale button of a row the state has left dispatches nothing.
        let (model, _platform) = claim_demo_model("updates-stale");
        model.set_update_state(UpdateState::Skipped {
            version: "2.3.0".into(),
        });
        assert_eq!(press(&model, UpdateAction::Skip), None);
    }

    /// Only the Windows installer handoff ends the app, and only on the change
    /// that enters it (REQ-UPD-07/08, D7).
    /// @req REQ-UPD-07
    #[test]
    fn quit_requested_quits() {
        let update = snackpilot_model::VerifiedUpdate {
            version: "2.3.0".into(),
            artifact: crate::screens::updates::GALLERY_ARTIFACT.into(),
            prepared: None,
        };
        let quitting = snackpilot_model::UpdateState::HandedOff {
            version: "2.3.0".into(),
            outcome: snackpilot_model::HandoffOutcome::QuitRequested,
            update: update.clone(),
        };
        assert!(crate::screens::updates::quit_after_handoff(
            &snackpilot_model::UpdateState::Idle,
            &quitting
        ));
        assert!(!crate::screens::updates::quit_after_handoff(
            &quitting, &quitting
        ));
        assert!(!crate::screens::updates::quit_after_handoff(
            &snackpilot_model::UpdateState::Idle,
            &snackpilot_model::UpdateState::HandedOff {
                version: "2.3.0".into(),
                outcome: snackpilot_model::HandoffOutcome::Revealed,
                update,
            }
        ));
    }

    /// The containment crossing 719 → 720 → 719 never re-enters the form:
    /// `should_create_inputs` stays false, so the one input instance keeps its
    /// unsaved text, and the model keeps the same settings detail (and with it
    /// the service binding) at every width (REQ-UI-10, REQ-SCR-04).
    /// @req REQ-UI-10 @req REQ-SCR-04
    #[test]
    fn containment_keeps_one_input_and_model_detail_across_719_720_719() {
        use snackpilot_model::desktop::HostKind;

        let (model, _platform) = claim_demo_model("containment-resize");
        model.set_host_kind(HostKind::Desktop);
        // Entry happens at 719: the narrow, pushed form, one input pair.
        model.set_content_width(719.);
        let mut detail = Detail::Settings;
        let mut inputs: Option<u32> = None;
        let mut creations = 0;

        let entered = Detail::LoginKantine;
        if should_create_inputs(detail, entered, inputs.is_some()) {
            creations += 1;
            inputs = Some(creations);
        }
        detail = entered;
        model.open_settings_detail(SettingsDetail::Profile);

        // Both crossings re-render the same model detail: content width is
        // presentation, so nothing may re-enter (or re-prefill) the form.
        for width in [720., 719.] {
            model.set_content_width(width);
            let requested = detail_from_model(model.state().settings_detail);
            assert!(
                !should_create_inputs(detail, requested, inputs.is_some()),
                "the crossing at {width} must reuse the one input instance"
            );
            detail = requested;
            assert_eq!(
                model.state().settings_detail,
                Some(SettingsDetail::Profile),
                "the model keeps one settings detail at {width}"
            );
        }

        assert_eq!(creations, 1, "one entry creates one input pair");
        assert_eq!(inputs, Some(1), "the same instance is still rendered");
        assert_eq!(
            model_settings_detail(detail),
            Some(SettingsDetail::Profile),
            "the same service binding (Kantine) is still open"
        );
        let (username, _password) = model.saved_credentials(detail == Detail::LoginAutomaten);
        assert_eq!(
            username.as_deref(),
            Some("demo"),
            "the form still binds to the Gourmet slot, not Ventopay"
        );
    }

    /// A dialog whose confirmed flow deleted the origin's record does not put
    /// focus back on that dead handle: the wide workspace restores the nearest
    /// surviving row and only falls back to the screen heading when no row
    /// survives, while the narrow shell keeps the incumbent restore
    /// (REQ-UI-14).
    /// @req REQ-UI-14
    #[test]
    fn deleted_dialog_origin_restores_the_nearest_surviving_row() {
        assert_eq!(
            focus_restore(true, true, true),
            FocusRestore::Origin,
            "the origin still exists: exact restore"
        );
        assert_eq!(
            focus_restore(true, false, true),
            FocusRestore::Nearest,
            "a deleted origin hands focus to its nearest surviving row"
        );
        assert_eq!(
            focus_restore(true, false, false),
            FocusRestore::Heading,
            "the heading is the last resort when no row survives"
        );
        assert_eq!(
            focus_restore(false, false, true),
            FocusRestore::Origin,
            "a narrow host keeps the incumbent restore"
        );

        // The real flow: the previewed order is cancelled, the model clears
        // its preview (the row unmounts) and reconciles the cursor to the
        // surviving sibling. The gate is the render set the list retained, not
        // the bare cursor: the sibling is still shown, so it can take focus.
        let (model, _platform) = claim_demo_model("dialog-deleted-origin");
        let orders = place_two_orders(&model);
        let previewed = orders[0].position_id.clone();
        let sibling = orders[1].position_id.clone();
        model.open_preview(ListKind::Orders, &previewed);
        assert_eq!(
            model.preview(ListKind::Orders).as_deref(),
            Some(previewed.as_str())
        );

        desktop_cancel_dispatch(&model, &previewed);
        let survives = model.preview(ListKind::Orders).as_deref() == Some(previewed.as_str());
        assert!(!survives, "the deleted record's preview is gone");
        assert_eq!(
            model.cursor(ListKind::Orders).as_deref(),
            Some(sibling.as_str()),
            "the neighbour is the nearest surviving row"
        );
        let rendered = upcoming_rows(&model);
        assert_eq!(rendered, vec![sibling.clone()], "the sibling still renders");
        assert_eq!(
            nearest_restore_cursor(Some(sibling.as_str()), &rendered),
            Some(sibling.as_str()),
            "a row the render shows may take the restore"
        );
        assert_eq!(
            focus_restore(
                true,
                survives,
                nearest_restore_cursor(Some(sibling.as_str()), &rendered).is_some()
            ),
            FocusRestore::Nearest
        );

        // A stale cursor alone is not proof: after a segment/filter change the
        // cursor can name an id this render no longer shows, the list has
        // pruned its handle, and the restore must fall back to the heading
        // rather than focus a dead row.
        let stale = past_rows(&model);
        assert!(
            stale.is_empty(),
            "a segment change renders a different row set"
        );
        assert_eq!(nearest_restore_cursor(Some(sibling.as_str()), &stale), None);
        assert_eq!(
            focus_restore(
                true,
                false,
                nearest_restore_cursor(Some(sibling.as_str()), &stale).is_some()
            ),
            FocusRestore::Heading
        );

        // Deleting the last surviving row leaves nothing to restore. A single
        // cancel is raised from the previewed order's detail, so the row is
        // previewed first: the model reconciles a cleared preview, and with no
        // surviving row the fallback cursor is empty.
        model.open_preview(ListKind::Orders, &sibling);
        assert_eq!(
            model.preview(ListKind::Orders).as_deref(),
            Some(sibling.as_str()),
            "the row to delete is previewed, as the detail's cancel button is"
        );
        desktop_cancel_dispatch(&model, &sibling);
        assert_eq!(model.preview(ListKind::Orders), None);
        assert_eq!(model.cursor(ListKind::Orders), None);
        let rendered = upcoming_rows(&model);
        assert_eq!(
            nearest_restore_cursor(model.cursor(ListKind::Orders).as_deref(), &rendered),
            None
        );
        assert_eq!(
            focus_restore(
                true,
                false,
                nearest_restore_cursor(model.cursor(ListKind::Orders).as_deref(), &rendered)
                    .is_some()
            ),
            FocusRestore::Heading
        );
    }

    /// The order identities the upcoming segment renders, i.e. the row set a
    /// list render retains.
    fn upcoming_rows(model: &AppModel) -> Vec<String> {
        model
            .state()
            .orders_split
            .as_ref()
            .map(|split| {
                split
                    .upcoming
                    .iter()
                    .map(|order| order.position_id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The order identities the past segment renders.
    fn past_rows(model: &AppModel) -> Vec<String> {
        model
            .state()
            .orders_split
            .as_ref()
            .map(|split| {
                split
                    .past
                    .iter()
                    .map(|order| order.position_id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The 15-minute rule behind both triggers: nothing refreshed yet is due,
    /// anything inside the window is not, and the boundary itself is due.
    #[test]
    fn a_refresh_is_due_once_the_data_is_fifteen_minutes_old() {
        assert!(
            refresh_due(None),
            "a launch has no last refresh to compare against"
        );
        assert!(
            !refresh_due(Some(Instant::now())),
            "coming back a second later reloads nothing"
        );
        let inside = Instant::now()
            .checked_sub(AUTO_REFRESH - Duration::from_secs(1))
            .unwrap();
        assert!(!refresh_due(Some(inside)), "14:59 is still fresh");
        let boundary = Instant::now().checked_sub(AUTO_REFRESH).unwrap();
        assert!(refresh_due(Some(boundary)), "15:00 is due");
        assert_eq!(AUTO_REFRESH, Duration::from_secs(15 * 60));
        // The update tick is hourly; the model's 24 h rule does the rest
        // (REQ-UPD-11).
        assert_eq!(UPDATE_TICK, Duration::from_secs(60 * 60));
    }

    /// The launch mark covers the empty states on the way to data, and still
    /// gives way when the launch order never settles.
    #[test]
    fn launch_mark_covers_the_first_frames_only() {
        assert!(
            launch_visible(Duration::ZERO),
            "the first frame is never the empty gate"
        );
        assert!(
            launch_visible(LAUNCH_MIN / 2),
            "a fast launch still gets its start mark"
        );
        assert!(
            !launch_visible(LAUNCH_MIN),
            "the mark gives way on its own clock, not on the network's"
        );
        assert!(
            !launch_visible(LAUNCH_MIN + Duration::from_secs(6)),
            "a slow sign-in shows the cached week instead of the mark"
        );
    }
}

/// The synthetic evidence entry is absent from a release build, so its
/// fixture coverage is debug-only.
#[cfg(all(test, debug_assertions))]
mod evidence_tests {
    use snackpilot_model::{AppModel, FakePlatform};
    use std::sync::Arc;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "snackpilot-app-evidence-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The isolated fixture entry renders every required synthetic state, and
    /// a normal store ignores it. The wrapper host records zero normal-slot
    /// accesses, notifications, permissions or analytics for the whole run.
    /// @req REQ-UI-16
    #[test]
    fn evidence_fixture_states_apply_only_to_an_isolated_store() {
        // A normal launch: the entry is inert, so fixture state cannot leak
        // into production rendering or storage.
        let normal_host = Arc::new(FakePlatform::new());
        let normal = AppModel::new(temp_dir("normal"), normal_host.clone()).unwrap();
        normal.apply_evidence_scenario("pending");
        assert!(
            !normal.has_pending_changes(),
            "a normal store ignores the evidence fixture"
        );
        assert!(
            normal.state().menu_snapshot.is_none(),
            "a normal store has no synthetic snapshot"
        );

        // An isolated run: the same entry fills the selected state.
        let host = Arc::new(FakePlatform::new());
        let model = AppModel::new(
            temp_dir("isolated"),
            AppModel::evidence_platform(host.clone()),
        )
        .unwrap();
        model.set_evidence_mode(true);
        model.bootstrap();

        model.apply_evidence_scenario("populated");
        assert!(
            model
                .state()
                .menu_snapshot
                .is_some_and(|snapshot| !snapshot.items.is_empty()),
            "populated shows the offline demo menu"
        );

        model.apply_evidence_scenario("empty");
        assert!(
            model
                .state()
                .menu_snapshot
                .is_some_and(|snapshot| snapshot.items.is_empty()),
            "empty has no menu rows"
        );
        assert!(
            model
                .state()
                .orders_split
                .is_some_and(|split| split.upcoming.is_empty() && split.past.is_empty()),
            "empty has no order rows"
        );

        model.apply_evidence_scenario("loading");
        assert!(model.state().menu_snapshot.is_none(), "loading has no rows");
        assert!(model.state().busy, "loading shows the initial spinner");

        model.apply_evidence_scenario("refresh");
        model.apply_evidence_scenario("populated");
        model.apply_evidence_scenario("refresh");
        assert!(
            model
                .state()
                .menu_snapshot
                .is_some_and(|snapshot| snapshot.refreshing && !snapshot.items.is_empty()),
            "refresh keeps the rows and adds the neutral refresh state"
        );

        model.apply_evidence_scenario("error");
        assert!(
            model.state().error_text.is_some(),
            "error shows the inline model message"
        );

        model.apply_evidence_scenario("pending");
        assert!(
            model.has_pending_changes(),
            "pending marks the selected day's menu"
        );

        model.apply_evidence_scenario("progress");
        assert_eq!(
            model.state().order_progress.as_deref(),
            Some("Bestellung wird bestätigt..."),
            "progress reuses the existing exact phase label"
        );

        model.apply_evidence_scenario("permission-denied");
        assert_eq!(
            model
                .state()
                .location_alert
                .as_ref()
                .map(|alert| alert.title.as_str()),
            Some("Berechtigung fehlt"),
            "the synthetic permission result is the existing alert"
        );
        model.apply_evidence_scenario("permission-granted");
        assert!(
            model.state().location_alert.is_none(),
            "granted permission shows no alert"
        );

        // The whole fixture run stays inside the wrapper: no normal slot, no
        // notification, no permission request, no geofence, no analytics.
        assert!(
            host.calls().is_empty(),
            "evidence fixtures must not call the host platform: {:?}",
            host.calls()
        );
        assert!(
            host.tracks().is_empty(),
            "evidence fixtures must not send analytics: {:?}",
            host.tracks()
        );
        for slot in [
            "gourmet_username",
            "gourmet_password",
            "ventopay_username",
            "ventopay_password",
        ] {
            assert_eq!(host.credential(slot), None, "normal slot {slot} untouched");
        }
    }
}
