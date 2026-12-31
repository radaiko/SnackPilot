#!/usr/bin/env python3
"""Convert `cargo test` text output to reqverify's libtest JSON-lines format.

reqverify ingests libtest JSON (`cargo nextest --message-format libtest-json` or a
nightly `--format json` run). Stable `cargo test` only prints human text, so this
reads the `test <name> ... ok|FAILED|ignored` lines and emits one JSON object per test.

    cargo test ... 2>&1 | tee /tmp/core-test.txt
    verification/tools/cargo-test-to-libtest.py /tmp/core-test.txt > /tmp/core.jsonl

Stdlib only. Exits non-zero if no test lines were found (wrong file or failed build).
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

TEST_LINE = re.compile(r"^test (?P<name>\S+) \.\.\. (?P<status>ok|FAILED|ignored)(?:,.*)?$")
STATUS = {"ok": "passed", "FAILED": "failed", "ignored": "skipped"}


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__.strip().splitlines()[-1], file=sys.stderr)
        return 2
    path = Path(argv[1])
    count = 0
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        match = TEST_LINE.match(line.strip())
        if not match:
            continue
        outcome = STATUS[match.group("status")]
        event = {"type": "test", "name": match.group("name"), "event": outcome}
        print(json.dumps(event, sort_keys=True))
        count += 1
    if count == 0:
        print(f"no cargo test result lines found in {path}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
