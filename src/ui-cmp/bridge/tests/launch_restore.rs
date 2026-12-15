//! Launch order (`src/ui/model/src/lifecycle.rs`): the bridge runs `bootstrap_local` on creation
//! and the deferred half off-thread; after logout keeps the credentials (v1 parity), the
//! deferred half signs back in from them alone.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn dir_string(dir: &tempfile::TempDir) -> String {
    dir.path().to_string_lossy().into_owned()
}

fn login_view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.login_view_json()).expect("login view")
}

#[test]
fn the_deferred_half_signs_back_in_from_the_saved_credentials() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir_string(&dir)).expect("bridge");
    // The demo credentials are the only ones the fake platform accepts offline.
    bridge
        .login("demo".into(), "demo1234!".into())
        .expect("demo login");
    bridge.logout();
    let after_logout = login_view(&bridge);
    assert_eq!(after_logout["authenticated"], false);
    assert_eq!(
        after_logout["saved_username"], "demo",
        "logout keeps credentials"
    );
    assert!(
        !bridge.bootstrap_settled(),
        "deferred half starts unsettled"
    );

    // The fake platform holds credentials in memory, so this stays on the same Bridge: the
    // point under test is that the launch order runs the model's auto-login, not that a fake
    // persists (the real hosts' platform stores them).
    bridge.bootstrap_deferred();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !bridge.bootstrap_settled() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(bridge.bootstrap_settled(), "deferred bootstrap settles");
    let restored = login_view(&bridge);
    assert_eq!(
        restored["authenticated"], true,
        "auto-login restored the session"
    );
    assert_eq!(restored["demo_mode"], true);
}

#[test]
fn a_fresh_directory_stays_on_the_login_form_after_bootstrap() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir_string(&dir)).expect("bridge");
    bridge.bootstrap_deferred();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !bridge.bootstrap_settled() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(bridge.bootstrap_settled());
    let v = login_view(&bridge);
    assert_eq!(v["authenticated"], false);
    assert_eq!(v["saved_username"], "");
}

#[test]
fn a_tapped_notifications_screen_is_drained_once_and_routes_the_tab() {
    snackpilot_cmp_bridge::bridge_set_pending_screen("/(tabs)/orders".into());
    assert_eq!(
        snackpilot_cmp_bridge::bridge_take_pending_screen(),
        "/(tabs)/orders"
    );
    assert_eq!(
        snackpilot_cmp_bridge::bridge_take_pending_screen(),
        "",
        "a pending screen is consumed once"
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir_string(&dir)).expect("bridge");
    assert_eq!(bridge.open_screen("/(tabs)/billing".into()), "billing");
    assert_eq!(bridge.open_screen("/(tabs)/orders".into()), "orders");
    assert_eq!(bridge.open_screen("/(tabs)/settings".into()), "settings");
    assert_eq!(bridge.open_screen("/somewhere-unknown".into()), "menus");
}

struct SharedStore(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl snackpilot_cmp_bridge::HostPlatform for SharedStore {
    fn get_credential(
        &self,
        key: String,
    ) -> Result<Option<String>, snackpilot_cmp_bridge::BridgeError> {
        Ok(self.0.lock().unwrap().get(&key).cloned())
    }
    fn save_credential(
        &self,
        key: String,
        value: String,
    ) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        self.0.lock().unwrap().insert(key, value);
        Ok(())
    }
    fn clear_credential(&self, key: String) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        self.0.lock().unwrap().remove(&key);
        Ok(())
    }
    fn notify(
        &self,
        _kind: u8,
        _id: String,
        _title: String,
        _body: String,
        _channel_id: String,
        _fire_at_epoch_ms: i64,
        _screen: String,
    ) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        Ok(())
    }
    fn supports_notifications(&self) -> bool {
        false
    }
    fn request_notification_permission(&self) -> Result<bool, snackpilot_cmp_bridge::BridgeError> {
        Ok(false)
    }
    fn request_location_authorisation(&self) -> Result<bool, snackpilot_cmp_bridge::BridgeError> {
        Ok(false)
    }
    fn current_location(&self) -> Result<String, snackpilot_cmp_bridge::BridgeError> {
        Ok(String::new())
    }
    fn start_geofence(
        &self,
        _latitude: f64,
        _longitude: f64,
        _trigger_on_entry: bool,
    ) -> Result<bool, snackpilot_cmp_bridge::BridgeError> {
        Ok(false)
    }
    fn stop_geofence(&self) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        Ok(())
    }
    fn is_geofence_monitoring(&self) -> Result<bool, snackpilot_cmp_bridge::BridgeError> {
        Ok(false)
    }
    fn compose_email(
        &self,
        _to: String,
        _subject: String,
        _body: String,
    ) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        Ok(())
    }
    fn open_app_settings(&self) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        Ok(())
    }
    fn register_background_sync(&self) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        Ok(())
    }
    fn track(
        &self,
        _event: String,
        _props_json: String,
    ) -> Result<(), snackpilot_cmp_bridge::BridgeError> {
        Ok(())
    }
}

#[test]
fn a_new_bridge_over_the_same_host_store_restores_the_login() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = std::sync::Arc::new(SharedStore(std::sync::Mutex::new(
        std::collections::HashMap::new(),
    )));
    {
        let bridge = Bridge::new_with_credentials(dir_string(&dir), store.clone()).expect("bridge");
        bridge
            .login("demo".into(), "demo1234!".into())
            .expect("demo login");
        bridge.logout();
        assert_eq!(login_view(&bridge)["authenticated"], false);
    }
    // A fresh process: the fake platform is empty, only the host store has the credentials.
    let again = Bridge::new_with_credentials(dir_string(&dir), store).expect("bridge");
    again.bootstrap_deferred();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !again.bootstrap_settled() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(again.bootstrap_settled());
    let restored = login_view(&again);
    assert_eq!(
        restored["authenticated"], true,
        "launch auto-login used the host store"
    );
    assert_eq!(restored["demo_mode"], true);
}
