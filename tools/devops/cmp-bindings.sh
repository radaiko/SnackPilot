#!/usr/bin/env bash
# Generate the core's interface artefacts for the Compose port.
#
#   tools/devops/cmp-bindings.sh kotlin   -> src/ui-cmp/generated/uniffi (JNA bindings, JVM+Android)
#   tools/devops/cmp-bindings.sh ios      -> src/ui-cmp/shared/src/nativeInterop/cinterop (C header)
#
# Kotlin bindings come from the host dylib; the iOS side needs a C header, which uniffi emits
# alongside the Swift bindings. Run on macOS for `ios` (needs the Apple targets installed).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
CORE_DIR="$REPO_ROOT/src/core"
BRIDGE_DIR="$REPO_ROOT/src/ui-cmp/bridge"
UI_CMP="$REPO_ROOT/src/ui-cmp"
MODE="${1:-kotlin}"

cd "$CORE_DIR"

case "$MODE" in
    kotlin)
        echo "▸ building the bridge (host) for the Kotlin bindings"
        cd "$BRIDGE_DIR" && cargo build --locked
        OUT="$UI_CMP/generated/uniffi"
        rm -rf "$OUT" && mkdir -p "$OUT"
        echo "▸ generating Kotlin bindings into $OUT"
        cd "$BRIDGE_DIR"
        cargo run --quiet --bin uniffi-bindgen -- generate \
            --library "$BRIDGE_DIR/target/debug/libsnackpilot_cmp_bridge.so" \
            --language kotlin --out-dir "$OUT" 2>/dev/null \
          || cargo run --quiet --bin uniffi-bindgen -- generate \
            --library "$BRIDGE_DIR/target/debug/libsnackpilot_cmp_bridge.dylib" \
            --language kotlin --out-dir "$OUT"
        find "$OUT" -name '*.kt' | sed 's/^/  /'
        ;;
    ios)
        OUT="$UI_CMP/shared/src/nativeInterop/cinterop"
        mkdir -p "$OUT"
        TMP="$BRIDGE_DIR/target/bindings-swift"
        rm -rf "$TMP" && mkdir -p "$TMP"
        echo "▸ generating the C header for the iOS shell"
        cd "$BRIDGE_DIR"
        # uniffi-bindgen reads the host dylib, so build the crate first (a fresh clone has no
        # target/debug yet; `cargo run` alone only builds the bin).
        cargo build --locked
        cargo run --quiet --bin uniffi-bindgen -- generate \
            --library "$BRIDGE_DIR/target/debug/libsnackpilot_cmp_bridge.dylib" \
            --language swift --out-dir "$TMP"
        cp "$TMP/snackpilot_cmp_bridgeFFI.h" "$OUT/"
        cp "$TMP/snackpilot_cmp_bridge.swift" "$OUT/snackpilot_cmp_bridge.swift"
        cat > "$OUT/bridge.def" <<'DEF'
headers = snackpilot_cmp_bridgeFFI.h
package = bridgeffi
DEF
        rm -rf "$TMP"
        echo "▸ $(ls -1 "$OUT")"
        ;;
    *)
        echo "usage: $0 [kotlin|ios]" >&2
        exit 2
        ;;
esac
