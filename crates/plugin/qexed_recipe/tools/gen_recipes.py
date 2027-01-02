#!/usr/bin/env python3
"""Export vanilla 26.4.1 (protocol 779) recipe/tag JSON from joined-26.4.1.jar.

Usage (from crate root or workspace root):
    python3 tools/gen_recipes.py                # export assets/vanilla/
    python3 tools/gen_recipes.py --check        # verify assets/ == official jar (no writes)
    python3 tools/gen_recipes.py --check-assets # verify committed assets only (CI, no jar needed)
    python3 tools/gen_recipes.py --jar <path> --out <dir> [--check | --check-assets]

The exported JSON is canonical (sorted keys, 2-space indent, LF ending), so
`--check` detects any field-level drift against the official jar as well as
missing/extra files and CRLF line endings; `--check-assets` verifies the
committed JSON/manifest self-consistency without the jar.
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

GAME_VERSION = "26.4.1"
PROTOCOL = 779
RECIPE_PREFIX = "data/minecraft/recipe/"
TAG_PREFIX = "data/minecraft/tags/item/"
MANIFEST_NAME = "manifest.json"


def canonical(data: object) -> str:
    return json.dumps(data, ensure_ascii=False, sort_keys=True, indent=2) + "\n"


def collect(jar: Path) -> dict[str, str]:
    """Return {relative asset path: canonical JSON text} for recipes and item tags."""
    if not jar.is_file():
        raise SystemExit(f"official jar not found: {jar}")
    files: dict[str, str] = {}
    with zipfile.ZipFile(jar) as archive:
        for name in archive.namelist():
            if name.endswith(".json") and (
                name.startswith(RECIPE_PREFIX) or name.startswith(TAG_PREFIX)
            ):
                parsed = json.loads(archive.read(name).decode("utf-8"))
                rel = name[len("data/") :]
                files[rel] = canonical(parsed)
    if not files:
        raise SystemExit(f"no data/minecraft/recipe/*.json found in {jar}")
    return dict(sorted(files.items()))


def manifest(files: dict[str, str], jar: Path) -> dict[str, object]:
    recipes = {k: v for k, v in files.items() if k.startswith("minecraft/recipe/")}
    tags = {k: v for k, v in files.items() if k.startswith("minecraft/tags/item/")}
    type_counts: collections.Counter[str] = collections.Counter()
    for text in recipes.values():
        type_counts[str(json.loads(text).get("type", ""))] += 1

    digest = hashlib.sha256()
    for path, text in files.items():
        digest.update(path.encode("utf-8"))
        digest.update(b"\0")
        digest.update(text.encode("utf-8"))
    return {
        "schema_version": 1,
        "generated_by": "qexed_recipe/tools/gen_recipes.py",
        "game_version": GAME_VERSION,
        "protocol": PROTOCOL,
        "source_jar": jar.name,
        "recipe_count": len(recipes),
        "tag_count": len(tags),
        "type_counts": dict(sorted(type_counts.items())),
        "sha256": digest.hexdigest(),
    }


def check(files: dict[str, str], out: Path, jar: Path) -> int:
    expected = manifest(files, jar)
    problems: list[str] = []

    expected_paths = {out / rel for rel in files}
    for rel, text in files.items():
        path = out / rel
        if not path.is_file():
            problems.append(f"missing: {rel}")
            continue
        raw = path.read_bytes()
        if b"\r\n" in raw:
            problems.append(f"CRLF: {rel}")
        actual = raw.decode("utf-8")
        if actual != text:
            try:
                actual_data = json.loads(actual)
                expected_data = json.loads(text)
                if actual_data != expected_data:
                    problems.append(f"content drift: {rel}")
                else:
                    problems.append(f"format drift: {rel}")
            except (UnicodeDecodeError, json.JSONDecodeError):
                problems.append(f"invalid JSON: {rel}")

    if out.is_dir():
        for path in sorted(out.rglob("*.json")):
            if path != out / MANIFEST_NAME and path not in expected_paths:
                problems.append(f"extra: {path.relative_to(out).as_posix()}")

    manifest_path = out / MANIFEST_NAME
    if not manifest_path.is_file():
        problems.append(f"missing: {MANIFEST_NAME}")
    else:
        raw = manifest_path.read_bytes()
        if b"\r\n" in raw:
            problems.append(f"CRLF: {MANIFEST_NAME}")
        try:
            actual_manifest = json.loads(raw.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            actual_manifest = None
        if actual_manifest != expected:
            problems.append(f"manifest drift: {MANIFEST_NAME}")

    if problems:
        for problem in problems[:40]:
            print(f"[FAIL] {problem}", file=sys.stderr)
        if len(problems) > 40:
            print(f"[FAIL] ... {len(problems) - 40} more", file=sys.stderr)
        print(
            f"--check FAILED: {len(problems)} drift(s) against {jar.name} "
            f"({expected['recipe_count']} recipes, {expected['tag_count']} tags)",
            file=sys.stderr,
        )
        return 1
    print(
        f"--check OK: {expected['recipe_count']} recipes, {expected['tag_count']} tags, "
        f"{len(expected['type_counts'])} types, sha256={expected['sha256']}",
        file=sys.stderr,
    )
    return 0


def check_assets(out: Path) -> int:
    """Verify committed assets against their manifest without needing the official jar."""
    manifest_path = out / MANIFEST_NAME
    if not manifest_path.is_file():
        print(f"[FAIL] missing: {MANIFEST_NAME}", file=sys.stderr)
        return 1
    raw_manifest = manifest_path.read_bytes()
    if b"\r\n" in raw_manifest:
        print(f"[FAIL] CRLF: {MANIFEST_NAME}", file=sys.stderr)
        return 1
    expected = json.loads(raw_manifest.decode("utf-8"))

    files: dict[str, str] = {}
    problems: list[str] = []
    for path in sorted(out.rglob("*.json")):
        if path == manifest_path:
            continue
        rel = path.relative_to(out).as_posix()
        raw = path.read_bytes()
        if b"\r\n" in raw:
            problems.append(f"CRLF: {rel}")
            continue
        text = raw.decode("utf-8")
        try:
            parsed = json.loads(text)
        except json.JSONDecodeError:
            problems.append(f"invalid JSON: {rel}")
            continue
        canonical_text = canonical(parsed)
        if text != canonical_text:
            problems.append(f"format drift: {rel}")
        files[rel] = canonical_text

    actual = manifest(files, Path(str(expected.get("source_jar", "joined-26.4.1.jar"))))
    if actual != expected:
        problems.append(f"manifest drift: {MANIFEST_NAME}")

    if problems:
        for problem in problems[:40]:
            print(f"[FAIL] {problem}", file=sys.stderr)
        if len(problems) > 40:
            print(f"[FAIL] ... {len(problems) - 40} more", file=sys.stderr)
        print(f"--check-assets FAILED: {len(problems)} drift(s)", file=sys.stderr)
        return 1
    print(
        f"--check-assets OK: {expected['recipe_count']} recipes, {expected['tag_count']} tags, "
        f"{len(expected['type_counts'])} types, sha256={expected['sha256']}",
        file=sys.stderr,
    )
    return 0


def export(files: dict[str, str], out: Path, jar: Path) -> None:
    for rel, text in files.items():
        path = out / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("utf-8"))
    manifest_path = out / MANIFEST_NAME
    manifest_path.write_bytes((canonical(manifest(files, jar))).encode("utf-8"))
    print(
        f"exported {len(files)} files ({manifest(files, jar)['recipe_count']} recipes, "
        f"{manifest(files, jar)['tag_count']} tags) to {out}",
        file=sys.stderr,
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=DEFAULT_JAR)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--check", action="store_true", help="verify assets against jar, no writes")
    parser.add_argument(
        "--check-assets",
        action="store_true",
        help="verify committed assets/manifest self-consistency without the jar",
    )
    args = parser.parse_args()

    if args.check_assets:
        return check_assets(args.out)
    files = collect(args.jar)
    if args.check:
        return check(files, args.out, args.jar)
    export(files, args.out, args.jar)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
