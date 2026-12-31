#!/usr/bin/env bash
# Self-test for tools/devops/requirements-index.py. Run: bash tools/devops/test-requirements-index.sh
set -uo pipefail
script="$(cd "$(dirname "$0")" && pwd)/requirements-index.py"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT

fails=0
assert() {
  if eval "$1"; then echo "ok: $2"; else echo "FAIL: $2"; fails=$((fails+1)); fi
}
expect_fail() {
  local label="$1" pattern="$2"; shift 2
  local out rc
  out="$("$@" 2>&1)"; rc=$?
  if [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -qE "$pattern"; then
    echo "ok: $label"
  else
    echo "FAIL: $label (rc=$rc, output: $out)"
    fails=$((fails+1))
  fi
}

mkdir -p "$tmp/docs/requirements" "$tmp/src/core"
cat > "$tmp/docs/requirements/ui.md" <<'EOF'
# UI

## 1. Buttons

> **REQ-UI-01** — Buttons SHALL be 48 px high.

## 1. Buttons

> **REQ-UI-02** — Buttons SHALL be disabled while busy.

## 2. Rows

> **REQ-UI-03** — Rows SHALL wrap.
EOF
cat > "$tmp/verification.yaml" <<'EOF'
schema_version: 1
requirements:
  source: yaml
  path: docs/requirements/requirements.yaml
  id_pattern: "REQ-[A-Z]+-\\d+"
test_roots:
  - src/core
layers: [unit, simulator]
not_applicable:
  - req: REQ-UI-02
    reason: "covered elsewhere"
journeys:
  - id: ui-buttons
    required:
      - unit  # core unit evidence
      - simulator
    reqs:
      - REQ-UI-01
  - id: ui-inline
    reqs: [REQ-UI-03]  # inline comment
    required: [unit]  # trailing comment
EOF
printf 'fn test_buttons() { /* @req %s */ }\n' 'REQ-UI-01' > "$tmp/src/core/lib.rs"

cp "$tmp/docs/requirements/ui.md" "$tmp/ui.md.orig"
cp "$tmp/verification.yaml" "$tmp/verification.yaml.orig"
cp "$tmp/src/core/lib.rs" "$tmp/lib.rs.orig"
restore() {
  cp "$tmp/ui.md.orig" "$tmp/docs/requirements/ui.md"
  cp "$tmp/verification.yaml.orig" "$tmp/verification.yaml"
  cp "$tmp/lib.rs.orig" "$tmp/src/core/lib.rs"
}

assert 'python3 "$script" --root "$tmp" --write >/dev/null && python3 "$script" --root "$tmp" --check >/dev/null' 'generates and validates the index'
assert 'grep -q "required_layers: \[unit, simulator\]" "$tmp/docs/requirements/requirements.yaml"' 'supports block lists, reordered keys and comments'
assert 'grep -q "source: \"docs/requirements/ui.md#1-buttons\"" "$tmp/docs/requirements/requirements.yaml"' 'derives the first heading anchor'
assert 'grep -q "source: \"docs/requirements/ui.md#1-buttons-1\"" "$tmp/docs/requirements/requirements.yaml"' 'disambiguates repeated headings like GitHub'
assert 'grep -q "source: \"docs/requirements/ui.md#2-rows\"" "$tmp/docs/requirements/requirements.yaml"' 'supports inline lists with trailing comments'

# Stale generated index (statement changed, IDs unchanged).
sed 's/Buttons SHALL be 48 px high./Buttons SHALL be 44 px high./' "$tmp/docs/requirements/ui.md" > "$tmp/ui.new" && mv "$tmp/ui.new" "$tmp/docs/requirements/ui.md"
expect_fail 'rejects a stale index' 'requirements.yaml is stale' python3 "$script" --root "$tmp" --check
restore

# Duplicate IDs.
printf '\n> **REQ-UI-01** — Duplicate.\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects a duplicate ID' 'duplicate requirement id REQ-UI-01' python3 "$script" --root "$tmp" --check
restore

# Malformed markers.
printf '\n> **REQ-UI-0X** — Bad id.\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects an invalid marker ID' 'invalid requirement id' python3 "$script" --root "$tmp" --check
restore
printf '\n> **REQ-UI-04** missing separator\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects a malformed marker' 'malformed requirement marker' python3 "$script" --root "$tmp" --check
restore
printf '\n> **REQ-UI-04* missing close star\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects a marker with broken closing bold syntax' 'malformed requirement marker' python3 "$script" --root "$tmp" --check
restore
printf '\n> *REQ-UI-04** broken opening bold syntax\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects a marker with broken opening bold syntax' 'malformed requirement marker' python3 "$script" --root "$tmp" --check
restore
printf '\n> REQ-UI-04 no bold syntax\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects a blockquote declaration without bold syntax' 'malformed requirement marker' python3 "$script" --root "$tmp" --check
restore
printf '\n  > **REQ-UI-04** — Indented.\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects an indented marker' 'must not be indented' python3 "$script" --root "$tmp" --check
restore
printf '\n> **REQ-UI-04** —\n' >> "$tmp/docs/requirements/ui.md"
expect_fail 'rejects an empty marker statement' 'empty statement' python3 "$script" --root "$tmp" --check
restore

# Quoted manifest keys must work the same as plain keys.
sed 's/^not_applicable:/"not_applicable":/; s/^journeys:/"journeys":/' "$tmp/verification.yaml" > "$tmp/verification.yaml.new"
mv "$tmp/verification.yaml.new" "$tmp/verification.yaml"
assert 'python3 "$script" --root "$tmp" --write >/dev/null && python3 "$script" --root "$tmp" --check >/dev/null' 'parses quoted manifest keys'
assert 'grep -q "required_layers: \[unit, simulator\]" "$tmp/docs/requirements/requirements.yaml"' 'quoted journeys keep required layers'
restore

# Unknown manifest references.
awk '/^journeys:/{print "  - req: REQ-UI-99"; print "    reason: \"missing\""} {print}' \
  "$tmp/verification.yaml" > "$tmp/verification.yaml.new"
mv "$tmp/verification.yaml.new" "$tmp/verification.yaml"
expect_fail 'rejects an unknown waiver reference' 'unknown requirement REQ-UI-99' python3 "$script" --root "$tmp" --check
restore

# Wrong manifest requirement source/path.
sed 's|path: docs/requirements/requirements.yaml|path: openspec/specs|' "$tmp/verification.yaml" > "$tmp/verification.yaml.new" && mv "$tmp/verification.yaml.new" "$tmp/verification.yaml"
expect_fail 'rejects a wrong manifest requirement path' 'requirements.path must be' python3 "$script" --root "$tmp" --check
restore

# Unsupported manifest syntax must fail loudly, not drop references.
sed 's/    required: \[unit\]  # trailing comment/    required: {bad: syntax}/' "$tmp/verification.yaml" > "$tmp/verification.yaml.new" && mv "$tmp/verification.yaml.new" "$tmp/verification.yaml"
expect_fail 'rejects unsupported manifest syntax' 'unsupported|inline maps|expected' python3 "$script" --root "$tmp" --check
restore

# Unknown @req tag.
printf 'fn test_bad() { /* @req %s */ }\n' 'REQ-UI-99' >> "$tmp/src/core/lib.rs"
expect_fail 'rejects an unknown @req tag' 'unknown requirement REQ-UI-99' python3 "$script" --root "$tmp" --check
restore

if [ "$fails" -ne 0 ]; then echo "$fails test(s) failed"; exit 1; fi
echo "all requirements-index tests passed"
