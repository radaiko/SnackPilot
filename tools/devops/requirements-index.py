#!/usr/bin/env python3
"""Generate and lint the machine-readable requirement index.

docs/requirements/ is the single requirement authority. Each requirement is
declared in its documentation section as a one-line blockquote:

    > **REQ-NTF-01** — <one-line statement>

`--write` scans those markers and verification.yaml and regenerates
docs/requirements/requirements.yaml with the statement, source section anchor
and the required verification layers from the manifest journeys. `--check`
fails when the index is stale, an ID is missing/duplicated, a manifest
requirement is unknown, or an @req tag names an unknown requirement.

Stdlib only.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

ID_PATTERN = r"REQ-[A-Z]+-\d+"
ID_RE = re.compile(rf"^{ID_PATTERN}$")
MARKER_START_RE = re.compile(r"^(\s*)>\s*(?:\*+\s*)?REQ-")
MARKER_FULL_RE = re.compile(r"^> \*\*(REQ-[^*]+)\*\* [—-]\s*(.*)$")
HEADING_RE = re.compile(r"^(#{1,6})\s+(.*)$")
TAG_RE = re.compile(rf"@req\s+({ID_PATTERN})\b")
MANIFEST_SOURCE = "yaml"
MANIFEST_PATH = "docs/requirements/requirements.yaml"

SKIP_DIRS = {
    ".git",
    ".pi",
    "target",
    "build",
    "dist",
    "node_modules",
    ".gradle",
    "__pycache__",
}
CODE_SUFFIXES = {".rs", ".py", ".kt", ".kts", ".swift", ".sh", ".bash", ".yaml", ".yml"}


class YamlError(ValueError):
    pass


def slugify(heading: str) -> str:
    slug = re.sub(r"[^\w\s-]", "", heading.strip().lower())
    return re.sub(r"\s", "-", slug)


def _strip_comment(line: str) -> str:
    quote: str | None = None
    i = 0
    while i < len(line):
        ch = line[i]
        if quote == '"':
            if ch == "\\":
                i += 2
                continue
            if ch == '"':
                quote = None
        elif quote == "'":
            if ch == "'":
                if i + 1 < len(line) and line[i + 1] == "'":
                    i += 2
                    continue
                quote = None
        else:
            if ch in ('"', "'"):
                quote = ch
            elif ch == "#" and (i == 0 or line[i - 1] in " \t"):
                return line[:i].rstrip()
        i += 1
    return line.rstrip()


def _parse_quoted(text: str, lineno: int) -> tuple[str, int]:
    quote = text[0]
    if quote == '"':
        i = 1
        while i < len(text):
            if text[i] == "\\":
                i += 2
                continue
            if text[i] == '"':
                try:
                    return json.loads(text[: i + 1]), i + 1
                except json.JSONDecodeError as exc:
                    raise YamlError(f"line {lineno}: invalid double-quoted scalar: {exc}") from exc
            i += 1
        raise YamlError(f"line {lineno}: unterminated double-quoted scalar")
    i = 1
    parts: list[str] = []
    while i < len(text):
        if text[i] == "'":
            if i + 1 < len(text) and text[i + 1] == "'":
                parts.append("'")
                i += 2
                continue
            return "".join(parts), i + 1
        parts.append(text[i])
        i += 1
    raise YamlError(f"line {lineno}: unterminated single-quoted scalar")


def _split_flow_items(inner: str, lineno: int) -> list[str]:
    items: list[str] = []
    start = 0
    depth = 0
    quote: str | None = None
    i = 0
    while i < len(inner):
        ch = inner[i]
        if quote == '"':
            if ch == "\\":
                i += 2
                continue
            if ch == '"':
                quote = None
        elif quote == "'":
            if ch == "'":
                if i + 1 < len(inner) and inner[i + 1] == "'":
                    i += 2
                    continue
                quote = None
        else:
            if ch in ('"', "'"):
                quote = ch
            elif ch in "[{":
                depth += 1
            elif ch in "]}":
                depth -= 1
            elif ch == "," and depth == 0:
                items.append(inner[start:i].strip())
                start = i + 1
        i += 1
    if quote is not None or depth != 0:
        raise YamlError(f"line {lineno}: unterminated flow sequence")
    tail = inner[start:].strip()
    if tail or items:
        items.append(tail)
    if any(item == "" for item in items):
        raise YamlError(f"line {lineno}: empty item in flow sequence")
    return items


def _parse_scalar(text: str, lineno: int) -> Any:
    text = text.strip()
    if not text:
        raise YamlError(f"line {lineno}: empty scalar")
    if text[0] in "|>":
        raise YamlError(f"line {lineno}: block scalars are not supported in verification.yaml parsing")
    if text[0] in "&*!":
        raise YamlError(f"line {lineno}: YAML anchors, aliases and tags are not supported")
    if text[0] == "[":
        if not text.endswith("]"):
            raise YamlError(f"line {lineno}: inline list must end with ']'")
        return [_parse_scalar(item, lineno) for item in _split_flow_items(text[1:-1], lineno)]
    if text[0] == "{":
        raise YamlError(f"line {lineno}: inline maps are not supported in verification.yaml parsing")
    if text[0] in ('"', "'"):
        value, end = _parse_quoted(text, lineno)
        if text[end:].strip():
            raise YamlError(f"line {lineno}: unexpected trailing content {text[end:]!r}")
        return value
    if text[0] in "-?:,[]{}#&*!|>%@`":
        raise YamlError(f"line {lineno}: unsupported YAML syntax {text!r}")
    return text


def _split_mapping(content: str, lineno: int) -> tuple[str, str] | None:
    quote: str | None = None
    i = 0
    while i < len(content):
        ch = content[i]
        if quote == '"':
            if ch == "\\":
                i += 2
                continue
            if ch == '"':
                quote = None
        elif quote == "'":
            if ch == "'":
                if i + 1 < len(content) and content[i + 1] == "'":
                    i += 2
                    continue
                quote = None
        else:
            if ch in ('"', "'"):
                quote = ch
            elif ch == ":" and (i + 1 == len(content) or content[i + 1] in " \t"):
                key_text = content[:i].strip()
                if not key_text:
                    raise YamlError(f"line {lineno}: empty mapping key")
                if key_text[0] in ('"', "'"):
                    key, end = _parse_quoted(key_text, lineno)
                    if key_text[end:].strip():
                        raise YamlError(f"line {lineno}: unexpected trailing content in mapping key")
                else:
                    key = key_text
                return str(key), content[i + 1 :].strip()
        i += 1
    return None


def _parse_yaml(text: str) -> Any:
    tokens: list[tuple[int, str, int]] = []
    for lineno, raw in enumerate(text.splitlines(), 1):
        cleaned = _strip_comment(raw)
        if not cleaned.strip():
            continue
        leading = cleaned[: len(cleaned) - len(cleaned.lstrip(" \t"))]
        if "\t" in leading:
            raise YamlError(f"line {lineno}: tabs are not allowed for indentation")
        indent = len(leading)
        tokens.append((indent, cleaned.strip(), lineno))
    if not tokens:
        return None

    def parse_node(index: int, indent: int) -> tuple[Any, int]:
        content = tokens[index][1]
        if content == "-" or content.startswith("- "):
            return parse_sequence(index, indent)
        if _split_mapping(content, tokens[index][2]) is not None:
            return parse_mapping(index, indent)
        return _parse_scalar(content, tokens[index][2]), index + 1

    def parse_sequence(index: int, indent: int) -> tuple[list[Any], int]:
        items: list[Any] = []
        while index < len(tokens):
            line_indent, content, lineno = tokens[index]
            if line_indent != indent or not (content == "-" or content.startswith("- ")):
                break
            rest = content[1:].strip()
            if not rest:
                index += 1
                if index < len(tokens) and tokens[index][0] > indent:
                    value, index = parse_node(index, tokens[index][0])
                else:
                    value = None
                items.append(value)
                continue
            mapping = _split_mapping(rest, lineno)
            if mapping is not None:
                tokens[index] = (indent + 2, rest, lineno)
                value, index = parse_mapping(index, indent + 2)
                items.append(value)
            else:
                items.append(_parse_scalar(rest, lineno))
                index += 1
        return items, index

    def parse_mapping(index: int, indent: int) -> tuple[dict[str, Any], int]:
        mapping: dict[str, Any] = {}
        while index < len(tokens):
            line_indent, content, lineno = tokens[index]
            if line_indent != indent or content == "-" or content.startswith("- "):
                break
            split = _split_mapping(content, lineno)
            if split is None:
                raise YamlError(f"line {lineno}: expected a mapping entry, got {content!r}")
            key, value_text = split
            if key in mapping:
                raise YamlError(f"line {lineno}: duplicate mapping key {key!r}")
            index += 1
            if value_text:
                mapping[key] = _parse_scalar(value_text, lineno)
            elif index < len(tokens) and tokens[index][0] > indent:
                mapping[key], index = parse_node(index, tokens[index][0])
            else:
                mapping[key] = None
        return mapping, index

    value, index = parse_node(0, tokens[0][0])
    if index != len(tokens):
        raise YamlError(f"line {tokens[index][2]}: unexpected indentation or trailing content")
    return value


def discover_markers(root: Path) -> list[dict[str, Any]]:
    requirements: list[dict[str, Any]] = []
    errors: list[str] = []
    seen: set[str] = set()
    docs = root / "docs" / "requirements"
    for path in sorted(docs.rglob("*.md")):
        rel = path.relative_to(root).as_posix()
        heading_slug: str | None = None
        slug_counts: dict[str, int] = {}
        in_fence = False
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if line.lstrip().startswith(("```", "~~~")):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            heading = HEADING_RE.match(line)
            if heading:
                base = slugify(heading.group(2))
                count = slug_counts.get(base, 0)
                slug_counts[base] = count + 1
                heading_slug = base if count == 0 else f"{base}-{count}"
                continue
            start = MARKER_START_RE.match(line)
            if not start:
                continue
            where = f"{rel}:{lineno}"
            if start.group(1):
                errors.append(f"{where}: requirement marker must not be indented")
                continue
            marker = MARKER_FULL_RE.match(line)
            if not marker:
                errors.append(f"{where}: malformed requirement marker")
                continue
            req_id, statement = marker.group(1), marker.group(2).strip()
            if not ID_RE.fullmatch(req_id):
                errors.append(f"{where}: invalid requirement id {req_id!r}")
                continue
            if req_id in seen:
                errors.append(f"{where}: duplicate requirement id {req_id}")
                continue
            if heading_slug is None:
                errors.append(f"{where}: {req_id} has no enclosing heading")
                continue
            if not statement:
                errors.append(f"{where}: {req_id} has an empty statement")
                continue
            seen.add(req_id)
            requirements.append(
                {
                    "id": req_id,
                    "text": statement,
                    "source": f"{rel}#{heading_slug}",
                }
            )
    if errors:
        raise ValueError("\n".join(errors))
    return requirements


def parse_manifest(root: Path) -> tuple[list[str], list[str], dict[str, str], dict[str, list[str]]]:
    data = _parse_yaml((root / "verification.yaml").read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise YamlError("verification.yaml must be a mapping")

    reqs = data.get("requirements")
    if not isinstance(reqs, dict):
        raise YamlError("verification.yaml: requirements mapping is missing")
    if reqs.get("source") != MANIFEST_SOURCE:
        raise YamlError(
            f"verification.yaml: requirements.source must be {MANIFEST_SOURCE!r}, got {reqs.get('source')!r}"
        )
    if reqs.get("path") != MANIFEST_PATH:
        raise YamlError(
            f"verification.yaml: requirements.path must be {MANIFEST_PATH!r}, got {reqs.get('path')!r}"
        )
    if reqs.get("id_pattern") != ID_PATTERN:
        raise YamlError(
            f"verification.yaml: requirements.id_pattern must be {ID_PATTERN!r}, got {reqs.get('id_pattern')!r}"
        )

    def string_list(key: str, *, required: bool = False) -> list[str]:
        value = data.get(key)
        if value is None:
            if required:
                raise YamlError(f"verification.yaml: {key} is missing")
            return []
        if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
            raise YamlError(f"verification.yaml: {key} must be a list of strings")
        return value

    layers = string_list("layers", required=True)
    test_roots = string_list("test_roots")

    waivers: dict[str, str] = {}
    raw_waivers = data.get("not_applicable")
    if raw_waivers is not None:
        if not isinstance(raw_waivers, list):
            raise YamlError("verification.yaml: not_applicable must be a list")
        for entry in raw_waivers:
            if not isinstance(entry, dict):
                raise YamlError("verification.yaml: each not_applicable entry must be a mapping")
            req_id = entry.get("req")
            reason = entry.get("reason")
            if not isinstance(req_id, str) or not isinstance(reason, str) or not reason:
                raise YamlError(
                    "verification.yaml: each not_applicable entry needs string req and reason"
                )
            if req_id in waivers:
                raise YamlError(f"verification.yaml: duplicate not_applicable req {req_id}")
            waivers[req_id] = reason

    journeys: dict[str, list[str]] = {}
    raw_journeys = data.get("journeys")
    if raw_journeys is not None:
        if not isinstance(raw_journeys, list):
            raise YamlError("verification.yaml: journeys must be a list")
        for journey in raw_journeys:
            if not isinstance(journey, dict):
                raise YamlError("verification.yaml: each journey must be a mapping")
            reqs_value = journey.get("reqs")
            required_value = journey.get("required")
            if not isinstance(reqs_value, list) or not all(
                isinstance(item, str) for item in reqs_value
            ):
                raise YamlError(
                    f"verification.yaml: journey {journey.get('id')!r} needs a reqs list of strings"
                )
            if not isinstance(required_value, list) or not all(
                isinstance(item, str) for item in required_value
            ):
                raise YamlError(
                    f"verification.yaml: journey {journey.get('id')!r} needs a required list of strings"
                )
            for req_id in reqs_value:
                bucket = journeys.setdefault(req_id, [])
                for layer in required_value:
                    if layer not in bucket:
                        bucket.append(layer)

    for req_id, required in journeys.items():
        journeys[req_id] = sorted(
            required, key=lambda layer: layers.index(layer) if layer in layers else len(layers)
        )
    return layers, test_roots, waivers, journeys


def scan_tags(root: Path) -> set[str]:
    tags: set[str] = set()
    for path in sorted(root.rglob("*")):
        if not path.is_file() or path.suffix.lower() not in CODE_SUFFIXES:
            continue
        rel = path.relative_to(root)
        if any(part in SKIP_DIRS for part in rel.parts[:-1]):
            continue
        if rel.parts[0] == "openspec":
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        tags.update(TAG_RE.findall(text))
    return tags


def render(requirements: list[dict[str, Any]]) -> str:
    lines = [
        "# Generated by tools/devops/requirements-index.py from the REQ markers in",
        "# docs/requirements/ and verification.yaml. Do not edit by hand;",
        "# run `make reqs-index` after changing a requirement marker or journey.",
        "schema_version: 1",
        "requirements:",
    ]
    for req in requirements:
        layers = req["required_layers"]
        layer_text = "[" + ", ".join(str(layer) for layer in layers) + "]"
        lines.append(f"  - id: {req['id']}")
        lines.append(f"    text: {json.dumps(req['text'], ensure_ascii=False)}")
        lines.append(f"    source: {json.dumps(req['source'], ensure_ascii=False)}")
        lines.append(f"    required_layers: {layer_text}")
    return "\n".join(lines) + "\n"


def build(root: Path) -> tuple[str, list[str]]:
    errors: list[str] = []
    try:
        markers = discover_markers(root)
    except ValueError as exc:
        return "", str(exc).splitlines()
    marker_ids = {req["id"] for req in markers}
    try:
        manifest_layers, _test_roots, waivers, journeys = parse_manifest(root)
    except YamlError as exc:
        return "", [str(exc)]

    for req_id in sorted(set(waivers) | set(journeys)):
        if req_id not in marker_ids:
            errors.append(f"verification.yaml references unknown requirement {req_id}")
    for req_id, required in journeys.items():
        unknown = [layer for layer in required if layer not in manifest_layers]
        if unknown:
            errors.append(f"verification.yaml journey for {req_id} uses unknown layers {unknown}")

    tags = scan_tags(root)
    for tag in sorted(tags - marker_ids):
        errors.append(f"@req tag references unknown requirement {tag}")

    ordered = sorted(
        markers,
        key=lambda req: (req["id"].rsplit("-", 1)[0], int(req["id"].rsplit("-", 1)[1])),
    )
    for req in ordered:
        req["required_layers"] = journeys.get(req["id"], [])
    return render(ordered), errors


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write", action="store_true", help="regenerate docs/requirements/requirements.yaml")
    mode.add_argument("--check", action="store_true", help="check the generated index is current (default)")
    parser.add_argument("--root", default=None, help="repository root (default: this checkout)")
    args = parser.parse_args(argv[1:])
    root = Path(args.root).resolve() if args.root else Path(__file__).resolve().parents[2]
    output_path = root / "docs" / "requirements" / "requirements.yaml"

    rendered, errors = build(root)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    if args.write:
        output_path.write_text(rendered, encoding="utf-8")
        print(f"wrote {output_path.relative_to(root)}")
        return 0
    if not output_path.exists():
        print(f"missing {output_path.relative_to(root)}; run `make reqs-index`", file=sys.stderr)
        return 1
    current = output_path.read_text(encoding="utf-8")
    if current != rendered:
        print(
            "docs/requirements/requirements.yaml is stale; run `make reqs-index`",
            file=sys.stderr,
        )
        return 1
    print(f"requirements index OK ({rendered.count('  - id: ')} requirements)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
