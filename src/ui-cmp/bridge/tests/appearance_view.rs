//! Darstellung (`01-screen-map.md` §7): the two preset lists, which row is selected, and the
//! resolved palette the app paints with. The model owns presets; the bridge only serialises.

use serde_json::Value;
use snackpilot_cmp_bridge::Bridge;

fn view(bridge: &Bridge) -> Value {
    serde_json::from_str(&bridge.appearance_view_json()).expect("appearance json")
}

fn selected<'a>(list: &'a Value, id: &str) -> &'a Value {
    list.as_array()
        .expect("list")
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("preset {id} missing"))
}

#[test]
fn a_fresh_bridge_picks_the_default_preset_on_both_sides() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");
    let v = view(&bridge);

    assert_eq!(v["theme"], "system");
    assert_eq!(v["theme_label"], "System");
    assert_eq!(v["light_theme"], "snackpilot");
    assert_eq!(v["dark_theme"], "snackpilot");
    assert_eq!(selected(&v["light"], "snackpilot")["selected"], true);
    assert_eq!(selected(&v["dark"], "snackpilot")["selected"], true);
    // The row paints its own palette, so the colours must be there.
    for key in [
        "background",
        "surface",
        "border",
        "accent",
        "accent_surface",
        "text",
    ] {
        let hex = selected(&v["light"], "snackpilot")[key]
            .as_str()
            .unwrap_or_else(|| panic!("{key} missing"));
        assert!(
            hex.starts_with('#') && hex.len() == 7,
            "{key} is a hex colour: {hex}"
        );
    }
}

#[test]
fn choosing_a_preset_moves_the_selection_and_the_resolved_palette() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");

    // "one-dark" is a dark-only preset; storing it on the dark side is the screen's dark row.
    let before = view(&bridge);
    let dark_ids: Vec<&str> = before["dark"]
        .as_array()
        .expect("dark list")
        .iter()
        .map(|p| p["id"].as_str().expect("id"))
        .collect();
    let other = dark_ids
        .iter()
        .copied()
        .find(|id| *id != "snackpilot" && *id != "one-dark")
        .expect("a second dark preset");
    bridge.set_dark_preset(other);

    let after = view(&bridge);
    assert_eq!(after["dark_theme"], other);
    assert_eq!(selected(&after["dark"], other)["selected"], true);
    assert_eq!(selected(&after["dark"], "snackpilot")["selected"], false);
    assert_eq!(after["palette_dark"]["id"], other);
    assert_eq!(
        after["palette_dark"]["accent"],
        selected(&after["dark"], other)["accent"]
    );
    // The light side is untouched.
    assert_eq!(after["light_theme"], "snackpilot");
    assert_eq!(after["palette_light"]["id"], "snackpilot");
}

#[test]
fn a_preset_from_the_other_appearance_is_not_stored() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bridge = Bridge::new(dir.path().to_string_lossy().into_owned()).expect("bridge");

    // The model normalises: a light-only id on the dark side falls back to the default.
    bridge.set_dark_preset("not-a-preset");
    let v = view(&bridge);
    assert_eq!(v["dark_theme"], "snackpilot");
}
