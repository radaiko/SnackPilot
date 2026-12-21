#!/usr/bin/env python3
"""Checks the port's generated iOS Info.plist against REQ-NTF-07.

Reads the plist that xcodegen writes from the `info:` block of `project.yml`
(src/ui-cmp/iosApp/Info.plist) and compares its keys with the requirement:
UIBackgroundModes == ["fetch"], BGTaskSchedulerPermittedIdentifiers containing the
menu-refresh identifier of REQ-NTF-06, the shipping bundle id, the display name,
the location purpose strings, ITSAppUsesNonExemptEncryption false, the scene
manifest and the launch screen. Prints the value of every checked key and every
mismatch; exits 1 when any check fails.
"""
from __future__ import annotations

import plistlib
import sys
from pathlib import Path

MENU_REFRESH_ID = "dev.radaiko.gourmetclient.menu-refresh"
SHIPPING_BUNDLE_ID = "dev.radaiko.gourmetclient"
DISPLAY_NAME = "SnackPilot"
PURPOSE_STRINGS = {
    "NSLocationWhenInUseUsageDescription": "SnackPilot nutzt deinen Standort, um deinen Firmenstandort zu speichern.",
    "NSLocationAlwaysAndWhenInUseUsageDescription": "SnackPilot nutzt deinen Standort, um dich an Bestellungen zu erinnern, wenn du im Büro bist.",
}


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check-ios-info-plist.py <Info.plist>", file=sys.stderr)
        return 2
    path = Path(sys.argv[1])
    if not path.exists():
        print(f"MISSING: {path}", file=sys.stderr)
        return 2
    plist = plistlib.loads(path.read_bytes())
    mismatches: list[str] = []

    def expect(key: str, actual, wanted) -> None:
        print(f"{key} = {actual!r} (wanted {wanted!r})")
        if actual != wanted:
            mismatches.append(f"{key}: {actual!r} != {wanted!r}")

    expect("UIBackgroundModes", plist.get("UIBackgroundModes"), ["fetch"])
    permitted = plist.get("BGTaskSchedulerPermittedIdentifiers", [])
    print(f"BGTaskSchedulerPermittedIdentifiers = {permitted!r} (wanted [{MENU_REFRESH_ID!r}])")
    if permitted != [MENU_REFRESH_ID]:
        mismatches.append(
            f"BGTaskSchedulerPermittedIdentifiers: {permitted!r} != {[MENU_REFRESH_ID]!r}"
        )
    bundle_id = plist.get("CFBundleIdentifier")
    print(f"CFBundleIdentifier = {bundle_id!r} (wanted {SHIPPING_BUNDLE_ID!r})")
    if bundle_id != SHIPPING_BUNDLE_ID:
        mismatches.append(f"CFBundleIdentifier: {bundle_id!r} != {SHIPPING_BUNDLE_ID!r}")
    expect("CFBundleDisplayName", plist.get("CFBundleDisplayName"), DISPLAY_NAME)
    for key, wanted in PURPOSE_STRINGS.items():
        expect(key, plist.get(key), wanted)
    expect("ITSAppUsesNonExemptEncryption", plist.get("ITSAppUsesNonExemptEncryption"), False)
    scene = plist.get("UIApplicationSceneManifest")
    print(f"UIApplicationSceneManifest = {'present' if scene else 'absent'}")
    if not scene:
        mismatches.append("UIApplicationSceneManifest: absent")
    print(f"UILaunchScreen = {'present' if 'UILaunchScreen' in plist else 'absent'}")
    if "UILaunchScreen" not in plist and "UILaunchStoryboardName" not in plist:
        mismatches.append("UILaunchScreen: absent")

    if mismatches:
        print("\nMISMATCHES:")
        for line in mismatches:
            print(f"  - {line}")
        return 1
    print("\nOK: the Info.plist satisfies REQ-NTF-07.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
