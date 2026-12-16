//! Abrechnung (`04-ui-ux.md` §3.3): the shape the shell depends on, exercised against the demo
//! store, which seeds four months of Gourmet bills and Ventopay transactions.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn bridge() -> (tempfile::TempDir, std::sync::Arc<Bridge>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");
    (dir, bridge)
}

fn demo() -> (tempfile::TempDir, std::sync::Arc<Bridge>) {
    let (dir, bridge) = bridge();
    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("demo login never fails");
    (dir, bridge)
}

fn view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.billing_view_json()).expect("billing json")
}

#[test]
fn the_view_carries_every_field_the_shell_renders() {
    let (_dir, bridge) = demo();
    let v = view(&bridge);

    for key in [
        "authenticated",
        "loading",
        "months",
        "selected_offset",
        "source",
        "gesamt_label",
        "belege",
        "zuschuss_label",
        "show_zuschuss",
        "entries",
    ] {
        assert!(v.get(key).is_some(), "missing {key} in {v}");
    }
    assert_eq!(v["source"], "alle", "the picker starts on Alle");

    // The demo store seeds the current month and the three before it (§3.3 item 1).
    let months = v["months"].as_array().expect("months");
    assert!(months.len() >= 3, "months: {v}");
    assert!(
        months[0]["label"].is_string(),
        "the chips carry de-AT labels"
    );

    // Every card carries a date line, a time, a source badge and a formatted amount.
    let entries = v["entries"].as_array().expect("entries");
    assert!(!entries.is_empty(), "demo billing must arrive: {v}");
    for entry in entries {
        for key in ["id", "date_label", "time_label", "source", "amount_label"] {
            assert!(entry.get(key).is_some(), "missing {key} in {entry}");
        }
        assert!(entry["amount_label"].as_str().unwrap().contains('€'));
    }

    // Every offered month has its own cached page so the carousel paints while swiping.
    let pages = v["pages"].as_array().expect("pages");
    assert_eq!(pages.len(), months.len(), "one page per offered month");
    for page in pages {
        for key in [
            "offset",
            "gesamt_label",
            "belege",
            "zuschuss_label",
            "show_zuschuss",
            "entries",
        ] {
            assert!(page.get(key).is_some(), "missing page {key} in {page}");
        }
    }
    let selected_page = pages
        .iter()
        .find(|p| p["offset"] == v["selected_offset"])
        .expect("the selected month has a page");
    assert_eq!(
        selected_page["entries"].as_array().unwrap().len(),
        entries.len(),
        "the selected page matches the top-level view"
    );
}

#[test]
fn the_source_filter_round_trips_through_the_model() {
    let (_dir, bridge) = demo();

    for (sent, expected) in [
        ("kantine", "kantine"),
        ("automaten", "automaten"),
        ("alle", "alle"),
    ] {
        bridge.set_billing_source_filter(sent);
        assert_eq!(view(&bridge)["source"], expected);
    }
}

#[test]
fn the_subsidy_column_follows_the_filter() {
    let (_dir, bridge) = demo();

    // §3.3: Zuschuss is shown while Gourmet is in the filter and the month has a subsidy…
    bridge.set_billing_source_filter("alle");
    let all = view(&bridge);
    assert_eq!(all["show_zuschuss"], true, "demo seeds a subsidy: {all}");

    // …and is gone with Automaten selected, regardless of the amount.
    bridge.set_billing_source_filter("automaten");
    let automaten = view(&bridge);
    assert_eq!(automaten["show_zuschuss"], false);
    assert!(
        automaten["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["source"] == "Automaten"),
        "filtering to Automaten drops the Kantine bills"
    );
}

#[test]
fn a_month_that_does_not_exist_is_refused_without_panicking() {
    let (_dir, bridge) = demo();

    bridge.select_billing_month(2);
    let v = view(&bridge);
    assert!(v["selected_offset"].is_number());
}

#[test]
fn refreshing_billing_never_signs_the_session_out() {
    let (_dir, bridge) = demo();

    // §3.3 refresh runs on every focus of the tab. Whatever the store answers, the session the
    // user just created has to survive it.
    bridge.reload_billing_view();

    let login: Value = serde_json::from_str(&bridge.login_view_json()).expect("login json");
    assert_eq!(
        login["authenticated"], true,
        "the billing refresh must not end the session: {login}"
    );
    let v = view(&bridge);
    assert_eq!(v["authenticated"], true, "and billing still renders: {v}");
}
