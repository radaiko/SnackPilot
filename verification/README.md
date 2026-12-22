# Requirement verification (reqverify)

`verification.yaml` at the repo root is the reqverify manifest for the Compose
Multiplatform port (`feat/cmp-port`). It joins the requirements in `openspec/specs/`
with two kinds of evidence:

- **traceability** — `@req REQ-...` tags on test definitions;
- **execution evidence** — run records written to `verification/runs/` (git-ignored),
  each carrying commit/dirty/pushed provenance, platform, device and artifacts.

The report labels a requirement `verified` when required layers have passing records
on a common commit. This preliminary verdict does not establish that all required
scenarios and platforms were tested or that build provenance is correct.

The tool is the separate repo [`radaiko/reqverify`](https://github.com/radaiko/reqverify)
(Apache-2.0, Python 3.11+, stdlib only). Run it from a checkout without installing:

```sh
export REQVERIFY="PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify"
```

## Commands

```sh
# requirement inventory, @req tags and diagnostics (dangling / non-test tags)
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify discover

# Rust unit results -> unit-layer records
(cd src/core && cargo test --workspace --all-targets --all-features 2>&1 | tee /tmp/core-test.txt)
(cd src/ui && cargo test -p snackpilot-model 2>&1 | tee /tmp/model-test.txt)
(cd src/ui-cmp/bridge && cargo test 2>&1 | tee /tmp/bridge-test.txt)
for f in core model bridge; do
  python3 verification/tools/cargo-test-to-libtest.py /tmp/$f-test.txt > /tmp/$f.jsonl
done
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify record \
  --input /tmp/core.jsonl --input /tmp/model.jsonl --input /tmp/bridge.jsonl \
  --format libtest --layer unit

# verdict matrix and gate
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify report
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify check
```

`cargo-test-to-libtest.py` converts stable `cargo test` text output to the libtest
JSON-lines format reqverify ingests (nextest JSON and nightly `--format json` are the
native inputs).

Provenance comes from git: a run recorded on a dirty tree, or on a commit that is not
pushed, is **provisional** and never counts as verified. Record evidence on a clean
pushed commit.

## Layers

| Layer | Evidence |
| --- | --- |
| `unit` | Rust core / model / bridge tests and Kotlin `desktopTest`, ingested from their results |
| `simulator` | rendered iOS simulator journey with before/after screenshots |
| `emulator` | rendered Android emulator journey with before/after screenshots |
| `physical-device` | OS delivery / background / geofence evidence on a real device |
| `release` | packaged-artifact inspection (Info.plist, signing, manifests) |
| `network-contract` | scraping/network contract checks |

## Scope and waivers

`openspec/specs/` is the gpui-era requirement inventory and is **not edited here**.
27 of its 60 requirements are marked `not_applicable` in `verification.yaml` because the
Compose port supersedes them: the gpui-specific shell requirements (`REQ-UI-01`, `-02`,
`-03`, `-07`, `-09`), the desktop fallbacks (`REQ-PLT-07`) and the desktop updater
(`REQ-UPD-01` … `-21`, "Updates is dropped in v2" in `docs/port/02-status.md`).

**Those waivers are manifest decisions pending the owner's confirmation.** If the owner
rejects a waiver, delete its entry and the requirement returns to scope.

The remaining 33 requirements carry the layer set a port of their kind needs; for the
UI requirements that includes rendered evidence on both shipped platforms.

## Current state (baseline adoption, `feat/cmp-port`)

The current report is provisional and must not be used as a coverage verdict:

- The tool reported seven requirements as verified, but scenario coverage, unit-result
  matching and provenance have not been independently validated.
- The iOS gate and permission-gate runs recorded as `196ae3e` used a build from
  `8d529d7`. They cannot establish same-revision evidence and must be rerun against
  matching builds. Broad flow tags do not establish all scenarios for those IDs.
- Unit results were converted from Cargo text; test-name collisions and complete
  ingestion have not been validated.
- **Source check failed — REQ-NTF-07**: the check
  `verification/tools/check-ios-info-plist.py` compares the source Info.plist, not the
  packaged app, with the requirement and fails: `UIBackgroundModes` is `[location, fetch]` (spec: `["fetch"]`),
  `BGTaskSchedulerPermittedIdentifiers` is `dev.radaiko.gourmetclient.sync` (spec:
  `dev.radaiko.gourmetclient.menu-refresh`, HostBridge uses the same `.sync` id),
  `CFBundleIdentifier` is the interim `…cmp` id, and `ITSAppUsesNonExemptEncryption` and
  a scene manifest are absent. This is a real spec/code disagreement to resolve.
- **Missing implementations (unverifiable, no journey can pass)**:
  `REQ-PLT-05` — nothing calls `set_app_icon` (`docs/port/02-status.md`: "stays unused
  because the model never calls it"); `REQ-NTF-14` — no Einstellungen → Diagnose row and
  no `Hintergrund-Sync` control exists.
- **Blocked by infrastructure**: the Android emulators (`android-vm` ci34/ci35) report a
  successful `app install` but the package is not on the device afterwards
  (`launch`: "no launcher activity found", Maestro: "Package … is not installed"), and
  Maestro's Android driver also times out starting on the cold emulator. Handed off to
  reqverify as https://github.com/radaiko/reqverify/issues/6. So no
  `emulator` evidence exists and every UI requirement stays `unit_passed`/
  `simulator_emulator_passed` unless the emulator install is fixed.
- **Blocked by device availability**: the physical iPhone (`mac` physical capacity) is
  offline; `physical-device` layers for `REQ-NTF-06/-09/-10`, `REQ-SCR-08`, `REQ-PLT-03`
  remain unrecorded. Physical background/geofence delivery cannot be emulated.
- **Spec inventory**: the six `unclassified` rows (`REQ-UI-10..16`, `REQ-DST-04`) are
  referenced by tags but live only in the unarchived change deltas
  (`openspec/changes/{desktop-ui-redesign,mobile-ui-rework}`); `openspec/specs` remains
  the requirement source and was not edited.
- The port's Kotlin `desktopTest` suite still carries no `@req` tags, and no JVM/Gradle
  is available on the dev VM to run it as a `unit` source anyway.

## Tooling notes

- `driver: maestro-gateway` (in `radaiko/reqverify`, branch `feat/device-gateway-driver`)
  runs a flow through the device gateway's `flow` tool; env `REQVERIFY_GATEWAY_URL`,
  `REQVERIFY_GATEWAY_TOKEN`, `REQVERIFY_GATEWAY_BUILD_ID` (optional
  `REQVERIFY_GATEWAY_SERIAL` to reuse a lease). Provenance records the lease's serial,
  node and `<platform>-<kind>` as `device_id`, `host`, `os_version`.
- Run rendered journeys on a clean, pushed commit with the build id of that commit:

```sh
REQVERIFY_GATEWAY_URL=… REQVERIFY_GATEWAY_TOKEN=… \
REQVERIFY_GATEWAY_BUILD_ID=<build> \
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify run gate-ios-menus \
  --root . --platform ios-sim --commit <sha> --clean --pushed --build-id <build>
```

