#!/usr/bin/env python3
"""为 764..774（1.20.2..1.21.11）从官方 server jar 用 DataGenerator 生成 --reports。

数据来源：``C:/Users/12198/.gradle/caches/fabric-loom/<version>/minecraft-extracted_server.jar``
（含 Mojang 命名的 ``net.minecraft.data.Main``）。运行期依赖从
``C:/Users/12198/.gradle/caches/modules-2/files-2.1`` 按
``mojang_minecraft_info.json`` 的 libraries 逐个解析；版本精确匹配缺失时，
在 artifact 内按语义化版本号选最接近的可用版本（authlib 5.x 缺失用 6.0.58
替代，已实测 1.20.2 DataGenerator 可完整产出 registries.json）。

用法：
    python tools/gen_reports.py --all
    python tools/gen_reports.py --version 1.20.2
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

GRADLE = Path(r"C:\Users\12198\.gradle\caches")
LOOM = GRADLE / "fabric-loom"
MODULES = GRADLE / "modules-2" / "files-2.1"
WORKSPACE = Path(r"C:\Users\12198\WorkBuddy\2026-12-21-16-18-24")
JAVA25 = Path(r"C:\Users\12198\.jdks\openjdk-25.0.2\bin\java.exe")

# 764..774 对应的 MC 版本（772 已有独立报告，这里也生成以交叉验证）
VERSIONS = {
    "1.20.2": 764, "1.20.3": 765, "1.20.5": 766, "1.21": 767,
    "1.21.2": 768, "1.21.4": 769, "1.21.5": 770, "1.21.6": 771,
    "1.21.7": 772, "1.21.9": 773, "1.21.11": 774,
}

# authlib 5.x 缺失时用 6.0.58（GameProfile.getId()/Property.name() 兼容）
AUTHLIB_FALLBACK = "6.0.58"


def _ver_tuple(v: str) -> tuple:
    parts = re.findall(r"\d+", v)
    return tuple(int(x) for x in parts[:4]) if parts else (0,)


def find_jar(group: str, artifact: str, version: str) -> Path | None:
    base = MODULES / group / artifact / version
    if base.is_dir():
        jars = [p for p in base.rglob("*.jar")
                if "-sources" not in p.name and "-javadoc" not in p.name
                and "natives" not in p.name.lower()]
        if jars:
            return jars[0]
    return None


# 本机缓存版本与 MC 请求版本不一致时，选一组经验证可驱动 DataGenerator 的兼容版本。
COMPAT = {
    "authlib": "6.0.58",        # 1.20.2..1.21.6 用 6.0.58（GameProfile.getId()/Property.name() 兼容）
    "fastutil": "8.5.15",       # 规避 8.5.6 computeIfAbsent 签名缺失
    "log4j-api": "2.19.0",
    "log4j-core": "2.19.0",
    "jtracy": "1.0.29",         # 避免 1.0.37 仅 natives jar 无 TracyClient class
    "datafixerupper": "8.0.16", # 1.20.5 优先精确匹配已补装的 7.0.14；其余版本用 8.0.16 兼容
}


def closest_jar(group: str, artifact: str, version: str) -> Path | None:
    direct = find_jar(group, artifact, version)
    if direct:
        # authlib 5.x 请求但本机无；用兼容版本替代以驱动 DataGenerator
        if artifact == "authlib" and version.startswith("5."):
            fb = find_jar(group, artifact, COMPAT["authlib"])
            if fb:
                return fb
        return direct
    if artifact in COMPAT:
        fb = find_jar(group, artifact, COMPAT[artifact])
        if fb:
            return fb
    parent = MODULES / group / artifact
    if not parent.is_dir():
        return None
    target = _ver_tuple(version)
    candidates = []
    for d in parent.iterdir():
        if not d.is_dir():
            continue
        jars = [p for p in d.rglob("*.jar")
                if "-sources" not in p.name and "-javadoc" not in p.name]
        # 过滤掉只有 sources/javadoc/natives 的目录，优先保留含主类的 jar
        main_jars = [p for p in jars
                     if "natives" not in p.name.lower() and "javadoc" not in p.name.lower()]
        if not main_jars:
            continue
        candidates.append((abs(_ver_tuple(d.name)[0] - target[0]) if target else 0,
                           d.name, main_jars[0]))
    if not candidates:
        return None
    candidates.sort(key=lambda x: (x[0], _ver_tuple(x[1])))
    return candidates[0][2]


def build_classpath(version: str) -> tuple[str, list[str]]:
    info_path = LOOM / version / "mojang_minecraft_info.json"
    jar_path = LOOM / version / "minecraft-extracted_server.jar"
    if not info_path.is_file() or not jar_path.is_file():
        raise FileNotFoundError(f"missing MC data for {version}")
    info = json.loads(info_path.read_text(encoding="utf-8"))
    jars = [str(jar_path)]
    missing = []
    for lib in info.get("libraries", []):
        name = lib["name"]
        # 跳过 classifier 原生库（natives-*），DataGenerator 不需要
        parts = name.split(":")
        if len(parts) >= 4 and parts[3].startswith("natives"):
            continue
        group, artifact, ver = parts[0], parts[1], parts[2]
        j = closest_jar(group, artifact, ver)
        if j:
            jars.append(str(j))
        else:
            missing.append(name)
    return ";".join(jars), missing


def run(version: str) -> dict:
    out_dir = WORKSPACE / "tmp_mc_data" / f"{version}_gen"
    out_dir.mkdir(parents=True, exist_ok=True)
    cp, missing = build_classpath(version)
    (out_dir / "cp.txt").write_text(cp, encoding="utf-8")
    proc = subprocess.run(
        [str(JAVA25), "-cp", cp, "net.minecraft.data.Main",
         "--reports", "--output", str(out_dir)],
        capture_output=True, text=True, timeout=300,
    )
    report = out_dir / "reports" / "registries.json"
    ok = report.is_file() and report.stat().st_size > 1000
    return {
        "version": version, "protocol": VERSIONS.get(version),
        "ok": ok, "report": str(report) if ok else None,
        "missing_libs": missing,
        "stderr_tail": (proc.stderr or "")[-400:],
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--all", action="store_true", help="generate all 764..774 reports")
    ap.add_argument("--version", default="", help="single MC version")
    args = ap.parse_args()
    versions = list(VERSIONS) if args.all or not args.version else [args.version]
    results = []
    for v in versions:
        try:
            r = run(v)
        except Exception as e:
            r = {"version": v, "ok": False, "error": repr(e)}
        results.append(r)
        print(f"{v} (protocol {r.get('protocol')}): "
              f"{'OK' if r.get('ok') else 'FAIL'} "
              f"missing_libs={len(r.get('missing_libs', []))} "
              f"{r.get('error', r.get('stderr_tail', ''))[:120]}")
    print(json.dumps(results, ensure_ascii=False, indent=2))
    return 0 if all(r.get("ok") for r in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
