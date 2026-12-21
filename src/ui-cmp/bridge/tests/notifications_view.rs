//! Benachrichtigungen (`04-ui-ux.md` §3.8) against the fake platform, which grants both
//! permissions and reports a location fix. The screen's states and status text are the model's;
//! these pin what the bridge hands the screen.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn new() -> (tempfile::TempDir, std::sync::Arc<Bridge>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");
    (dir, bridge)
}

fn view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.notifications_view_json()).expect("notifications json")
}

#[test]
/// @req REQ-NTF-04
fn a_fresh_bridge_has_the_reminder_off_twelve_chips_and_an_inactive_log() {
    let (_dir, bridge) = new();
    let v = view(&bridge);

    assert_eq!(v["reminder_enabled"], false);
    // §3.8: no stored time until a first enable; the picker's default is 11:00.
    assert_eq!(v["reminder_time"], "11:00");
    let labels: Vec<&str> = v["times"]
        .as_array()
        .expect("chips")
        .iter()
        .map(|c| c["label"].as_str().expect("label"))
        .collect();
    assert_eq!(labels.len(), 12, "hour 11-13 x 0/15/30/45");
    assert_eq!(labels.first(), Some(&"11:00"));
    assert_eq!(labels.last(), Some(&"13:45"));
    assert_eq!(
        v["times"][0]["selected"], true,
        "the default chip is selected"
    );
    assert_eq!(v["company_location_set"], false);
    assert_eq!(v["log_active"], false);
    assert_eq!(v["log_expired"], false);
    assert_eq!(v["log_status"], "", "inactive has an empty status");
    assert!(v["alert"].is_null());
}

#[test]
/// @req REQ-NTF-04
fn enabling_the_reminder_keeps_the_default_time_and_marks_its_chip() {
    let (_dir, bridge) = new();
    bridge.set_reminder_enabled(true);
    let v = view(&bridge);

    assert_eq!(v["reminder_enabled"], true);
    assert_eq!(v["reminder_time"], "11:00");
    let selected: Vec<&str> = v["times"]
        .as_array()
        .expect("chips")
        .iter()
        .filter(|c| c["selected"] == true)
        .map(|c| c["label"].as_str().expect("label"))
        .collect();
    assert_eq!(selected, vec!["11:00"]);

    bridge.set_reminder_time(12, 30);
    let v = view(&bridge);
    assert_eq!(v["reminder_time"], "12:30");
    assert_eq!(v["times"][11]["label"], "13:45");
}

#[test]
/// @req REQ-NTF-04
fn a_chip_is_persisted_immediately_and_survives_a_restart() {
    let (dir, bridge) = new();
    bridge.set_reminder_enabled(true);
    bridge.set_reminder_time(13, 15);

    // A second bridge on the same directory reads the stored time back.
    drop(bridge);
    let again = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");
    let v = view(&again);
    assert_eq!(v["reminder_time"], "13:15");
    assert_eq!(v["reminder_enabled"], true);
}

#[test]
fn the_location_flow_sets_the_company_location_and_raises_its_alert_once() {
    let (_dir, bridge) = new();
    // The fake platform reports whatever fix the host feeds it; set one before the flow.
    bridge.set_location_fix(48.2082, 16.3738);
    bridge.set_company_location();
    let v = view(&bridge);

    assert_eq!(v["company_location_set"], true);
    let alert = &v["alert"];
    assert_eq!(alert["title"], "Gespeichert");
    assert!(
        alert["message"]
            .as_str()
            .expect("message")
            .starts_with("Firmenstandort gesetzt. Du wirst um "),
        "the message names the configured reminder time"
    );

    // The screen takes it once; the next view has no alert and the alert is not re-presented.
    let taken: Value =
        serde_json::from_str(&bridge.take_alert_json().expect("alert")).expect("alert json");
    assert_eq!(taken["title"], "Gespeichert");
    assert_eq!(bridge.take_alert_json(), None);
    assert!(view(&bridge)["alert"].is_null());
}

#[test]
fn clearing_the_location_removes_the_switch_and_its_alert() {
    let (_dir, bridge) = new();
    bridge.set_location_fix(48.2082, 16.3738);
    bridge.set_company_location();
    let _ = bridge.take_alert_json();
    bridge.clear_company_location();

    let v = view(&bridge);
    assert_eq!(v["company_location_set"], false);
    assert!(v["alert"].is_null());
}

#[test]
fn activating_the_log_shows_the_active_status_and_clearing_returns_to_inactive() {
    let (_dir, bridge) = new();
    bridge.activate_log(12);

    let v = view(&bridge);
    assert_eq!(v["log_active"], true);
    assert_eq!(v["log_expired"], false);
    let status = v["log_status"].as_str().expect("status");
    assert!(
        status.starts_with("Aufzeichnung läuft bis "),
        "active state copy, got {status:?}"
    );

    bridge.clear_log();
    let v = view(&bridge);
    assert_eq!(v["log_active"], false);
    assert_eq!(v["log_expired"], false);
    assert_eq!(v["log_status"], "");
}
