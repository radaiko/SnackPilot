# 08 — gpui-kit UI and the desktop addendum

Historical addendum for the parked gpui-kit UI (`archive/v2-gpui`). The shipped
v2 app is the Compose Multiplatform UI in `src/ui-cmp`; the gpui tree under
`src/ui` (gpui-pre + gpui-kit, iOS/Android hosts and the macOS desktop target)
is parked. This document records the gpui-era desktop layout, durable-data and
updater/packaging requirements kept in the requirement index. `src/core` is
unchanged and still owns scraping, parsing, caching, notifications and demo
mode.

## Layout

> **REQ-UI-01** — The app SHALL render its whole user interface from one Rust gpui-kit code base shared by iOS, Android and desktop. Platform-specific code SHALL be limited to host projects and platform services.

> **REQ-UI-02** — The UI workspace SHALL pin `gpui-pre` to exactly `=0.3.4` with default features off, `gpui-kit` to git revision `7d9efcd2069f9eaa6eb3ba6345aac4aa7d87c9f7` and `gpui-pre-mobile` to git revision `0b882efdac7f524e0bb0b1d4c886b2aa752f9f20`. The lockfile SHALL resolve exactly one `gpui-pre` version.

> **REQ-UI-08** — The UI crates SHALL reach Gourmet, Ventopay and the broadcast gist only through the `snackpilot-core` facade and SHALL NOT depend on an HTTP client. No Gourmet or Ventopay request shape SHALL change.

> **REQ-UI-09** — When the change is complete the repository SHALL contain no SwiftUI or Jetpack Compose view code and no UniFFI-generated Swift or Kotlin binding use. The iOS bundle id and Android application id `dev.radaiko.gourmetclient` SHALL be unchanged.

- `src/ui/model` — `snackpilot-model`: UI-facing model, session flows, platform
  trait, state hub, pure screen logic and its tests (no gpui).
- `src/ui/app` — `snackpilot-app`: the gpui UI (shell, screens, components),
  plus the Android (`android/`, Gradle + NativeActivity), iOS (`ios/`, UIKit
  containment + xcodegen) and desktop (`bin/desktop.rs`) hosts.
- `src/ui/desktop/macos` — the release `Info.plist` template and the
  `SnackPilot.icns` generated from the existing Orange app icon.
- `make check` includes `make ui-check` (fmt, clippy, model tests); the app
  crate, native hosts and `tools/devops/test-package-macos.sh` run in their
  documented loops.

## Shipping matrix

> **REQ-DST-01** — SnackPilot SHALL ship a macOS 26+ Apple Silicon `SnackPilot.app` and an unsigned Windows 11 x64 installer. Both SHALL run the shared UI and contain the product icon, bundled fonts/assets and matching version/build metadata. Desktop identity SHALL remain `dev.radaiko.gourmetclient`. Linux, Intel Macs, Windows ARM, stores and automatic updates SHALL NOT be advertised as supported by this change.

| Platform | Artifact | Minimum | Architecture | Trust |
| --- | --- | --- | --- | --- |
| macOS | `SnackPilot-{version}-macos-arm64.zip`, containing the signed, notarized and stapled `SnackPilot.app` | macOS 26.0 | Apple Silicon (`arm64`) | Developer ID Application, hardened runtime, notarized and stapled |
| Windows | `SnackPilot-{version}-windows-x64-setup.exe`, a per-user NSIS installer | Windows 11 | x64 | **UNSIGNED**, labelled as such |
| iOS / Android | existing App Store / Play artifacts | unchanged | unchanged | unchanged |

Desktop identity is `dev.radaiko.gourmetclient`. Linux, Intel Macs, Windows ARM
and App Store distribution are not supported and are not advertised. The macOS
deliverable is the signed and stapled `SnackPilot.app` inside
`SnackPilot-<version>-macos-arm64.zip` as `desktop.yml` publishes it; no DMG is
produced. `package-macos.sh` makes a separate temporary ZIP only as the notary
submission transport and deletes it again.

## Desktop

> **REQ-UI-07** — The app SHALL run as a desktop window on macOS using the same UI crate, with the mobile layout centred in a column of at most 480 logical px, a minimum window width of 360 px, and system light and dark following. Linux and Windows builds SHALL compile where the pinned gpui supports them.

> **REQ-UI-10** — Navigation, settings-detail kind, filters, orders segment, stable record preview IDs, list cursors and explicit no-preview state SHALL belong to the gpui-free model. Preview SHALL be distinct from pending menu and batch-order selection. Resize/resume SHALL preserve valid in-memory state without domain actions. GPUI focus/input objects SHALL remain view resources, not duplicate navigation state.

> **REQ-UI-11** — Desktop SHALL support the approved focused keyboard map at every width: Cmd+1–4, Cmd+comma and Cmd+R on macOS; Ctrl equivalents on Windows. Esc SHALL cancel dialog, then exit batch selection, then close preview/settings detail, then do nothing. Arrows SHALL act only in the focused group. Mutation keys SHALL ignore repeat, respect eligibility/busy guards and never bypass explicit actions.

> **REQ-UI-12** — All enabled desktop actions SHALL have pointer, hover, press and visible keyboard-focus states, including narrow legacy controls. Inputs SHALL use I-beam and passive data SHALL NOT appear actionable. Focus SHALL use the brief's independent 2 px ring/2 px gap without clipping or layout shift. Disabled controls SHALL have no activation/hover/pointer behaviour and SHALL be skipped in traversal.

> **REQ-UI-13** — Desktop SHALL extend the incumbent theme with the exact Desktop Ledger tokens, recipes, typography and geometry of the approved brief, not a second design system. Desktop text SHALL meet 4.5:1 contrast, focus/control boundaries 3:1, across all five accents and both appearances. Mobile tokens SHALL stay unchanged. Selection/hover/resize SHALL be immediate; reduced motion SHALL suppress authored movement/fades.

> **REQ-UI-14** — macOS SHALL expose the approved German SnackPilot, Ablage, Bearbeiten, Darstellung and Fenster menus at every width, dispatching the same enabled intents as the UI. About SHALL use real version/build and retained GourmetClient credit. Themed dialogs SHALL isolate input, trap/restore focus and resolve once; Enter activates the focused button and Esc/backdrop resolves index 0, never confirms.

The desktop shell mounts the same `Root` in a resizable native window (minimum
360×480, default 1180×780, clamped to the visible work area) with one model and
one main window. The **SnackPilot Desktop Ledger** is the approved desktop
extension of the incumbent design system: a labelled 176/192 px rail at 720 px
and wider, a persistent master–detail workspace, desktop-only table density,
roving keyboard focus and the exact native menu inventory. Both layouts share
one responsive UI code path; the mobile layouts at the same widths are
unchanged. A Dock reopen restores the existing window and session instead of
starting a second one.

Keyboard: Cmd+1–4, Cmd+, and Cmd+R (Ctrl equivalents on Windows), Esc
precedence, standard Tab/arrow/Enter/Space behaviour and native Bearbeiten
editing keys. Menus dispatch the same guarded intents as on-screen controls and
are disabled while a modal owns the session. Quit, Hide, Close, Minimise and
Zoom keep their native behaviour.

About and the rail footer read the shared product version/build inputs (the iOS
`MARKETING_VERSION`/`CURRENT_PROJECT_VERSION` that `make ship` bumps) or the
packaging override, never the app crate's `0.0.0` placeholder. The macOS
release validates the same version/build in its `Info.plist`, receipt and About
surface.

## Durable desktop data

> **REQ-DST-04** — Desktop cache/preferences SHALL use per-user application data, not development temp or installation directories. Credentials SHALL remain in the OS secure store under service `app:no-auth` and the existing four slots. Install/update/relaunch SHALL preserve data. Desktop notifications/geofence/alarms SHALL stay unavailable, analytics a no-op, and unsupported mail/settings/icon services SHALL NOT be presented as implemented features.

A shipping desktop build stores its cache and preferences per user, outside the
installed application:

- macOS: `~/Library/Application Support/dev.radaiko.gourmetclient/`
- Windows: `%LOCALAPPDATA%\dev.radaiko.gourmetclient\`

A missing home/`LOCALAPPDATA`, an unsupported host or an unwritable directory
stops startup with the real reason; the app never falls back to a temp
directory, the install location or the development evidence directory. An
installer replacing the `.app`/installation directory therefore cannot
overwrite user data, and a relaunch reads the same state.

Credentials remain in the OS secure store under service `app:no-auth` and the
existing four slots (`gourmet_username`, `gourmet_password`,
`ventopay_username`, `ventopay_password`). Persist-before-validate,
logout-keeps-credentials/cookies and cookie retention are unchanged. Desktop
evidence runs use a dedicated non-production dummy keyring entry instead of the
four normal slots.

## Desktop capability gaps

> **REQ-PLT-07** — On desktop, credentials SHALL be stored in the OS keychain, analytics MAY be a no-op, and notifications, geofence and alarms SHALL be unavailable with the Benachrichtigungen row hidden.

Desktop declares notifications and geofence unavailable, so bootstrap does not
request those OS permissions and Einstellungen does not present them as working
features at any width. A stale/debug route shows the honest unavailable copy.
Analytics is a no-op: no `app.launched` or other event leaves the desktop host.
Mail export, system-settings actions and dynamic Dock icons are not implemented
and are not promised. The accepted GPUI limitation that the
rendered surface has no accessibility tree still applies, and native system
alerts remain replaced by the themed modal.

## Known regressions

- **Accessibility**: GPUI renders to Metal/Skia with no accessibility tree.
  XCUITest can only drive raw coordinate taps and the system keyboard (see
  `src/ui/ios/UITests/LoginTypingTests.swift`). VoiceOver/TalkBack parity with
  the v1 native shells is a regression accepted for v2 and tracked as a
  follow-up. The desktop host inherits the limitation.
- No native platform alerts: dialogs are the themed §4.1 modal.
- Desktop has no notification, geofence, analytics or dynamic icon
  implementation; see the capability gaps above.

## Updates (desktop)

> **REQ-UPD-01** — The desktop app SHALL discover updates only through the GitHub Releases of `radaiko/SnackPilot`, using one unauthenticated GET of the release list and never `releases/latest`. It SHALL ignore drafts, prereleases and every tag that is not exactly `desktop/vX.Y.Z`, and SHALL select the highest tag by numeric semver comparison. No request SHALL carry credentials or any Gourmet or Ventopay value.

> **REQ-UPD-02** — For the selected release the app SHALL fetch the manifest `SnackPilot-manifest-{platform}-{architecture}.json` and its detached signature `….json.sig` for the running host (`macos`/`arm64`, `windows`/`x64`). It SHALL offer an update only when the manifest version is strictly greater than the installed version, platform, architecture and tag match the host and release, and the host OS meets the minimum OS. Release notes SHALL come from the signed manifest.

> **REQ-UPD-03** — The app SHALL verify an Ed25519 signature over the exact manifest bytes, using a public key compiled into the binary, before it reads any manifest field. An absent, malformed or invalid signature SHALL fail the check. Failure messages SHALL be German, plain and free of URLs, hashes and keys.

> **REQ-UPD-04** — The artifact address SHALL come from the release asset list (an `https://github.com/radaiko/SnackPilot/releases/download/` address whose file name equals the signed manifest `artifact`), never from the manifest alone. The download SHALL stop at the manifest `size`, and its byte count and SHA-256 SHALL match the manifest. Any failure SHALL delete the staged download and leave nothing installable.

> **REQ-UPD-05** — After the signature and SHA-256 checks the macOS app SHALL extract the ZIP into a new empty directory and SHALL require exactly one `SnackPilot.app` whose `CFBundleIdentifier` is `dev.radaiko.gourmetclient` and whose `CFBundleShortVersionString` equals the manifest version.

> **REQ-UPD-06** — The extracted bundle SHALL pass `codesign --verify --deep --strict`, carry a Developer ID signature of team `555V4MNLK3`, have a valid stapled ticket (`stapler validate`) and pass `spctl --assess --type execute`. These tools SHALL be invoked by absolute path. A failing step SHALL delete the extraction and the ZIP and the app SHALL report that the update was discarded.

> **REQ-UPD-07** — Installation SHALL be delegated to the platform: the app SHALL NOT replace its own files, SHALL NOT claim an installation it did not perform and SHALL word a finished handoff only as the update having been prepared. A failed handoff SHALL show a typed German failure, keep the verified files and allow a retry.

> **REQ-UPD-08** — On Windows the app SHALL start the verified installer from its per-update staging directory once, without elevation, silent switches or an install-directory override (the installer already defaults to `HKCU\Software\SnackPilot\InstallDir`), and SHALL quit immediately afterwards.

> **REQ-UPD-09** — On macOS the app SHALL reveal the verified extracted `SnackPilot.app` in Finder, keep running and leave its own bundle unmodified.

> **REQ-UPD-10** — The model SHALL own one update state machine with the states idle, checking, up to date, available, skipped, downloading, verifying, ready, handed off and failed, SHALL change state only through explicit transitions and SHALL run at most one operation at a time.

> **REQ-UPD-11** — Checks SHALL run on every launch and then once per 24 hours of runtime while "Automatisch nach Updates suchen" is on (default on, persisted in the existing KV store), and on demand through "Jetzt prüfen" regardless of the switch.

> **REQ-UPD-12** — Downloads SHALL start only on explicit user action. Skipping a version SHALL persist and hide that version from automatic checks only.

> **REQ-UPD-13** — Update traffic SHALL NOT occur in evidence mode, on mobile or on hosts without update support. A failed automatic check SHALL be silent outside the Updates detail, and no update failure SHALL block ordering, billing or any other screen.

> **REQ-UPD-14** — Einstellungen SHALL show an "Updates" entry on supported desktop hosts only, opening the existing `Advanced` settings detail and projected like every other detail at all desktop widths.

> **REQ-UPD-15** — The Updates detail SHALL show the installed version and build, the switch "Automatisch nach Updates suchen", the action "Jetzt prüfen" and a German state line for every state of the state machine.

> **REQ-UPD-16** — For an available update the detail SHALL show the release notes and their link before offering "Herunterladen" and "Diese Version überspringen". A download SHALL show progress and a verified update SHALL offer the platform handoff action. Actions SHALL be disabled while an operation runs.

> **REQ-UPD-17** — The Updates detail SHALL use the existing detail pane geometry and controls and SHALL not scroll horizontally at 360, 720 and 1280 logical pixels.

> **REQ-UPD-18** — The desktop release workflow SHALL, in the publish job after both platform builds and before publishing, generate one manifest per platform from the real artifacts and attach manifest and signature to the same GitHub release. The manifest SHALL carry schema version, platform, architecture, version, build, minimum OS, artifact file name, size, SHA-256, release notes body, release notes URL and tag.

> **REQ-UPD-20** — The desktop Datenschutz text and `docs/privacy.html` SHALL state that the desktop app asks GitHub, unauthenticated, at launch and every 24 hours whether a newer version exists. The mobile Datenschutz text SHALL stay unchanged.

> **REQ-UPD-21** — `docs/requirements/08-gpui-desktop.md` SHALL describe the published desktop artifacts and the updater behaviour, and SHALL NOT state that no updater or no public ZIP exists.

The parked gpui desktop app described by this addendum reads the signed manifest
(`SnackPilot-manifest-<platform>-<architecture>.json` and its `.sig`) from the
newest `desktop/vX.Y.Z` GitHub release. It checks on
launch and every 24 hours while "Automatisch nach Updates suchen" is on (persisted,
default on), and on "Jetzt prüfen". A candidate is accepted only after the Ed25519
signature over the manifest verifies and, for the downloaded artifact, the SHA-256
matches. Each manifest names and hashes the file that is published — the macOS
zip and the Windows installer, not the `.app` named by the macOS receipt; on macOS
the bundle is then also checked with
`codesign --verify --deep --strict` (team `555V4MNLK3`), a validated stapled
ticket and `spctl --assess`.

Windows starts the verified installer and quits; macOS reveals the verified bundle
in Finder. The app contacts GitHub Releases unauthenticated. The macOS bundle is
never self-replaced, and the app never claims an update is installed.

## Release trust and packaging (macOS)

> **REQ-DST-02** — macOS releases SHALL use Developer ID Application signing, hardened runtime, notarization and stapling through externally configured identities. A missing or failing signing/notary stage SHALL fail the release without unsigned fallback. Windows releases SHALL be unsigned and labelled as such; documentation SHALL explain possible SmartScreen/unknown-publisher warnings without disabling OS protections. No signing secret SHALL enter source, artifacts or logs.

> **REQ-UPD-19** — The manifest SHALL be signed with the Ed25519 private key held only in the Forgejo secret `SNACKPILOT_UPDATE_SIGNING_KEY`. A missing key SHALL fail the publish, and a macOS build whose receipt trust state is not `developer-id-notarized-stapled` SHALL get no macOS manifest. No key material SHALL appear in the repository, a log or an artifact.

`make package-macos` builds `snackpilot-desktop` with `--locked --release` for
`aarch64-apple-darwin` and `MACOSX_DEPLOYMENT_TARGET=26.0`, assembles
`SnackPilot.app` with the shared icon/assets/Inter/Lucide runtime closure and the
common version/build, signs nested code and then the outer app with the external
Developer ID Application identity and hardened runtime, submits a temporary ZIP
with the external `notarytool` keychain profile, requires `Accepted`, staples the
app and validates `codesign --verify --deep --strict`, `stapler validate` and
`spctl --assess --type execute`. A missing identity/profile, ad-hoc signing,
rejected notarization or failed trust check exits nonzero without a receipt;
there is no dry-run or unsigned fallback. The build writes the common
`native-build-receipt.json` (`macos`, `aarch64`, version, build, artifact path,
`developer-id-notarized-stapled` only after verification, and the SHA-256 of the
deterministic bundle-content manifest over sorted relative paths, entry types,
modes, symlink targets and file hashes) for `make ship` to consume. No signing
secret is read into, stored in or printed from the repository, artifact or
evidence.

## Measured artifacts (task 6.2, 2026-11-09)

- Android release cdylib: 46 MB (arm64-v8a), 44 MB (x86_64), unstripped by
  design; the Gradle debug APK is ~159 MB (all ABIs, unstripped).
- iOS simulator debug staticlib: ~1.2 GB (`libsnackpilot_app.a`), a debug
  artifact; the release archive uses the same crate but optimised.
- Startup: not yet instrumented end to end (no first-frame timestamp hook);
  recorded as a follow-up rather than estimated.

## macOS release measurements (task 1.6, pending)

No macOS release measurement has been captured yet. These are **not** copied
from the mobile figures and must be recorded from the real signed/stapled
artifact on the Mac host:

- Size: `du -sk SnackPilot.app` (KiB) and `du -sh SnackPilot.app`, after
  stapling, with the macOS version and CPU recorded.
- Launch to first frame: screen recording at 60 fps from launch, counting frames
  until the first painted window content, on the installed app on macOS 26
  Apple Silicon; host and method recorded with the result. Not estimated from
  mobile startup.
