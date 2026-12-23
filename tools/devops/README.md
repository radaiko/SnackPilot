# Local devops

Single `make` entrypoint at the repo root for the daily build/run loop and local releases.
Run `make help` for the target list; `make doctor` to check prerequisites.

## Build & run (Compose port, `src/ui-cmp`)
- `make ios-run` — run `src/ui-cmp/iosApp/bootstrap.sh` (Rust core, Kotlin/Native framework, `SnackPilot.xcodeproj`), then build + install + launch on a simulator. `DEVICE=<udid>` or `IOS_SIM="<name>"` to pick one.
- `make android-run` — `./gradlew :androidApp:assembleDebug` in `src/ui-cmp` (the Gradle build links the bridge itself via cargo-ndk), install + launch on an emulator/device. `ANDROID_AVD="<name>"` to pick the AVD started when none is connected (otherwise the first AVD on the host is used).
- The Compose hosts are the build targets; the gpui hosts in `src/ui/{ios,android}` are parked with the desktop target.

### Android emulator on this VM

This VM is itself a KVM guest, and the emulator's nested-KVM vCPUs hang within
seconds (`detected a hanging thread 'QEMU2 CPU0'`), so `run-android.sh` starts it
with software emulation (`ANDROID_EMU_ACCEL`, default `-accel off`). Two other
things are required and are set by the script:

- `ANDROID_EMULATOR_WAIT_TIME_BEFORE_KILL` is raised (default 30 min). The
  emulator's hang watchdog otherwise kills its own vCPUs after 15 s, which a
  slow software-emulated boot routinely exceeds.
- `ANDROID_HOME=$HOME/android-sdk` and a **JDK 21** (not just a JRE): installed
  under `~/.local/jdk`, or install a JDK and export `JAVA_HOME`. The distro's
  `java-17-openjdk-amd64` here is JRE-only and fails the Kotlin/Java compile with
  "does not provide the required capabilities: [JAVA_COMPILER]".

Expect a cold boot of ~5–6 minutes and an app start of ~40 s; the guest is slow
enough that Android shows "… isn't responding" dialogs. `adb shell settings put
global hide_error_dialogs 1` silences them, and the app itself renders correctly.

The Compose Gradle build links the Rust bridge itself (`cargo-ndk`); there is no separate
prebuilt-jniLibs step.

## Mac sync
- `make mac-sync` — rsync the current worktree to `mac:~/vm-sync/SnackPilot-cmp/` so Mac-side builds run against this checkout. `--delete` keeps it clean, but `.git`, `target`, `build`, `DerivedData`, `*.xcodeproj`, `.gradle` and `node_modules` are excluded **and protected from deletion** (they are generated on the Mac). `tools/devops/sync-mac.sh --dry-run` prints the plan; `SNACKPILOT_MAC_SRC=` / `SNACKPILOT_MAC_DEST=` override source/destination (the tests use a temp dir). Syncing to `~/vm-sync/SnackPilot` (the mutagen-managed copy) is refused.
- Non-interactive ssh on the Mac has **no user PATH**: start every remote command with `export PATH=/opt/homebrew/bin:$HOME/.cargo/bin:$PATH`, e.g. `ssh mac 'export PATH=/opt/homebrew/bin:$HOME/.cargo/bin:$PATH; cargo --version'`.
- `bash tools/devops/test-sync-mac.sh` — unit tests for the sync script (dry-run against a temp tree, no Mac contact).

## Release (local)
- `make package-macos` — build, sign, notarize, staple and verify the macOS
  release `SnackPilot.app` (see **macOS release** below). Mac host only.
- `make ios-archive` — build a signed release archive, export `dist/SnackPilot-<version>.ipa` with App Store signing, and (with `ORGANIZER_OPEN=1`) also open **Xcode Organizer**. Upload the `.ipa` with `xcrun altool --upload-app -f dist/SnackPilot-<version>.ipa -t ios --apiKey <id> --apiIssuer <issuer>`, or drop it on Transporter; the build then lands in **TestFlight**. Build numbers auto-increment and never go below `project.yml`'s `CURRENT_PROJECT_VERSION`; `IOS_TEAM=<id>` overrides the team.
- `make android-keystore` — one-time: generate the signed-release keystore. Back up `src/ui-cmp/snackpilot-release.jks` + `src/ui-cmp/keystore.properties`.
- `make android-upload` — push an `.aab` to Google Play with the Play Developer API: `TRACK=alpha` by default, `AAB=dist/store/SnackPilot-X.Y.Z.aab` overrides the file, and the service-account key is read from `SNACKPILOT_PLAY_SA` (default `~/ci/play-sa.json`). The service account is `snackpilot-play@play-publish-487619.iam.gserviceaccount.com` (GCP project `play-publish`); in Play Console it holds **Release apps to testing tracks** for Snack Pilot only — no production, no admin, no account-wide rights. Promotion from `alpha` to production stays a manual Play Console step.
- `.github/workflows/android-publish.yml` — the same build on an `android/v*` tag, uploading to `alpha`. Repository secrets: `GOOGLE_PLAY_SERVICE_ACCOUNT_JSON_B64`, `ANDROID_SIGNING_KEYSTORE_B64`, `ANDROID_SIGNING_KEYSTORE_PASSWORD`, `ANDROID_SIGNING_KEY_ALIAS`, `ANDROID_SIGNING_KEY_PASSWORD`. A GitHub secret stores the text verbatim, so pass base64 **text** for the two binary payloads (the workflow base64-decodes them once) and plain text for the passwords. `workflow_dispatch` with `dry_run` builds without publishing.
- `make ship` — one command for the next release of both platforms. Prompts for a new semver
  (must be > the last) + platforms, bumps `Cargo.toml` / `project.yml` / `build.gradle.kts` + the
  shared build number (iOS `CURRENT_PROJECT_VERSION` / Android `versionCode`, auto-incrementing),
  then:
  - **iOS** → bootstraps `src/ui-cmp/iosApp` (device release Rust archive + framework),
    archives a signed build and exports `dist/SnackPilot-X.Y.Z.ipa` (App Store signing) —
    same path as `make ios-archive`; upload that `.ipa`.
  - **Android** → signed `dist/SnackPilot-X.Y.Z.aab` + `.apk` from
    `src/ui-cmp`'s `:androidApp:bundleRelease` (Gradle builds the bridge in release
    mode itself; upload the AAB to Play).
  - **Desktop** is parked: desktop is no longer offered by `make ship` (`archive/v2-gpui`
    keeps the gpui desktop target and its `desktop.yml` pipeline).
  - Commits `Release vX.Y.Z (label)` and tags `ios/vX.Y.Z` / `android/vX.Y.Z` locally (no push —
    prints the push command).
  - `DRY_RUN=1 make ship` — validate + build to a temp dir, no git/file/counter changes, no Organizer.
  - `IOS_TEAM=<id> make ship` — override the auto-detected Apple team.
  - Note: a version can only be shipped once (tag pre-check) — the next `make ship` needs a *new*
    version. Native Android debug symbols are intentionally NOT bundled (Play rejects re-signed AABs;
    the warning is non-blocking).

See `docs/superpowers/specs/2026-07-17-v2-local-devops-design.md` for the design and the Play upload-key continuity caveat.

## macOS release (desktop, parked)

`make package-macos` is the macOS desktop release path (task 1.6). It runs only
on the Mac host, produces the signed/stapled `SnackPilot.app` (no DMG and no
public ZIP) and writes `dist/macos/native-build-receipt.json` for `make ship`.

Prerequisites, all externally configured by the human:

- macOS 26 Apple Silicon with Xcode command-line tools (`cargo`, `codesign`,
  `xcrun notarytool`, `xcrun stapler`, `ditto`, `spctl`, `lipo`, `otool`).
- The Rust target `aarch64-apple-darwin` in the pinned toolchain.
- A **Developer ID Application** identity in the login keychain, exported as
  `SNACKPILOT_SIGNING_IDENTITY` (the exact `codesign` identity string).
- An existing notarytool keychain profile, exported as
  `SNACKPILOT_NOTARY_PROFILE`. Create/update it once with
  `xcrun notarytool store-credentials <profile> --apple-id ... --team-id ...`;
  keep the Apple ID/password/team values in the password manager, never in this
  repository, a shell history file or evidence.

The script builds `--locked --release -p snackpilot-app --bin
snackpilot-desktop --target aarch64-apple-darwin` with
`MACOSX_DEPLOYMENT_TARGET=26.0`, fills `src/ui/desktop/macos/Info.plist.in`
with the shared version/build and the stable `dev.radaiko.gourmetclient`
identity, copies the `SnackPilot.icns` generated from the existing Orange icon,
verifies the arm64 slice/minimum OS/plist/assets, signs nested code then the app
with hardened runtime, submits a temporary ZIP to the notary service, requires
`Accepted`, staples and validates `codesign --verify --deep --strict`,
`stapler validate` and `spctl --assess --type execute`. A missing
identity/profile, ad-hoc identity, rejected notarization or failed verification
exits nonzero and writes no receipt; there is no dry-run or unsigned fallback.
`SNACKPILOT_PACKAGE_OUT` and `CARGO_TARGET_DIR` only relocate build output.

After packaging, install and relaunch the real artifact on macOS 26 arm64:

```sh
ditto dist/macos/SnackPilot.app /Applications/SnackPilot.app
open /Applications/SnackPilot.app
```

Verify durable state and the dedicated non-production keyring entry across a
relaunch (and after replacing `/Applications/SnackPilot.app` with a rebuilt
bundle): appearance/cache must survive and the test credential must still read
under service `app:no-auth`. Never record a real credential in evidence.

`bash tools/devops/test-package-macos.sh` runs the same script offline with
stubbed Apple/Rust tools (part of `make test-lib` and `make check`): wrong
architecture/minimum OS/plist/version/assets, ad-hoc or missing identity,
rejected notarization, failed signing/staple/Gatekeeper, changed bundle content
and any dry-run flag all fail without a receipt. Actual signature/notary,
install/relaunch and artifact-size/startup evidence are recorded under
`docs/evidence/desktop-ui-redesign/1.6/`.

## iOS release pipeline (GitHub Actions)

`.github/workflows/ios-publish.yml` archives a signed build on `ios/vX.Y.Z` and
uploads the `.ipa` to App Store Connect, where it appears in TestFlight. The
simulator-only `ios.yml` job stays as the per-PR check.

- Signing is manual: `IOS_DISTRIBUTION_P12_B64` + `IOS_DISTRIBUTION_P12_PASSWORD`
  (an **Apple Distribution** identity exported from Xcode → Settings → Accounts →
  Manage Certificates → Export) and `IOS_PROVISIONING_PROFILE_B64` (an active
  **App Store** profile for `dev.radaiko.gourmetclient`). Cloud signing is
  deliberately not used: it needs an Admin-role API key, while the notarization
  key is Developer-scoped.
- A `.p12` re-exported with OpenSSL 3 uses PBES2/AES-256, which `security import`
  rejects as a MAC failure; the workflow falls back to re-encoding the container
  with the legacy cipher set.
- Build number: `CURRENT_PROJECT_VERSION` from `project.yml`. App Store Connect
  rejects a number it has already seen for that version, so `make ship` must
  bump it before the tag.
- Internal TestFlight: the build is uploaded to the app but not assigned to a
  beta group. Automatic internal distribution needs the App Store Connect API
  (`betaGroups/<id>/relationships/builds`); that key must have the **App
  Manager** role, while the notarization key was created with **Developer**.

## Desktop release pipeline (GitHub Actions, parked)

`.github/workflows/desktop.yml` builds the desktop app on GitHub Actions and
publishes it as a GitHub Release. Trigger: the tag `desktop/vX.Y.Z` (created by
`make ship` when Desktop is selected) or a manual run with the version. The
version must equal `MARKETING_VERSION` in `src/ui/ios/project.yml`, so a tag can
never ship a build that reports a different version.

| Job | Runner | Produces |
| --- | --- | --- |
| `macos` | `macos-26` | `SnackPilot-{version}-macos-arm64.zip` via `tools/devops/package-macos.sh` (or `package-macos-unsigned.sh` without signing secrets) |
| `windows` | `windows-latest` | `SnackPilot-{version}-windows-x64-setup.exe` + `.sha256` via `tools/devops/package-windows.ps1` |
| `publish` | `ubuntu-latest` | the GitHub Release, via `tools/ci/github_release.py` |

The macOS artifact is signed, notarized and stapled **as soon as the five
signing secrets exist** (below); until then the job falls back to
`package-macos-unsigned.sh` and the zip carries `UNSIGNED.txt`. The release
notes read the trust state from `native-build-receipt.json`, so they never claim
a signature the run did not produce. The Windows installer is always unsigned:
no Authenticode certificate exists.

### Signing secrets (macOS)

`tools/devops/ci-signing.sh` builds a throwaway keychain from these, so the
private key never sits on the runner:

| Secret | Value |
| --- | --- |
| `MACOS_DEVELOPER_ID_P12_B64` | base64 of the exported `Developer ID Application` identity |
| `MACOS_DEVELOPER_ID_P12_PASSWORD` | its export password |
| `APP_STORE_CONNECT_API_KEY_B64` | base64 of an App Store Connect API key (`.p8`) |
| `APP_STORE_CONNECT_API_KEY_ID` | that key's Key ID |
| `APP_STORE_CONNECT_ISSUER_ID` | the issuer UUID from App Store Connect |

`ci-signing.sh` passes the key straight to `notarytool submit` instead of
storing a keychain profile: the runner is a LaunchDaemon user with no default
keychain, so `notarytool store-credentials` fails there with
`keychainLocked(default)`. `package-macos.sh` accepts either form — a profile
locally, the key trio in CI.

The identity cannot be exported from an SSH session (`SecKeychainItemExport:
User interaction is not allowed`), so the `.p12` is exported once in Keychain
Access on the Mac and stored here. The API key is made in App Store Connect →
Users and Access → Integrations → App Store Connect API, with the **Developer**
role; notarization needs nothing more.

### Secrets and runners

- **`GITHUB_TOKEN`**: the publish job requests `contents: write`; the workflow
  uses the built-in token, so no release PAT is needed.
- **`windows-latest`**: Rust with the `x86_64-pc-windows-msvc` target and Visual
  Studio Build Tools are preinstalled. The workflow installs NSIS 3
  (`choco install nsis`) and puts `makensis` on PATH when it is missing.
- Windows is deliberately **not** cross-compiled from Linux: `gpui-pre`'s
  resource step hands `llvm-rc` `resources/windows/gpui.manifest.xml` relative
  to the crate root while running from the build output directory, which fails
  for any cross-build. Do not reintroduce `cargo xwin` for this app.

### Actions setup

Repository settings → Actions must be enabled. All job inputs are repository
secrets (Settings → Secrets and variables → Actions): the macOS signing trio,
the Android keystore quartet, the Play service account, and
`DESKTOP_UPDATE_SIGNING_KEY`.

### Running it without a tag

A manual run (`workflow_dispatch`) needs the version as input; it publishes a
real release, so run it when you mean to ship.


### Update manifests (`make-update-manifest.sh`)

`tools/devops/make-update-manifest.sh <version> <macos-dir> <windows-dir> <notes-file> <out-dir>`
writes one signed manifest per platform for the in-app updater (design D4): compact,
sorted-key ASCII JSON plus a 64-byte Ed25519 signature as lowercase hex, next to it.

- `size` and `sha256` are computed from the artifact the receipt names
  (`native-build-receipt.json`, read as `utf-8-sig` because Windows PowerShell 5
  writes a BOM); `build` comes from the same receipt.
- Files: `SnackPilot-manifest-macos-arm64.json` and
  `SnackPilot-manifest-windows-x64.json` (plus `.json.sig` each).
- A macOS receipt whose `trust_state` is not `developer-id-notarized-stapled` gets
  no macOS manifest and a warning: the app re-verifies the bundle and must not offer
  an unsigned one. A missing key, a missing receipt/artifact or a receipt for another
  version fails the run, and nothing is written for that platform.
- The key is read from the `SNACKPILOT_UPDATE_SIGNING_KEY` environment variable (PKCS#8 PEM, Ed25519), written
  to a mode-600 `mktemp` file and removed on every exit path; OpenSSL 3.x signs with
  `pkeyutl -sign -rawin`, and each signature is verified against the derived public
  key before anything is published. Never echo the variable or run this script under
  `set -x`.

Tests: `bash tools/devops/test-update-manifest.sh` (part of `make test-lib`). The
committed `docs/fixtures/update/openssl-*` trio is one real run of this script with a
throwaway key whose private half was deleted; `src/core/tests/update.rs` verifies it
with the app's own verifier.

### Signing key

The workflow's "Sign the update manifests" step needs the repository secret
`DESKTOP_UPDATE_SIGNING_KEY`. Generate an Ed25519 key once, offline:

```sh
openssl genpkey -algorithm Ed25519 -out update-signing-key.pem
chmod 600 update-signing-key.pem
openssl pkey -in update-signing-key.pem -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n'
```

Store the PEM as the secret and the 64 hex chars as the public key
(`UPDATE_PUBLIC_KEY` in `src/core/src/update/key.rs`, pinned in the change's
`design.md`). Keep a backup: the secret is the only copy.

**Rotation is out of scope.** The public key is compiled into the app, so a new key
means the app rejects every manifest signed with it until a release carrying the new
key is out — and that release has to be installed through the old key or by hand. A
rotated key therefore needs an app release first, and the manifests must keep being
signed with the old key until that release has shipped.
