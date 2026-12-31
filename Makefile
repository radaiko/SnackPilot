# SnackPilot v2 — local devops entrypoint. Run `make help`.
SHELL := /bin/bash
DEVOPS := tools/devops

.DEFAULT_GOAL := help

.PHONY: help doctor clean check lint test test-lib reqs-index reqs-check spec-lint ui-check cmp-check mac-sync ios-run ios-archive android-run android-keystore android-upload package-macos package-macos-unsigned ship

help: ## List available targets
	@grep -hE '^[a-zA-Z0-9_-]+:.*?## ' $(MAKEFILE_LIST) \
	  | awk 'BEGIN{FS=":.*?## "} {printf "  \033[1m%-18s\033[0m %s\n", $$1, $$2}'

check: lint test test-lib reqs-check ui-check cmp-check ## Local mirror of CI: fmt, clippy, core tests, shell helpers, requirement index, model, bridge

lint: ## Rust formatting and lints
	cd src/core && cargo fmt --all --check
	cd src/core && cargo clippy --all-targets --all-features -- -D warnings

test: ## Core tests
	cd src/core && cargo test --workspace --all-targets --all-features

test-lib: ## Unit tests for the devops shell helpers
	@bash $(DEVOPS)/test-lib.sh
	@bash $(DEVOPS)/test-package-macos.sh
	@bash $(DEVOPS)/test-update-manifest.sh
	@bash $(DEVOPS)/test-requirements-index.sh

reqs-index: ## Regenerate the requirement index from docs/requirements markers
	python3 $(DEVOPS)/requirements-index.py --write

reqs-check: ## Lint the requirement index, manifest references and @req tags
	python3 $(DEVOPS)/requirements-index.py --check

spec-lint: ## Optional OpenSpec change validation (needs openspec CLI; not in make check)
	OPENSPEC_TELEMETRY=0 openspec validate --all --strict --no-interactive

# The gpui app crate (desktop, parked; see archive/v2-gpui) needs system graphics libraries
# and only builds for macOS, so clippy and tests here cover the model crate only.
ui-check: ## Shared model crate fmt, lints and tests (the Compose UI's rules layer)
	cd src/ui && cargo fmt --all --check
	cd src/ui && cargo clippy -p snackpilot-model --all-targets -- -D warnings
	cd src/ui && cargo test -p snackpilot-model

# The Compose shells (src/ui-cmp/{androidApp,iosApp}) cannot be built on this VM; the
# gateway/MCP builds cover them. The bridge is the Rust<->Kotlin seam both shells call.
cmp-check: ## CMP bridge crate fmt, lints and tests
	cd src/ui-cmp/bridge && cargo fmt --check
	cd src/ui-cmp/bridge && cargo clippy --locked --all-targets -- -D warnings
	cd src/ui-cmp/bridge && cargo test --locked --all-targets

doctor: ## Check that required build tools are installed
	@bash $(DEVOPS)/doctor.sh

clean: ## Remove dist/ and generated build artifacts
	@rm -rf dist src/ui-cmp/iosApp/build src/ui-cmp/androidApp/build src/ui-cmp/shared/build && echo "cleaned dist/ + build outputs"

mac-sync: ## Rsync this worktree to the Mac (~/vm-sync/SnackPilot-cmp) for Mac-side builds
	@bash $(DEVOPS)/sync-mac.sh

ios-run: ## Build + install + launch on an iOS simulator (DEVICE= to override)
	@bash $(DEVOPS)/run-ios.sh

ios-archive: ## Build a signed release archive + export dist/SnackPilot-<version>.ipa (App Store)
	@bash $(DEVOPS)/archive-ios.sh

package-macos: ## Build, sign, notarize, staple + verify the macOS release .app (Mac host; identity/profile from env)
	@bash $(DEVOPS)/package-macos.sh

package-macos-unsigned: ## CI-shaped unsigned macOS .app + zip (Mac host, no identity needed)
	@bash $(DEVOPS)/package-macos-unsigned.sh

android-run: ## Build + install + launch on an Android emulator/device
	@bash $(DEVOPS)/run-android.sh

android-keystore: ## One-time: generate the Android release keystore
	@bash $(DEVOPS)/android-keystore.sh

android-upload: ## Upload dist/store/*.aab to Play (TRACK=alpha, SNACKPILOT_PLAY_SA=<json>)
	@bash $(DEVOPS)/play-upload.sh "$(or $(AAB),$(shell ls dist/store/*.aab 2>/dev/null | tail -1))" "$(or $(TRACK),alpha)"

ship: ## Interactive release: bump version, build artifacts, commit + tag (DRY_RUN=1)
	@bash $(DEVOPS)/ship.sh
