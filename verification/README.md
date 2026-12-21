# Requirement verification (reqverify)

`verification.yaml` at the repo root is the reqverify manifest for the Compose
Multiplatform port (`feat/cmp-port`). It joins the requirements in `openspec/specs/`
with two kinds of evidence:

- **traceability** — `@req REQ-...` tags on test definitions;
- **execution evidence** — run records written to `verification/runs/` (git-ignored),
  each carrying commit/dirty/pushed provenance, platform, device and artifacts.

A requirement is only `verified` when every layer listed in its `required` list has a
non-provisional passing record on one common (clean, pushed) commit.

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

## Known gaps at adoption (baseline)

- The Compose port's Kotlin tests (`src/ui-cmp/shared/src/*Test`) carry **no `@req`
  tags**, so none of their results are traceable; the bridge tests tag only
  `REQ-SCR-01`/`REQ-SCR-02`.
- The existing Maestro flows (`src/ui-cmp/maestro/*.yaml`) are not mapped to requirement
  IDs and use commands outside reqverify's deterministic `maestro` driver subset
  (`setLocation`, `launchApp.permissions`, `assertNotVisible`, `runFlow`), so no rendered
  journey runs through reqverify yet.
- No `simulator`/`emulator`/`physical-device`/`release` evidence exists yet; `check`
  exits non-zero until those journeys are written and run.
- Tags for `REQ-UI-10` … `REQ-UI-16` and `REQ-DST-04` reference requirements that are not
  in the five current specs (they live in `openspec/changes/*`), hence the `unclassified`
  rows and dangling-tag diagnostics.
