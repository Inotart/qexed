#!/usr/bin/env python3
"""Export vanilla 26.4.1 (protocol 779) advancement JSON from joined-26.4.1.jar.

Usage (from crate root or workspace base):
    python tools/export_advancements.py                # export assets/vanilla/
    python tools/export_advancements.py --check        # verify assets/ == official jar (no writes)
    python tools/export_advancements.py --jar <path> --out <dir> [--check]

The exported JSON is canonical (sorted keys, 2-space indent, LF ending), so
`--check` detects any field-level drift against the official jar as well as
missing/extra files and CRLF line endings. Like qexed_recipe, all generated
JSON data needed by build.rs is committed under assets/vanilla/, so CI builds
never need the local (untracked) official jar.
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import sys
import zipfile
from pathlib import Path

CRATE_ROOT = Path(__file__).resolve().parent.parent
WORKSPACE_ROOT = CRATE_ROOT.parent.parent.parent
DEFAULT_JAR = (
    WORKSPACE_ROOT
    / "crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar"
)
DEFAULT_OUT = CRATE_ROOT / "assets/vanilla"
PREFIX = "data/minecraft/advancement/"
GAME_VERSION = "26.4.1"
PROTOCOL = 779
EXPECTED_COUNT = 1919


def canonical(data: object) -> str:
    return json.dumps(data, ensure_ascii=False, sort_keys=True, indent=2) + "\n"


def collect(jar: Path) -> dict[str, str]:
    """Return {relative asset path: canonical JSON text} for all advancement JSON."""
    if not jar.is_file():
        raise SystemExit(f"official jar not found: {jar}")
    files: dict[str, str] = {}
    with zipfile.ZipFile(jar) as archive:
        for name in archive.namelist():
            if name.startswith(PREFIX) and name.endswith(".json"):
                parsed = json.loads(archive.read(name).decode("utf-8"))
                rel = "minecraft/advancement/" + name[len(PREFIX) :]
                files[rel] = canonical(parsed)
    if len(files) != EXPECTED_COUNT:
        raise SystemExit(f"expected {EXPECTED_COUNT} advancements, found {len(files)} in {jar}")
    return dict(sorted(files.items()))


def manifest(files: dict[str, str], jar: Path) -> dict[str, object]:
    trigger_counts: collections.Counter[str] = collections.Counter()
    frame_counts: collections.Counter[str] = collections.Counter()
    display_count = 0
    for text in files.values():
        data = json.loads(text)
        for criterion in data.get("criteria", {}).values():
            trigger_counts[str(criterion.get("trigger", ""))] += 1
        display = data.get("display")
        if display:
            display_count += 1
            frame_counts[str(display.get("frame", "task"))] += 1
    digest = hashlib.sha256()
    for path, text in files.items():
        adv_id = "minecraft:" + path[len("minecraft/advancement/"):-len(".json")]
        digest.update(adv_id.encode("utf-8"))
        digest.update(b"\0")
        digest.update(text.encode("utf-8"))
    return {
        "schema_version": 1,
        "generated_by": "qexed_advancement/tools/export_advancements.py",
        "game_version": GAME_VERSION,
        "protocol": PROTOCOL,
        "source_jar": jar.name,
        "advancement_count": len(files),
        "display_count": display_count,
        "trigger_count": len(trigger_counts),
        "trigger_counts": dict(sorted(trigger_counts.items())),
        "frame_counts": dict(sorted(frame_counts.items())),
        "sha256": digest.hexdigest(),
    }


def collect_exported(out: Path) -> dict[str, str]:
    base = out / "minecraft/advancement"
    if not base.is_dir():
        raise SystemExit(f"exported advancement directory not found: {base}")
    files: dict[str, str] = {}
    for path in sorted(base.rglob("*.json")):
        rel = path.relative_to(out).as_posix()
        files[rel] = path.read_text(encoding="utf-8")
    return files


def check(files: dict[str, str], out: Path, jar: Path) -> int:
    problems: list[str] = []
    expected = manifest(files, jar)
    expected_paths = {out / rel for rel in files}
    actual_paths = set((out / "minecraft/advancement").rglob("*.json"))
    for extra in sorted(actual_paths - expected_paths):
        problems.append(f"extra file: {extra.relative_to(out).as_posix()}")
    for missing in sorted(expected_paths - actual_paths):
        problems.append(f"missing file: {missing.relative_to(out).as_posix()}")
    for rel, text in files.items():
        path = out / rel
        if not path.is_file():
            continue
        actual = path.read_bytes()
        if actual != text.encode("utf-8"):
            problems.append(f"content drift: {rel}")
        if b"\r\n" in actual:
            problems.append(f"CRLF line ending: {rel}")
    manifest_path = out / "manifest.json"
    if not manifest_path.is_file():
        problems.append("missing manifest.json")
    else:
        stored = json.loads(manifest_path.read_text(encoding="utf-8"))
        for key in ("advancement_count", "display_count", "trigger_count", "trigger_counts", "frame_counts", "sha256"):
            if stored.get(key) != expected[key]:
                problems.append(f"manifest mismatch: {key}")
    if problems:
        for line in problems[:40]:
            print(f"FAIL: {line}", file=sys.stderr)
        if len(problems) > 40:
            print(f"FAIL: ... and {len(problems) - 40} more", file=sys.stderr)
        return 1
    print(f"OK: {len(files)} advancement assets match {jar.name} (sha256={expected['sha256']})")
    return 0


def export(files: dict[str, str], out: Path, jar: Path) -> None:
    base = out / "minecraft/advancement"
    if base.is_dir():
        for old in base.rglob("*.json"):
            old.unlink()
    for rel, text in files.items():
        path = out / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("utf-8"))
    manifest_path = out / "manifest.json"
    manifest_path.write_text(canonical(manifest(files, jar)), encoding="utf-8", newline="\n")
    print(f"exported {len(files)} advancement assets to {base}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=DEFAULT_JAR)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    files = collect(args.jar)
    if args.check:
        return check(files, args.out, args.jar)
    export(files, args.out, args.jar)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
