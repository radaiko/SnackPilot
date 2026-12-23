//! The Compose port's seam to the Rust model layer.
//!
//! `snackpilot-model` owns the app's view model — session flows, store orchestration, the
//! v1-parity rules and their 167 tests. The shipping gpui app talks to it directly; the port
//! talks to it here, over UniFFI, and reads view state as JSON.
//!
//! JSON rather than typed UniFFI records because the iOS shell reaches this crate over the raw
//! C ABI, where the JVM-oriented Kotlin bindings do not apply: one protocol, one parser, and the
//! same bytes on both platforms. Serialization stays in Rust.

#![allow(
    // The UniFFI callback trait follows the model's HostPlatform::notify arity; the extern "C"
    // entry points dereference their raw pointer arguments by FFI contract; the synthetic gate
    // tests assert a compile-time constant on purpose; and clippy's module-order lint would
    // otherwise force moving the FFI blocks that follow the test module.
    clippy::too_many_arguments,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::items_after_test_module,
    clippy::assertions_on_constants
)]

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;

use serde::Serialize;
use snackpilot_core::datetime::FixedClock;
use snackpilot_core::domain::{GeofenceEvent, LocationReminderTime, MenuItem, OrdersSplit};
use snackpilot_core::notify::geofence::handle_geofence_event;
use snackpilot_core::notify::{NotificationCommand, GEOFENCE_REMINDER_ID};
use snackpilot_model::{
    format_date_long, format_eur, format_time, AppModel, BillingSource, Capabilities, EntrySource,
    FakePlatform, HandoffOutcome, LocationFix, Platform, PlatformError, SupportEmail,
    ThemePreference, UpdateHostInfo, VerifiedManifest, VerifiedUpdate,
};

uniffi::setup_scaffolding!();

/// The host services the port's shells provide, implemented in Kotlin on Android. Credentials
/// are the four v1 slots (`gourmet_username`, ...) kept in the platform's secure storage; no
/// credential is ever written to the storage directory. Notifications follow the shipping
/// Android wire form: `kind` 0 = FireNow, 1 = ScheduleAt, 2 = CancelPending, and empty
/// `channel_id`/`screen` mean "none".
#[uniffi::export(with_foreign)]
pub trait HostPlatform: Send + Sync {
    fn get_credential(&self, key: String) -> Result<Option<String>, BridgeError>;
    fn save_credential(&self, key: String, value: String) -> Result<(), BridgeError>;
    fn clear_credential(&self, key: String) -> Result<(), BridgeError>;

    fn notify(
        &self,
        kind: u8,
        id: String,
        title: String,
        body: String,
        channel_id: String,
        fire_at_epoch_ms: i64,
        screen: String,
    ) -> Result<(), BridgeError>;

    /// Whether the host can show notifications at all (Android: true; the launch order asks the
    /// user for POST_NOTIFICATIONS only when this is true).
    fn supports_notifications(&self) -> bool;

    /// Ask for notification permission when needed and report the standing grant.
    fn request_notification_permission(&self) -> Result<bool, BridgeError>;

    /// Ask for the location grant the model needs (Android: fine + background) and report it.
    fn request_location_authorisation(&self) -> Result<bool, BridgeError>;
    /// One-shot high-accuracy fix as `"lat,lon"`, or an empty string when unavailable.
    fn current_location(&self) -> Result<String, BridgeError>;
    /// Arm the single company region; true when the system accepted the registration.
    fn start_geofence(
        &self,
        latitude: f64,
        longitude: f64,
        trigger_on_entry: bool,
    ) -> Result<bool, BridgeError>;
    fn stop_geofence(&self) -> Result<(), BridgeError>;
    fn is_geofence_monitoring(&self) -> Result<bool, BridgeError>;
    /// Open the system mail composer; Android opens a `mailto:` activity.
    fn compose_email(&self, to: String, subject: String, body: String) -> Result<(), BridgeError>;
    /// Open the system settings page.
    fn open_app_settings(&self) -> Result<(), BridgeError>;
    /// Schedule the periodic OS background refresh task (Android: WorkManager).
    fn register_background_sync(&self) -> Result<(), BridgeError>;
    /// Fire-and-forget analytics event; `props_json` is a JSON object of string properties.
    fn track(&self, event: String, props_json: String) -> Result<(), BridgeError>;
}

/// Function table the iOS host registers at launch (Swift `HostBridge.swift`), the same shape as
/// the shipping app's shim table: plain C function pointers, mirrored by `#[repr(C)]` on both
/// sides. `keychain_get` writes a `strdup`'d UTF-8 value through `out` and returns 1 on a hit, 0
/// when absent, 2 on failure; the caller frees it. `notify` follows the Android wire kinds
/// (0 FireNow, 1 ScheduleAt, 2 CancelPending). `request_permission` asks and answers the standing
/// grant as 1/0.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct IosHostTable {
    pub size: u32,
    pub keychain_get: Option<extern "C" fn(*const c_char, *mut *mut c_char) -> u8>,
    pub keychain_set: Option<extern "C" fn(*const c_char, *const c_char) -> u8>,
    pub keychain_delete: Option<extern "C" fn(*const c_char) -> u8>,
    pub notify: Option<
        extern "C" fn(
            i32,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            i64,
            *const c_char,
        ) -> u8,
    >,
    pub request_permission: Option<extern "C" fn() -> u8>,
    /// Request "Always" location authorisation (blocking; called off the main thread).
    pub location_authorisation: Option<extern "C" fn() -> u8>,
    /// One-shot fix: writes latitude/longitude and returns 1, 0 for no fix, 2 for failure.
    pub location_current: Option<extern "C" fn(*mut f64, *mut f64) -> u8>,
    /// Arm the single company region; 1 when CoreLocation is monitoring it afterwards.
    pub geofence_start: Option<extern "C" fn(f64, f64, u8) -> u8>,
    pub geofence_stop: Option<extern "C" fn() -> u8>,
    pub geofence_is_monitoring: Option<extern "C" fn() -> u8>,
    /// Register the OS background refresh task (BGTaskScheduler).
    pub background_sync: Option<extern "C" fn() -> u8>,
    pub open_email: Option<extern "C" fn(*const c_char, *const c_char, *const c_char) -> u8>,
    pub open_app_settings: Option<extern "C" fn() -> u8>,
    /// Fire-and-forget analytics; second argument is a JSON object of string properties.
    pub track: Option<extern "C" fn(*const c_char, *const c_char) -> u8>,
}

const IOS_HOST_TABLE_SIZE: u32 = 15;

static IOS_HOST: OnceLock<IosHostTable> = OnceLock::new();

extern "C" {
    fn free(ptr: *mut c_void);
}

/// Register the iOS host services. Size-checked like the shipping table so a mismatched header
/// fails loudly instead of calling a garbage pointer. Must run before `bridge_start`.
#[unsafe(no_mangle)]
pub extern "C" fn snackpilot_cmp_ios_register_host(table: *const IosHostTable) -> u8 {
    if table.is_null() {
        return 0;
    }
    let table = unsafe { *table };
    if table.size != IOS_HOST_TABLE_SIZE
        || table.keychain_get.is_none()
        || table.keychain_set.is_none()
        || table.keychain_delete.is_none()
        || table.notify.is_none()
        || table.request_permission.is_none()
        || table.location_authorisation.is_none()
        || table.location_current.is_none()
        || table.geofence_start.is_none()
        || table.geofence_stop.is_none()
        || table.geofence_is_monitoring.is_none()
        || table.background_sync.is_none()
        || table.open_email.is_none()
        || table.open_app_settings.is_none()
    {
        return 0;
    }
    IOS_HOST.set(table).is_ok() as u8
}

struct IosHostPlatform(IosHostTable);

fn cstr(value: &str) -> Result<CString, BridgeError> {
    CString::new(value).map_err(|e| BridgeError::new(e.to_string()))
}

impl HostPlatform for IosHostPlatform {
    fn get_credential(&self, key: String) -> Result<Option<String>, BridgeError> {
        let get = self
            .0
            .keychain_get
            .ok_or_else(|| BridgeError::new("no keychain_get"))?;
        let key = cstr(&key)?;
        let mut out: *mut c_char = std::ptr::null_mut();
        let code = get(key.as_ptr(), &mut out);
        if code == 0 {
            return Ok(None);
        }
        if code != 1 || out.is_null() {
            return Err(BridgeError::new("keychain get failed"));
        }
        let value = unsafe { CStr::from_ptr(out) }
            .to_str()
            .map(|s| s.to_string());
        unsafe { free(out as *mut c_void) };
        value.map(Some).map_err(|e| BridgeError::new(e.to_string()))
    }

    fn save_credential(&self, key: String, value: String) -> Result<(), BridgeError> {
        let set = self
            .0
            .keychain_set
            .ok_or_else(|| BridgeError::new("no keychain_set"))?;
        let key = cstr(&key)?;
        let value = cstr(&value)?;
        if set(key.as_ptr(), value.as_ptr()) == 0 {
            return Err(BridgeError::new("keychain set failed"));
        }
        Ok(())
    }

    fn clear_credential(&self, key: String) -> Result<(), BridgeError> {
        let delete = self
            .0
            .keychain_delete
            .ok_or_else(|| BridgeError::new("no keychain_delete"))?;
        let key = cstr(&key)?;
        if delete(key.as_ptr()) == 0 {
            return Err(BridgeError::new("keychain delete failed"));
        }
        Ok(())
    }

    fn notify(
        &self,
        kind: u8,
        id: String,
        title: String,
        body: String,
        channel_id: String,
        fire_at_epoch_ms: i64,
        screen: String,
    ) -> Result<(), BridgeError> {
        let notify = self.0.notify.ok_or_else(|| BridgeError::new("no notify"))?;
        let id = cstr(&id)?;
        let title = cstr(&title)?;
        let body = cstr(&body)?;
        let channel = cstr(&channel_id)?;
        let screen = cstr(&screen)?;
        if notify(
            i32::from(kind),
            id.as_ptr(),
            title.as_ptr(),
            body.as_ptr(),
            channel.as_ptr(),
            fire_at_epoch_ms,
            screen.as_ptr(),
        ) == 0
        {
            return Err(BridgeError::new("notify failed"));
        }
        Ok(())
    }

    fn supports_notifications(&self) -> bool {
        true
    }

    fn request_notification_permission(&self) -> Result<bool, BridgeError> {
        let request = self
            .0
            .request_permission
            .ok_or_else(|| BridgeError::new("no request_permission"))?;
        Ok(request() != 0)
    }

    fn request_location_authorisation(&self) -> Result<bool, BridgeError> {
        Err(BridgeError::new("iOS location uses the host table"))
    }

    fn current_location(&self) -> Result<String, BridgeError> {
        Err(BridgeError::new("iOS location uses the host table"))
    }

    fn start_geofence(
        &self,
        _latitude: f64,
        _longitude: f64,
        _trigger_on_entry: bool,
    ) -> Result<bool, BridgeError> {
        Err(BridgeError::new("iOS geofence uses the host table"))
    }

    fn stop_geofence(&self) -> Result<(), BridgeError> {
        Err(BridgeError::new("iOS geofence uses the host table"))
    }

    fn is_geofence_monitoring(&self) -> Result<bool, BridgeError> {
        Err(BridgeError::new("iOS geofence uses the host table"))
    }

    fn compose_email(
        &self,
        _to: String,
        _subject: String,
        _body: String,
    ) -> Result<(), BridgeError> {
        Err(BridgeError::new("iOS mail uses the host table"))
    }

    fn open_app_settings(&self) -> Result<(), BridgeError> {
        Err(BridgeError::new("iOS settings use the host table"))
    }

    fn register_background_sync(&self) -> Result<(), BridgeError> {
        Err(BridgeError::new("iOS background sync uses the host table"))
    }

    fn track(&self, event: String, props_json: String) -> Result<(), BridgeError> {
        let track = self.0.track.ok_or_else(|| BridgeError::new("no track"))?;
        let event = cstr(&event)?;
        let props = cstr(&props_json)?;
        if track(event.as_ptr(), props.as_ptr()) == 0 {
            return Err(BridgeError::new("track failed"));
        }
        Ok(())
    }
}

/// Swift: CoreLocation enter/exit edge. The model decides what to notify; the callback may fire
/// while the bridge is busy, so it is handled on its own thread.
#[unsafe(no_mangle)]
pub extern "C" fn snackpilot_cmp_ios_on_geofence_event(inside: u8) {
    let inside = inside != 0;
    std::thread::spawn(move || {
        if let Ok(bridge) = global() {
            bridge.model.on_geofence_event(inside);
        }
    });
}

/// JVM/Android: the geofence receiver's entry point.
#[uniffi::export]
pub fn bridge_on_geofence_event(inside: bool) {
    if let Ok(bridge) = global() {
        bridge.model.on_geofence_event(inside);
    }
}

/// A notification tap that arrives before the UI exists (process started by tapping). Both
/// hosts store the screen here; the Compose loop drains it once the bridge is alive.
static PENDING_SCREEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[uniffi::export]
pub fn bridge_set_pending_screen(screen: String) {
    if let Ok(mut pending) = PENDING_SCREEN.lock() {
        *pending = Some(screen);
    }
}

/// iOS (raw C ABI): apply a tapped notification's screen through the global bridge.
#[uniffi::export]
pub fn bridge_open_screen(screen: String) -> String {
    match global() {
        Ok(bridge) => bridge.open_screen(screen),
        Err(_) => "menus".to_string(),
    }
}

/// The pending screen, or the empty string when none is waiting.
#[uniffi::export]
pub fn bridge_take_pending_screen() -> String {
    PENDING_SCREEN
        .lock()
        .ok()
        .and_then(|mut pending| pending.take())
        .unwrap_or_default()
}

/// Swift: notification delegate stores the tapped screen before/after the bridge exists.
#[unsafe(no_mangle)]
pub extern "C" fn snackpilot_cmp_ios_set_pending_screen(screen: *const c_char) {
    if screen.is_null() {
        return;
    }
    let value = unsafe { CStr::from_ptr(screen) }.to_string_lossy();
    bridge_set_pending_screen(value.into_owned());
}

/// Swift: the BGTask handler's entry point. Re-evaluates reminders from the cached orders and
/// runs the new-menu check on its own thread; the model delivers notifications through the host.
#[unsafe(no_mangle)]
pub extern "C" fn snackpilot_cmp_ios_run_background_tick() {
    std::thread::spawn(|| {
        if let Ok(bridge) = global() {
            bridge.model.run_background_checks();
        }
    });
}

/// The model's `Platform` with credentials and notifications backed by the host and the
/// remaining services on the fake. The iOS raw C ABI registers a host table whose location and
/// geofence entries are used when present; Android keeps the fake for those until its own
/// services are ported.
struct CredentialPlatform {
    inner: Arc<dyn Platform>,
    store: Arc<dyn HostPlatform>,
    storage_dir: PathBuf,
}

impl Platform for CredentialPlatform {
    fn get_credential(&self, key: &str) -> Result<Option<String>, PlatformError> {
        self.store
            .get_credential(key.to_string())
            .map_err(|e| PlatformError::Storage(e.to_string()))
    }

    fn save_credential(&self, key: &str, value: &str) -> Result<(), PlatformError> {
        self.store
            .save_credential(key.to_string(), value.to_string())
            .map_err(|e| PlatformError::Storage(e.to_string()))
    }

    fn clear_credential(&self, key: &str) -> Result<(), PlatformError> {
        self.store
            .clear_credential(key.to_string())
            .map_err(|e| PlatformError::Storage(e.to_string()))
    }

    fn notify(&self, command: NotificationCommand) -> Result<(), PlatformError> {
        let (kind, id, title, body, channel_id, fire_at, screen) = match command {
            NotificationCommand::FireNow {
                id,
                title,
                body,
                channel_id,
                screen,
            } => (0u8, id, title, body, channel_id, 0i64, screen),
            NotificationCommand::ScheduleAt {
                id,
                title,
                body,
                channel_id,
                fire_at_epoch_ms,
                screen,
            } => (1u8, id, title, body, channel_id, fire_at_epoch_ms, screen),
            NotificationCommand::CancelPending { id } => {
                (2u8, id, String::new(), String::new(), None, 0i64, None)
            }
        };
        self.store
            .notify(
                kind,
                id,
                title,
                body,
                channel_id.unwrap_or_default(),
                fire_at,
                screen.unwrap_or_default(),
            )
            .map_err(|e| PlatformError::Notification(e.to_string()))
    }
    fn request_notification_permission(&self) -> Result<bool, PlatformError> {
        self.store
            .request_notification_permission()
            .map_err(|e| PlatformError::Notification(e.to_string()))
    }
    fn request_location_authorisation(&self) -> Result<bool, PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let request = table
                .location_authorisation
                .ok_or_else(|| PlatformError::Location("no location_authorisation".into()))?;
            return Ok(request() != 0);
        }
        self.store
            .request_location_authorisation()
            .map_err(|e| PlatformError::Location(e.to_string()))
    }
    fn current_location(&self) -> Result<Option<LocationFix>, PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let fetch = table
                .location_current
                .ok_or_else(|| PlatformError::Location("no location_current".into()))?;
            let mut latitude = 0f64;
            let mut longitude = 0f64;
            return match fetch(&mut latitude, &mut longitude) {
                1 => Ok(Some(LocationFix {
                    latitude,
                    longitude,
                })),
                0 => Ok(None),
                _ => Err(PlatformError::Location("location unavailable".into())),
            };
        }
        let value = self
            .store
            .current_location()
            .map_err(|e| PlatformError::Location(e.to_string()))?;
        if value.is_empty() {
            return Ok(None);
        }
        let (lat, lon) = value
            .split_once(',')
            .ok_or_else(|| PlatformError::Location("malformed location".into()))?;
        let latitude = lat
            .parse::<f64>()
            .map_err(|_| PlatformError::Location("malformed latitude".into()))?;
        let longitude = lon
            .parse::<f64>()
            .map_err(|_| PlatformError::Location("malformed longitude".into()))?;
        Ok(Some(LocationFix {
            latitude,
            longitude,
        }))
    }
    fn start_geofence(&self, trigger_on_entry: bool) -> Result<(), PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let start = table
                .geofence_start
                .ok_or_else(|| PlatformError::Location("no geofence_start".into()))?;
            let kv = snackpilot_core::storage::FileKv::new(self.storage_dir.clone());
            let loc = snackpilot_core::storage::cache::load_company_location(&kv)
                .ok_or_else(|| PlatformError::Location("no company location saved".into()))?;
            if start(loc.latitude, loc.longitude, u8::from(trigger_on_entry)) == 0 {
                return Err(PlatformError::Location(
                    "CoreLocation will not monitor the company region".into(),
                ));
            }
            return Ok(());
        }
        let kv = snackpilot_core::storage::FileKv::new(self.storage_dir.clone());
        let loc = snackpilot_core::storage::cache::load_company_location(&kv)
            .ok_or_else(|| PlatformError::Location("no company location saved".into()))?;
        let armed = self
            .store
            .start_geofence(loc.latitude, loc.longitude, trigger_on_entry)
            .map_err(|e| PlatformError::Location(e.to_string()))?;
        if !armed {
            return Err(PlatformError::Location(
                "the system refused to monitor the company region".into(),
            ));
        }
        Ok(())
    }
    fn stop_geofence(&self) -> Result<(), PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let stop = table
                .geofence_stop
                .ok_or_else(|| PlatformError::Location("no geofence_stop".into()))?;
            if stop() == 0 {
                return Err(PlatformError::Location("geofence stop failed".into()));
            }
            return Ok(());
        }
        self.store
            .stop_geofence()
            .map_err(|e| PlatformError::Location(e.to_string()))
    }
    fn is_geofence_monitoring(&self) -> Result<bool, PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let query = table
                .geofence_is_monitoring
                .ok_or_else(|| PlatformError::Location("no geofence_is_monitoring".into()))?;
            return Ok(query() != 0);
        }
        self.store
            .is_geofence_monitoring()
            .map_err(|e| PlatformError::Location(e.to_string()))
    }
    fn register_background_sync(&self) -> Result<(), PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let register = table
                .background_sync
                .ok_or_else(|| PlatformError::System("no background_sync".into()))?;
            if register() == 0 {
                return Err(PlatformError::System("background_sync failed".into()));
            }
            return Ok(());
        }
        self.store
            .register_background_sync()
            .map_err(|e| PlatformError::System(e.to_string()))
    }
    fn track(&self, event: &str, props: HashMap<String, String>) -> Result<(), PlatformError> {
        let props_json = serde_json::to_string(&props).unwrap_or_else(|_| "{}".to_string());
        self.store
            .track(event.to_string(), props_json)
            .map_err(|e| PlatformError::System(e.to_string()))
    }
    fn set_app_icon(&self, accent: &str) -> Result<(), PlatformError> {
        self.inner.set_app_icon(accent)
    }
    fn open_app_settings(&self) -> Result<(), PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let open = table
                .open_app_settings
                .ok_or_else(|| PlatformError::System("no open_app_settings".into()))?;
            if open() == 0 {
                return Err(PlatformError::System("open_app_settings failed".into()));
            }
            return Ok(());
        }
        self.store
            .open_app_settings()
            .map_err(|e| PlatformError::System(e.to_string()))
    }
    fn compose_email(&self, email: SupportEmail) -> Result<(), PlatformError> {
        if let Some(table) = IOS_HOST.get() {
            let open = table
                .open_email
                .ok_or_else(|| PlatformError::System("no open_email".into()))?;
            let to = cstr(&email.to).map_err(|e| PlatformError::System(e.to_string()))?;
            let subject = cstr(&email.subject).map_err(|e| PlatformError::System(e.to_string()))?;
            let body = cstr(&email.body).map_err(|e| PlatformError::System(e.to_string()))?;
            if open(to.as_ptr(), subject.as_ptr(), body.as_ptr()) == 0 {
                return Err(PlatformError::System("open_email failed".into()));
            }
            return Ok(());
        }
        self.store
            .compose_email(email.to, email.subject, email.body)
            .map_err(|e| PlatformError::System(e.to_string()))
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            notifications: self.store.supports_notifications(),
            geofence: true,
        }
    }
    fn update_target(&self) -> Option<UpdateHostInfo> {
        self.inner.update_target()
    }
    fn update_staging_dir(&self, version: &str) -> Result<PathBuf, PlatformError> {
        self.inner.update_staging_dir(version)
    }
    fn verify_update_artifact(
        &self,
        artifact: &Path,
        manifest: &VerifiedManifest,
    ) -> Result<VerifiedUpdate, PlatformError> {
        self.inner.verify_update_artifact(artifact, manifest)
    }
    fn hand_off_update(&self, update: &VerifiedUpdate) -> Result<HandoffOutcome, PlatformError> {
        self.inner.hand_off_update(update)
    }
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum BridgeError {
    /// Named `reason`, not `message`: UniFFI's Kotlin generator would otherwise emit a field
    /// that collides with `Throwable.message`.
    #[error("{reason}")]
    Message { reason: String },
}

impl BridgeError {
    fn new(message: impl Into<String>) -> Self {
        Self::Message {
            reason: message.into(),
        }
    }
}

/// One Bestellungen card (`04-ui-ux.md` §4.6), flattened from the core's record.
#[derive(Debug, Serialize)]
pub struct OrderEntry {
    pub position_id: String,
    /// The category title, e.g. `MENÜ I` — kept as data, never rendered as a native title.
    pub title: String,
    pub subtitle: String,
    pub approved: bool,
    pub date_epoch_ms: i64,
    /// The card's date label, formatted in Rust so the shell never owns a calendar.
    pub date_label: String,
    /// The cancellation cutoff has passed for this order's day (same rule as ordering).
    pub cutoff: bool,
}

/// One Abrechnung row (`04-ui-ux.md` §4.7).
#[derive(Debug, Clone, Serialize)]
pub struct BillingEntryJson {
    pub id: String,
    /// `Mo., 10. Feb. 2026` — the card's date line, formatted in Rust.
    pub date_label: String,
    /// `HH:mm`.
    pub time_label: String,
    /// `Kantine` or `Automaten`.
    pub source: String,
    /// The Ventopay restaurant line; empty for Gourmet cards.
    pub description: String,
    pub amount_label: String,
    /// The Gourmet item rows; Ventopay transactions never show theirs (§4.7).
    pub items: Vec<BillingLineJson>,
}

/// A Gourmet bill's item row (§4.7).
#[derive(Debug, Clone, Serialize)]
pub struct BillingLineJson {
    pub count: i64,
    pub description: String,
    pub total_label: String,
}

/// One month chip in the selector (§3.3 item 1).
#[derive(Debug, Clone, Serialize)]
pub struct BillingMonthJson {
    pub offset: u8,
    pub label: String,
}

/// One month page of the Abrechnung carousel: the rows and totals for that month only.
#[derive(Debug, Clone, Serialize)]
pub struct BillingPageJson {
    pub offset: u8,
    pub gesamt_label: String,
    pub belege: usize,
    pub zuschuss_label: String,
    pub show_zuschuss: bool,
    pub entries: Vec<BillingEntryJson>,
}

/// The Abrechnung tab (§3.3).
#[derive(Debug, Clone, Serialize)]
pub struct BillingViewJson {
    pub authenticated: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub months: Vec<BillingMonthJson>,
    pub selected_offset: u8,
    /// `alle`, `kantine` or `automaten`.
    pub source: String,
    pub gesamt_label: String,
    pub belege: usize,
    pub zuschuss_label: String,
    /// §3.3: the column is rendered only when there is a subsidy to show.
    pub show_zuschuss: bool,
    pub entries: Vec<BillingEntryJson>,
    /// All offered months' content, including cached history, so swiping paints immediately.
    pub pages: Vec<BillingPageJson>,
}

/// One of the twelve reminder-time chips (`04-ui-ux.md` §3.8): 11:00–13:45 in 15-minute steps.
#[derive(Debug, Clone, Serialize)]
pub struct ReminderChipJson {
    pub label: String,
    pub hour: u8,
    pub minute: u8,
    pub selected: bool,
}

/// A model alert the screen presents once (title and message are the model's exact copy).
#[derive(Debug, Clone, Serialize)]
pub struct AlertJson {
    pub title: String,
    pub message: String,
}

/// Benachrichtigungen (`04-ui-ux.md` §3.8, `01-screen-map.md` §8): reminder, location and log.
#[derive(Debug, Clone, Serialize)]
pub struct NotificationsViewJson {
    pub reminder_enabled: bool,
    /// The selected chip's label ("HH:MM"), or the picker's default before a first enable.
    pub reminder_time: String,
    pub times: Vec<ReminderChipJson>,
    pub location_busy: bool,
    pub company_location_set: bool,
    pub log_active: bool,
    pub log_expired: bool,
    pub log_status: String,
    pub alert: Option<AlertJson>,
}

/// One selectable palette on the Darstellung screen (`01-screen-map.md` §7). The row paints its
/// own palette, so every colour it needs crosses the bridge.
#[derive(Debug, Clone, Serialize)]
pub struct PaletteJson {
    pub id: String,
    pub label: String,
    pub background: String,
    pub surface: String,
    pub border: String,
    pub border_strong: String,
    pub text: String,
    pub accent: String,
    pub accent_surface: String,
    pub on_accent: String,
    pub surface_alt: String,
    pub text_secondary: String,
    pub text_tertiary: String,
    pub selected: bool,
}

/// The Darstellung screen (`01-screen-map.md` §7): the three theme choices, the two preset lists
/// and the resolved palette the app itself paints with.
#[derive(Debug, Clone, Serialize)]
pub struct AppearanceViewJson {
    /// `system`, `light` or `dark`.
    pub theme: String,
    pub theme_label: String,
    pub light_theme: String,
    pub dark_theme: String,
    pub light: Vec<PaletteJson>,
    pub dark: Vec<PaletteJson>,
    /// The palette for the light appearance (the selected light preset).
    pub palette_light: PaletteJson,
    /// The palette for the dark appearance (the selected dark preset).
    pub palette_dark: PaletteJson,
}

fn palette(p: &snackpilot_model::tokens::Preset, selected: bool) -> PaletteJson {
    PaletteJson {
        id: p.id.to_string(),
        label: p.label.to_string(),
        background: p.background.to_string(),
        surface: p.surface.to_string(),
        border: p.border.to_string(),
        border_strong: p.border_strong.to_string(),
        text: p.text.to_string(),
        accent: p.accent.to_string(),
        accent_surface: p.accent_surface.to_string(),
        on_accent: p.on_accent.to_string(),
        surface_alt: p.surface_alt.to_string(),
        text_secondary: p.text_secondary.to_string(),
        text_tertiary: p.text_tertiary.to_string(),
        selected,
    }
}

/// The Automaten login screen's state (`04-ui-ux.md` §3.6). Ventopay keeps no user info, so there
/// is no username here — only the saved form values and the session flag.
#[derive(Debug, Clone, Serialize)]
pub struct AutomatenLoginJson {
    pub authenticated: bool,
    pub saved_username: String,
    pub saved_password: String,
    pub busy: bool,
    pub error_text: Option<String>,
}

/// The Einstellungen tab's row states (`04-ui-ux.md` §3.4). Hints are built here so the screen
/// never formats a status itself.
#[derive(Debug, Clone, Serialize)]
pub struct SettingsViewJson {
    pub gourmet_authenticated: bool,
    /// `Angemeldet als …` or `Nicht angemeldet` for the Kantine row.
    pub kantine_hint: String,
    pub ventopay_authenticated: bool,
    /// `Sitzung aktiv` or `Nicht angemeldet` for the Automaten row.
    pub automaten_hint: String,
    /// `system`, `light` or `dark`.
    pub theme: String,
    /// `System`, `Hell` or `Dunkel` — the Darstellung row's hint.
    pub theme_label: String,
}

/// The Bestellungen tab (`04-ui-ux.md` §3.2).
#[derive(Debug, Serialize)]
pub struct OrdersView {
    pub authenticated: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub upcoming: Vec<OrderEntry>,
    pub past: Vec<OrderEntry>,
    /// The confirm banner's text, built by the model so the plural rule is not re-derived.
    pub unconfirmed_banner: Option<String>,
    /// The active segment: false = Kommende, true = Vergangene.
    pub past_selected: bool,
    /// The order a cancellation is running for; while set, every other cancel is hidden.
    pub cancelling: Option<String>,
}

/// Process-wide bridge handle.
///
/// The object API is fine for the JVM, where the bindings own an `Arc` per handle. On Apple the
/// shell calls the generated C ABI directly, and a raw pointer held in Kotlin does not keep the
/// `Arc` alive: the first call succeeds, the second one works on freed memory and dies in a
/// mutex lock. Rust owning the instance removes that lifetime from every caller.
static GLOBAL: std::sync::OnceLock<Arc<Bridge>> = std::sync::OnceLock::new();

fn global() -> Result<Arc<Bridge>, BridgeError> {
    GLOBAL
        .get()
        .cloned()
        .ok_or_else(|| BridgeError::new("bridge is not initialised"))
}

/// Start the process-wide bridge. Calling it twice is an error rather than a silent reset, so a
/// host cannot lose the previous instance's state by accident.
#[uniffi::export]
pub fn bridge_start(storage_dir: String) -> Result<(), BridgeError> {
    let bridge = match IOS_HOST.get() {
        Some(table) => {
            Bridge::new_with_credentials(storage_dir, Arc::new(IosHostPlatform(*table)))?
        }
        None => Bridge::new(storage_dir)?,
    };
    GLOBAL
        .set(bridge)
        .map_err(|_| BridgeError::new("bridge is already initialised"))
}

/// Test-only synthetic reminder entry point for the Apple C ABI (`BridgeFfi`).
#[uniffi::export]
pub fn bridge_synthetic_reminder_event(
    hour: u8,
    minute: u8,
    inside: bool,
    has_location: bool,
) -> Result<String, BridgeError> {
    global()?.run_synthetic_reminder(hour, minute, inside, has_location)
}

/// Kick the network/permission half of the launch order (auto-login from saved credentials,
/// broadcast refresh, notification permission, geofence restore) without blocking the caller.
#[uniffi::export]
pub fn bridge_bootstrap_deferred() -> Result<(), BridgeError> {
    global()?.bootstrap_deferred();
    Ok(())
}

#[uniffi::export]
pub fn bridge_bootstrap_settled() -> Result<bool, BridgeError> {
    Ok(global()?.bootstrap_settled())
}

/// What the Kantine login screen renders (`04-ui-ux.md` §3.5).
#[derive(Debug, Serialize)]
pub struct LoginView {
    /// Gourmet status is `authenticated`.
    pub authenticated: bool,
    /// The signed-in user's name, empty when there is no session.
    pub username: String,
    /// The stored credentials, so the form re-opens filled in (§3.5 "pre-fill on mount").
    pub saved_username: String,
    pub saved_password: String,
    pub demo_mode: bool,
    pub busy: bool,
    /// The model's failure copy, when the last attempt left one.
    pub error_text: Option<String>,
}

#[uniffi::export]
pub fn bridge_login_view_json() -> Result<String, BridgeError> {
    Ok(global()?.login_view_json())
}

#[uniffi::export]
pub fn bridge_logout() -> Result<(), BridgeError> {
    global()?.logout();
    Ok(())
}

#[uniffi::export]
pub fn bridge_menus_json() -> Result<String, BridgeError> {
    Ok(global()?.menus_json())
}

#[uniffi::export]
pub fn bridge_login(username: String, password: String) -> Result<(), BridgeError> {
    global()?.login(username, password)
}

#[uniffi::export]
pub fn bridge_refresh_menus() -> Result<(), BridgeError> {
    global()?.refresh_menus();
    Ok(())
}

#[uniffi::export]
pub fn bridge_select_day(day: String) -> Result<(), BridgeError> {
    global()?.select_day(day);
    Ok(())
}

#[uniffi::export]
pub fn bridge_toggle(menu_id: String, day: String) -> Result<(), BridgeError> {
    global()?.toggle(menu_id, day)
}

#[uniffi::export]
pub fn bridge_orders_view_json() -> Result<String, BridgeError> {
    Ok(global()?.orders_view_json())
}

#[uniffi::export]
pub fn bridge_billing_view_json() -> Result<String, BridgeError> {
    Ok(global()?.billing_view_json())
}

#[uniffi::export]
pub fn bridge_notifications_view_json() -> Result<String, BridgeError> {
    Ok(global()?.notifications_view_json())
}

#[uniffi::export]
pub fn bridge_take_alert_json() -> Result<String, BridgeError> {
    // "null" when there is nothing to present: the ABI stays one String.
    Ok(global()?.take_alert_json().unwrap_or_else(|| "null".into()))
}

#[uniffi::export]
pub fn bridge_set_reminder_enabled(enabled: bool) -> Result<(), BridgeError> {
    global()?.set_reminder_enabled(enabled);
    Ok(())
}

#[uniffi::export]
pub fn bridge_set_reminder_time(hour: u8, minute: u8) -> Result<(), BridgeError> {
    global()?.set_reminder_time(hour, minute);
    Ok(())
}

#[uniffi::export]
pub fn bridge_set_company_location() -> Result<(), BridgeError> {
    global()?.set_company_location();
    Ok(())
}

#[uniffi::export]
pub fn bridge_clear_company_location() -> Result<(), BridgeError> {
    global()?.clear_company_location();
    Ok(())
}

#[uniffi::export]
pub fn bridge_activate_log(hours: u32) -> Result<(), BridgeError> {
    global()?.activate_log(hours);
    Ok(())
}

#[uniffi::export]
pub fn bridge_clear_log() -> Result<(), BridgeError> {
    global()?.clear_log();
    Ok(())
}

#[uniffi::export]
pub fn bridge_refresh_log() -> Result<(), BridgeError> {
    global()?.refresh_log();
    Ok(())
}

#[uniffi::export]
pub fn bridge_send_log() -> Result<(), BridgeError> {
    global()?.send_log()
}

#[uniffi::export]
pub fn bridge_appearance_view_json() -> Result<String, BridgeError> {
    Ok(global()?.appearance_view_json())
}

#[uniffi::export]
pub fn bridge_set_dark_preset(id: String) -> Result<(), BridgeError> {
    global()?.set_dark_preset(&id);
    Ok(())
}

#[uniffi::export]
pub fn bridge_set_light_preset(id: String) -> Result<(), BridgeError> {
    global()?.set_light_preset(&id);
    Ok(())
}

#[uniffi::export]
pub fn bridge_automaten_login_json() -> Result<String, BridgeError> {
    Ok(global()?.automaten_login_json())
}

#[uniffi::export]
pub fn bridge_automaten_login(username: String, password: String) -> Result<(), BridgeError> {
    global()?.automaten_login(username, password)
}

#[uniffi::export]
pub fn bridge_automaten_logout() -> Result<(), BridgeError> {
    global()?.automaten_logout();
    Ok(())
}

#[uniffi::export]
pub fn bridge_settings_view_json() -> Result<String, BridgeError> {
    Ok(global()?.settings_view_json())
}

#[uniffi::export]
pub fn bridge_set_theme_preference(theme: String) -> Result<(), BridgeError> {
    global()?.set_theme_preference_from(&theme);
    Ok(())
}

#[uniffi::export]
pub fn bridge_select_billing_month(offset: u8) -> Result<(), BridgeError> {
    global()?.select_billing_month(offset);
    Ok(())
}

#[uniffi::export]
pub fn bridge_reload_billing() -> Result<(), BridgeError> {
    global()?.reload_billing_view();
    Ok(())
}

#[uniffi::export]
pub fn bridge_set_billing_source(source: String) -> Result<(), BridgeError> {
    global()?.set_billing_source_filter(&source);
    Ok(())
}

#[uniffi::export]
pub fn bridge_refresh_orders() -> Result<(), BridgeError> {
    global()?.refresh_orders();
    Ok(())
}

#[uniffi::export]
pub fn bridge_set_orders_segment(past: bool) -> Result<(), BridgeError> {
    global()?.set_orders_segment(past);
    Ok(())
}

#[uniffi::export]
pub fn bridge_confirm_orders() -> Result<(), BridgeError> {
    global()?.confirm_orders();
    Ok(())
}

#[uniffi::export]
pub fn bridge_cancel_order(position_id: String) -> Result<(), BridgeError> {
    global()?.cancel_order(&position_id);
    Ok(())
}

#[uniffi::export]
pub fn bridge_submit() -> Result<(), BridgeError> {
    global()?.submit()
}

/// What the menus screen renders, plus the flags that decide what it may do.
#[derive(Debug, Serialize)]
struct MenusView {
    /// `None` before the first fetch: an empty list would look like "no menu today".
    items: Vec<ItemView>,
    available_dates: Vec<String>,
    selected_day: Option<String>,
    demo_mode: bool,
    busy: bool,
    error: Option<String>,
    /// True when the selected day is past its ordering cutoff — the core decides, not the shell.
    cutoff_selected: bool,
    /// Progress label of an in-flight submit/cancel, if any.
    order_progress: Option<String>,
    /// Number of dishes pending right now; the shell shows it, it does not count.
    pending_count: usize,
    /// The v1 action-button label (`03-features/menus.md` §6.4). Built by the model so the
    /// counting rule (orders vs cancellations vs both) is not re-derived in Kotlin.
    fab_label: String,
    /// True once a snapshot exists, so an empty menu can be told from "nothing loaded".
    loaded: bool,
}

#[derive(Debug, Serialize)]
struct ItemView {
    id: String,
    day: String,
    title: String,
    subtitle: String,
    allergens: Vec<String>,
    available: bool,
    ordered: bool,
    category: String,
    category_label: String,
    price: String,
    /// Whether this dish is pending right now. The core stores pending as `id|day` keys; that
    /// encoding is the core's business, so it is resolved here and never leaks into a shell.
    pending: bool,
}

/// The app model plus the JSON protocol. The platform is the model's fake until the port brings
/// the real credential store, notifications and location glue across; everything that decides
/// *what* is shown is already the real model.
#[derive(uniffi::Object)]
pub struct Bridge {
    model: Arc<AppModel>,
    /// The platform shim the port runs on. Held so a host can feed it the device location; on
    /// the real hosts this is where the native services get wired in.
    fake: Arc<FakePlatform>,
    /// The real host services for notification delivery; absent for the desktop/test bridge.
    host: Option<Arc<dyn HostPlatform>>,
}

#[uniffi::export]
impl Bridge {
    #[uniffi::constructor]
    pub fn new(storage_dir: String) -> Result<Arc<Self>, BridgeError> {
        let fake = Arc::new(FakePlatform::default());
        let model = AppModel::new(PathBuf::from(storage_dir), fake.clone())
            .map_err(|e| BridgeError::new(e.to_string()))?;
        // The local half of the launch order (lifecycle.rs `bootstrap`): cached snapshots and a
        // selected day, so the first frame shows the last state without touching the network.
        model.bootstrap_local();
        Ok(Arc::new(Self {
            model: Arc::new(model),
            fake,
            host: None,
        }))
    }

    /// Same as [`Bridge::new`], with credentials and notifications backed by the host: a saved
    /// login survives a process restart (auto-login runs on launch) and notifications reach the
    /// OS instead of the fake.
    #[uniffi::constructor]
    pub fn new_with_credentials(
        storage_dir: String,
        credentials: Arc<dyn HostPlatform>,
    ) -> Result<Arc<Self>, BridgeError> {
        let fake = Arc::new(FakePlatform::default());
        let platform: Arc<dyn Platform> = Arc::new(CredentialPlatform {
            inner: fake.clone(),
            store: credentials.clone(),
            storage_dir: PathBuf::from(&storage_dir),
        });
        let model = AppModel::new(PathBuf::from(storage_dir), platform)
            .map_err(|e| BridgeError::new(e.to_string()))?;
        model.bootstrap_local();
        Ok(Arc::new(Self {
            model: Arc::new(model),
            fake,
            host: Some(credentials),
        }))
    }

    /// The deferred half of the launch order: broadcast, permission, geofence restore, saved-
    /// credentials auto-login. Runs off the caller's thread; the UI refreshes when it settles.
    pub fn bootstrap_deferred(&self) {
        let model = self.model.clone();
        std::thread::spawn(move || model.bootstrap_deferred());
    }

    /// Headless background entry point (Android WorkManager): re-evaluates reminders from the
    /// cached orders and runs the new-menu check over the same storage directory.
    pub fn run_background_checks(&self) {
        self.model.run_background_checks();
    }

    /// Headless geofence entry point (Android receiver): apply Enter/Exit to this model.
    pub fn on_geofence_event(&self, inside: bool) {
        self.model.on_geofence_event(inside);
    }

    /// Test-only synthetic reminder trigger. Compiled in only when the build sets
    /// `SNACKPILOT_SYNTHETIC_REMINDER`; drives the production geofence decision against a
    /// fixed Vienna clock and delivers the resulting commands to the real host platform.
    pub fn synthetic_reminder_event(
        &self,
        hour: u8,
        minute: u8,
        inside: bool,
        has_location: bool,
    ) -> Result<String, BridgeError> {
        self.run_synthetic_reminder(hour, minute, inside, has_location)
    }

    /// A tapped notification names its screen (v1 `data.screen`). Routes through the model's
    /// navigation and returns the active tab key (`menus`, `orders`, `billing`, `settings`) so
    /// the Compose shell can show the same tab.
    pub fn open_screen(&self, screen: String) -> String {
        self.model.open_screen(&screen);
        match self.model.navigation().active_tab() {
            snackpilot_model::navigation::Tab::Menus => "menus",
            snackpilot_model::navigation::Tab::Orders => "orders",
            snackpilot_model::navigation::Tab::Billing => "billing",
            snackpilot_model::navigation::Tab::Settings => "settings",
        }
        .to_string()
    }

    /// Whether the deferred launch work has settled (lifecycle.rs `launch_settled`).
    pub fn bootstrap_settled(&self) -> bool {
        self.model.state().launch_settled
    }

    /// The device fix the platform shim reports (§3.8's "Aktuellen Standort setzen").
    pub fn set_location_fix(&self, latitude: f64, longitude: f64) {
        self.fake.set_location(Some(snackpilot_model::LocationFix {
            latitude,
            longitude,
        }));
    }

    /// Log a user in. Magic demo credentials switch the core to demo mode, which is how the
    /// port gets real menu data without an account (demo-mode §1).
    pub fn login_view_json(&self) -> String {
        let state = self.model.state();
        let (saved_username, saved_password) = self.model.saved_credentials(false);
        let view = LoginView {
            authenticated: state.gourmet_authenticated,
            username: state
                .user_info
                .as_ref()
                .map(|u| u.username.clone())
                .unwrap_or_default(),
            saved_username: saved_username.unwrap_or_default(),
            saved_password: saved_password.unwrap_or_default(),
            demo_mode: state.demo_mode,
            busy: state.busy,
            error_text: state.error_text.as_ref().map(|e| e.message.clone()),
        };
        serde_json::to_string(&view).expect("login view is serialisable")
    }

    pub fn orders_view_json(&self) -> String {
        let state = self.model.state();
        let empty = OrdersSplit {
            upcoming: Vec::new(),
            past: Vec::new(),
        };
        let split = state.orders_split.clone().unwrap_or(empty);
        let entry = |o: &snackpilot_core::domain::OrderedMenu| OrderEntry {
            position_id: o.position_id.clone(),
            title: o.title.clone(),
            subtitle: o.subtitle.clone(),
            approved: o.approved,
            date_epoch_ms: o.date_epoch_ms,
            date_label: snackpilot_model::format_day_short(
                &snackpilot_model::day_key_from_epoch_ms(o.date_epoch_ms),
            ),
            cutoff: self.model.is_cancellation_cutoff(o),
        };
        let view = OrdersView {
            authenticated: state.gourmet_authenticated,
            loading: state.orders_loading,
            error: state.orders_error.as_ref().map(|e| e.message.clone()),
            upcoming: split.upcoming.iter().map(entry).collect(),
            past: split.past.iter().map(entry).collect(),
            unconfirmed_banner: self.model.unconfirmed_banner_text(),
            past_selected: state.orders_past,
            cancelling: state.cancelling_id.clone(),
        };
        serde_json::to_string(&view).expect("orders view is serialisable")
    }

    pub fn refresh_orders(&self) {
        self.model.refresh_orders();
    }

    pub fn set_orders_segment(&self, past: bool) {
        self.model.set_orders_segment(past);
    }

    /// The Abrechnung view (§3.3) as JSON: totals and entries already respect the source filter,
    /// so the shell formats what the model hands it and never re-counts.
    pub fn billing_view_json(&self) -> String {
        let state = self.model.state();
        let source = match state.billing_source {
            BillingSource::All => "alle",
            BillingSource::Gourmet => "kantine",
            BillingSource::Ventopay => "automaten",
        };
        let entries_json = |entries: Vec<snackpilot_model::BillingEntry>| -> Vec<BillingEntryJson> {
            entries
                .into_iter()
                .map(|entry| BillingEntryJson {
                    id: entry.id,
                    date_label: format_date_long(entry.epoch_ms),
                    time_label: format_time(entry.epoch_ms),
                    source: match entry.source {
                        EntrySource::Gourmet => "Kantine",
                        EntrySource::Ventopay => "Automaten",
                    }
                    .to_string(),
                    description: entry.description,
                    amount_label: format_eur(entry.amount),
                    items: entry
                        .items
                        .into_iter()
                        .map(|line| BillingLineJson {
                            count: line.count,
                            description: line.description,
                            total_label: format_eur(line.total),
                        })
                        .collect(),
                })
                .collect()
        };
        let totals = self.model.billing_totals();
        let entries = entries_json(self.model.merged_entries());
        let pages = state
            .month_options
            .iter()
            .map(|option| {
                let page_entries = self.model.billing_entries_for(option.offset);
                let page_totals = self.model.billing_totals_for(option.offset);
                BillingPageJson {
                    offset: option.offset,
                    gesamt_label: format_eur(page_totals.gesamt),
                    belege: page_totals.belege,
                    zuschuss_label: format_eur(page_totals.zuschuss),
                    show_zuschuss: page_totals.zuschuss > 0.0 && source != "automaten",
                    entries: entries_json(page_entries),
                }
            })
            .collect();
        let view = BillingViewJson {
            authenticated: state.gourmet_authenticated || state.ventopay_authenticated,
            loading: state.billing_loading,
            error: self.model.billing_error().map(|e| e.message),
            months: state
                .month_options
                .iter()
                .map(|option| BillingMonthJson {
                    offset: option.offset,
                    label: option.label.clone(),
                })
                .collect(),
            selected_offset: state.selected_offset,
            source: source.to_string(),
            gesamt_label: format_eur(totals.gesamt),
            belege: totals.belege,
            zuschuss_label: format_eur(totals.zuschuss),
            show_zuschuss: totals.zuschuss > 0.0 && source != "automaten",
            entries,
            pages,
        };
        serde_json::to_string(&view).unwrap_or_else(|_| "{}".into())
    }

    /// The Automaten login screen (§3.6).
    pub fn automaten_login_json(&self) -> String {
        let state = self.model.state();
        let (saved_username, saved_password) = self.model.saved_credentials(true);
        let view = AutomatenLoginJson {
            authenticated: state.ventopay_authenticated,
            saved_username: saved_username.unwrap_or_default(),
            saved_password: saved_password.unwrap_or_default(),
            busy: state.ventopay_busy,
            error_text: state.ventopay_error.map(|e| e.message),
        };
        serde_json::to_string(&view).unwrap_or_else(|_| "{}".into())
    }

    /// §3.6: save then authenticate, exactly as the Kantine form does.
    pub fn automaten_login(&self, username: String, password: String) -> Result<(), BridgeError> {
        self.model
            .ventopay_login(&username, &password, true)
            .map_err(|e| BridgeError::new(e.to_string()))
    }

    pub fn automaten_logout(&self) {
        self.model.ventopay_logout();
    }

    /// Benachrichtigungen (`04-ui-ux.md` §3.8) as JSON. The alert travels with the view and is
    /// taken with `take_alert`, which is how the screen can present it once and not again.
    pub fn notifications_view_json(&self) -> String {
        use snackpilot_model::format_clock;
        let state = self.model.state();
        let current = state
            .reminder_time
            .unwrap_or(snackpilot_model::ReminderTime {
                hour: snackpilot_model::REMINDER_PICKER_DEFAULT_HOUR,
                minute: snackpilot_model::REMINDER_PICKER_DEFAULT_MINUTE,
            });
        let mut times = Vec::new();
        for hour in 11u8..=13 {
            for minute in [0u8, 15, 30, 45] {
                times.push(ReminderChipJson {
                    label: format_clock(hour, minute),
                    hour,
                    minute,
                    selected: hour == current.hour && minute == current.minute,
                });
            }
        }
        let view = NotificationsViewJson {
            reminder_enabled: state.daily_reminder_enabled,
            reminder_time: format_clock(current.hour, current.minute),
            times,
            location_busy: state.location_busy,
            company_location_set: state.company_location.is_some(),
            log_active: state.log_active,
            log_expired: state.log_expired,
            log_status: state.log_status.clone(),
            alert: state.location_alert.as_ref().map(|a| AlertJson {
                title: a.title.clone(),
                message: a.message.clone(),
            }),
        };
        serde_json::to_string(&view).unwrap_or_else(|_| "{}".into())
    }

    pub fn take_alert_json(&self) -> Option<String> {
        let alert = self.model.take_location_alert()?;
        let json = serde_json::to_string(&AlertJson {
            title: alert.title,
            message: alert.message,
        })
        .ok()?;
        Some(json)
    }

    pub fn set_reminder_enabled(&self, enabled: bool) {
        self.model.set_daily_reminder_enabled(enabled);
    }

    pub fn set_reminder_time(&self, hour: u8, minute: u8) {
        self.model.set_daily_reminder_time(hour, minute);
    }

    pub fn set_company_location(&self) {
        self.model.set_company_location_from_current_position();
    }

    pub fn clear_company_location(&self) {
        self.model.clear_company_location();
    }

    pub fn activate_log(&self, hours: u32) {
        self.model.activate_diagnostic_log(hours);
    }

    pub fn clear_log(&self) {
        self.model.clear_diagnostic_log();
    }

    pub fn refresh_log(&self) {
        self.model.refresh_diagnostic_log();
    }

    pub fn send_log(&self) -> Result<(), BridgeError> {
        self.model
            .send_diagnostic_log()
            .map_err(|e| BridgeError::new(e.to_string()))
    }

    /// The Darstellung screen (`01-screen-map.md` §7) as JSON.
    pub fn appearance_view_json(&self) -> String {
        use snackpilot_model::tokens;
        let state = self.model.state();
        let theme_label = match state.theme {
            ThemePreference::System => "System",
            ThemePreference::Light => "Hell",
            ThemePreference::Dark => "Dunkel",
        };
        let list = |dark: bool, selected_id: &str| -> Vec<PaletteJson> {
            let selected = tokens::preset(selected_id, dark).id;
            tokens::presets(dark)
                .map(|p| palette(p, p.id == selected))
                .collect()
        };
        let light = list(false, state.light_theme);
        let dark = list(true, state.dark_theme);
        let effective = |dark: bool, id: &str| palette(tokens::preset(id, dark), true);
        let view = AppearanceViewJson {
            theme: state.theme.raw_value().to_string(),
            theme_label: theme_label.to_string(),
            light_theme: state.light_theme.to_string(),
            dark_theme: state.dark_theme.to_string(),
            palette_light: effective(false, state.light_theme),
            palette_dark: effective(true, state.dark_theme),
            light,
            dark,
        };
        serde_json::to_string(&view).unwrap_or_else(|_| "{}".into())
    }

    pub fn set_dark_preset(&self, id: &str) {
        self.model.set_dark_theme(id);
    }

    pub fn set_light_preset(&self, id: &str) {
        self.model.set_light_theme(id);
    }

    /// The Einstellungen tab (§3.4) as JSON.
    pub fn settings_view_json(&self) -> String {
        let state = self.model.state();
        let theme_label = match state.theme {
            ThemePreference::System => "System",
            ThemePreference::Light => "Hell",
            ThemePreference::Dark => "Dunkel",
        };
        let login = self.model.state().user_info;
        let kantine_hint = if state.gourmet_authenticated {
            format!(
                "Angemeldet als {}",
                login
                    .as_ref()
                    .map(|u| u.username.clone())
                    .unwrap_or_default()
            )
        } else {
            "Nicht angemeldet".to_string()
        };
        let automaten_hint = if state.ventopay_authenticated {
            "Sitzung aktiv"
        } else {
            "Nicht angemeldet"
        };
        let view = SettingsViewJson {
            gourmet_authenticated: state.gourmet_authenticated,
            kantine_hint,
            ventopay_authenticated: state.ventopay_authenticated,
            automaten_hint: automaten_hint.to_string(),
            theme: state.theme.raw_value().to_string(),
            theme_label: theme_label.to_string(),
        };
        serde_json::to_string(&view).unwrap_or_else(|_| "{}".into())
    }

    /// The Darstellung picker's write (§3.4 item 3, themes §1.2).
    pub fn set_theme_preference_from(&self, theme: &str) {
        let theme = theme.parse::<ThemePreference>().unwrap_or_default();
        self.model.set_theme_preference(theme);
    }

    pub fn select_billing_month(&self, offset: u8) {
        self.model.select_month(offset);
    }

    pub fn reload_billing_view(&self) {
        self.model.reload_billing();
    }

    pub fn set_billing_source_filter(&self, source: &str) {
        let source = match source {
            "kantine" => BillingSource::Gourmet,
            "automaten" => BillingSource::Ventopay,
            _ => BillingSource::All,
        };
        self.model.set_billing_source(source);
    }

    pub fn confirm_orders(&self) {
        self.model.confirm_orders();
    }

    pub fn cancel_order(&self, position_id: &str) {
        self.model.cancel_order(position_id);
    }

    pub fn logout(&self) {
        self.model.gourmet_logout();
    }

    pub fn login(&self, username: String, password: String) -> Result<(), BridgeError> {
        self.model
            .login(&username, &password)
            .map_err(|e| BridgeError::new(e.to_string()))
    }

    /// Fetch menus again; no-op while a fetch is already running.
    pub fn refresh_menus(&self) {
        self.model.refresh_menus();
    }

    pub fn menus_json(&self) -> String {
        let state = self.model.state();
        let selected = state.selected_day.clone();
        let cutoff = selected
            .as_deref()
            .map(|day| self.model.is_cutoff(day))
            .unwrap_or(false);

        let snapshot = state.menu_snapshot.clone();
        let pending_keys: Vec<String> = snapshot
            .as_ref()
            .map(|s| {
                s.pending_orders
                    .iter()
                    .chain(&s.pending_cancellations)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let heading = |category| snackpilot_model::category_heading(category);
        let items: Vec<ItemView> = snapshot
            .as_ref()
            .map(|s| {
                s.items
                    .iter()
                    .map(|item| ItemView {
                        id: item.id.clone(),
                        day: item.day.clone(),
                        title: item.title.clone(),
                        subtitle: item.subtitle.clone(),
                        allergens: item.allergens.clone(),
                        available: item.available,
                        ordered: item.ordered,
                        category: format!("{:?}", item.category),
                        category_label: heading(item.category)
                            .map(str::to_string)
                            .unwrap_or_else(|| item.category.display().to_string()),
                        price: item.price.clone(),
                        pending: pending_keys.iter().any(|key| {
                            key == &format!("{}|{}", item.id, item.day) || key == &item.id
                        }),
                    })
                    .collect()
            })
            .unwrap_or_default();

        let view = MenusView {
            pending_count: items.iter().filter(|i| i.pending).count(),
            fab_label: self.model.fab_label(),
            loaded: snapshot.is_some(),
            items,
            available_dates: snapshot
                .as_ref()
                .map(|s| s.available_dates.clone())
                .unwrap_or_default(),
            selected_day: selected,
            demo_mode: state.demo_mode,
            busy: state.busy,
            error: state.error_text.map(|e| e.message),
            cutoff_selected: cutoff,
            order_progress: state.order_progress,
        };
        serde_json::to_string(&view)
            .unwrap_or_else(|e| serde_json::json!({ "error": e.to_string() }).to_string())
    }

    pub fn select_day(&self, day: String) {
        self.model.select_day(&day);
    }

    /// Toggle one dish's pending state. The model is the authority on what a toggle means
    /// (order, or cancel of an already-ordered category), so the shell only names the dish.
    pub fn toggle(&self, menu_id: String, day: String) -> Result<(), BridgeError> {
        let item = self.find_item(&menu_id, &day)?;
        let state = self.model.state();
        let key = format!("{}|{}", item.id, item.day);
        let is_pending = state.menu_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.pending_orders.contains(&key)
                || snapshot.pending_cancellations.contains(&key)
                || snapshot.pending_orders.contains(&item.id)
        });
        if !is_pending && self.model.is_cutoff(&day) {
            return Err(BridgeError::new(
                "Bestellung für heute geschlossen (Bestellschluss 9:00)",
            ));
        }
        self.model.toggle(&item);
        Ok(())
    }

    pub fn submit(&self) -> Result<(), BridgeError> {
        self.model.submit_orders();
        Ok(())
    }

    /// Ids of the dishes that are pending right now, for a shell that wants them without the
    /// full snapshot.
    pub fn pending_ids_json(&self) -> String {
        let state = self.model.state();
        let ids = state
            .menu_snapshot
            .map(|s| s.pending_orders)
            .unwrap_or_default();
        serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string())
    }
}

/// Fixed Vienna day used only by the test-only synthetic reminder (2026-02-10, CET).
const SYNTHETIC_DAY_START_MS: i64 = 1_770_678_000_000;
/// Test-only builds bake this marker into a debug profile; a release profile never enables it,
/// even if the marker is present in the build environment.
const SYNTHETIC_REMINDER_ENABLED: bool =
    cfg!(debug_assertions) && option_env!("SNACKPILOT_SYNTHETIC_REMINDER").is_some();

#[cfg(test)]
mod synthetic_gate_tests {
    use super::SYNTHETIC_REMINDER_ENABLED;

    #[test]
    fn synthetic_gate_requires_debug_profile_even_when_the_marker_is_set() {
        let marker = option_env!("SNACKPILOT_SYNTHETIC_REMINDER").is_some();
        if cfg!(debug_assertions) {
            assert_eq!(SYNTHETIC_REMINDER_ENABLED, marker);
        } else {
            assert!(!SYNTHETIC_REMINDER_ENABLED);
        }
    }
}

impl Bridge {
    fn run_synthetic_reminder(
        &self,
        hour: u8,
        minute: u8,
        inside: bool,
        has_location: bool,
    ) -> Result<String, BridgeError> {
        if !SYNTHETIC_REMINDER_ENABLED {
            return Err(BridgeError::new(
                "synthetic reminder harness is not enabled in this build",
            ));
        }
        if hour > 23 || minute > 59 {
            return Err(BridgeError::new("invalid synthetic clock time"));
        }
        let host = self
            .host
            .as_ref()
            .ok_or_else(|| BridgeError::new("host platform is unavailable"))?;
        let epoch_ms = SYNTHETIC_DAY_START_MS + ((hour as i64 * 60 + minute as i64) * 60_000);
        let clock = FixedClock::new(epoch_ms);
        let event = if inside {
            GeofenceEvent::Enter
        } else {
            GeofenceEvent::Exit
        };
        let commands = handle_geofence_event(
            event,
            &clock,
            &[],
            LocationReminderTime::default(),
            has_location,
        );
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(epoch_ms);
        let mut notice = "Kein Standort-Hinweis";
        for command in &commands {
            match command {
                NotificationCommand::ScheduleAt {
                    id,
                    title,
                    body,
                    channel_id,
                    fire_at_epoch_ms,
                    screen,
                } => {
                    if id == GEOFENCE_REMINDER_ID {
                        notice = "Standort-Hinweis für 08:45 geplant (Testzustellung in 10 s)";
                    }
                    // Keep the production decision but compress the wait for a device test.
                    let _ = fire_at_epoch_ms;
                    host.notify(
                        1,
                        id.clone(),
                        title.clone(),
                        body.clone(),
                        channel_id.clone().unwrap_or_default(),
                        now_ms + 10_000,
                        screen.clone().unwrap_or_default(),
                    )
                    .map_err(|e| BridgeError::new(e.to_string()))?;
                }
                NotificationCommand::FireNow {
                    id,
                    title,
                    body,
                    channel_id,
                    screen,
                } => {
                    if id == GEOFENCE_REMINDER_ID {
                        notice = "Standort-Hinweis sofort ausgelöst (im 10-Minuten-Fenster)";
                    }
                    host.notify(
                        0,
                        id.clone(),
                        title.clone(),
                        body.clone(),
                        channel_id.clone().unwrap_or_default(),
                        0,
                        screen.clone().unwrap_or_default(),
                    )
                    .map_err(|e| BridgeError::new(e.to_string()))?;
                }
                NotificationCommand::CancelPending { id } => {
                    host.notify(
                        2,
                        id.clone(),
                        String::new(),
                        String::new(),
                        String::new(),
                        0,
                        String::new(),
                    )
                    .map_err(|e| BridgeError::new(e.to_string()))?;
                }
            }
        }
        Ok(format!(
            "{hour:02}:{minute:02} · Standort {} · {notice}",
            if has_location {
                "gesetzt"
            } else {
                "nicht gesetzt"
            }
        ))
    }

    fn find_item(&self, menu_id: &str, day: &str) -> Result<MenuItem, BridgeError> {
        let state = self.model.state();
        state
            .menu_snapshot
            .as_ref()
            .and_then(|snapshot| {
                snapshot
                    .items
                    .iter()
                    .find(|item| item.id == menu_id && item.day == day)
            })
            .cloned()
            .ok_or_else(|| BridgeError::new(format!("unbekanntes Gericht: {menu_id} @ {day}")))
    }
}
