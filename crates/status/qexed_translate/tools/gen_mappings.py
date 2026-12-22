#!/usr/bin/env python3
"""离线映射表生成器：qexed_translate/data/ -> src/mappings_generated.rs

纯 Python 标准库，幂等、可重复，支持 --check / --apply。

数据源分工：
- 1.8–26.1（协议 47..775）：ViaVersion/Mappings 的 mappings/mapping-<v>.json
  （数组下标即协议数值 ID；同名标识符去重池 + 每协议每注册表的索引数组）。
- 26.1–26.4.1（协议 775..779）：本地 Minecraft 官方 --reports 筛选结果
  data/official/<v>.json（registries.json + blocks.json，同源且 95–98 注册表更全）；
  与 ViaVersion 重叠的注册表保留 ViaVersion 的手动修正（如 26.1–26.3 的 brigadier:*），
  仅补充官方多出的注册表。
- 779（26.4.1）别名到 778（26.4）：两者官方 registries/blocks 报告字节级一致。
- 协议 4/5（1.7.2/1.7.4）：ViaVersion/Mappings 无数据，返回 None，不伪造。
- diff：ViaVersion/Mappings 的 mappings/diff/mapping-<from>to<to>.json 全量 61 份，
  字符串值进 DIFF_ENTRIES，结构化值（blockstate 规则 / tags / materials /
  custom_model_data）以紧凑 JSON 进 DIFF_STRUCTURED；"" 表示不可映射，返回 None。

许可证：仅复制 ViaVersion/Mappings 的 mappings/ 数据文件；按该仓库 README：
"The Java and Python code is licensed under the GNU GPL v3 license. The files
under `mappings/` are free to copy, use, and expand upon in whatever way you like."
未复制任何 src/ 下的 Java/Python 生成器或 ViaVersion Java 代码。

用法：
    python tools/gen_mappings.py --check
    python tools/gen_mappings.py --apply
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
OUT = ROOT / "src" / "mappings_generated.rs"

VIA_CLONE_SHA = "b52766e764d6bc791a15c14905cdb06e17188542"
# 同一注册表快照的补丁版本别名（依据 ViaVersion ProtocolVersion 版本族 /
# 本地 tmp_mc_data/protocolVersions.json；779→778 经官方报告 SHA256 校验）
ALIASES: tuple[tuple[int, int], ...] = (
    (108, 107), (109, 107),      # 1.9.1 / 1.9.2 -> 1.9
    (316, 315),                  # 1.11.1 / 1.11.2 -> 1.11
    (338, 335), (340, 335),      # 1.12.1 / 1.12.2 -> 1.12
    (401, 393),                  # 1.13.1 -> 1.13
    (480, 477), (485, 477), (490, 477), (498, 477),  # 1.14.1–1.14.4 -> 1.14
    (575, 573), (578, 573),      # 1.15.1 / 1.15.2 -> 1.15
    (736, 735),                  # 1.16.1 -> 1.16
    (753, 751), (754, 751),      # 1.16.3 / 1.16.4 / 1.16.5 -> 1.16.2
    (756, 755),                  # 1.17.1 -> 1.17
    (758, 757),                  # 1.18.2 -> 1.18 / 1.18.1
    (760, 759),                  # 1.19.1 / 1.19.2 -> 1.19
    (779, 778),                  # 26.4.1 -> 26.4（官方报告字节级一致）
)
UNSUPPORTED_PROTOCOLS: tuple[int, ...] = (4, 5)

# Minecraft 版本 -> 协议号，取自本地 tmp_mc_data/protocolVersions.json（usesNetty=true）
VERSION_TO_PROTOCOL: dict[str, int] = {
    "1.7.10": 5,
    "1.8": 47,
    "1.9": 107,
    "1.9.4": 110,
    "1.10": 210,
    "1.11": 315,
    "1.12": 335,
    "1.13": 393,
    "1.13.2": 404,
    "1.14": 477,
    "1.15": 573,
    "1.16": 735,
    "1.16.2": 751,
    "1.17": 755,
    "1.18": 757,
    "1.19": 759,
    "1.19.3": 761,
    "1.19.4": 762,
    "1.20": 763,
    "1.20.2": 764,
    "1.20.3": 765,
    "1.20.5": 766,
    "1.21": 767,
    "1.21.2": 768,
    "1.21.4": 769,
    "1.21.5": 770,
    "1.21.6": 771,
    "1.21.7": 772,
    "1.21.9": 773,
    "1.21.11": 774,
    "26.1": 775,
    "26.2": 776,
    "26.3": 777,
    "26.4": 778,
    "26.4.1": 779,
}
PROTOCOL_TO_VERSION = {v: k for k, v in VERSION_TO_PROTOCOL.items()}
OFFICIAL_PROTOCOLS: tuple[int, ...] = (775, 776, 777, 778, 779)

NONE_INDEX = "u32::MAX"


def rust_str(s: str) -> str:
    """转义为 Rust 字符串字面量（含双引号），保留 UTF-8 原字符。"""
    out = ['"']
    for ch in s:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\r":
            out.append("\\r")
        elif ch == "\t":
            out.append("\\t")
        elif ord(ch) < 0x20 or ord(ch) == 0x7F:
            out.append(f"\\u{{{ord(ch):x}}}")
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def load_json(path: Path):
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def read_inputs():
    """返回 (tables, extra_data, diff_entries, diff_structured, stats)。"""
    tables: dict[tuple[int, str], list[str | None]] = {}
    extra_data: dict[tuple[int, str], str] = {}
    extra_entries: dict[tuple[int, str, str], str] = {}
    stats = {"via_files": 0, "official_files": 0, "diff_files": 0}

    # 1) ViaVersion 单版本注册表快照
    for path in sorted((DATA / "viaversion").glob("mapping-*.json")):
        ver = path.name[len("mapping-") : -len(".json")]
        if ver not in VERSION_TO_PROTOCOL:
            raise SystemExit(f"unknown mapping version: {path}")
        proto = VERSION_TO_PROTOCOL[ver]
        if proto in UNSUPPORTED_PROTOCOLS:
            continue
        data = load_json(path)
        if not isinstance(data, dict):
            raise SystemExit(f"invalid mapping file: {path}")
        for registry, val in data.items():
            key = (proto, registry)
            if isinstance(val, list):
                if key in tables:
                    raise SystemExit(f"duplicate registry table: {key}")
                tables[key] = [x if isinstance(x, str) else None for x in val]
            elif isinstance(val, dict):
                # mapping-1.12.json 的稀疏旧版数值表（id<<4|data 与合成 spawn-egg 键）
                # 及标签聚合表：均非连续协议 ID 数组，保留为紧凑 JSON + 逐键查询
                extra_data[key] = json.dumps(
                    val, separators=(",", ":"), ensure_ascii=False, sort_keys=True
                )
                for k, v in val.items():
                    if isinstance(v, str):
                        extra_entries[(proto, registry, k)] = v
            else:
                raise SystemExit(f"invalid registry data: {key}")
        stats["via_files"] += 1

    # 2) 官方 --reports 筛选结果（仅补充 ViaVersion 未覆盖的注册表）
    for proto in OFFICIAL_PROTOCOLS:
        ver = PROTOCOL_TO_VERSION[proto]
        path = DATA / "official" / f"{ver}.json"
        if not path.is_file():
            raise SystemExit(f"missing official data: {path}")
        data = load_json(path)
        for registry, arr in data.items():
            key = (proto, registry)
            if key not in tables:
                tables[key] = [x if isinstance(x, str) else None for x in arr]
        stats["official_files"] += 1

    # 3) 校验 26.4.1（779）与 26.4（778）注册表完全一致，方可别名
    h264 = hashlib.sha256((DATA / "official" / "26.4.json").read_bytes()).hexdigest()
    h2641 = hashlib.sha256((DATA / "official" / "26.4.1.json").read_bytes()).hexdigest()
    if h264 != h2641:
        raise SystemExit("26.4.1 and 26.4 official registries differ; alias 779->778 is invalid")
    for alias, target in ALIASES:
        for (proto, registry), arr in list(tables.items()):
            if proto == alias:
                if tables.get((target, registry)) != arr:
                    raise SystemExit(f"alias {alias}->{target} mismatch on registry {registry}")
                del tables[(alias, registry)]

    # 4) 相邻/双向 diff
    diff_entries: dict[tuple[int, int, str, str], str] = {}
    diff_structured: dict[tuple[int, int, str, str], str] = {}
    for path in sorted((DATA / "viaversion" / "diff").glob("mapping-*to*.json")):
        stem = path.name[len("mapping-") : -len(".json")]
        from_ver, to_ver = stem.split("to", 1)
        if from_ver not in VERSION_TO_PROTOCOL or to_ver not in VERSION_TO_PROTOCOL:
            continue  # 愚人节/特殊版本 diff 不纳入正式协议表
        from_proto = VERSION_TO_PROTOCOL[from_ver]
        to_proto = VERSION_TO_PROTOCOL[to_ver]
        data = load_json(path)
        for registry, mapping in data.items():
            if not isinstance(mapping, dict):
                continue
            for from_ident, to_val in mapping.items():
                key = (from_proto, to_proto, registry, from_ident)
                if isinstance(to_val, str):
                    if to_val == "":
                        continue  # 显式不可映射 -> None
                    diff_entries[key] = to_val
                else:
                    diff_structured[key] = json.dumps(
                        to_val, separators=(",", ":"), ensure_ascii=False, sort_keys=True
                    )
        stats["diff_files"] += 1

    stats["tables"] = len(tables)
    stats["entries"] = sum(len(a) for a in tables.values())
    stats["extra_data"] = len(extra_data)
    stats["extra_entries"] = len(extra_entries)
    stats["diff_entries"] = len(diff_entries)
    stats["diff_structured"] = len(diff_structured)
    return tables, extra_data, extra_entries, diff_entries, diff_structured, stats


def emit(tables, extra_data, extra_entries, diff_entries, diff_structured, stats) -> str:
    # 全局去重标识符池，按 Unicode 码点排序（与 Rust &str 的 UTF-8 字节序一致）
    strings: set[str] = set()
    for arr in tables.values():
        strings.update(x for x in arr if x is not None)
    strings.update(diff_entries.values())
    strings.update(extra_data.values())
    strings.update(extra_entries.values())
    pool = sorted(strings)
    pool_idx = {s: i for i, s in enumerate(pool)}

    sorted_tables = sorted(tables.items(), key=lambda kv: (kv[0][0], kv[0][1]))
    protocols = sorted({proto for proto, _ in tables})
    registries = sorted({reg for _, reg in tables})
    diff_pairs = sorted({(a, b) for a, b, _, _ in diff_entries} | {(a, b) for a, b, _, _ in diff_structured})

    lines: list[str] = []
    add = lines.append
    add("//! 自动生成文件，请勿手工编辑。")
    add("//! 生成命令：`python crates/status/qexed_translate/tools/gen_mappings.py --apply`")
    add("//! 数据源：ViaVersion/Mappings @ " + VIA_CLONE_SHA + " 的 mappings/ 数据文件")
    add("//!          + 本地 Minecraft 官方 --reports（26.1–26.4.1 筛选结果）。")
    add("//! 许可证：mappings/ 数据文件按 ViaVersion/Mappings README 可自由复制使用；")
    add('//! "The files under `mappings/` are free to copy, use, and expand upon in whatever way you like."')
    add("//! 说明：仅含注册表 ID↔标识符与相邻版本标识符 diff；")
    add("//! 26.4 组件/NBT 载荷与 registry_data 完整内容仍需另建数据源。")
    add("//! 协议 4/5（1.7.2/1.7.4）无映射；779（26.4.1）别名到 778（26.4）。")
    add(f"//! 覆盖：{len(protocols)} 协议 / {len(registries)} 注册表 / {stats['tables']} 张表 /")
    add(f"//!       {stats['entries']} 条 ID 映射 / {len(diff_pairs)} 对 diff /")
    add(f"//!       {stats['diff_entries']} 条字符串 diff / {stats['diff_structured']} 条结构化 diff /")
    add(f"//!       {stats['extra_data']} 份额外聚合数据 / {stats['extra_entries']} 条稀疏键映射。")
    add("")
    add("#![allow(clippy::all)]")
    add("")
    add("/// 全局去重标识符池（字典序，便于二分查找）。")
    add(f"pub const IDENTIFIER_COUNT: usize = {len(pool)};")
    add("pub static IDENTIFIERS: &[&str] = &[")
    for i in range(0, len(pool), 12):
        add("    " + ",".join(rust_str(s) for s in pool[i : i + 12]) + ",")
    add("];")
    add("")
    add("/// 协议号别名：补丁版本复用对应主版本注册表；779（26.4.1）→778（26.4）")
    add("/// 经官方 registries/blocks 报告字节级一致校验。")
    add(
        "pub const PROTOCOL_ALIASES: &[(i32, i32)] = &["
        + ",".join(f"({a}, {b})" for a, b in ALIASES)
        + "];"
    )
    add("")
    add("/// ViaVersion/Mappings 无数据的协议号，查询恒返回 None。")
    add("pub const UNSUPPORTED_PROTOCOLS: &[i32] = &[4, 5];")
    add("")
    add("/// 具备静态注册表表的协议号（已排除别名 779）。")
    add("pub const SUPPORTED_PROTOCOLS: &[i32] = &[" + ",".join(str(p) for p in protocols) + "];")
    add("")
    add("/// 单张 `(协议号, 注册表)` ID 表；`ids[i]` 为 [`IDENTIFIERS`] 下标，")
    add("/// `u32::MAX` 表示该槽位无标识符。")
    add("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    add("pub struct RegistryTable {")
    add("    pub protocol: i32,")
    add("    pub registry: &'static str,")
    add("    pub ids: &'static [u32],")
    add("}")
    add("")
    add("/// 所有静态表，按 `(protocol, registry)` 字典序排列，供二分查找。")
    add("pub static REGISTRY_TABLES: &[RegistryTable] = &[")
    for (proto, registry), arr in sorted_tables:
        add(f'    RegistryTable {{ protocol: {proto}, registry: {rust_str(registry)}, ids: &[')
        nums = [
            (str(pool_idx[x]) if x is not None else NONE_INDEX)
            for x in arr
        ]
        for i in range(0, len(nums), 48):
            add("        " + ",".join(nums[i : i + 48]) + ",")
        add("    ] },")
    add("];")
    add("")

    add("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    add("pub struct DiffEntry {")
    add("    pub from_protocol: i32,")
    add("    pub to_protocol: i32,")
    add("    pub registry: &'static str,")
    add("    pub from_identifier: &'static str,")
    add("    pub to_value: &'static str,")
    add("}")
    add("")

    def emit_diff(name: str, entries: dict[tuple[int, int, str, str], str], doc: str):
        add(doc)
        add(f"pub static {name}: &[DiffEntry] = &[")
        for (fp, tp, reg, ident), val in sorted(entries.items()):
            add(
                f"    DiffEntry {{ from_protocol: {fp}, to_protocol: {tp}, "
                f"registry: {rust_str(reg)}, from_identifier: {rust_str(ident)}, "
                f"to_value: {rust_str(val)} }},"
            )
        add("];")
        add("")

    add("/// 非连续 ID↔标识符数组的聚合数据（1.12 的稀疏旧版数值表与标签表），值为紧凑 JSON。")
    add("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    add("pub struct ExtraRegistryData {")
    add("    pub protocol: i32,")
    add("    pub registry: &'static str,")
    add("    pub json: &'static str,")
    add("}")
    add("pub static EXTRA_REGISTRY_DATA: &[ExtraRegistryData] = &[")
    for (proto, reg), val in sorted(extra_data.items()):
        add(f"    ExtraRegistryData {{ protocol: {proto}, registry: {rust_str(reg)}, json: {rust_str(val)} }},")
    add("];")
    add("")
    add("/// 查询非 ID↔标识符数组的聚合数据（紧凑 JSON）。")
    add("pub fn extra_registry_json(protocol: i32, registry: &str) -> Option<&'static str> {")
    add("    let protocol = resolve_protocol(protocol)?;")
    add("    let pos = EXTRA_REGISTRY_DATA")
    add("        .binary_search_by(|e| (e.protocol, e.registry).cmp(&(protocol, registry)))")
    add("        .ok()?;")
    add("    Some(EXTRA_REGISTRY_DATA[pos].json)")
    add("}")
    add("")
    add("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    add("pub struct ExtraEntry {")
    add("    pub protocol: i32,")
    add("    pub registry: &'static str,")
    add("    pub key: &'static str,")
    add("    pub value: &'static str,")
    add("}")
    add("pub static EXTRA_ENTRIES: &[ExtraEntry] = &[")
    for (proto, reg, key), val in sorted(extra_entries.items()):
        add(
            f"    ExtraEntry {{ protocol: {proto}, registry: {rust_str(reg)}, "
            f"key: {rust_str(key)}, value: {rust_str(val)} }},"
        )
    add("];")
    add("")
    add("/// 查询稀疏旧版数值表中的单个键（如 1.12 的 `blocks` / `items` 旧版 `id<<4|data`）。")
    add("pub fn extra_entry(protocol: i32, registry: &str, key: &str) -> Option<&'static str> {")
    add("    let protocol = resolve_protocol(protocol)?;")
    add("    let pos = EXTRA_ENTRIES")
    add("        .binary_search_by(|e| (e.protocol, e.registry, e.key).cmp(&(protocol, registry, key)))")
    add("        .ok()?;")
    add("    Some(EXTRA_ENTRIES[pos].value)")
    add("}")
    add("")

    emit_diff(
        "DIFF_ENTRIES",
        diff_entries,
        "/// 字符串值 diff：按 `(from_protocol, to_protocol, registry, from_identifier)` 排序。",
    )
    emit_diff(
        "DIFF_STRUCTURED",
        diff_structured,
        "/// 结构化 diff（blockstate 规则 / tags / materials / custom_model_data），值为紧凑 JSON。",
    )

    add("/// 解析协议号别名；无静态表支持的协议（含 4/5）返回 None。")
    add("pub fn resolve_protocol(protocol: i32) -> Option<i32> {")
    add("    if UNSUPPORTED_PROTOCOLS.contains(&protocol) {")
    add("        return None;")
    add("    }")
    add("    let resolved = PROTOCOL_ALIASES")
    add("        .iter()")
    add("        .find(|(from, _)| *from == protocol)")
    add("        .map(|(_, to)| *to)")
    add("        .unwrap_or(protocol);")
    add("    if SUPPORTED_PROTOCOLS.binary_search(&resolved).is_ok() {")
    add("        Some(resolved)")
    add("    } else {")
    add("        None")
    add("    }")
    add("}")
    add("")
    add("fn find_table(protocol: i32, registry: &str) -> Option<&'static RegistryTable> {")
    add("    let protocol = resolve_protocol(protocol)?;")
    add("    let pos = REGISTRY_TABLES")
    add("        .binary_search_by(|t| (t.protocol, t.registry).cmp(&(protocol, registry)))")
    add("        .ok()?;")
    add("    Some(&REGISTRY_TABLES[pos])")
    add("}")
    add("")
    add("/// 按协议号、注册表与数值 ID 查询标识符。")
    add("/// 别名 779→778；协议 4/5 及越界/空槽位返回 None，不 panic。")
    add("pub fn id_to_identifier(protocol: i32, registry: &str, id: i32) -> Option<&'static str> {")
    add("    let table = find_table(protocol, registry)?;")
    add("    let idx = usize::try_from(id).ok()?;")
    add("    let pool_index = *table.ids.get(idx)?;")
    add("    if pool_index == u32::MAX {")
    add("        return None;")
    add("    }")
    add("    IDENTIFIERS.get(pool_index as usize).copied()")
    add("}")
    add("")
    add("/// 全局标识符池下标（字典序二分）。")
    add("pub fn identifier_index(identifier: &str) -> Option<u32> {")
    add("    let pos = IDENTIFIERS.binary_search(&identifier).ok()?;")
    add("    u32::try_from(pos).ok()")
    add("}")
    add("")
    add("/// 按协议号、注册表与标识符反查数值 ID（线性扫描该表，无运行时哈希开销）。")
    add("pub fn identifier_to_id(protocol: i32, registry: &str, identifier: &str) -> Option<i32> {")
    add("    let table = find_table(protocol, registry)?;")
    add("    let pool_index = identifier_index(identifier)?;")
    add("    table")
    add("        .ids")
    add("        .iter()")
    add("        .position(|&idx| idx == pool_index)")
    add("        .and_then(|id| i32::try_from(id).ok())")
    add("}")
    add("")
    add("/// 查询相邻版本标识符 diff；`\"\"`（显式不可映射）与结构化条目返回 None。")
    add("pub fn diff_entry(")
    add("    from_protocol: i32,")
    add("    to_protocol: i32,")
    add("    registry: &str,")
    add("    from_identifier: &str,")
    add(") -> Option<&'static str> {")
    add("    let pos = DIFF_ENTRIES")
    add("        .binary_search_by(|e| {")
    add("            (e.from_protocol, e.to_protocol, e.registry, e.from_identifier).cmp(&(")
    add("                from_protocol,")
    add("                to_protocol,")
    add("                registry,")
    add("                from_identifier,")
    add("            ))")
    add("        })")
    add("        .ok()?;")
    add("    Some(DIFF_ENTRIES[pos].to_value)")
    add("}")
    add("")
    add("/// 查询结构化 diff 的紧凑 JSON 原文（规则 / tags / materials / custom_model_data）。")
    add("pub fn diff_structured_json(")
    add("    from_protocol: i32,")
    add("    to_protocol: i32,")
    add("    registry: &str,")
    add("    from_identifier: &str,")
    add(") -> Option<&'static str> {")
    add("    let pos = DIFF_STRUCTURED")
    add("        .binary_search_by(|e| {")
    add("            (e.from_protocol, e.to_protocol, e.registry, e.from_identifier).cmp(&(")
    add("                from_protocol,")
    add("                to_protocol,")
    add("                registry,")
    add("                from_identifier,")
    add("            ))")
    add("        })")
    add("        .ok()?;")
    add("    Some(DIFF_STRUCTURED[pos].to_value)")
    add("}")
    add("")
    add("/// 该协议拥有的注册表名称（已解析别名）。")
    add("pub fn registries_for_protocol(protocol: i32) -> &'static [&'static str] {")
    add("    match resolve_protocol(protocol) {")
    add("        Some(p) => match p {")
    for p in protocols:
        regs = sorted(reg for proto, reg in tables if proto == p)
        add(f"            {p} => &[" + ",".join(rust_str(r) for r in regs) + "],")
    add("            _ => &[],")
    add("        },")
    add("        None => &[],")
    add("    }")
    add("}")
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--check", action="store_true", help="比对现有生成文件，报告漂移")
    group.add_argument("--apply", action="store_true", help="重新生成 mappings_generated.rs")
    args = parser.parse_args()

    tables, extra_data, extra_entries, diff_entries, diff_structured, stats = read_inputs()
    generated = emit(tables, extra_data, extra_entries, diff_entries, diff_structured, stats)
    digest = hashlib.sha256(generated.encode("utf-8")).hexdigest()

    if args.check:
        if not OUT.is_file():
            print(f"[check] MISSING: {OUT}")
            return 1
        current = OUT.read_text(encoding="utf-8")
        if current == generated:
            print(f"[check] OK: {OUT.name} sha256={digest}")
            print(
                f"[check] {stats['tables']} tables, {stats['entries']} id entries, "
                f"{stats['diff_entries']} string diffs, {stats['diff_structured']} structured diffs, "
                f"{stats['extra_data']} extra datasets, {stats['extra_entries']} extra entries"
            )
            return 0
        print(f"[check] DRIFT: {OUT.name} differs from generated content")
        print(f"  current sha256={hashlib.sha256(current.encode('utf-8')).hexdigest()}")
        print(f"  expected sha256={digest}")
        return 1

    OUT.write_text(generated, encoding="utf-8", newline="\n")
    print(f"[apply] wrote {OUT} ({OUT.stat().st_size} bytes, sha256={digest})")
    print(
        f"[apply] {stats['via_files']} via files, {stats['official_files']} official files, "
        f"{stats['diff_files']} diff files, {stats['tables']} tables, {stats['entries']} id entries, "
        f"{stats['diff_entries']} string diffs, {stats['diff_structured']} structured diffs, "
        f"{stats['extra_data']} extra datasets, {stats['extra_entries']} extra entries"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
