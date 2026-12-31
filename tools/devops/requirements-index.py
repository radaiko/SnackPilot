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

ID_RE = re.compile(r"^REQ-[A-Z]+-\d+$")
MARKER_RE = re.compile(r"^>\s+\*\*(REQ-[A-Z]+-\d+)\*\*\s+[—-]\s*(.+?)\s*$")
HEADING_RE = re.compile(r"^(#{1,6})\s+(.*)$")
TAG_RE = re.compile(r"@req\s+(REQ-[A-Z]+-\d+)\b")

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


def slugify(heading: str) -> str:
    slug = re.sub(r"[^\w\s-]", "", heading.strip().lower())
    slug = re.sub(r"\s", "-", slug)
    return slug


def discover_markers(root: Path) -> list[dict[str, Any]]:
    requirements: list[dict[str, Any]] = []
    errors: list[str] = []
    seen: set[str] = set()
    docs = root / "docs" / "requirements"
    for path in sorted(docs.rglob("*.md")):
        rel = path.relative_to(root).as_posix()
        heading_slug: str | None = None
        in_fence = False
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if line.lstrip().startswith(("```", "~~~")):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            heading = HEADING_RE.match(line)
            if heading:
                heading_slug = slugify(heading.group(2))
                continue
            marker = MARKER_RE.match(line)
            if not marker:
                continue
            req_id, statement = marker.group(1), marker.group(2).strip()
            where = f"{rel}:{lineno}"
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
        raise SystemExit("\n".join(errors))
    return requirements


def parse_manifest(root: Path) -> tuple[list[str], list[str], dict[str, str], dict[str, list[str]]]:
    lines = (root / "verification.yaml").read_text(encoding="utf-8").splitlines()

    def scalar_list(key: str) -> list[str]:
        for line in lines:
            match = re.match(rf"^{re.escape(key)}:\s*\[(.*)\]\s*$", line)
            if match:
                return [item.strip() for item in match.group(1).split(",") if item.strip()]
        return []

    def section(name: str) -> list[str]:
        start = None
        for index, line in enumerate(lines):
            if re.match(rf"^{re.escape(name)}:", line):
                start = index + 1
                break
        if start is None:
            return []
        result: list[str] = []
        for line in lines[start:]:
            if line and not line[0].isspace() and not line.startswith("#"):
                break
            result.append(line)
        return result

    layers = scalar_list("layers")
    test_roots = [line.strip()[2:].strip() for line in section("test_roots") if line.strip().startswith("- ")]

    waivers: dict[str, str] = {}
    for line in section("not_applicable"):
        match = re.match(r"^\s*-\s+req:\s*(\S+)\s*$", line)
        if match:
            waivers[match.group(1)] = ""

    journeys: dict[str, list[str]] = {}
    current_reqs: list[str] = []
    for line in section("journeys"):
        if re.match(r"^\s{2}-\s+id:", line):
            current_reqs = []
            continue
        reqs_match = re.match(r"^\s{4}reqs:\s*\[(.*)\]\s*$", line)
        if reqs_match:
            current_reqs = [item.strip() for item in reqs_match.group(1).split(",") if item.strip()]
            continue
        required_match = re.match(r"^\s{4}required:\s*\[(.*)\]\s*$", line)
        if required_match and current_reqs:
            required = [item.strip() for item in required_match.group(1).split(",") if item.strip()]
            for req_id in current_reqs:
                bucket = journeys.setdefault(req_id, [])
                for layer in required:
                    if layer not in bucket:
                        bucket.append(layer)
    for req_id, required in journeys.items():
        journeys[req_id] = sorted(required, key=lambda layer: layers.index(layer) if layer in layers else len(layers))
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
    markers = discover_markers(root)
    marker_ids = {req["id"] for req in markers}
    manifest_layers, _test_roots, waivers, journeys = parse_manifest(root)

    for req_id in sorted(set(waivers) | set(journeys)):
        if req_id not in marker_ids:
            errors.append(f"verification.yaml references unknown requirement {req_id}")
    for req_id in sorted(marker_ids):
        if req_id not in waivers and req_id not in journeys:
            # Not an error: an unclassified requirement is still a valid index entry.
            pass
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
