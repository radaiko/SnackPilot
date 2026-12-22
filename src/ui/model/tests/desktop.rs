//! Desktop workspace identities (desktop-ui-redesign D1/D2): host-gated
//! breakpoints, identity-stable previews/cursors with reconciliation, settings
//! projection across resizes, Esc precedence and duplicate-safe commands.
//! Demo mode only — no test reaches a real host.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use snackpilot_core::domain::MenuCategory;
use snackpilot_model::desktop::{
    command_allowed, contrast_ratio, control_fill, control_ink, desktop_geometry, layout_mode,
    nearest_surviving, parse_color, text_ink, ControlState, DesktopCommand, EscapeAction, HostKind,
    KeyScope, LayoutMode, CONTENT_MAX, DIVIDER_WIDTH, MASTER_COMPACT, OUTER_GUTTER, RAIL_WIDTH,
    ROW_HEIGHT,
};
use snackpilot_model::navigation::{ListKind, Screen, SettingsDetail, Tab};
use snackpilot_model::tokens::FOCUS_GAP;
use snackpilot_model::tokens::FOCUS_WIDTH;
use snackpilot_model::tokens::{ACCENT, BG, SURFACE, SURFACE_ALT, TEXT, TEXT_TERTIARY};
use snackpilot_model::tokens::{CONTENT_MAX as PHONE_CONTENT_MAX, TARGET};
use snackpilot_model::{
    menu_key, AppModel, BillingSource, FakePlatform, Platform, PlatformError, State,
};

const DEMO_USER: &str = "demo";
const DEMO_PASS: &str = "demo1234!";

/// How long a gated worker may block before the test declares a deadlock.
const GATE_TIMEOUT: Duration = Duration::from_secs(60);

fn temp_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "snackpilot-model-desktop-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Platform wrapper that blocks the first call of one named method (a
/// `calls()`-style name such as `track(order.cancelled)`) until the test
/// releases it, so the test can observe state mid-flow.
struct GatePlatform {
    inner: Arc<FakePlatform>,
    gate_method: String,
    entered: Mutex<Option<mpsc::Sender<()>>>,
    release: Mutex<Option<mpsc::Receiver<()>>>,
    hit: AtomicBool,
}

impl GatePlatform {
    fn new(
        inner: Arc<FakePlatform>,
        gate_method: &str,
    ) -> (Arc<Self>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let gate = Arc::new(Self {
            inner,
            gate_method: gate_method.to_string(),
            entered: Mutex::new(Some(entered_tx)),
            release: Mutex::new(Some(release_rx)),
            hit: AtomicBool::new(false),
        });
        (gate, entered_rx, release_tx)
    }

    /// Blocks once on `name` if it is the gated method.
    fn gate(&self, name: &str) {
        if self.gate_method == name && !self.hit.swap(true, Ordering::SeqCst) {
            if let Some(tx) = self.entered.lock().unwrap().take() {
                tx.send(()).unwrap();
            }
            if let Some(rx) = self.release.lock().unwrap().take() {
                rx.recv_timeout(GATE_TIMEOUT).unwrap();
            }
        }
    }
}

impl Platform for GatePlatform {
    fn get_credential(&self, key: &str) -> Result<Option<String>, PlatformError> {
        self.inner.get_credential(key)
    }
    fn save_credential(&self, key: &str, value: &str) -> Result<(), PlatformError> {
        self.gate(&format!("save_credential({key})"));
        self.inner.save_credential(key, value)
    }
    fn clear_credential(&self, key: &str) -> Result<(), PlatformError> {
        self.inner.clear_credential(key)
    }
    fn notify(
        &self,
        command: snackpilot_core::notify::NotificationCommand,
    ) -> Result<(), PlatformError> {
        self.inner.notify(command)
    }
    fn request_notification_permission(&self) -> Result<bool, PlatformError> {
        self.inner.request_notification_permission()
    }
    fn request_location_authorisation(&self) -> Result<bool, PlatformError> {
        self.inner.request_location_authorisation()
    }
    fn current_location(&self) -> Result<Option<snackpilot_model::LocationFix>, PlatformError> {
        self.inner.current_location()
    }
    fn start_geofence(&self, trigger_on_entry: bool) -> Result<(), PlatformError> {
        self.inner.start_geofence(trigger_on_entry)
    }
    fn stop_geofence(&self) -> Result<(), PlatformError> {
        self.inner.stop_geofence()
    }
    fn is_geofence_monitoring(&self) -> Result<bool, PlatformError> {
        self.inner.is_geofence_monitoring()
    }
    fn track(&self, event: &str, props: HashMap<String, String>) -> Result<(), PlatformError> {
        self.gate(&format!("track({event})"));
        self.inner.track(event, props)
    }
    fn set_app_icon(&self, accent: &str) -> Result<(), PlatformError> {
        self.inner.set_app_icon(accent)
    }
    fn open_app_settings(&self) -> Result<(), PlatformError> {
        self.inner.open_app_settings()
    }
    fn compose_email(&self, email: snackpilot_model::SupportEmail) -> Result<(), PlatformError> {
        self.inner.compose_email(email)
    }
    fn capabilities(&self) -> snackpilot_model::Capabilities {
        self.inner.capabilities()
    }
}

/// Platform wrapper whose `notify` panics once armed: lets a test crash a
/// flow mid-way and prove the command claim is still released on the unwind.
struct PanicPlatform {
    inner: Arc<FakePlatform>,
    armed: AtomicBool,
}

impl PanicPlatform {
    fn new(inner: Arc<FakePlatform>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            armed: AtomicBool::new(false),
        })
    }

    /// Make the next `notify` panic.
    fn arm(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }
}

impl Platform for PanicPlatform {
    fn get_credential(&self, key: &str) -> Result<Option<String>, PlatformError> {
        self.inner.get_credential(key)
    }
    fn save_credential(&self, key: &str, value: &str) -> Result<(), PlatformError> {
        self.inner.save_credential(key, value)
    }
    fn clear_credential(&self, key: &str) -> Result<(), PlatformError> {
        self.inner.clear_credential(key)
    }
    fn notify(
        &self,
        command: snackpilot_core::notify::NotificationCommand,
    ) -> Result<(), PlatformError> {
        if self.armed.load(Ordering::SeqCst) {
            panic!("armed platform crashed on {command:?}");
        }
        self.inner.notify(command)
    }
    fn request_notification_permission(&self) -> Result<bool, PlatformError> {
        self.inner.request_notification_permission()
    }
    fn request_location_authorisation(&self) -> Result<bool, PlatformError> {
        self.inner.request_location_authorisation()
    }
    fn current_location(&self) -> Result<Option<snackpilot_model::LocationFix>, PlatformError> {
        self.inner.current_location()
    }
    fn start_geofence(&self, trigger_on_entry: bool) -> Result<(), PlatformError> {
        self.inner.start_geofence(trigger_on_entry)
    }
    fn stop_geofence(&self) -> Result<(), PlatformError> {
        self.inner.stop_geofence()
    }
    fn is_geofence_monitoring(&self) -> Result<bool, PlatformError> {
        self.inner.is_geofence_monitoring()
    }
    fn track(&self, event: &str, props: HashMap<String, String>) -> Result<(), PlatformError> {
        self.inner.track(event, props)
    }
    fn set_app_icon(&self, accent: &str) -> Result<(), PlatformError> {
        self.inner.set_app_icon(accent)
    }
    fn open_app_settings(&self) -> Result<(), PlatformError> {
        self.inner.open_app_settings()
    }
    fn compose_email(&self, email: snackpilot_model::SupportEmail) -> Result<(), PlatformError> {
        self.inner.compose_email(email)
    }
    fn capabilities(&self) -> snackpilot_model::Capabilities {
        self.inner.capabilities()
    }
}

fn demo_model_in(dir: PathBuf, platform: Arc<dyn Platform>) -> AppModel {
    let model = AppModel::new(dir, platform).unwrap();
    model.login(DEMO_USER, DEMO_PASS).unwrap();
    model
}

fn demo_model(tag: &str) -> (AppModel, Arc<FakePlatform>) {
    let fake = Arc::new(FakePlatform::new());
    let model = demo_model_in(temp_dir(tag), fake.clone());
    (model, fake)
}

fn item_in(model: &AppModel, day: &str, category: MenuCategory) -> MenuItemLike {
    let snap = model.state().menu_snapshot.clone().expect("menus loaded");
    snap.items
        .into_iter()
        .filter(|i| i.day == day)
        .find(|i| i.category == category)
        .unwrap_or_else(|| panic!("no {} item on {day}", category.display()))
}

type MenuItemLike = snackpilot_core::domain::MenuItem;

/// Stable ids of the selected day's menu rows, in list order.
fn menu_ids(model: &AppModel) -> Vec<String> {
    let day = model.state().selected_day.clone().expect("day selected");
    model
        .state()
        .menu_snapshot
        .clone()
        .expect("menus loaded")
        .items
        .into_iter()
        .filter(|i| i.day == day)
        .map(|i| menu_key(&i))
        .collect()
}

/// The last offered day: always in the future, so the 09:00 Vienna ordering
/// cutoff (docs/requirements/06-testing.md §6.3) can never block the submit.
fn future_day(model: &AppModel) -> String {
    model
        .state()
        .menu_snapshot
        .as_ref()
        .expect("menus loaded")
        .available_dates
        .last()
        .cloned()
        .expect("demo offers days")
}

/// Order one item of the last offered day through the real submit pipeline.
fn order_one(model: &AppModel, category: MenuCategory) -> MenuItemLike {
    let day = future_day(model);
    let item = item_in(model, &day, category);
    model.toggle(&item);
    model.submit_orders();
    item
}

fn upcoming(model: &AppModel) -> Vec<snackpilot_core::domain::OrderedMenu> {
    model
        .state()
        .orders_split
        .clone()
        .expect("orders loaded")
        .upcoming
}

/// The `order.cancelled` tracks recorded by the fake, with their count props.
fn cancelled_tracks(fake: &FakePlatform) -> Vec<String> {
    fake.tracks()
        .into_iter()
        .filter(|(event, _)| event == "order.cancelled")
        .map(|(_, props)| props.get("count").cloned().unwrap_or_default())
        .collect()
}

/// A day other than the selected one, for context-change tests.
fn other_day(model: &AppModel) -> String {
    let state = model.state();
    let selected = state.selected_day.clone().expect("day selected");
    state
        .menu_snapshot
        .clone()
        .expect("menus loaded")
        .available_dates
        .into_iter()
        .find(|d| *d != selected)
        .expect("demo offers more than one day")
}

#[test]
/// @req REQ-UI-04
/// @req REQ-UI-07
fn desktop_breakpoint_is_host_gated() {
    // Pure rule: only a Desktop host may ever leave Phone, whatever it reports.
    assert_eq!(layout_mode(HostKind::Phone, 1920.0), LayoutMode::Phone);
    assert_eq!(layout_mode(HostKind::Tablet, 1920.0), LayoutMode::Phone);
    assert_eq!(layout_mode(HostKind::Desktop, 719.0), LayoutMode::Phone);
    assert_eq!(
        layout_mode(HostKind::Desktop, 720.0),
        LayoutMode::DesktopCompact
    );
    assert_eq!(
        layout_mode(HostKind::Desktop, 1023.0),
        LayoutMode::DesktopCompact
    );
    assert_eq!(
        layout_mode(HostKind::Desktop, 1024.0),
        LayoutMode::DesktopExpanded
    );

    // Through the model: a tablet reporting a desktop width stays Phone.
    let (model, _fake) = demo_model("breakpoint");
    model.set_host_kind(HostKind::Tablet);
    model.set_content_width(1440.0);
    assert_eq!(model.layout_mode(), LayoutMode::Phone);
    assert!(!model.is_expanded());
    assert!(!model.settings_contained());
    model.set_host_kind(HostKind::Desktop);
    assert_eq!(model.layout_mode(), LayoutMode::DesktopExpanded);
    assert!(model.is_expanded());
    assert!(model.settings_contained());
    model.set_content_width(800.0);
    assert_eq!(model.layout_mode(), LayoutMode::DesktopCompact);
    assert!(
        !model.is_expanded(),
        "compact is not the expanded split geometry"
    );
    assert!(
        model.settings_contained(),
        "compact desktop contains the settings detail from 720 on"
    );
}

/// Geometry is derived, so every assertion compares within a hundredth of a
/// logical pixel; the brief's numbers are whole pixels.
fn assert_px(got: f32, want: f32, what: &str) {
    assert!(
        (got - want).abs() < 0.01,
        "{what}: got {got}, expected {want}"
    );
}

/// The shell may only ever lay these boxes out edge to edge: the rail, the two
/// region gutters and the workspace tile the content width, and the two panes
/// plus the divider tile the workspace (brief "Responsive geometry").
fn assert_tiles(
    rail: f32,
    gutter: f32,
    workspace: f32,
    master: f32,
    divider: f32,
    detail: f32,
    content: f32,
) {
    assert_px(
        rail + gutter * 2.0 + workspace,
        content,
        "rail + gutters + workspace",
    );
    assert_px(
        master + divider + detail,
        workspace,
        "master + divider + detail",
    );
}

#[test]
/// @req REQ-UI-07
fn desktop_geometry_at_boundaries() {
    // 719: still the flat phone shell — no rail, no split, 560 cap.
    let g = desktop_geometry(HostKind::Desktop, 719.0);
    assert_px(g.rail_width, 0., "719 rail");
    assert_px(g.outer_gutter, 0., "719 gutter");
    assert_px(g.divider_width, 0., "719 divider");
    assert_px(g.workspace_width, PHONE_CONTENT_MAX, "719 workspace");
    assert_px(
        g.workspace_width,
        560.,
        "719 workspace equals the phone cap",
    );
    assert_px(g.master_width, 560., "719 master");
    assert_px(g.detail_width, 0., "719 detail");
    assert_px(
        g.master_width + g.divider_width + g.detail_width,
        g.workspace_width,
        "719 panes tile the workspace",
    );

    // Host-gated: a phone or tablet never gets the rail dialect from width.
    assert_px(
        desktop_geometry(HostKind::Phone, 1280.0).rail_width,
        0.,
        "phone rail",
    );
    assert_px(
        desktop_geometry(HostKind::Tablet, 1280.0).rail_width,
        0.,
        "tablet rail",
    );
    assert_px(
        desktop_geometry(HostKind::Phone, 1280.0).workspace_width,
        560.,
        "phone workspace",
    );

    // 720: one 240 px rail, 16 px gutters, 448 workspace = 248 + 1 + 199.
    let g = desktop_geometry(HostKind::Desktop, 720.0);
    assert_px(g.rail_width, RAIL_WIDTH, "720 rail");
    assert_px(g.rail_width, 240., "720 rail is the single rail width");
    assert_px(g.outer_gutter, OUTER_GUTTER, "720 gutter");
    assert_px(g.outer_gutter, 16., "720 gutter is the single outer gutter");
    assert_px(g.workspace_width, 448., "720 workspace");
    assert_px(g.master_width, MASTER_COMPACT, "720 master");
    assert_px(g.master_width, 248., "720 master is the compact constant");
    assert_px(g.divider_width, DIVIDER_WIDTH, "720 divider");
    assert_px(g.divider_width, 1., "720 divider is one pixel");
    assert_px(g.detail_width, 199., "720 detail");
    assert_tiles(
        g.rail_width,
        g.outer_gutter,
        g.workspace_width,
        g.master_width,
        g.divider_width,
        g.detail_width,
        720.0,
    );

    // 768: the evidence checkpoint, not a breakpoint — master stays 248.
    let g = desktop_geometry(HostKind::Desktop, 768.0);
    assert_px(g.rail_width, 240., "768 rail");
    assert_px(g.outer_gutter, 16., "768 gutter");
    assert_px(g.workspace_width, 496., "768 workspace");
    assert_px(g.master_width, 248., "768 master");
    assert_px(g.detail_width, 247., "768 detail");
    assert_tiles(
        g.rail_width,
        g.outer_gutter,
        g.workspace_width,
        g.master_width,
        g.divider_width,
        g.detail_width,
        768.0,
    );

    // 1023: the last compact width; detail takes the whole remainder.
    let g = desktop_geometry(HostKind::Desktop, 1023.0);
    assert_px(g.rail_width, 240., "1023 rail");
    assert_px(g.outer_gutter, 16., "1023 gutter");
    assert_px(g.master_width, 248., "1023 master");
    assert_px(g.workspace_width, 1023. - 240. - 32., "1023 workspace");
    assert_px(
        g.detail_width,
        1023. - 240. - 32. - 248. - 1.,
        "1023 detail",
    );
    assert_tiles(
        g.rail_width,
        g.outer_gutter,
        g.workspace_width,
        g.master_width,
        g.divider_width,
        g.detail_width,
        1023.0,
    );

    // 1024: expanded — same 240 rail, 56/44 of the interior width.
    let g = desktop_geometry(HostKind::Desktop, 1024.0);
    assert_px(g.rail_width, RAIL_WIDTH, "1024 rail");
    assert_px(g.rail_width, 240., "1024 rail is the single rail width");
    assert_px(g.outer_gutter, OUTER_GUTTER, "1024 gutter");
    assert_px(
        g.outer_gutter,
        16.,
        "1024 gutter is the single outer gutter",
    );
    assert_px(g.workspace_width, 752., "1024 workspace");
    assert_px(g.master_width, (752. - 1.) * 0.56, "1024 master");
    assert_px(g.detail_width, (752. - 1.) * 0.44, "1024 detail");
    assert_tiles(
        g.rail_width,
        g.outer_gutter,
        g.workspace_width,
        g.master_width,
        g.divider_width,
        g.detail_width,
        1024.0,
    );

    // 1280: the workspace hits its 960 cap, so the gutters grow to 40 each.
    let g = desktop_geometry(HostKind::Desktop, 1280.0);
    assert_px(g.rail_width, 240., "1280 rail");
    assert_px(g.workspace_width, CONTENT_MAX, "1280 workspace");
    assert_px(g.workspace_width, 960., "1280 workspace is the content cap");
    assert_px(g.outer_gutter, 40., "1280 gutters");
    assert_px(g.master_width, (960. - 1.) * 0.56, "1280 master");
    assert_px(g.detail_width, (960. - 1.) * 0.44, "1280 detail");
    assert_tiles(
        g.rail_width,
        g.outer_gutter,
        g.workspace_width,
        g.master_width,
        g.divider_width,
        g.detail_width,
        1280.0,
    );

    // Past the cap the gutters absorb the extra width; the workspace holds.
    let g = desktop_geometry(HostKind::Desktop, 1600.0);
    assert_px(g.workspace_width, 960., "1600 workspace stays capped");
    assert_px(g.outer_gutter, (1600. - 240. - 960.) / 2., "1600 gutters");
    assert_tiles(
        g.rail_width,
        g.outer_gutter,
        g.workspace_width,
        g.master_width,
        g.divider_width,
        g.detail_width,
        1600.0,
    );

    // Every desktop target is at least 44 px and every list row is 40 px.
    assert_px(TARGET, 44., "desktop target floor");
    assert_px(ROW_HEIGHT, 40., "desktop list row");

    // The shell reads the same numbers through the model, on every resize.
    let (model, _fake) = demo_model("geometry");
    model.set_host_kind(HostKind::Desktop);
    model.set_content_width(720.0);
    assert_px(
        model.desktop_geometry().detail_width,
        199.,
        "model 720 detail",
    );
    model.set_content_width(1280.0);
    assert_px(
        model.desktop_geometry().outer_gutter,
        40.,
        "model 1280 gutter",
    );
    model.set_host_kind(HostKind::Phone);
    assert_px(model.desktop_geometry().rail_width, 0., "model phone rail");
}

#[test]
/// @req REQ-UI-10
fn preview_does_not_mutate() {
    let (model, fake) = demo_model("preview-readonly");
    let day = model.state().selected_day.clone().unwrap();
    let item = item_in(&model, &day, MenuCategory::Menu1);
    let key = menu_key(&item);
    let calls_before = fake.calls().len();
    let tracks_before = fake.tracks().len();

    model.begin_order_selection();
    model.open_preview(ListKind::Menus, &key);
    model.open_preview(ListKind::Orders, "pos-1");

    assert_eq!(
        model.preview(ListKind::Menus).as_deref(),
        Some(key.as_str())
    );
    assert_eq!(
        model.preview(ListKind::Orders).as_deref(),
        Some("pos-1"),
        "orders preview is keyed by position_id, independent of the menus preview"
    );
    assert!(
        !model.has_pending_changes(),
        "opening a preview must never toggle a pending order"
    );
    assert!(
        model.state().selected_order_ids.is_empty(),
        "opening a preview must never check a batch order"
    );
    assert!(
        model.state().order_selection_mode,
        "opening a preview must not exit batch mode"
    );
    assert_eq!(
        fake.calls().len(),
        calls_before,
        "opening a preview must not fetch anything"
    );
    assert_eq!(
        fake.tracks().len(),
        tracks_before,
        "opening a preview must not track anything"
    );
}

/// @req REQ-PLT-04
#[test]
fn menu_refreshes_report_their_trigger_and_outcome() {
    let (model, fake) = demo_model("refresh-analytics");
    model.refresh_menus();
    model.refresh_menus_caused_by("auto");

    let refreshes: Vec<_> = fake
        .tracks()
        .into_iter()
        .filter(|(event, _)| event == "menu.refreshed")
        .map(|(_, props)| props)
        .collect();
    assert_eq!(refreshes.len(), 2, "{refreshes:?}");
    assert_eq!(
        refreshes[0].get("trigger").map(String::as_str),
        Some("manual"),
        "the refresh button, retry and Cmd+R are a person's choice"
    );
    assert_eq!(
        refreshes[1].get("trigger").map(String::as_str),
        Some("auto"),
        "the 15-minute tick names itself"
    );
    assert_eq!(
        refreshes[0].get("ok").map(String::as_str),
        Some("true"),
        "demo data answers without a host"
    );
}

#[test]
/// @req REQ-UI-10
fn refresh_keeps_stable_identity() {
    let (model, _fake) = demo_model("stable-id");
    let day = model.state().selected_day.clone().unwrap();
    let item = item_in(&model, &day, MenuCategory::Menu1);
    let key = menu_key(&item);
    assert_eq!(
        key,
        format!("{}|{}", item.id, item.day),
        "the menu identity is the core composite key id|day, never a row index"
    );

    model.open_preview(ListKind::Menus, &key);
    model.set_cursor(ListKind::Menus, Some(key.clone()));
    let previous = menu_ids(&model);
    assert!(previous.contains(&key));

    model.refresh_menus();

    let surviving = menu_ids(&model);
    assert_eq!(
        previous, surviving,
        "a refresh republishes the same rows with the same identities"
    );
    assert!(
        !model.reconcile_list(ListKind::Menus, &previous, &surviving),
        "a surviving identity keeps its preview"
    );
    assert_eq!(
        model.preview(ListKind::Menus).as_deref(),
        Some(key.as_str())
    );
    assert_eq!(model.cursor(ListKind::Menus).as_deref(), Some(key.as_str()));
}

#[test]
/// @req REQ-UI-10
fn removed_identity_clears_preview() {
    let (model, _fake) = demo_model("removed-id");
    let previous: Vec<String> = ["r1", "r2", "r3", "r4"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let surviving: Vec<String> = ["r1", "r3", "r4"].iter().map(|s| s.to_string()).collect();

    assert_eq!(
        nearest_surviving(&previous, &surviving, "r2"),
        Some("r1".to_string()),
        "equidistant neighbours fall back to the one earlier in the surviving list"
    );
    assert_eq!(
        nearest_surviving(&previous, &surviving, "gone"),
        None,
        "an anchor that was never in the previous list has no fallback"
    );

    model.open_preview(ListKind::Menus, "r2");
    model.set_cursor(ListKind::Menus, Some("r2".to_string()));
    assert!(
        model.reconcile_list(ListKind::Menus, &previous, &surviving),
        "a removed identity must report that it cleared the preview"
    );
    assert_eq!(model.preview(ListKind::Menus), None);
    assert_eq!(
        model.cursor(ListKind::Menus).as_deref(),
        Some("r1"),
        "the cursor moves to the nearest surviving row without activating it"
    );

    // No preview open: reconciliation is a no-op and reports nothing cleared.
    assert!(!model.reconcile_list(ListKind::Menus, &previous, &surviving));
}

#[test]
/// @req REQ-UI-10
fn context_change_clears_only_preview() {
    let (model, _fake) = demo_model("ctx");
    let day = model.state().selected_day.clone().unwrap();
    let key = menu_key(&item_in(&model, &day, MenuCategory::Menu1));

    model.open_preview(ListKind::Menus, &key);
    model.set_cursor(ListKind::Menus, Some(key.clone()));
    model.open_preview(ListKind::Orders, "pos-x");
    model.set_cursor(ListKind::Orders, Some("pos-x".to_string()));
    model.open_preview(ListKind::Receipts, "g-1");
    model.set_cursor(ListKind::Receipts, Some("g-1".to_string()));

    // Day change: the menus rows are a different list; cursor stays.
    model.select_day(&other_day(&model));
    assert_eq!(model.preview(ListKind::Menus), None);
    assert_eq!(model.cursor(ListKind::Menus).as_deref(), Some(key.as_str()));
    assert_eq!(model.preview(ListKind::Orders).as_deref(), Some("pos-x"));
    assert_eq!(model.preview(ListKind::Receipts).as_deref(), Some("g-1"));

    // Billing source filter: only the receipts list is a new context.
    model.open_preview(ListKind::Menus, &key);
    model.set_billing_source(BillingSource::Gourmet);
    assert_eq!(model.preview(ListKind::Receipts), None);
    assert_eq!(
        model.cursor(ListKind::Receipts).as_deref(),
        Some("g-1"),
        "a context change clears the preview but keeps the cursor"
    );
    assert_eq!(
        model.preview(ListKind::Menus).as_deref(),
        Some(key.as_str())
    );
    assert_eq!(model.preview(ListKind::Orders).as_deref(), Some("pos-x"));

    // Orders segment switch: only the orders preview goes.
    model.set_orders_segment(true);
    assert_eq!(model.preview(ListKind::Orders), None);
    assert_eq!(
        model.preview(ListKind::Menus).as_deref(),
        Some(key.as_str())
    );
}

#[test]
/// @req REQ-UI-04
/// @req REQ-UI-07
fn resize_preserves_settings_projection() {
    let (model, _fake) = demo_model("resize");
    model.set_host_kind(HostKind::Desktop);
    model.set_content_width(800.0);
    assert_eq!(model.layout_mode(), LayoutMode::DesktopCompact);

    model.select_tab(Tab::Settings);
    model.open_settings_detail(SettingsDetail::Security);
    assert_eq!(model.settings_detail(), Some(SettingsDetail::Security));
    assert_eq!(
        model.navigation().top(),
        Screen::Settings,
        "compact desktop contains the open detail, so nothing is pushed"
    );
    assert_eq!(
        model.navigation().depth(),
        1,
        "720+ contains instead of pushing"
    );

    model.set_content_width(1280.0);
    assert!(model.is_expanded());
    assert_eq!(
        model.settings_detail(),
        Some(SettingsDetail::Security),
        "the detail identity survives the resize"
    );
    assert_eq!(
        model.navigation().top(),
        Screen::Settings,
        "expanded desktop contains too"
    );
    assert_eq!(model.navigation().depth(), 1);

    model.set_content_width(719.0);
    assert_eq!(model.navigation().top(), Screen::SettingsDetail);
    assert_eq!(
        model.navigation().depth(),
        2,
        "narrow again: pushed, never duplicated"
    );
    model.set_content_width(760.0);
    assert_eq!(
        model.navigation().depth(),
        1,
        "compact desktop drops the push and must not push a second detail"
    );
    assert_eq!(
        model.settings_detail(),
        Some(SettingsDetail::Security),
        "the contained detail keeps its identity across the crossing"
    );

    model.close_settings_detail();
    assert_eq!(model.settings_detail(), None);
    assert_eq!(model.navigation().top(), Screen::Settings);
    assert_eq!(model.navigation().depth(), 1);
}

#[test]
/// @req REQ-UI-10
/// @req REQ-SCR-04
fn settings_containment_covers_compact_and_never_duplicates() {
    let (model, _fake) = demo_model("settings-719-720");
    model.set_host_kind(HostKind::Desktop);
    model.select_tab(Tab::Settings);

    // 719 (desktop below the breakpoint) is the phone projection: the same
    // detail is the pushed screen, exactly once.
    model.set_content_width(719.);
    assert_eq!(model.layout_mode(), LayoutMode::Phone);
    model.open_settings_detail(SettingsDetail::Profile);
    assert_eq!(model.navigation().depth(), 2);
    assert_eq!(model.navigation().top(), Screen::SettingsDetail);

    // 720 is compact desktop: containment, so the push is dropped and the
    // model stack returns to the tab root.
    model.set_content_width(720.);
    assert_eq!(model.layout_mode(), LayoutMode::DesktopCompact);
    assert!(!model.is_expanded());
    assert!(model.settings_contained());
    assert_eq!(model.navigation().depth(), 1, "720 contains, never pushes");
    assert_eq!(model.navigation().top(), Screen::Settings);

    // Back down to 719 pushes exactly one narrow screen again.
    model.set_content_width(719.);
    assert_eq!(
        model.navigation().depth(),
        2,
        "phone projection pushes once"
    );
    assert_eq!(model.navigation().top(), Screen::SettingsDetail);

    // Expanded desktop contains too, and the identity never changes.
    model.set_content_width(1280.);
    assert!(model.is_expanded());
    assert!(model.settings_contained());
    assert_eq!(model.navigation().depth(), 1);
    assert_eq!(model.settings_detail(), Some(SettingsDetail::Profile));

    // A phone host projects the same detail as one pushed screen at any width.
    model.set_host_kind(HostKind::Phone);
    model.set_content_width(1280.);
    assert_eq!(model.layout_mode(), LayoutMode::Phone);
    assert!(!model.settings_contained());
    model.set_content_width(719.);
    assert_eq!(model.navigation().depth(), 2);
    assert_eq!(model.navigation().top(), Screen::SettingsDetail);
}

#[test]
/// @req REQ-UI-10
/// @req REQ-SCR-04
fn settings_containment_never_pushes_twice_or_mutates() {
    let (model, fake) = demo_model("settings-containment");
    model.set_host_kind(HostKind::Desktop);
    model.set_content_width(800.0);
    model.select_tab(Tab::Settings);
    let before = fake.calls().len();

    // Entering the same detail twice keeps one identity and no second push:
    // 800 is compact desktop, so the detail is contained, not pushed.
    model.open_settings_detail(SettingsDetail::Profile);
    model.open_settings_detail(SettingsDetail::Profile);
    assert_eq!(model.settings_detail(), Some(SettingsDetail::Profile));
    assert_eq!(
        model.navigation().depth(),
        1,
        "compact desktop contains the detail; a re-entry never pushes"
    );

    // Crossing the breakpoint is presentation only: no refetch, login, save,
    // order or cancel may run (REQ-UI-10).
    for width in [720.0, 719.0, 720.0, 1280.0, 719.0] {
        model.set_content_width(width);
        assert_eq!(
            model.settings_detail(),
            Some(SettingsDetail::Profile),
            "the detail identity survives every width"
        );
    }
    assert_eq!(
        model.navigation().depth(),
        2,
        "only the narrow projection holds one push, never a duplicate"
    );
    assert_eq!(
        fake.calls().len(),
        before,
        "resizing and reprojecting must not run a domain operation"
    );

    // Closing and opening another detail swaps the identity without refetch.
    model.set_content_width(720.0);
    model.close_settings_detail();
    assert_eq!(model.navigation().depth(), 1);
    model.open_settings_detail(SettingsDetail::Data);
    assert_eq!(model.settings_detail(), Some(SettingsDetail::Data));
    assert_eq!(model.navigation().depth(), 1);
    assert_eq!(
        fake.calls().len(),
        before,
        "opening a settings detail never loads domain data"
    );
}

#[test]
/// @req REQ-UI-11
fn escape_precedence_preserves_pending() {
    let (model, fake) = demo_model("escape");
    let state = model.state();
    let snap = state.menu_snapshot.as_ref().unwrap();
    let day = snap.available_dates.last().cloned().unwrap();
    let item = snap
        .items
        .iter()
        .find(|i| i.day == day && i.category == MenuCategory::Menu1 && (i.available || i.ordered))
        .cloned()
        .unwrap();
    let key = menu_key(&item);
    model.toggle(&item);
    assert!(model.has_pending_changes());

    // 1. A modal wins and the model only reports it; the app owns closing it.
    model.set_modal_open(true);
    assert_eq!(model.escape(), EscapeAction::ClosedModal);
    assert!(
        model.state().modal_open,
        "the model must not close the app's modal"
    );
    model.set_modal_open(false);

    // 2. Batch selection exits next, without cancelling anything.
    model.begin_order_selection();
    model.toggle_order_selection("pos-1");
    assert_eq!(model.escape(), EscapeAction::EndedBatch);
    assert!(!model.state().order_selection_mode);
    assert!(model.state().selected_order_ids.is_empty());
    assert!(
        !fake.calls().iter().any(|c| c == "track(order.cancelled)"),
        "leaving batch mode must not cancel anything"
    );

    // 3. Then the active tab's preview; the cursor stays for re-activation.
    model.open_preview(ListKind::Menus, &key);
    model.set_cursor(ListKind::Menus, Some(key.clone()));
    assert_eq!(model.escape(), EscapeAction::ClosedPreview);
    assert_eq!(model.preview(ListKind::Menus), None);
    assert_eq!(model.cursor(ListKind::Menus).as_deref(), Some(key.as_str()));

    // 4. Then the settings detail.
    model.open_settings_detail(SettingsDetail::Notifications);
    assert_eq!(model.escape(), EscapeAction::ClosedSettingsDetail);
    assert_eq!(model.settings_detail(), None);

    // 5. Nothing left to unwind.
    assert_eq!(model.escape(), EscapeAction::Nothing);

    // Through the whole chain, pending menu changes were never touched.
    assert!(
        model.has_pending_changes(),
        "Esc must never drop pending menu changes"
    );
    assert_eq!(
        model
            .state()
            .menu_snapshot
            .clone()
            .unwrap()
            .pending_orders
            .len(),
        1
    );
}

#[test]
/// @req REQ-UI-11
fn scoped_keys_do_not_capture_inputs() {
    // Per-command scoping (REQ-UI-11): refresh only on the tabs that own a
    // reload, navigation on every tab, nothing outside the Workspace scope.
    assert!(command_allowed(
        DesktopCommand::Refresh,
        KeyScope::Workspace,
        Tab::Menus
    ));
    assert!(command_allowed(
        DesktopCommand::Refresh,
        KeyScope::Workspace,
        Tab::Orders
    ));
    assert!(command_allowed(
        DesktopCommand::Refresh,
        KeyScope::Workspace,
        Tab::Billing
    ));
    assert!(command_allowed(
        DesktopCommand::Retry,
        KeyScope::Workspace,
        Tab::Billing
    ));
    assert!(
        !command_allowed(DesktopCommand::Refresh, KeyScope::Workspace, Tab::Settings),
        "Cmd+R has no flow on Einstellungen and must not be captured"
    );
    assert!(
        !command_allowed(DesktopCommand::Retry, KeyScope::Workspace, Tab::Settings),
        "Retry is the Refresh twin and shares its gate"
    );
    assert!(
        command_allowed(
            DesktopCommand::OpenSettings,
            KeyScope::Workspace,
            Tab::Menus
        ),
        "Cmd+1–4 work on every tab"
    );
    assert!(command_allowed(
        DesktopCommand::OpenMenus,
        KeyScope::Workspace,
        Tab::Settings
    ));
    assert!(command_allowed(
        DesktopCommand::OrderToday,
        KeyScope::Workspace,
        Tab::Billing
    ));
    assert!(
        !command_allowed(DesktopCommand::OrderToday, KeyScope::TextInput, Tab::Menus),
        "workspace shortcuts must be inert while a text field has focus"
    );
    assert!(
        !command_allowed(DesktopCommand::Refresh, KeyScope::TextInput, Tab::Menus),
        "no shortcut may steal keys from a focused text field"
    );
    // The navigation chords are app chords, not typing keys: they work while
    // a credential field has focus and only a modal takes them away.
    for (cmd, tab) in [
        (DesktopCommand::OpenMenus, Tab::Orders),
        (DesktopCommand::OpenOrders, Tab::Billing),
        (DesktopCommand::OpenBilling, Tab::Settings),
        (DesktopCommand::OpenSettings, Tab::Menus),
    ] {
        assert!(
            command_allowed(cmd, KeyScope::TextInput, tab),
            "{cmd:?} must navigate while editing"
        );
        assert!(
            !command_allowed(cmd, KeyScope::Modal, tab),
            "{cmd:?} must not escape an open modal"
        );
    }
    assert!(
        !command_allowed(DesktopCommand::OpenMenus, KeyScope::Modal, Tab::Menus),
        "a modal captures keys before the workspace"
    );
    assert!(
        !command_allowed(DesktopCommand::Refresh, KeyScope::Modal, Tab::Billing),
        "a modal captures keys before the workspace, even on a reloadable tab"
    );

    let (model, _fake) = demo_model("scope");
    assert_eq!(model.key_scope(), KeyScope::Workspace);

    model.set_text_input_focused(true);
    assert_eq!(model.key_scope(), KeyScope::TextInput);
    assert!(!model.handle_command(DesktopCommand::Refresh));
    assert!(
        model.handle_command(DesktopCommand::OpenOrders),
        "Cmd+2 navigates while a credential field has focus"
    );
    assert_eq!(model.navigation().active_tab(), Tab::Orders);
    assert_eq!(
        model.claimed_command(),
        None,
        "a rejected command claims nothing, a navigation chord takes no claim"
    );
    assert!(
        !model.state().busy,
        "a rejected command must not start a flow"
    );

    model.set_text_input_focused(false);
    model.set_modal_open(true);
    assert_eq!(model.key_scope(), KeyScope::Modal);
    assert!(!model.handle_command(DesktopCommand::OrderToday));
    assert_eq!(model.claimed_command(), None);

    model.set_modal_open(false);
    assert!(model.handle_command(DesktopCommand::OpenOrders));
    assert_eq!(model.navigation().active_tab(), Tab::Orders);
    assert_eq!(
        model.claimed_command(),
        None,
        "synchronous commands release their claim before returning"
    );
}

#[test]
/// @req REQ-UI-11
fn begin_command_claims_a_flow_without_running_it() {
    let (model, _fake) = demo_model("begin-command");
    assert!(
        model.begin_command(DesktopCommand::OpenOrders).is_none(),
        "a navigation chord runs no flow, so it takes no claim"
    );
    let claim = model
        .begin_command(DesktopCommand::Refresh)
        .expect("Cmd+R is claimable on Menüs");
    assert_eq!(
        model.claimed_command().as_deref(),
        Some("refresh"),
        "the shell-owned thread still holds the model's claim"
    );
    assert!(
        model.begin_command(DesktopCommand::Refresh).is_none(),
        "a duplicate dispatch is rejected while the claim is held"
    );
    assert!(
        !model.handle_command(DesktopCommand::Refresh),
        "the inline path obeys the same claim"
    );
    drop(claim);
    assert_eq!(
        model.claimed_command(),
        None,
        "dropping the claim releases it on every exit path"
    );

    // The scope policy still decides: Cmd+R has no flow on Einstellungen.
    model.select_tab(Tab::Settings);
    assert!(model.begin_command(DesktopCommand::Refresh).is_none());
}

#[test]
/// @req REQ-UI-11
fn repeat_or_busy_command_is_rejected() {
    let fake = Arc::new(FakePlatform::new());
    let (gate, entered, release_tx) = GatePlatform::new(fake.clone(), "track(order.cancelled)");
    let model = demo_model_in(temp_dir("repeat"), gate);
    order_one(&model, MenuCategory::Menu1);
    order_one(&model, MenuCategory::Menu2);
    let orders = upcoming(&model);
    assert_eq!(orders.len(), 2, "two orders needed for the duplicate test");

    model.begin_order_selection();
    model.toggle_order_selection(&orders[0].position_id);
    model.toggle_order_selection(&orders[1].position_id);
    model.open_preview(ListKind::Orders, &orders[0].position_id);

    let accepted = std::thread::scope(|s| {
        let worker = s.spawn(|| model.handle_command(DesktopCommand::CancelSelected));
        entered
            .recv_timeout(GATE_TIMEOUT)
            .expect("batch cancel never reached the analytics track");
        // Assertions under catch_unwind so a failure still releases the gate.
        let mid = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_eq!(
                model.claimed_command().as_deref(),
                Some("order.cancel_selected"),
                "the running flow must hold its command claim"
            );
            assert!(
                !model.handle_command(DesktopCommand::CancelSelected),
                "a duplicate tap while the batch runs must be rejected, not queued"
            );
            assert!(
                !model.handle_command(DesktopCommand::Refresh),
                "no command may start while another is claimed"
            );
            assert!(
                model.handle_command(DesktopCommand::OpenBilling),
                "a navigation chord runs no flow, so it stays available"
            );
            assert_eq!(model.navigation().active_tab(), Tab::Billing);
        }));
        release_tx.send(()).unwrap();
        let accepted = worker.join().unwrap();
        mid.unwrap();
        accepted
    });
    assert!(accepted, "the first command was accepted and dispatched");

    assert_eq!(
        cancelled_tracks(&fake),
        vec!["2".to_string()],
        "the double tap ran exactly ONE batch operation with the full selection"
    );
    assert!(upcoming(&model).is_empty(), "both orders cancelled");
    assert_eq!(
        model.claimed_command(),
        None,
        "the flow released its claim when it finished"
    );

    // The claim is free again; a fresh command with an empty selection is
    // rejected by the flow itself and must not leave a claim behind.
    assert!(!model.handle_command(DesktopCommand::CancelSelected));
    assert_eq!(model.claimed_command(), None);
    assert!(!model.state().busy);
}

#[test]
/// @req REQ-UI-11
/// @req REQ-NTF-08
fn refresh_dispatches_the_flow_of_the_active_tab() {
    use chrono::{Local, Timelike};
    use chrono_tz::Europe::Vienna;

    // The Bestellungen phase proves "the orders flow ran" through the
    // post-fetch notification decisions; the core suppresses them at/after
    // the reminder target minute, so that one minute is skipped explicitly.
    let vienna_now = Local::now().with_timezone(&Vienna);
    if (vienna_now.hour(), vienna_now.minute()) == (23, 59) {
        eprintln!("skipped: Vienna is at 23:59, no future reminder minute exists");
        return;
    }

    let (model, fake) = demo_model("refresh-tab");
    // Only the enabled daily reminder makes an orders fetch reach notify; the
    // toggle itself delivers one command, so the baseline is taken after it.
    model.set_daily_reminder_time(23, 59);
    model.set_daily_reminder_enabled(true);

    // Every refresh flow is synchronous, so a state subscriber is the only
    // way to see WHICH pipeline ran: busy belongs to the menus reload,
    // billing_loading to the billing reload, notifications to the orders load.
    let saw_busy = Arc::new(AtomicBool::new(false));
    let saw_billing = Arc::new(AtomicBool::new(false));
    {
        let (busy, billing) = (Arc::clone(&saw_busy), Arc::clone(&saw_billing));
        model.subscribe(Box::new(move |s: &State| {
            if s.busy {
                busy.store(true, Ordering::SeqCst);
            }
            if s.billing_loading {
                billing.store(true, Ordering::SeqCst);
            }
        }));
    }
    let reset = || {
        saw_busy.store(false, Ordering::SeqCst);
        saw_billing.store(false, Ordering::SeqCst);
    };

    // Menüs → the menus reload: the only refresh flow that toggles busy.
    model.select_tab(Tab::Menus);
    let notes = fake.notifications().len();
    reset();
    assert!(
        model.handle_command(DesktopCommand::Refresh),
        "Cmd+R on Menüs is accepted"
    );
    assert!(
        saw_busy.load(Ordering::SeqCst),
        "Cmd+R on Menüs must run the menus reload (busy)"
    );
    assert!(
        !saw_billing.load(Ordering::SeqCst),
        "the billing reload must not run on Menüs"
    );
    assert_eq!(
        fake.notifications().len(),
        notes,
        "the menus reload must not notify"
    );
    assert_eq!(
        model.claimed_command(),
        None,
        "the menus flow released its claim"
    );

    // Bestellungen → the orders reload: the only flow delivering the
    // post-fetch notification decisions.
    model.select_tab(Tab::Orders);
    reset();
    assert!(
        model.handle_command(DesktopCommand::Refresh),
        "Cmd+R on Bestellungen is accepted"
    );
    assert!(
        fake.notifications().len() > notes,
        "Cmd+R on Bestellungen must run the orders load (post-fetch notifications)"
    );
    assert!(
        !saw_busy.load(Ordering::SeqCst),
        "the menus reload must not run on Bestellungen"
    );
    assert!(
        !saw_billing.load(Ordering::SeqCst),
        "the billing reload must not run on Bestellungen"
    );
    assert_eq!(
        model.claimed_command(),
        None,
        "the orders flow released its claim"
    );

    // Abrechnung → the billing reload: the only flow toggling billing_loading.
    let notes = fake.notifications().len();
    model.select_tab(Tab::Billing);
    reset();
    assert!(
        model.handle_command(DesktopCommand::Refresh),
        "Cmd+R on Abrechnung is accepted"
    );
    assert!(
        saw_billing.load(Ordering::SeqCst),
        "Cmd+R on Abrechnung must run the billing reload (billing_loading)"
    );
    assert!(
        !saw_busy.load(Ordering::SeqCst),
        "the menus reload must not run on Abrechnung"
    );
    assert_eq!(
        fake.notifications().len(),
        notes,
        "the billing reload must not notify"
    );
    assert_eq!(
        model.claimed_command(),
        None,
        "the billing flow released its claim"
    );

    // Einstellungen → no reload exists: rejected, claimed nothing, ran nothing.
    model.select_tab(Tab::Settings);
    reset();
    assert!(
        !model.handle_command(DesktopCommand::Refresh),
        "Cmd+R must be inert on Einstellungen"
    );
    assert!(
        !saw_busy.load(Ordering::SeqCst) && !saw_billing.load(Ordering::SeqCst),
        "no flow may start from Einstellungen"
    );
    assert_eq!(
        fake.notifications().len(),
        notes,
        "the rejected command must not run any flow"
    );
    assert_eq!(
        model.claimed_command(),
        None,
        "a rejected command claims nothing"
    );
}

#[test]
/// @req REQ-UI-11
fn failing_flow_leaves_no_claim_behind() {
    use chrono::{Local, Timelike};
    use chrono_tz::Europe::Vienna;

    // The crash rides the daily-reminder decision delivered by the post-submit
    // orders load; the core suppresses it at/after the target minute.
    let vienna_now = Local::now().with_timezone(&Vienna);
    if (vienna_now.hour(), vienna_now.minute()) == (23, 59) {
        eprintln!("skipped: Vienna is at 23:59, no future reminder minute exists");
        return;
    }

    let fake = Arc::new(FakePlatform::new());
    let crash = PanicPlatform::new(Arc::clone(&fake));
    let platform: Arc<dyn Platform> = crash.clone();
    let model = demo_model_in(temp_dir("claim-crash"), platform);

    // Everything that legitimately notifies runs while disarmed; enabling the
    // reminder delivers its ScheduleAt through the live platform.
    model.set_daily_reminder_time(23, 59);
    model.set_daily_reminder_enabled(true);
    crash.arm();

    let day = future_day(&model);
    let item = item_in(&model, &day, MenuCategory::Menu1);
    model.toggle(&item);

    // The submit flow reaches platform.notify inside its orders reload and
    // dies there; the drop guard must release the claim on the unwind.
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        model.handle_command(DesktopCommand::OrderToday)
    }));
    assert!(
        ran.is_err(),
        "the armed notify must crash the submit flow mid-way"
    );
    assert_eq!(
        model.claimed_command(),
        None,
        "a crashed flow must not wedge the duplicate-command guard"
    );
    // busy stays true by design here: the crashed flow never reached its
    // busy_off update, which is exactly why the claim guard must not stick.
}

/// The host wiring the desktop shell performs at startup and on resize: the
/// model starts as a phone, and set_host_kind/set_content_width drive the
/// exact geometry tiles the shell paints (rail 0 on phone, full shell on a
/// desktop-wide window, phone-like content below the 720 breakpoint).
/// @req REQ-UI-07
#[test]
fn host_layout_wiring_drives_geometry() {
    let (model, _fake) = demo_model("host-layout");
    let phone = model.desktop_geometry();
    assert_eq!(
        model.state().host_kind,
        HostKind::Phone,
        "model default host is phone"
    );
    assert_eq!(phone.rail_width, 0.0, "phone shows no rail");

    model.set_host_kind(HostKind::Desktop);
    model.set_content_width(1024.0);
    let wide = model.desktop_geometry();
    assert_eq!(wide.rail_width, RAIL_WIDTH, "wide desktop rail");
    assert_eq!(wide.outer_gutter, OUTER_GUTTER, "wide desktop gutter");
    assert_eq!(
        wide.workspace_width, 752.0,
        "1024 workspace is rail-and-gutter remainder"
    );
    assert_eq!(wide.divider_width, DIVIDER_WIDTH, "wide desktop divider");
    assert!(
        wide.detail_width > 0.0,
        "wide desktop shows the detail pane"
    );

    model.set_content_width(1280.0);
    let capped = model.desktop_geometry();
    assert_eq!(
        capped.workspace_width, CONTENT_MAX,
        "wide window hits the content cap"
    );
    assert_eq!(
        capped.outer_gutter, 40.0,
        "past the cap the gutters absorb the rest"
    );

    model.set_content_width(768.0);
    let mid = model.desktop_geometry();
    assert_eq!(mid.rail_width, RAIL_WIDTH, "compact desktop rail");
    assert_eq!(
        mid.master_width, MASTER_COMPACT,
        "compact desktop master is pinned"
    );

    model.set_content_width(600.0);
    let narrow = model.desktop_geometry();
    assert_eq!(narrow.rail_width, 0.0, "desktop below 720 is phone-like");
    assert_eq!(
        narrow.workspace_width, PHONE_CONTENT_MAX,
        "narrow desktop uses the phone column"
    );

    model.set_host_kind(HostKind::Phone);
    let phone = model.desktop_geometry();
    assert_eq!(phone.rail_width, 0.0, "back to phone: no rail");
    assert_eq!(
        phone.workspace_width, PHONE_CONTENT_MAX,
        "phone column stays capped"
    );
}

/// The shell's push/pop affordance goes through the model's navigation, so
/// one shared Root has no second authoritative stack (REQ-UI-04).
/// @req REQ-UI-04
#[test]
fn shell_push_and_pop_use_model_navigation() {
    let (model, _fake) = demo_model("push-pop");
    model.select_tab(Tab::Settings);
    assert_eq!(model.navigation().top(), Screen::Settings);
    model.push_screen(Screen::SettingsDetail);
    assert_eq!(model.navigation().top(), Screen::SettingsDetail);
    assert_eq!(model.navigation().depth(), 2);
    model.pop_screen();
    assert_eq!(model.navigation().top(), Screen::Settings);
    assert_eq!(model.navigation().depth(), 1);
    model.pop_screen();
    assert_eq!(model.navigation().depth(), 1, "the root screen never pops");
}

/// The orders segmented control is model state, not view state: the shell
/// renders `state.orders_past` and writes through set_orders_segment, so the
/// segment survives any view rebuild.
/// @req REQ-UI-04
#[test]
fn orders_segment_is_model_state() {
    let (model, _fake) = demo_model("orders-segment");
    assert!(
        !model.state().orders_past,
        "orders opens on the upcoming segment"
    );
    model.set_orders_segment(true);
    assert!(model.state().orders_past, "past segment is model state");
    model.set_orders_segment(false);
    assert!(!model.state().orders_past, "back to upcoming");
}

/// The shell dispatches desktop operations on the background executor, so the
/// future it spawns must be `Send`; the `Arc<AppModel>` it captures therefore
/// requires `AppModel: Send + Sync`. This is a compile-time guard, not a
/// runtime check (task 1.2, "move desktop operation dispatch off the render
/// thread").
/// @req REQ-UI-07
#[test]
fn app_model_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<snackpilot_model::AppModel>();
}

/// Shared compositions paint the brief's pointer/focus states from the pinned
/// tokens, so the desktop extension adds no colour literal and mobile keeps
/// its own defaults. Rest/hover/selected are the incumbent surface fills;
/// focus keeps the rest fill because the reserved ring carries it; disabled
/// keeps the fill and changes to the tertiary ink. The 44 px target and the
/// reserved 2 + 2 px ring are the brief's numbers.
/// @req REQ-UI-13
#[test]
fn desktop_control_states_resolve_from_tokens() {
    assert_eq!(TARGET, 44.0, "target floor");
    assert_eq!(FOCUS_WIDTH, 2.0, "focus ring width");
    assert_eq!(FOCUS_GAP, 2.0, "focus ring gap");

    for dark in [false, true] {
        let pick = |t: snackpilot_model::tokens::ColorToken| {
            parse_color(if dark { t.dark } else { t.light })
        };
        let surface = pick(SURFACE);
        let variant = pick(SURFACE_ALT);
        let selection = pick(snackpilot_model::tokens::ACCENT_SURFACE);
        let tertiary = pick(TEXT_TERTIARY);

        assert_eq!(control_fill(ControlState::Rest, dark), surface);
        assert_eq!(control_fill(ControlState::Hover, dark), variant);
        assert_eq!(control_fill(ControlState::Selected, dark), selection);
        assert_eq!(control_fill(ControlState::Focus, dark), surface);
        assert_eq!(control_fill(ControlState::Disabled, dark), surface);
        assert_eq!(control_ink(ControlState::Rest, dark), text_ink(dark));
        assert_eq!(control_ink(ControlState::Selected, dark), text_ink(dark));
        assert_eq!(control_ink(ControlState::Disabled, dark), tertiary);

        assert!(ControlState::Focus.ring_visible());
        assert!(!ControlState::Selected.ring_visible());
        // The accent carries the focus ring at 3:1 on both containers.
        for bg in [pick(SURFACE), pick(BG)] {
            assert!(
                contrast_ratio(pick(ACCENT), bg) >= snackpilot_model::tokens::CONTROL_MIN_CONTRAST,
                "focus ring on {bg:?} (dark={dark})"
            );
        }
        assert!(
            contrast_ratio(text_ink(dark), surface) >= snackpilot_model::tokens::TEXT_MIN_CONTRAST
        );
        assert!(contrast_ratio(pick(TEXT), surface) >= snackpilot_model::tokens::TEXT_MIN_CONTRAST);
    }
}

/// The Day Tray extension must not move the wide Desktop Ledger: 720/768/1280
/// keep their pinned rail, gutters, workspace, master and detail widths, and
/// the mobile projection declines to supply geometry from 720 on.
/// @req REQ-UI-15
#[test]
fn day_tray_keeps_wide_ledger_geometry() {
    use snackpilot_model::tokens;

    let cases = [
        // width, rail, gutter, workspace, master, detail
        (720., 240., 16., 448., 248., 199.),
        (768., 240., 16., 496., 248., 247.),
        (1280., 240., 40., 960., 537.04, 421.96),
    ];
    for (width, rail, gutter, workspace, master, detail) in cases {
        let geometry = desktop_geometry(HostKind::Desktop, width);
        assert_eq!(geometry.rail_width, rail, "rail at {width}");
        assert_eq!(geometry.outer_gutter, gutter, "gutter at {width}");
        assert_eq!(geometry.workspace_width, workspace, "workspace at {width}");
        assert_eq!(geometry.master_width, master, "master at {width}");
        assert_eq!(geometry.detail_width, detail, "detail at {width}");
        assert_eq!(geometry.divider_width, DIVIDER_WIDTH, "divider at {width}");
        assert!(
            tokens::geometry(HostKind::Desktop, width).is_none(),
            "the mobile projection never replaces the Ledger at {width}"
        );
    }

    // The breakpoint itself is unchanged: 719 is still the flat Day Tray,
    // 720 is the inclusive Ledger gate.
    assert_eq!(
        layout_mode(HostKind::Desktop, 719.),
        LayoutMode::Phone,
        "719 stays the flat Day Tray"
    );
    assert_eq!(
        layout_mode(HostKind::Desktop, 720.),
        LayoutMode::DesktopCompact,
        "720 is the inclusive Ledger gate"
    );
    assert!(
        tokens::geometry(HostKind::Desktop, 719.).is_some(),
        "the Day Tray column exists exactly below the Ledger gate"
    );
}
