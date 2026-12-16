//! The port's contract with the model, exercised the way a shell uses it: demo login, read the
//! menus view, select a day, toggle a dish, submit. Everything runs offline through the core's
//! demo backend, so this is a real flow, not a mock.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn bridge() -> (tempfile::TempDir, std::sync::Arc<Bridge>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");
    (dir, bridge)
}

fn view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.menus_json()).expect("menus json")
}

#[test]
/// @req REQ-SCR-02
fn cutoff_cancellation_surfaces_error_and_preserves_order() {
    use snackpilot_core::domain::OrderedMenu;
    use snackpilot_core::storage::{cache, FileKv};

    let dir = tempfile::tempdir().unwrap();
    let order = OrderedMenu {
        position_id: "past-position".into(),
        eating_cycle_id: "past-cycle".into(),
        date_epoch_ms: 1_577_880_000_000,
        title: "Menu".into(),
        subtitle: "Dish".into(),
        approved: false,
    };
    cache::save_orders(&FileKv::new(dir.path().to_path_buf()), &[order]).unwrap();
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).unwrap();
    let before: Value = serde_json::from_str(&bridge.orders_view_json()).unwrap();
    assert_eq!(before["past"][0]["cutoff"], true);

    bridge.cancel_order("past-position");

    let after: Value = serde_json::from_str(&bridge.orders_view_json()).unwrap();
    assert_eq!(
        after["error"],
        "Bestellung für heute geschlossen (Bestellschluss 9:00)"
    );
    assert_eq!(after["past"], before["past"]);
    assert!(after["cancelling"].is_null());
}

#[test]
/// @req REQ-SCR-02
fn unknown_cancellation_surfaces_failure() {
    let (_dir, bridge) = bridge();
    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .unwrap();
    bridge.cancel_order("missing-position");
    let v: Value = serde_json::from_str(&bridge.orders_view_json()).unwrap();
    assert!(!v["error"].is_null());
}

#[test]
fn demo_login_fills_the_menu_snapshot() {
    let (_dir, bridge) = bridge();
    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("demo login never fails");

    let v = view(&bridge);
    assert_eq!(
        v["demo_mode"], true,
        "magic credentials switch on demo mode"
    );

    let items = v["items"].as_array().expect("items");
    assert!(!items.is_empty(), "demo menus must arrive after login");
    // The core owns the display strings; the shell prints them verbatim.
    assert!(items.iter().any(|i| i["category"] == "Menu1"));
    assert!(items.iter().any(|i| i["category_label"] == "MENÜ I"));
    assert!(
        v["available_dates"].as_array().expect("dates").len() >= 5,
        "a demo week, not a single day"
    );
    assert_eq!(v["loaded"], true);
    assert_eq!(v["busy"], false, "login leaves the busy flag clear");
    assert!(v["error"].is_null());
}

#[test]
fn toggling_a_dish_marks_it_pending_and_submit_clears_it() {
    let (_dir, bridge) = bridge();
    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("login");

    let v = view(&bridge);
    // Ordering today is past the 09:00 cutoff; a later demo day is still orderable, which is
    // what the core decides and what the shell must not second-guess.
    let last_day = v["available_dates"]
        .as_array()
        .expect("dates")
        .last()
        .and_then(|d| d.as_str())
        .expect("a last day")
        .to_string();
    let item = v["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["day"] == last_day.as_str())
        .expect("a dish on the last day");
    let id = item["id"].as_str().expect("id").to_string();
    let day = item["day"].as_str().expect("day").to_string();

    bridge.select_day(day.clone());
    bridge.toggle(id.clone(), day.clone()).expect("toggle");

    let pending = view(&bridge);
    assert_eq!(pending["selected_day"], day.as_str());
    assert_eq!(
        pending["pending_count"], 1,
        "exactly the toggled dish is pending"
    );
    let toggled = pending["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["id"] == id.as_str())
        .expect("dish still listed");
    assert_eq!(toggled["pending"], true, "the toggled dish is pending");
    assert_eq!(
        pending["cutoff_selected"], false,
        "a demo weekday is orderable"
    );
    assert_eq!(
        pending["fab_label"], "Bestellen (1)",
        "the action label counts new orders (03-features/menus.md §6.4)"
    );

    bridge.submit().expect("submit");
    let after = view(&bridge);
    assert_eq!(
        after["pending_count"], 0,
        "a successful submit leaves nothing pending"
    );
}

/// @req REQ-SCR-01
#[test]
fn queued_cancellation_is_visible_and_can_be_removed() {
    let (_dir, bridge) = bridge();
    bridge.login("demo".into(), "demo1234!".into()).unwrap();
    let initial = view(&bridge);
    let day = initial["available_dates"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let item = initial["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["day"] == day.as_str())
        .unwrap();
    let id = item["id"].as_str().unwrap().to_string();
    bridge.select_day(day.clone());
    bridge.toggle(id.clone(), day.clone()).unwrap();
    bridge.submit().unwrap();
    bridge.toggle(id.clone(), day.clone()).unwrap();
    let pending = view(&bridge);
    let item = pending["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str() && i["day"] == day.as_str())
        .unwrap();
    assert_eq!(item["pending"], true);
    bridge.toggle(id.clone(), day.clone()).unwrap();
    let after = view(&bridge);
    let item = after["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str() && i["day"] == day.as_str())
        .unwrap();
    assert_eq!(item["pending"], false);
}

#[test]
fn toggling_an_unknown_dish_is_an_error_not_a_silent_no_op() {
    let (_dir, bridge) = bridge();
    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("login");

    let err = bridge
        .toggle("does-not-exist".to_string(), "2026-12-14".to_string())
        .expect_err("unknown id must fail");
    assert!(err.to_string().contains("does-not-exist"));
}

/// `04-ui-ux.md` §3.5: the form opens from stored credentials, a save writes them before the
/// login is validated, and a successful session reports the user it belongs to.
#[test]
fn the_login_view_tracks_the_session_and_the_saved_pair() {
    let (_dir, bridge) = bridge();

    let fresh: serde_json::Value =
        serde_json::from_str(&bridge.login_view_json()).expect("login view is JSON");
    assert_eq!(fresh["authenticated"], false);
    assert_eq!(fresh["saved_username"], "");
    assert_eq!(fresh["saved_password"], "");

    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("demo login never fails");

    let after: serde_json::Value =
        serde_json::from_str(&bridge.login_view_json()).expect("login view is JSON");
    assert_eq!(after["authenticated"], true);
    assert_eq!(
        after["username"], "Demo User",
        "the screen shows the account's own name, not the typed username"
    );
    assert_eq!(after["demo_mode"], true);
    assert_eq!(
        after["saved_username"], "demo",
        "the pair is persisted, so the form re-opens filled in"
    );
    assert_eq!(after["saved_password"], "demo1234!");
    assert_eq!(after["error_text"], serde_json::Value::Null);

    bridge.logout();

    let out: serde_json::Value =
        serde_json::from_str(&bridge.login_view_json()).expect("login view is JSON");
    assert_eq!(out["authenticated"], false, "logout ends the session");
    assert_eq!(
        out["saved_username"], "demo",
        "v1 keeps the credentials across a logout"
    );
}

/// `04-ui-ux.md` §3.2: the Bestellungen tab renders the core's split, and the confirm banner's
/// text comes from the model rather than from Kotlin.
///
/// The fake platform serves no orders, so this pins the *shape* — both lists always present, no
/// banner without unconfirmed orders, nothing marked as cancelling. Cards themselves are covered
/// by the model's own order tests and by the device flow.
#[test]
fn the_orders_view_publishes_the_split_and_the_banner() {
    let (_dir, bridge) = bridge();

    bridge
        .login("demo".to_string(), "demo1234!".to_string())
        .expect("demo login never fails");
    bridge.refresh_orders();

    let orders: serde_json::Value =
        serde_json::from_str(&bridge.orders_view_json()).expect("orders view is JSON");
    assert_eq!(orders["authenticated"], true);
    assert_eq!(orders["loading"], false);
    assert_eq!(orders["error"], serde_json::Value::Null);
    assert_eq!(orders["cancelling"], serde_json::Value::Null);
    assert!(
        orders["upcoming"].as_array().is_some() && orders["past"].as_array().is_some(),
        "both segments are always published"
    );
    assert_eq!(
        orders["unconfirmed_banner"],
        serde_json::Value::Null,
        "no unconfirmed orders, no banner"
    );

    // Both actions are callable with an empty split and must stay quiet rather than panic.
    bridge.confirm_orders();
    bridge.cancel_order("missing-position");
}
