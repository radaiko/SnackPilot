# Port plan: gpui → Compose Multiplatform

Branch `feat/cmp-port`. Nothing here replaces the shipping app until the last step; the gpui tree
(`src/ui`) keeps building untouched, so `make check` stays green throughout.

## Why port at all

Decided on evidence (see `~/hermes/dev/cmp-spike`, report in `~/hermes/dev/artifacts/spike/REPORT.md`):
a shared Compose screen builds, installs, launches and passes a Maestro flow on an iOS simulator and
on an Android emulator today. GPUI on mobile is custom-drawn pixels: no accessibility tree, so no
widget-level UI tests, and every platform service (notifications, permissions, location) needs a
Rust-side bridge. The port keeps the Rust core and gives the UI a native toolkit per platform.

## Architecture: Kotlin renders, Rust owns state

The model, not the widgets, is what must survive. `src/ui/model` is 35 files / ~5.8k lines with 167
tests encoding v1 parity (persist-before-validate, logout keeps credentials, device-local midnight,
the 200-entry log cap). Rewriting that in Kotlin throws the suite and the rules away.

So:

| Layer | Today | After |
| --- | --- | --- |
| `src/core` (scraping, parsing, cache, notify) | Rust + UniFFI 0.28 | unchanged |
| `src/ui/model` (view state, commands, parity rules) | Rust crate inside the gpui app | unchanged, exposed over UniFFI |
| screens | 28,384 lines of Rust in `src/ui/app/src/screens` (9 files) | Compose in `src/ui-cmp/compose` |
| Android host | `SnackPilotActivity.java` + 9 Kotlin services | Compose Activity + **the same** 9 Kotlin services |
| iOS host | `src/ui/ios/Host/App.swift` + embedding headers | SwiftUI + Kotlin framework |

A new facade crate (outside the Cargo workspace, path-dependency only, so no manifest change) exposes
the model to Kotlin: state snapshots + command functions, plus UniFFI callback interfaces for the
events the model already emits.

## Gate before any screen work

**UniFFI → Kotlin/Native on iOS is unproven.** Swift bindings exist
(`src/ios/SnackPilot/Generated/snackpilot_core.swift`), but a KMP shared module calls Kotlin. Two
probes run in parallel, both outside this repo:

1. `port-probe/android` — generate Kotlin bindings for Android, call a real core function through
   the JNI/NDK path, prove it on the emulator.
2. `port-probe/ios` — get the same call working from Kotlin/Native on the simulator (uniffi's KMP
   output with cinterop, or an ObjC/Swift bridge behind expect/actual).

If (2) cannot be made to work, the port is off and this branch is deleted. No screen is ported
until both are green.

## Order of work

1. Gate (both probes green).
2. Facade crate + `@req` tests for the FFI boundary, in Rust.
3. `src/ui-cmp` skeleton: Gradle tree, package `dev.radaiko.gourmetclient` (unchanged, per README),
   the 9 screens stubbed, navigation/theme from `docs/port/screen-map.md`.
4. Screens, driven by the map, one commit each, each with a Maestro flow per platform.
5. Android Activity swap; iOS host swap.
6. Build wiring (`Makefile`, `tools/devops`), then CI — CI config needs the owner's approval.

## Constraints

- No `docs/requirements/`, `openspec/specs/`, CI, or `Cargo.toml`/`Cargo.lock` edits without the
  owner's explicit approval.
- Package/bundle id stays `dev.radaiko.gourmetclient`; README credit link stays.
- Scraping request shapes are untouched: the port moves pixels, not requests.
- No force-push. The owner pushes; the sandbox has no credentials.
