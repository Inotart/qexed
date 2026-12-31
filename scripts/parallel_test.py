#!/usr/bin/env python3
"""并行执行 workspace 全部测试二进制（绕过 cargo test 的二进制串行执行）。

背景：
- `cargo test --workspace -- --test-threads=N` 的 N 只作用于**单个测试二进制内部**；
  不同测试二进制由 Cargo 串行启动，32 核机器上大部分时间只用 1 核。
- 本脚本先 `cargo test --workspace --no-run` 一次性构建，再从
  `--message-format=json` 解析全部测试可执行文件路径，随后按 `--workers`
  并行直接执行（不再持有 cargo 构建锁）。
- 适合本机全核回归；Perf 门禁若因并发抖动失败，可用 `--workers 1` 复跑对应二进制。

用法：
  python scripts/parallel_test.py --workers 16
  python scripts/parallel_test.py --workers 0            # 使用全部逻辑核心
  python scripts/parallel_test.py --only qexed_play_world # 仅匹配路径含关键词的二进制
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def build_test_binaries(extra_cargo_args: list[str]) -> tuple[list[Path], list[str]]:
    cmd = [
        "cargo", "test", "--workspace", "--no-run",
        "--message-format=json", "--offline", "--locked",
        *extra_cargo_args,
    ]
    proc = subprocess.Popen(
        cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, encoding="utf-8", errors="replace",
    )
    bins: list[Path] = []
    proc_macro_crates: list[str] = []
    build_errors: list[str] = []
    assert proc.stdout is not None
    for line in proc.stdout:
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") == "compiler-artifact" and msg.get("profile", {}).get("test"):
            exe = msg.get("executable")
            target = msg.get("target", {})
            if exe and "proc-macro" in target.get("crate_types", []):
                # proc-macro 测试二进制依赖 cargo 注入的 proc_macro.dll 环境，
                # 直接 exec 会报 0xC0000135；留给 cargo test -p 串行执行。
                proc_macro_crates.append(target.get("name", ""))
            elif exe:
                bins.append(Path(exe))
        elif msg.get("reason") == "compiler-message":
            m = msg.get("message", {})
            if m.get("level") == "error":
                build_errors.append(m.get("rendered", str(m)))
    code = proc.wait()
    if code != 0 or build_errors:
        print("BUILD FAILED:\n" + "\n".join(build_errors[:20]), file=sys.stderr)
        raise SystemExit(code or 1)
    # 去重并按文件大小降序（大体量测试二进制通常耗时更长，先启动以缩短尾延迟）
    return sorted(set(bins), key=lambda p: (-p.stat().st_size if p.exists() else 0, str(p))), sorted(set(proc_macro_crates))


def run_one(binary: Path, test_threads: int, tmpdir: Path, extra_args: list[str]) -> tuple[Path, int, float, str]:
    log = tmpdir / f"{binary.name}.log"
    started = time.monotonic()
    with log.open("w", encoding="utf-8", errors="replace") as fh:
        proc = subprocess.run(
            [str(binary), f"--test-threads={test_threads}", *extra_args],
            cwd=ROOT, stdout=fh, stderr=subprocess.STDOUT,
            text=True, encoding="utf-8", errors="replace",
        )
    return binary, proc.returncode, time.monotonic() - started, str(log)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--workers", type=int, default=0, help="parallel binaries; 0 = all logical CPUs")
    ap.add_argument("--test-threads", type=int, default=2, help="threads inside each binary")
    ap.add_argument("--only", default="", help="filter binary path/name substring")
    ap.add_argument("--extra-test-args", nargs="*", default=[])
    args = ap.parse_args()

    workers = args.workers if args.workers > 0 else min(12, os.cpu_count() or 4)
    bins, macro_crates = build_test_binaries([])
    if args.only:
        bins = [b for b in bins if args.only in str(b)]
        macro_crates = [c for c in macro_crates if args.only in c]
    print(f"built {len(bins)} test binaries (+{len(macro_crates)} proc-macro crates); "
          f"running with {workers} workers x {args.test_threads} test-threads", flush=True)

    failures: list[tuple[str, str]] = []
    sum_sec = 0.0
    wall_start = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="qexed-ptest-") as td:
        tmpdir = Path(td)
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
            futs = [
                pool.submit(run_one, b, args.test_threads, tmpdir, args.extra_test_args)
                for b in bins
            ]
            for fut in concurrent.futures.as_completed(futs):
                binary, code, elapsed, log = fut.result()
                sum_sec += elapsed
                text = Path(log).read_text(encoding="utf-8", errors="replace")
                marker = "OK  " if code == 0 else "FAIL"
                print(f"[{marker}] {binary.name} ({elapsed:.2f}s)", flush=True)
                if code != 0:
                    tail = text[-2000:]
                    failures.append((binary.name, tail))
                    print(tail, file=sys.stderr)

        # proc-macro 测试通过 cargo 执行，避免缺少 proc_macro.dll 环境
        for crate in macro_crates:
            started = time.monotonic()
            log = tmpdir / f"macro-{crate}.log"
            with log.open("w", encoding="utf-8", errors="replace") as fh:
                proc = subprocess.run(
                    ["cargo", "test", "-p", crate, "--offline", "--locked", *args.extra_test_args],
                    cwd=ROOT, stdout=fh, stderr=subprocess.STDOUT,
                    text=True, encoding="utf-8", errors="replace",
                )
            elapsed = time.monotonic() - started
            sum_sec += elapsed
            marker = "OK  " if proc.returncode == 0 else "FAIL"
            print(f"[{marker}] cargo test -p {crate} ({elapsed:.2f}s)", flush=True)
            if proc.returncode != 0:
                tail = log.read_text(encoding="utf-8", errors="replace")[-2000:]
                failures.append((crate, tail))
                print(tail, file=sys.stderr)

    wall = time.monotonic() - wall_start
    print(f"finished {len(bins)} binaries + {len(macro_crates)} proc-macro crates "
          f"in {wall:.1f}s wall (sum {sum_sec:.1f}s, speedup {sum_sec / max(wall, 0.01):.2f}x); "
          f"failures={len(failures)}")
    if failures:
        print("FAILED:", ", ".join(name for name, _ in failures), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
