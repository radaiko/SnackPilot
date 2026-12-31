# Requirement verification (reqverify)

`verification.yaml` at the repo root is the reqverify manifest for the Compose
Multiplatform port (`feat/cmp-port`). It joins the requirements in
`docs/requirements/requirements.yaml` — the generated index over the `REQ-...`
markers in `docs/requirements/` (regenerate with `make reqs-index`, lint with
`make reqs-check`) — with two kinds of evidence:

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

# verdict matrix and gate, pinned to one commit
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify report --commit <sha>
PYTHONPATH=$HOME/dev/reqverify/src python3 -m reqverify check --commit <sha>
```

`--commit <sha>` counts only records of that commit; without it the report shows the
newest commit on which every required layer passed. An `error` record (environment /
infrastructure) blocks its layer but is reported separately from a product `failed`
assertion; a later passing run on the same commit supersedes it.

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

`docs/requirements/` is the single requirement authority; `requirements.yaml` is its
generated machine-readable index. 27 of the 72 requirements are marked
`not_applicable` in `verification.yaml` because the Compose port supersedes them: the
gpui-specific shell requirements (`REQ-UI-01`, `-02`, `-03`, `-07`, `-09`), the desktop
fallbacks (`REQ-PLT-07`) and the desktop updater (`REQ-UPD-01` … `-21`, "Updates is
dropped in v2" in `docs/port/02-status.md`).

**Those waivers are manifest decisions pending the owner's confirmation.** If the owner
rejects a waiver, delete its entry in `verification.yaml`, run `make reqs-index`, and
the requirement returns to scope.

The 33 requirements with journeys carry the layer set a port of their kind needs; for
the UI requirements that includes rendered evidence on both shipped platforms. The 12
requirements introduced by the active gpui redesign changes (`REQ-DST-01..04`,
`REQ-UI-10..16`, `REQ-SCR-10`) have no journey yet and stay unclassified.

## Current state (commit `81aab67`)

See [`verification/COVERAGE.md`](COVERAGE.md) for the full per-requirement matrix,
evidence scope and blockers as of `81aab67` (7 verified, 11 `error`, 1 `failed`,
15 `unit_passed`, 5 `tagged_not_executed`, 6 `unclassified`, 27 unapproved waivers).
Key points:

- Only records on the target commit count (`report --commit <sha>`); unit results were
  rerun on `81aab67` (core/model/bridge exit 0, 425 tests). The iOS gate and
  reminder-permission journeys passed on that commit's simulator build
  (`mac:2fd19e48-87b1-4350-af1c-eeb56f0c7cd2`).
- **Source check failed — REQ-NTF-07**: the check
  `verification/tools/check-ios-info-plist.py` compares the source Info.plist, not the
  packaged app, with the requirement and fails: `UIBackgroundModes` is `[location, fetch]` (spec: `["fetch"]`),
  `BGTaskSchedulerPermittedIdentifiers` is `dev.radaiko.gourmetclient.sync` (spec:
  `dev.radaiko.gourmetclient.menu-refresh`), `CFBundleIdentifier` is the interim `…cmp` id,
  and `ITSAppUsesNonExemptEncryption` and a scene manifest are absent. This is a real
  spec/code disagreement to resolve.
- **Missing implementations (unverifiable, no journey can pass)**:
  `REQ-PLT-05` — nothing calls `set_app_icon` (`docs/port/02-status.md`: "stays unused
  because the model never calls it"); `REQ-NTF-14` — no Einstellungen → Diagnose row and
  no `Hintergrund-Sync` control exists.
- **Blocked by infrastructure**: the Android emulators (`android-vm` ci34/ci35) report a
  successful `app install` but the package is not on the device afterwards
  (`launch`: "no launcher activity found", Maestro: "Package … is not installed").
  reqverify records this as an `error` (environment), not a product failure, and the
  handoff is https://github.com/radaiko/reqverify/issues/6. No `emulator` evidence exists.
  The allowlisted OnePlus 8T installed and launched the macOS-built APK but was locked,
  so no UI observation was captured and the gateway cannot run Maestro flows on it.
- **Blocked by device availability**: physical background/geofence delivery
  (`REQ-NTF-06/-09/-10`, `REQ-SCR-08`, `REQ-PLT-03`) needs an unlocked physical device.
- **Requirement index**: at `81aab67` six `unclassified` rows (`REQ-UI-10..16`,
  `REQ-DST-04`) were referenced by tags but absent from the old `openspec/specs`
  inventory. They now live in `docs/requirements/requirements.yaml` with all 72 IDs;
  the matrix above is the historical snapshot and its classifications are unchanged.
- **Scenario scope**: the broad gate flows tag eleven IDs but cover one happy-path
  walkthrough; a `verified` layer verdict does not establish every scenario in the
  requirement. See COVERAGE.md.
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

