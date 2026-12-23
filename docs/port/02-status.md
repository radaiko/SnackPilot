# Port status

## What runs

| Target | State |
| --- | --- |
| Rust bridge (`src/ui-cmp/bridge`) | green — 25 tests over login, menus, orders, billing, settings, appearance, automaten login, notifications |
| Desktop (Compose/JVM) | green — `:shared:desktopTest`, 49 tests over all nine screens |
| iOS (Kotlin/Native + Swift host) | build, install, launch green; Maestro flow 68 steps from a clean Keychain through every screen, including the real CoreLocation flow |
| Android (Kotlin/JVM + JNI bridge) | build, install, launch green on VM 114 emulator `ci34` (Android 14 x86_64); Maestro flow 22/22 on `2c29f75`; full flow `maestro/full.yaml` green at `ae68b97` including real Play Services location/geofence (saved company location + remove action); credentials in Android Keystore since `f960c2d` — login then force-stop + relaunch restores the Menüplan on the emulator; manual check of menus, orders, billing, settings and notifications passed |

## iOS

`ios_bootstrap` (repo shim `src/ui/ios/bootstrap.sh` under `~/hermes/dev/cmp-ios`) does: Rust archive
for `aarch64-apple-ios-sim` into `bridge/target-mac` (the sandbox and the Mac share this tree, so a
shared `target/` mixed Linux and Mach-O artefacts and cargo called a cross-platform build "fresh");
uniffi C header → cinterop `bridgeffi`; `:shared:linkDebugFrameworkIosSimulatorArm64`; xcodegen;
xcodebuild pinned to the leased device and `ARCHS=arm64`.

Kotlin/Native cannot use the JVM UniFFI bindings, so `BridgeFfi.kt` speaks the C ABI directly. A
top-level `String` is a `RustBuffer` of plain UTF-8 (verified against `uniffi_core` sources), and
the C ABI exposes **no** `object_free`, so the handle lives for the process.

Two link facts worth keeping: `linkerOpts` on a *static* Kotlin framework does not pull an archive
in (`--archive` stays out of the framework; undefined symbols appear at app link), and
`generic/platform=iOS Simulator` picks x86_64, which cannot link an arm64-only framework. The Rust
archive therefore goes into the app's `OTHER_LDFLAGS`.

## Screens

| Screen | State |
| --- | --- |
| Kantine login (`04-ui-ux.md` §3.5) | ported; Maestro drives the cold start on iOS — empty-save alert, demo credentials, transition to the plan |
| Menüs (`03-features/menus.md`) | ported; model-backed, tap toggles, floating FAB per §3.1/§6.4 |
| Tab bar (§2) | ported; iOS glass pill with icons + active dot, Android material bar with labels |
| Bestellungen (§3.2) | ported; segments with counts, model-built confirm banner, cards, cancel dialog with the cutoff and single-flight guard |
| Abrechnung (§3.3) | ported; month chips, source chips, summary bar with the subsidised-gate, `BillCard` with Gourmet item rows and the Ventopay restaurant line |
| Automaten login (§3.6) | ported on the Kantine form's layout: title, subtitle, fixed session line and success copy are v1's; backed by the Ventopay model methods |
| Einstellungen (§3.4) | ported; four rows with model-built hints, Darstellung, Datenschutz dialog with v1's exact copy |
| Darstellung (`01-screen-map.md` §7) | ported from the shipping app, not the RN accent screen: theme row, both preset lists, and the app paints the resolved model palette |
| Benachrichtigungen (§3.8) | ported: reminder switch + 12 time chips, location set/remove, log's three states with send/discard, model alerts as dialogs. Android background hint is gated on `isAndroidPlatform()`. Location uses real CoreLocation on iOS (simulator: Always + seeded fix, saved location, geofence armed/remove shown) and real Play Services on Android (emulator: seeded fix, saved company location, geofence armed, remove shown). Opening system settings uses the host URL callback on iOS; Android remains inert. Updates is dropped in v2. |

The login form's back affordance returns to Einstellungen when pushed from it, and is inert at the app root.

## iOS — works end to end

Builds, installs, launches, logs in, renders the plan, and accepts a tap. Verified on the leased
iPhone 17 simulator:

- each FFI call succeeds repeatedly (5 consecutive `menus_json` calls, no crash);
- the demo login runs its full flow (`busy` → `gourmet_logged_in` → `demo_ventopay` → `menus` →
  `orders` → `billing_loaded` → `busy_off`), i.e. the network path works;
- the screen shows Menüplan with 7 weekday chips from Mo 14, three Menüs at 6,00 € plus Suppe &
  Salat and allergens;
- the Maestro flow `src/ui-cmp/maestro/ios-menus.yaml` passes from a cold start: login screen with
  the v1 copy, an empty save answering `Bitte Benutzername und Passwort eingeben`, typing
  `demo` / `demo1234!`, the transition to Menüplan, no action bar while nothing is pending, then
  the tap leaves "Vorgemerkt" and "Bestellen (1)" — the label is the model's `fab_label`.
- the flow's company-location step runs through real CoreLocation on a simulator granted
  `location-always` with a seeded fix: the model's permission check, one-shot fix, saved company
  location and geofence call all run; region monitoring itself is device-only, so either the
  "Gespeichert" or "nicht aktiv" alert is accepted. The flow starts from a clean Keychain
  (`simctl keychain reset` in the bootstrap shim); Keychain restore across relaunch was verified
  separately with the 72-step run and the Android emulator equivalent.
- simulator builds are ad-hoc signed (`CODE_SIGNING_ALLOWED[sdk=iphonesimulator*]=YES`,
  identity `-`). Without it `SecItemAdd` fails with errSecMissingEntitlement and the model's
  persist-before-validate login fails; no entitlements file is needed.
- `BridgeFfi.checkStatus` decodes the UniFFI error buffer's length-prefixed reason and frees it,
  so failures read `bridge error: credential storage failed: …` instead of a bare status 1.

### The defect that took the day

The first C-ABI design passed the bridge as an object handle. The first call after construction
worked and the second one died inside the model's state mutex with a faulting address that was
UTF-16 text — a use-after-free: a raw pointer held in Kotlin does not keep the Rust `Arc` alive.
`BridgeFfi` now calls UniFFI **free functions** and the instance lives in the bridge behind a
`OnceLock`, so no caller owns a lifetime. The object API stays for the JVM bindings.

Bisection steps that paid off, in case this repeats: print before/after the FFI call (a segfault
leaves only the last line), call the network-free method twice in a row to see whether the crash
depends on login at all, and cross-check with the shipping gpui app on the same simulator to clear
the platform.


## Android

Snapshot transfer and nested builds are in place via ops's authenticated helper
(`--subdir src/ui-cmp`). Location/geofence now uses Play Services
(`com.google.android.gms:play-services-location:21.3.0`, approved by the owner): the host asks
for fine then background location, fetches a high-accuracy fix through
FusedLocationProviderClient, registers the 500 m geofence and a receiver forwards enter/exit to
the model's bridge event. WorkManager (`androidx.work:work-runtime-ktx:2.10.0`, approved) schedules
a 15-minute periodic background check re-armed on launch and boot; the worker and a geofence
receiver in a fresh process build a headless bridge over the same storage and run the model's
background checks / Enter-Exit handling. Emulator validation covers launch/build and the full
flow; WorkManager execution and a boot/geofence broadcast while the process is dead remain to be
exercised on a device.

Notification taps: both hosts store a tapped notification's `screen` in the bridge
(`snackpilot.screen` intent extra on Android, `didReceive` on iOS); the Compose loop drains it,
routes it through the model's `open_screen` and selects the mapped tab. Covered by a Rust bridge
test; the Android host intent size is covered by a compile, a runtime tap remains a device test.

## Not done

- `FakePlatform` in the bridge: **Android** credentials, notifications and location are real
  (`HostPlatform`: Keystore-backed credential slots, notification channels/alarm/permission
  mirroring the shipping service, Play Services location/geofence; capabilities.notifications
  true). Mail composer and app settings use Android intents (validated at build level; sending
  the log opens `mailto:`); analytics events are sent anonymously to the shipping self-hosted
  Aptabase endpoint (direct `HttpURLConnection`, fire-and-forget, no dependency); android
  launcher icons and label come from the shipping resources. **iOS** has a size-checked C host
  table (`HostBridge.swift`): Keychain credentials (service `app:no-auth`), notification
  authorisation through `UNUserNotificationCenter`, CoreLocation permission, one-shot fix,
  company geofence and enter/exit callback, BGTaskScheduler background refresh, mailto
  composition, app-settings URL, and anonymous Aptabase analytics (`URLSession`,
  fire-and-forget); the iOS asset catalog including alternate accent icons is included.
  `set_app_icon` stays unused because the model never calls it.
- Android: punch-hole / cutout geometry (the emulator has no hole punch; the safeDrawing +
  `LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS` path is only structurally in place) and other emulator
  configurations.
- Credential persistence: Android is done (verified on the emulator: login → force-stop →
  relaunch → Menüplan); iOS is done through the Keychain callback (verified on the simulator:
  relaunch restores the session and the flow's sign-out/login round trip passes).
- Platform validation gaps: geofence enter/exit delivery on physical devices (emulators/simulator
  only exercise registration), live-network login/flows (all demo flows are offline), and
  runtime proof of notification taps, periodic WorkManager ticks and Aptabase delivery.
  Android emulator `maestro/full.yaml` passed all 40 steps on the build with analytics, icons
  and tap routing; iOS simulator bootstrap built with the host table and asset catalog and
  `ios-menus.yaml` completed all 68 actions (one earlier run was flaky after tapping a settings
  back button; the rerun passed).
- The final swap: the shipping gpui app in `src/ui`, the bundle/package id and the generated
  projects are untouched.

## Physical device install (iOS)

- Project: `src/ui-cmp/iosApp/CmpApp.xcodeproj`; bundle id `dev.radaiko.gourmetclient.cmp`
  (installs beside the shipping app). Automatic signing uses team `555V4MNLK3`; the owner's
  Apple ID must be signed in under Xcode → Settings → Accounts.
- The Mac-side device shim is `/Users/radaiko/hermes/dev/cmp-ios-device/src/ui/ios/bootstrap.sh`
  (outside the repository). It defaults to the physical target, builds the iosArm64 Release
  framework and Rust archive, runs `xcodebuild -allowProvisioningUpdates`, then installs and
  launches on device `00008150-000E2DDA1A40401C` through `xcrun devicectl`. The Xcode project
  must open once on the Mac and automatic signing must have a valid profile; the phone must be
  connected, trusted, unlocked and in Developer Mode.
- Agent invocation: `ios_bootstrap(repo="cmp-ios-device")`. With the owner's explicit
  permission for SnackPilot, bootstrap `i20261215192753` built Release, installed and launched
  `dev.radaiko.gourmetclient.cmp` on the physical iPhone 17 Pro; a screenshot captured through
  `physical-devices` confirmed the running settings screen (`Kantine-Zugangsdaten`). Keep the
  unlock/connected/Developer Mode preconditions; the permission is limited to SnackPilot.
