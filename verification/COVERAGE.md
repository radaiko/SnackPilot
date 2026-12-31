# Coverage report — SnackPilot Compose port

Evaluated at commit `81aab67c4ccd4ae1f4991d84a2bc406da19868a8` (clean, pushed) with
`reqverify` `feat/device-gateway-driver` at `b56fe87`:

```sh
PYTHONPATH=~/dev/reqverify/src python3 -m reqverify report \
  --root . --commit 81aab67c4ccd4ae1f4991d84a2bc406da19868a8
```

Only records of that commit count; a pass from another revision cannot verify it.
The tool reports **7 of 66 requirements verified**, statuses: `error=11, failed=1,
not_applicable=27, simulator_emulator_passed=1, tagged_not_executed=5,
unclassified=6, unit_passed=15`.

## What the evidence is

- **Unit layer** — ran on `81aab67`: `cargo test --workspace --all-targets --all-features`
  in `src/core`, `cargo test -p snackpilot-model` in `src/ui`, `cargo test` in
  `src/ui-cmp/bridge`; all three exited 0. 425 passing Rust tests (223 + 169 + 33).
  224 tagged test functions map to 249 requirement-tagged unit records; 201 untagged
  tests are not evidence. Test ids were matched by unique test-name suffix (no
  short-name collisions); the Kotlin `desktopTest` suite has no `@req` tags and was not
  run (no JVM/Gradle on the dev VM).
- **Simulator layer** — `gate-ios-menus` and `ntf-05-reminder-permission-gate` passed on
  the iOS simulator with build `mac:2fd19e48-87b1-4350-af1c-eeb56f0c7cd2` of `81aab67`
  (run records `simulator-gate-ios-menus-ios-sim-81aab67-bf3c7e06` and
  `simulator-ntf-05-reminder-permission-gate-ios-sim-81aab67-2c4f3318`). Their flows
  assert the rendered German labels, navigation, demo login, empty-form alert,
  category selection, billing demo data, settings rows, appearance picker, privacy
  dialog, notification settings sections/log, a foreground company-location alert and
  the reminder-permission denial path.
- **Emulator layer** — the Android debug APK was built from `81aab67` on `android-vm`
  (`android-vm:b20261222080805`), but the emulator gateway reports a successful `app
  install` while `app list` lacks `dev.radaiko.gourmetclient.cmp`; the journey records
  `error` with an `environment` assertion before any flow runs. A macOS-built APK
  (`mac:cfd6d948-1ec0-42fa-8f81-fdd4fd423820`) installed and launched on the allowlisted
  OnePlus 8T, but its screen was locked; no UI observation was possible and the device
  gateway cannot run Maestro flows on it. **No Android rendered evidence exists.**
- **Release layer** — `REQ-NTF-07` failed at `81aab67`: the source Info.plist check
  reports `UIBackgroundModes` `[location, fetch]` (spec `["fetch"]`),
  `BGTaskSchedulerPermittedIdentifiers` `dev.radaiko.gourmetclient.sync` (spec
  `dev.radaiko.gourmetclient.menu-refresh`), interim bundle id `…cmp`, missing
  `ITSAppUsesNonExemptEncryption` and scene manifest. This is a source/spec conflict,
  not packaged-artifact evidence.
- **Physical-device layer** — no records. Background refresh, geofence enter/exit,
  notification delivery and tap routing cannot be established on a simulator.

## Requirement matrix (commit `81aab67`)

`error` = environment/infrastructure failure that blocked the layer; it is not a
product failure but prevents verification. `failed` = a product assertion/check failed.
Rows omitted: the 27 `not_applicable` waivers listed in `verification.yaml` (still
pending owner confirmation).

| Requirement | Status | Verified | Required layers | Passed | Failed/Error | Missing |
| --- | --- | --- | --- | --- | --- | --- |
| REQ-NTF-01 | unit_passed | yes | unit | unit | — | — |
| REQ-NTF-02 | unit_passed | yes | unit | unit | — | — |
| REQ-NTF-03 | unit_passed | yes | unit | unit | — | — |
| REQ-NTF-04 | unit_passed | yes | unit | unit | — | — |
| REQ-NTF-05 | simulator_emulator_passed | no | unit, simulator, emulator | unit, simulator | — | emulator |
| REQ-NTF-06 | unit_passed | no | unit, physical-device | unit | — | physical-device |
| REQ-NTF-07 | failed | no | release | — | release | release |
| REQ-NTF-08 | unit_passed | no | unit, simulator, emulator | unit | — | simulator, emulator |
| REQ-NTF-09 | tagged_not_executed | no | unit, simulator, physical-device | — | — | unit, simulator, physical-device |
| REQ-NTF-10 | unit_passed | no | unit, physical-device | unit | — | physical-device |
| REQ-NTF-11 | tagged_not_executed | no | unit, emulator | — | — | unit, emulator |
| REQ-NTF-12 | tagged_not_executed | no | unit, emulator | — | — | unit, emulator |
| REQ-NTF-13 | unit_passed | yes | unit | unit | — | — |
| REQ-NTF-14 | tagged_not_executed | no | unit, simulator, emulator | — | — | unit, simulator, emulator |
| REQ-PLT-01 | unit_passed | no | unit, simulator, emulator | unit | — | simulator, emulator |
| REQ-PLT-02 | unit_passed | no | unit, simulator, emulator | unit | — | simulator, emulator |
| REQ-PLT-03 | unit_passed | no | unit, simulator, emulator, physical-device | unit | — | simulator, emulator, physical-device |
| REQ-PLT-04 | unit_passed | yes | unit | unit | — | — |
| REQ-PLT-05 | tagged_not_executed | no | unit, simulator, emulator | — | — | unit, simulator, emulator |
| REQ-PLT-06 | unit_passed | no | unit, simulator, emulator | unit | — | simulator, emulator |
| REQ-SCR-01 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-02 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-03 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-04 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-05 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-06 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-07 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-SCR-08 | error | no | unit, simulator, emulator, physical-device | unit, simulator | emulator | emulator, physical-device |
| REQ-SCR-09 | unit_passed | no | unit, simulator, emulator | unit | — | simulator, emulator |
| REQ-UI-04 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-UI-05 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-UI-06 | error | no | unit, simulator, emulator | unit, simulator | emulator | emulator |
| REQ-UI-08 | unit_passed | yes | unit | unit | — | — |
| REQ-UI-10 | unclassified | no | — | — | — | — |
| REQ-UI-11 | unclassified | no | — | — | — | — |
| REQ-UI-12 | unclassified | no | — | — | — | — |
| REQ-UI-13 | unclassified | no | — | — | — | — |
| REQ-UI-15 | unclassified | no | — | — | — | — |
| REQ-DST-04 | unclassified | no | — | — | — | — |

At `81aab67` the six `unclassified` rows were referenced by `@req` tags but existed
only in unarchived change deltas, not in the old `openspec/specs/` inventory. The
requirement source is now `docs/requirements/requirements.yaml` (all 72 IDs); this
matrix is the historical snapshot and its classifications are unchanged.

## What "verified" does and does not mean here

The seven verified requirements (`REQ-NTF-01..04`, `REQ-NTF-13`, `REQ-PLT-04`,
`REQ-UI-08`) require only the `unit` layer; they are verified by tagged Rust tests at
`81aab67`. They do not cover rendered screens or OS integration.

The broad gate flows tag eleven IDs (`REQ-SCR-01..08`, `REQ-UI-04..06`) but exercise a
single happy-path walkthrough: no real Kantine/Ventopay authentication, no live
scraping or ordering/cancellation, no error states beyond the empty login form, no
desktop layout, no OS background refresh, geofence enter/exit, notification delivery or
tap routing. A passing simulator record for those IDs therefore covers only the
asserted steps in the flow, not every scenario in the requirement. `REQ-NTF-05`'s
simulator pass covers the denial path only; the permission-granted and Android
notification-channel paths are unproven.

## Known blockers and gaps

1. **Android emulator install no-op** (`android-vm:ci34/ci35`): gateway `app install`
   returns success but the package is absent; `launch` reports no launcher activity.
   Tracked in https://github.com/radaiko/reqverify/issues/6. This blocks every
   `emulator` layer and all Android UI/scenario verification. `reqverify` now records
   this as an `error` with the package listing and releases the lease.
2. **Physical iOS device offline**: `physical-device` evidence for `REQ-NTF-06`,
   `-09`, `-10`, `REQ-SCR-08`, `REQ-PLT-03` is absent. The allowlisted OnePlus 8T needs
   to be unlocked for device observation; the gateway cannot run Maestro flows on it.
3. **`REQ-NTF-07` source/spec conflict**: the source Info.plist uses `.sync` background
   id, `location` in `UIBackgroundModes` and interim bundle id; owner/spec reconciliation
   and packaged-release inspection are needed.
4. **Missing implementations**: `REQ-PLT-05` (nothing calls `set_app_icon`) and
   `REQ-NTF-14` (no Einstellungen → Diagnose row / `Hintergrund-Sync` control).
5. **Unapproved waivers**: the 27 `not_applicable` entries are manifest classifications,
   not owner decisions. They must be confirmed or removed.
6. **Kotlin `desktopTest`** has no `@req` tags and cannot run on this VM (no JVM/Gradle).
7. **Scenario granularity**: requirement-level tags on whole flows overstate coverage;
   the matrix is a layer verdict, not per-scenario acceptance.

## Tooling notes

`reqverify` reports `error` separately from `failed`; a later passing run of the same
layer on the same commit supersedes an earlier environment error, while a failed
assertion stays failed. `check --commit <sha>` fails while any in-scope requirement is
not verified at that commit. The gateway driver verifies installs via `app list`,
retries Maestro startup timeouts (`options.retries`, default 1), and classifies
infrastructure symptoms as environment errors (see `reqverify`
`docs/backends/device-gateway.md`).
