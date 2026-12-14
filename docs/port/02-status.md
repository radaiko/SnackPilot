# Port status

## What runs

| Target | State |
| --- | --- |
| Rust bridge (`src/ui-cmp/bridge`) | green — 3 integration tests drive demo login → menus → toggle → submit offline |
| Desktop (Compose/JVM) | green — `:shared:desktopTest`, 6 tests, golden render of the menus screen from live model data |
| iOS (Kotlin/Native + Swift host) | builds, installs, launches; bridge construction and model state initialisation work over the C ABI; **crashes inside `login`** |
| Android | module and Maestro flow written, APK not built — see below |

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

### Open defect

`login` segfaults (`EXC_BAD_ACCESS at 0x10`) in the faulting stack
`AppModel::login_async` → `StateHub::update` → `Mutex::lock` → `rustls` `OnceBox::get_or_init`.
Bridge construction and the model's own state updates have already happened at that point, so the
FFI marshalling is sound; the crash is in the TLS/provider initialisation reachable only from the
network path. Next step is to compare the reqwest/rustls feature set and linker inputs against the
shipping gpui iOS build, which does network on the same platform, and to reproduce the call from a
plain (non-Compose) iOS entry point to rule out threading.

## Android

Blocked on transport: `android_push_chunk` carries base64 inside the tool call, and the tree that
has to travel (`src/core` + `src/ui/model` + `src/ui-cmp`, ~319 kB gzipped) is far too large for
that. Options: push `feat/cmp-port` and build with `android_build(ref)`, or have ops copy the tree
onto the VM. A spike-sized tree uploads fine; a repository-sized one does not.

## Not done

- Real (non-demo) login screen in Compose; the port still logs in with the demo account.
- `FakePlatform` in the bridge: credentials, notifications, location and the rest of the platform
  surface still come from the model's fake, not from Kotlin.
- Only the menus screen is ported; the remaining screens are still gpui.
