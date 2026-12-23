//! Automaten login (`04-ui-ux.md` §3.6): the same save-then-login form as the Kantine one, backed
//! by the Ventopay store, with no username in the session line.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.automaten_login_json()).expect("automaten json")
}

#[test]
fn a_fresh_bridge_is_signed_out_with_an_empty_form() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");

    let v = view(&bridge);
    assert_eq!(v["authenticated"], false);
    assert_eq!(v["saved_username"], "");
    assert_eq!(v["saved_password"], "");
    assert_eq!(v["busy"], false);
    assert!(v["error_text"].is_null());
}

#[test]
fn the_empty_field_check_persists_nothing_and_reports_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");

    // v1 validates client-side before talking to Ventopay; the saved pair stays empty.
    let err = bridge
        .automaten_login("".to_string(), "".to_string())
        .expect_err("empty credentials are rejected");
    assert!(!err.to_string().is_empty());
    let v = view(&bridge);
    assert_eq!(v["authenticated"], false);
    assert_eq!(v["saved_username"], "");
}

#[test]
fn a_failed_sign_in_keeps_the_saved_pair_for_prefill() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");

    // §3.5/§3.6 parity: credentials are saved before validation, so a rejected attempt is read
    // back into the form.
    let _ = bridge.automaten_login("kantine".to_string(), "geheim".to_string());
    let v = view(&bridge);
    assert_eq!(v["saved_username"], "kantine");
    assert_eq!(v["saved_password"], "geheim");
    assert_eq!(
        v["authenticated"], false,
        "the fake platform has no Ventopay session"
    );
}
