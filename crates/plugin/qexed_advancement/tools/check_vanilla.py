#!/usr/bin/env python3
"""--check 等价性校验：入库资产 vs manifest.json / 静态表 / 本地官方 jar。

用法（工作区根目录）：
    python crates/plugin/qexed_advancement/tools/check_vanilla.py --check
    python crates/plugin/qexed_advancement/tools/export_advancements.py --check   # 与官方 jar 逐字段比对

无 jar 的 CI 环境仅校验入库资产与编译期静态表清单；本地存在 jar 时额外逐字段比对 jar。
逐字段 Rust 对比另见：
    cargo test -p qexed_advancement --offline check_static_table_equals_official_jar_field_by_field
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import zipfile
from pathlib import Path

CRATE_ROOT = Path(__file__).resolve().parent.parent
WORKSPACE_ROOT = CRATE_ROOT.parent.parent.parent
DEFAULT_JAR = WORKSPACE_ROOT / "crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar"
ASSETS = CRATE_ROOT / "assets/vanilla"
PREFIX = "minecraft/advancement/"
EXPECTED_COUNT = 1919


def digest_files(files: dict[str, str]) -> str:
    digest = hashlib.sha256()
    for path, text in sorted(files.items()):
        adv_id = "minecraft:" + path[len(PREFIX):-len(".json")]
        digest.update(adv_id.encode("utf-8"))
        digest.update(b"\0")
        digest.update(text.encode("utf-8"))
    return digest.hexdigest()


def exported_files() -> dict[str, str]:
    base = ASSETS / "minecraft/advancement"
    return {
        p.relative_to(ASSETS).as_posix(): p.read_text(encoding="utf-8")
        for p in sorted(base.rglob("*.json"))
    }


def jar_files(jar: Path) -> dict[str, str]:
    result: dict[str, str] = {}
    with zipfile.ZipFile(jar) as archive:
        for name in archive.namelist():
            if name.startswith("data/minecraft/advancement/") and name.endswith(".json"):
                rel = PREFIX + name[len("data/minecraft/advancement/"):]
                parsed = json.loads(archive.read(name).decode("utf-8"))
                result[rel] = json.dumps(parsed, ensure_ascii=False, sort_keys=True, indent=2) + "\n"
    return dict(sorted(result.items()))


def generated_manifest() -> tuple[int, str] | None:
    candidates = sorted(
        (WORKSPACE_ROOT / "target").glob("*/build/qexed_advancement-*/out/vanilla_advancements.rs"),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    for path in candidates:
        text = path.read_text(encoding="utf-8")
        m = re.search(r"VANILLA_MANIFEST: VanillaManifest = VanillaManifest \{ count: (\d+), sha256: \"([0-9a-f]+)\"", text)
        if m:
            return int(m.group(1)), m.group(2)
    return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="verify committed assets / static manifest / optional jar")
    parser.add_argument("--jar", type=Path, default=DEFAULT_JAR)
    args = parser.parse_args()
    if not args.check:
        parser.print_help()
        return 0

    files = exported_files()
    sha = digest_files(files)
    if len(files) != EXPECTED_COUNT:
        print(f"FAIL: expected {EXPECTED_COUNT} advancement assets, found {len(files)}", file=sys.stderr)
        return 1
    manifest = json.loads((ASSETS / "manifest.json").read_text(encoding="utf-8"))
    if manifest.get("sha256") != sha or manifest.get("advancement_count") != EXPECTED_COUNT:
        print(f"FAIL: assets drift against manifest.json (sha256={sha})", file=sys.stderr)
        return 1
    generated = generated_manifest()
    if generated is not None and generated != (EXPECTED_COUNT, sha):
        print(f"FAIL: static table {generated} != assets ({EXPECTED_COUNT}, {sha})", file=sys.stderr)
        return 1

    jar_status = "skipped (no local jar)"
    if args.jar.is_file():
        jf = jar_files(args.jar)
        if jf != files:
            print("FAIL: committed assets differ from official jar", file=sys.stderr)
            return 1
        jar_status = "matched official jar"
    elif "QEXED_ADVANCEMENT_JAR" in __import__("os").environ:
        jar_status = "skipped (QEXED_ADVANCEMENT_JAR override)"
    print(f"OK: {len(files)} advancement assets, sha256={sha}, {jar_status}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
