//! Einstellungen (`04-ui-ux.md` §3.4): the row hints and the Darstellung write, against the demo
//! session. The hints are the model's, so a session change has to change them.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn demo() -> (tempfile::TempDir, std::sync::Arc<Bridge>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");
    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("demo login never fails");
    (dir, bridge)
}

fn view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.settings_view_json()).expect("settings json")
}

#[test]
fn a_signed_out_app_reports_both_rows_as_signed_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");

    let v = view(&bridge);
    assert_eq!(v["gourmet_authenticated"], false);
    assert_eq!(v["kantine_hint"], "Nicht angemeldet");
    assert_eq!(v["automaten_hint"], "Nicht angemeldet");
    assert_eq!(v["theme"], "system", "§1.2 defaults to System");
    assert_eq!(v["theme_label"], "System");
}

#[test]
fn a_demo_session_names_the_user_on_the_kantine_row() {
    let (_dir, bridge) = demo();
    let v = view(&bridge);

    assert_eq!(v["gourmet_authenticated"], true);
    let hint = v["kantine_hint"].as_str().expect("hint");
    assert!(
        hint.starts_with("Angemeldet als "),
        "§3.4: the hint names the user, got {hint:?}"
    );
}

#[test]
fn the_theme_choice_round_trips_and_its_label_follows() {
    let (_dir, bridge) = demo();

    for (theme, label) in [("light", "Hell"), ("dark", "Dunkel"), ("system", "System")] {
        bridge.set_theme_preference_from(theme);
        let v = view(&bridge);
        assert_eq!(v["theme"], theme);
        assert_eq!(v["theme_label"], label, "the Darstellung hint is the label");
    }

    // An unknown value is not stored: ThemePreference falls back to its default.
    bridge.set_theme_preference_from("ultraviolet");
    assert_eq!(view(&bridge)["theme"], "system");
}
