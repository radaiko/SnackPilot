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
