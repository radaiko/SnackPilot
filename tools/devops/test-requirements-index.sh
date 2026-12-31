#!/usr/bin/env bash
# Self-test for tools/devops/requirements-index.py. Run: bash tools/devops/test-requirements-index.sh
set -uo pipefail
script="$(cd "$(dirname "$0")" && pwd)/requirements-index.py"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT

fails=0
assert() { if eval "$1"; then echo "ok: $2"; else echo "FAIL: $2"; fails=$((fails+1)); fi; }

mkdir -p "$tmp/docs/requirements" "$tmp/src/core"
cat > "$tmp/docs/requirements/ui.md" <<'EOF'
# UI

## 1. Buttons

> **REQ-UI-01** — Buttons SHALL be 48 px high.
EOF
cat > "$tmp/verification.yaml" <<'EOF'
schema_version: 1
requirements:
  source: yaml
  path: docs/requirements/requirements.yaml
test_roots:
  - src/core
layers: [unit, simulator]
journeys:
  - id: ui-buttons
    reqs: [REQ-UI-01]
    required: [unit, simulator]
not_applicable: []
EOF
# Minimal paths are enough for the check: empty not_applicable/journeys sections parse cleanly.
printf 'fn test_buttons() { /* @req REQ-UI-01 */ }\n' > "$tmp/src/core/lib.rs"

assert 'python3 "$script" --root "$tmp" --write >/dev/null && python3 "$script" --root "$tmp" --check >/dev/null' 'generates and validates the index'
assert 'grep -q "required_layers: \[unit, simulator\]" "$tmp/docs/requirements/requirements.yaml"' 'copies required layers from journeys'
assert 'grep -q "source: \"docs/requirements/ui.md#1-buttons\"" "$tmp/docs/requirements/requirements.yaml"' 'derives the source heading anchor'

echo '> **REQ-UI-01** — Stale statement.' >> "$tmp/docs/requirements/ui.md"
assert '! python3 "$script" --root "$tmp" --check >/dev/null 2>&1' 'rejects a stale index'

sed -i '$d' "$tmp/docs/requirements/ui.md"
python3 "$script" --root "$tmp" --write >/dev/null
printf 'fn test_bad() { /* @req %s */ }\n' 'REQ-UI-99' >> "$tmp/src/core/lib.rs"
assert '! python3 "$script" --root "$tmp" --check 2>&1 | grep -q "unknown requirement REQ-UI-99"' 'rejects an unknown @req tag'

if [ "$fails" -ne 0 ]; then echo "$fails test(s) failed"; exit 1; fi
echo "all requirements-index tests passed"
