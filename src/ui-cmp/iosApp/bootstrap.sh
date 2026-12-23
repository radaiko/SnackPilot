#!/usr/bin/env bash
# SnackPilot Compose iOS host: build the Rust bridge archive, the uniffi C header and the
# Kotlin/Native framework, then generate SnackPilot.xcodeproj with xcodegen.
#
# Run from anywhere, on the Mac:  bash src/ui-cmp/iosApp/bootstrap.sh
# Then: xcodebuild -project SnackPilot.xcodeproj -scheme SnackPilot ARCHS=arm64 \
#        -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
#        CODE_SIGNING_ALLOWED=NO build
#
# Simulator (default) builds the debug Rust archive and linkDebugFrameworkIosSimulatorArm64.
# Device release:
#   RUST_IOS_TARGETS=aarch64-apple-ios RUST_IOS_PROFILE=release bash src/ui-cmp/iosApp/bootstrap.sh
# builds the optimised iosArm64 archive and linkReleaseFrameworkIosArm64 (the project links
# `iosArm64/releaseFramework` and `bridge/target-mac/aarch64-apple-ios/release`).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"   # src/ui-cmp/iosApp
CMP="$(cd "$HERE/.." && pwd)"           # src/ui-cmp
BRIDGE="$CMP/bridge"
ROOT="$(cd "$CMP/.." && pwd)"           # repo root

export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"

profile="${RUST_IOS_PROFILE:-debug}"
target="${RUST_IOS_TARGETS:-aarch64-apple-ios-sim}"
[[ "$profile" == debug || "$profile" == release ]] || {
  echo "error: RUST_IOS_PROFILE must be debug or release" >&2
  exit 1
}

case "$target" in
  aarch64-apple-ios-sim)
    [[ "$profile" == debug ]] || {
      echo "error: the simulator host links the debug archive only (project.yml FRAMEWORK_SEARCH_PATHS)" >&2
      exit 1
    }
    framework_task=":shared:linkDebugFrameworkIosSimulatorArm64"
    ;;
  aarch64-apple-ios)
    [[ "$profile" == release ]] || {
      echo "error: the device host links the release archive only (project.yml FRAMEWORK_SEARCH_PATHS)" >&2
      exit 1
    }
    framework_task=":shared:linkReleaseFrameworkIosArm64"
    ;;
  *)
    echo "error: unsupported RUST_IOS_TARGETS '$target' (aarch64-apple-ios-sim or aarch64-apple-ios)" >&2
    exit 1
    ;;
esac

echo "==> uniffi C header for the Kotlin/Native cinterop"
bash "$ROOT/tools/devops/cmp-bindings.sh" ios

# The Rust archive goes to its own target dir: the shared tree is also built on Linux, and a
# mixed Mach-O/ELF `target/` makes cargo serve stale artefacts to one of the two hosts.
echo "==> cargo bridge archive ($profile) for $target"
cargo_profile=()
[[ "$profile" == release ]] && cargo_profile=(--release)
( cd "$BRIDGE" && CARGO_TARGET_DIR="$BRIDGE/target-mac" cargo build --locked ${cargo_profile[@]+"${cargo_profile[@]}"} --target "$target" )
archive="$BRIDGE/target-mac/$target/$profile/libsnackpilot_cmp_bridge.a"
[ -f "$archive" ] || { echo "error: no bridge archive at $archive" >&2; exit 1; }
ls -la "$archive"

echo "==> gradle $framework_task"
"$CMP/gradlew" -p "$CMP" "$framework_task" "-PsnackpilotRustProfile=$profile"

echo "==> xcodegen generate"
cd "$HERE"
xcodegen generate
