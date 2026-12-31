#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""gen_packets.py — 生成 qexed_protocol 全版本（1.7.2..26.4.1 / 协议 4..779）数据包定义。

生成对象：
- ``src/packets/<module>.rs``：每个包名一个模块，模块内每个 (stage, direction) 组合（或手工合并的
  多组合）对应一个 ``versioned!`` 声明；版本布局差异用字段级 ``#[packet(..., version(start, end))]``
  区间表达。
- ``src/packets_manifest.rs``：全部 305 个组合的 tier 清单（typed / empty / opaque），供 verify 统计。

数据来源：
- 协议 4..775（1.7.2..26.1.2）：minecraft-data ``protocol.json``（随工具保存在 ``tools/md_data.zip``，
  也可用 ``--md-dir`` 指向解包目录）。版本 -> minecraft-data 目录的选择与 ``gen_packet_id_tables.py``
  一致：108/316/485/753/754 复用相邻 md 协议目录，4/5 复用 1.7；包名经 ``name_bridge_26_1.json`` +
  ``context_overrides`` 桥接到官方包名；字段解析合并根 ``types`` 与 state 级 ``types``，解析命名别名、
  array/option/buffer/switch 等。
- 协议 776..779（26.2..26.4.1）：minecraft-data 没有字段。默认沿用 775 的布局，再按 ``PATCHES``
  逐包覆盖；新包 / 改名的组合必须在 ``PATCHES`` 或 ``OVERRIDES`` 中显式给出，否则生成失败。
  这些补丁依据 ViaVersion 26.x 协议代码、NeoForge 26.x javadoc、minecraft-data 形态与社区协议库
  推导，**未经官方包格式验证**。
- 14 个流程常用模块（hello / key / keep_alive / disconnect / intention / login_* / status_* /
  ping_request / pong_response / setup_compression）由 ``OVERRIDE_STRUCTS`` 手写字段区间，
  保留既有 struct 名与字段名（crates/status 依赖的公开 API），并把覆盖范围扩展到 1.7.2..26.4.1。

用法::

    python tools/gen_packets.py                 # 只打印统计，不写文件
    python tools/gen_packets.py --apply         # 写入 src/packets/*.rs 与 src/packets_manifest.rs
    python tools/gen_packets.py --check         # 对比磁盘内容；有漂移则 exit 1
    python tools/gen_packets.py --report-json out.json

纯标准库、不依赖网络；重复运行结果一致（幂等）。
"""

import argparse
import io
import json
import re
import sys
import zipfile
from collections import Counter, defaultdict
from pathlib import Path

import md_codegen

# ───────────────────────────── 常量 ─────────────────────────────

STAGES = ("handshake", "status", "login", "configuration", "play")
DIRS = ("clientbound", "serverbound")
STAGE_PASCAL = {
    "handshake": "Handshake",
    "status": "Status",
    "login": "Login",
    "configuration": "Configuration",
    "play": "Play",
}
DIR_PASCAL = {"clientbound": "Clientbound", "serverbound": "Serverbound"}

MD_STATE_MAP = {"handshaking": "handshake"}
MD_DIR_MAP = {"toClient": "clientbound", "toServer": "serverbound"}

# 与 gen_packet_id_tables.py 的 PATCH_PROTOCOL_MAP 保持一致：这些协议复用相邻 md 目录。
MD_PATCH_PROTOCOL_MAP = {
    4: "1.7",
    5: "1.7",
    108: "1.9",
    316: "1.11",
    485: "1.14.1",
    753: "1.16.2",
    754: "1.16.2",
}

# 无 minecraft-data 字段的协议（26.2 / 26.3 / 26.4 / 26.4.1）。
NO_MD_PROTOCOLS = (776, 777, 778, 779)

RUST_KEYWORDS = {
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "union",
}

# 由 qexed_packet::net_types 提供的类型。
NET_TYPE_IMPORTS = {
    "VarInt", "VarLong", "OptionalVarInt", "ByteArray", "RestBuffer", "Position", "Bitset",
    "OptionalNbt", "AnyNbt", "GameProfile", "ProfileProperty", "Either", "LengthPrefixed",
}
# 由本 crate net_extra 提供的补充类型。
EXTRA_TYPE_IMPORTS = {
    "Vec3f", "Vec3f64", "Vec2f", "Vec4f", "Vec3i", "Vec3i32", "Vec3i16", "PackedChunkPos",
    "LegacyPosition", "ShortByteArray", "GameRule", "GameRuleById", "GameRuleByKey",
    "ChatSignature", "LegacyVerifyToken", "LegacySignature", "StringMap", "LowPrecisionVector",
    "GlobalPos", "PositionIbi", "PositionIsi", "CompressedNbt", "KnownPack", "ReportDetail",
    "RegistryDataEntry", "TagEntry", "TagGroup", "SuggestionMatch", "SuggestionMatchNbt",
    "WorldClockUpdate", "MinecartMoveStep", "ChunkBiomeEntry", "RecipeBookSetting",
    "TestInstanceBlockData", "LegacyStatEntry", "StatEntry", "ServerLink",
    "AddEntityObjectData", "I8PrefixedVec", "U8PrefixedVec", "I16PrefixedVec", "I32PrefixedVec",
    "MoveEntityDelta", "MoveEntityDelta779", "PositionPath", "PositionPath779", "OptionalVec3f64",
    "MdDynamic", "MdSchema", "MdValue",
}

# 由 `tools/md_codegen.py` 自动类型化的 OPAQUE 组合白名单（4..775 走 md 类型表达式编译；
# 776..779 默认继承 775 布局，再按 PATCHES 打补丁）。分阶段启用，保证可增量验证。
MD_TYPED_COMBOS = {
    # 全部 59 个 md 覆盖的历史 OPAQUE 组合：4..775 由 md 类型表达式编译，
    # 776..779 默认继承 775 布局并按 PATCHES（Wiki 777 + 26.4.1 字节码）逐包覆盖。
    ("minecraft:boss_event", "play", "clientbound"),
    ("minecraft:chat", "play", "serverbound"),
    ("minecraft:chat_ack", "play", "serverbound"),
    ("minecraft:chat_command", "play", "serverbound"),
    ("minecraft:chat_command_signed", "play", "serverbound"),
    ("minecraft:combat_event", "play", "clientbound"),
    ("minecraft:commands", "play", "clientbound"),
    ("minecraft:container_click", "play", "serverbound"),
    ("minecraft:container_set_content", "play", "clientbound"),
    ("minecraft:container_set_slot", "play", "clientbound"),
    ("minecraft:crafting_book_data", "play", "serverbound"),
    ("minecraft:debug/block_value", "play", "clientbound"),
    ("minecraft:debug/chunk_value", "play", "clientbound"),
    ("minecraft:debug/entity_value", "play", "clientbound"),
    ("minecraft:debug/event", "play", "clientbound"),
    ("minecraft:delete_chat", "play", "clientbound"),
    ("minecraft:disguised_chat", "play", "clientbound"),
    ("minecraft:edit_book", "play", "serverbound"),
    ("minecraft:explode", "play", "clientbound"),
    ("minecraft:interact", "play", "serverbound"),
    ("minecraft:level_chunk_with_light", "play", "clientbound"),
    ("minecraft:level_particles", "play", "clientbound"),
    ("minecraft:map_chunk_bulk", "play", "clientbound"),
    ("minecraft:map_item_data", "play", "clientbound"),
    ("minecraft:merchant_offers", "play", "clientbound"),
    ("minecraft:named_entity_spawn", "play", "clientbound"),
    ("minecraft:open_screen", "play", "clientbound"),
    ("minecraft:place_ghost_recipe", "play", "clientbound"),
    ("minecraft:player_chat", "play", "clientbound"),
    ("minecraft:player_info_update", "play", "clientbound"),
    ("minecraft:player_look_at", "play", "clientbound"),
    ("minecraft:prepare_crafting_grid", "play", "serverbound"),
    ("minecraft:recipe_book_add", "play", "clientbound"),
    ("minecraft:scoreboard_team", "play", "clientbound"),
    ("minecraft:sculk_vibration_signal", "play", "clientbound"),
    ("minecraft:section_blocks_update", "play", "clientbound"),
    ("minecraft:seen_advancements", "play", "serverbound"),
    ("minecraft:set_creative_mode_slot", "play", "serverbound"),
    ("minecraft:set_cursor_item", "play", "clientbound"),
    ("minecraft:set_entity_data", "play", "clientbound"),
    ("minecraft:set_equipment", "play", "clientbound"),
    ("minecraft:set_objective", "play", "clientbound"),
    ("minecraft:set_player_inventory", "play", "clientbound"),
    ("minecraft:set_player_team", "play", "clientbound"),
    ("minecraft:set_score", "play", "clientbound"),
    ("minecraft:show_dialog", "play", "clientbound"),
    ("minecraft:sound", "play", "clientbound"),
    ("minecraft:sound_entity", "play", "clientbound"),
    ("minecraft:spawn_entity_living", "play", "clientbound"),
    ("minecraft:stop_sound", "play", "clientbound"),
    ("minecraft:title", "play", "clientbound"),
    ("minecraft:unlock_recipes", "play", "clientbound"),
    ("minecraft:update_advancements", "play", "clientbound"),
    ("minecraft:update_attributes", "play", "clientbound"),
    ("minecraft:update_recipes", "play", "clientbound"),
    ("minecraft:use_item_on", "play", "serverbound"),
    ("minecraft:waypoint", "play", "clientbound"),
    ("minecraft:world_border", "play", "clientbound"),
}
BUILTIN_TYPE_WORDS = {"Option", "Vec", "String", "Box", "Result"}

# ───────────────────── minecraft-data 类型 -> Rust 类型 ─────────────────────

PRIM = {
    "varint": "VarInt",
    "varlong": "VarLong",
    "optvarint": "VarInt",
    "u8": "u8",
    "u16": "u16",
    "u32": "u32",
    "u64": "u64",
    "i8": "i8",
    "i16": "i16",
    "i32": "i32",
    "i64": "i64",
    "f32": "f32",
    "f64": "f64",
    "bool": "bool",
    "UUID": "uuid::Uuid",
    "string": "String",
    "ContainerID": "VarInt",
    "anonymousNbt": "AnyNbt",
    "anonNbt": "AnyNbt",
    "nbt": "AnyNbt",
    "compressedNbt": "CompressedNbt",
    "lpVec3": "LowPrecisionVector",
    "optionalNbt": "OptionalNbt",
    "anonOptionalNbt": "OptionalNbt",
    "restBuffer": "RestBuffer",
}
INT_PRIM = {"u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64", "varint", "varlong", "optvarint"}


class Unmapped(Exception):
    def __init__(self, reason):
        super().__init__(reason)
        self.reason = reason


def _resolve_alias(t, types, depth=0):
    seen = set()
    while isinstance(t, str) and t in types and t not in PRIM and t != "position" and t != "GameRule":
        if t in seen or depth > 16:
            break
        seen.add(t)
        t = types[t]
        depth += 1
    return t


def map_type(t, types, depth=0):
    """把 minecraft-data 类型表达式映射成 Rust 类型字符串；无法可靠映射时抛 Unmapped。"""
    if depth > 16:
        raise Unmapped("嵌套过深")
    if isinstance(t, str):
        if t in PRIM:
            return PRIM[t]
        if t == "position":
            d = _resolve_alias(types.get("position"), types)
            if isinstance(d, list) and d and d[0] == "bitfield":
                sig = [(f.get("name"), f.get("size"), bool(f.get("signed"))) for f in d[1]]
                if sig == [("x", 26, True), ("z", 26, True), ("y", 12, True)]:
                    return "Position"
                if sig == [("x", 26, True), ("y", 12, True), ("z", 26, True)]:
                    return "LegacyPosition"
            raise Unmapped("position 布局未知")
        if t == "GameRule":
            d = _resolve_alias(types.get("GameRule"), types)
            if isinstance(d, list) and d and d[0] == "container":
                fs = d[1]
                if [(f.get("name"), f.get("type")) for f in fs] == [("name", "string"), ("value", "string")]:
                    return "GameRule"
            raise Unmapped("GameRule 布局不是 {name, value}")
        if t in types:
            return map_type(types[t], types, depth + 1)
        raise Unmapped("命名类型 `%s` 未定义" % t)
    if isinstance(t, list) and t:
        op = t[0]
        arg = t[1] if len(t) > 1 else None
        if op == "native":
            raise Unmapped("native 原生类型")
        if op == "pstring":
            if isinstance(arg, dict) and arg.get("countType") == "varint":
                return "String"
            raise Unmapped("pstring 长度前缀不是 varint")
        if op == "buffer":
            if isinstance(arg, dict):
                ct = arg.get("countType")
                if ct == "varint":
                    return "ByteArray"
                if ct == "i16" and "count" not in arg:
                    return "ShortByteArray"
                if "count" in arg and isinstance(arg["count"], int):
                    return "[u8; %d]" % arg["count"]
            raise Unmapped("buffer 形态无法映射")
        if op == "array":
            if isinstance(arg, dict):
                ct = arg.get("countType")
                if ct == "varint":
                    inner = map_type(arg.get("type"), types, depth + 1)
                    return "Vec<%s>" % inner
                pref = {
                    "i8": "I8PrefixedVec",
                    "u8": "U8PrefixedVec",
                    "i16": "I16PrefixedVec",
                    "i32": "I32PrefixedVec",
                }.get(ct)
                if pref:
                    inner = map_type(arg.get("type"), types, depth + 1)
                    return "%s<%s>" % (pref, inner)
            raise Unmapped("array 计数类型不是 varint（或是 countFor）")
        if op == "option":
            inner = map_type(arg, types, depth + 1)
            return "Option<%s>" % inner
        if op == "mapper":
            if isinstance(arg, dict):
                return map_type(arg.get("type"), types, depth + 1)
            raise Unmapped("mapper 形态无法映射")
        if op == "bitflags":
            if isinstance(arg, dict):
                bt = arg.get("type")
                if isinstance(bt, str) and bt in INT_PRIM and bt != "varint" and PRIM[bt] in ("u8", "u16", "u32", "u64"):
                    return PRIM[bt]
            raise Unmapped("bitflags 形态无法映射")
        if op == "bitfield":
            if isinstance(arg, list):
                total = sum(int(f.get("size", 0)) for f in arg)
                if total in (8, 16, 32, 64):
                    return {8: "u8", 16: "u16", 32: "u32", 64: "u64"}[total]
                sig = [(f.get("name"), f.get("size"), bool(f.get("signed"))) for f in arg]
                if sig == [("x", 26, True), ("z", 26, True), ("y", 12, True)]:
                    return "Position"
                if sig == [("x", 26, True), ("y", 12, True), ("z", 26, True)]:
                    return "LegacyPosition"
            raise Unmapped("bitfield 位宽/布局无法映射")
        if op == "container":
            if isinstance(arg, list):
                names = tuple(f.get("name") for f in arg)
                if names in (("x", "y", "z"), ("x", "y", "z", "w")):
                    ts = tuple(map_type(f.get("type"), types, depth + 1) for f in arg)
                    tbl = {
                        ("f32", "f32", "f32"): "Vec3f",
                        ("f64", "f64", "f64"): "Vec3f64",
                        ("f32", "f32", "f32", "f32"): "Vec4f",
                        ("VarInt", "VarInt", "VarInt"): "Vec3i",
                        ("i32", "i32", "i32"): "Vec3i32",
                        ("i16", "i16", "i16"): "Vec3i16",
                        ("i32", "u8", "i32"): "PositionIbi",
                        ("i32", "i16", "i32"): "PositionIsi",
                    }
                    if ts in tbl:
                        return tbl[ts]
                if names == ("x", "y") and tuple(map_type(f.get("type"), types, depth + 1) for f in arg) == ("f32", "f32"):
                    return "Vec2f"
                if names == ("z", "x") and [f.get("type") for f in arg] == ["i32", "i32"]:
                    return "PackedChunkPos"
                if names == ("dimensionName", "location") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["String", "Position"]:
                    return "GlobalPos"
                if names == ("hasKnownType", "knownType", "unknownType", "link"):
                    return "ServerLink"
                if names == ("namespace", "id", "version") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["String", "String", "String"]:
                    return "KnownPack"
                if names == ("key", "value"):
                    ts = [map_type(f.get("type"), types, depth + 1) for f in arg]
                    if ts == ["String", "String"]:
                        return "ReportDetail"
                    if ts == ["String", "Option<AnyNbt>"]:
                        return "RegistryDataEntry"
                if names == ("tagName", "entries") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["String", "Vec<VarInt>"]:
                    return "TagEntry"
                if names == ("tagType", "tags") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["String", "Vec<TagEntry>"]:
                    return "TagGroup"
                if names == ("match", "tooltip"):
                    ts = [map_type(f.get("type"), types, depth + 1) for f in arg]
                    if ts == ["String", "Option<String>"]:
                        return "SuggestionMatch"
                    if ts == ["String", "Option<AnyNbt>"]:
                        return "SuggestionMatchNbt"
                if names == ("id", "totalTicks", "partialTick", "rate") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["VarInt", "VarLong", "f32", "f32"]:
                    return "WorldClockUpdate"
                if names in (
                    ("position", "movement", "yaw", "pitch", "weight"),
                    ("position", "velocity", "yaw", "pitch", "weight"),
                ) and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["Vec3f", "Vec3f", "f32", "f32", "f32"]:
                    return "MinecartMoveStep"
                if names == ("position", "data") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["PackedChunkPos", "ByteArray"]:
                    return "ChunkBiomeEntry"
                if names == ("open", "filtering") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["bool", "bool"]:
                    return "RecipeBookSetting"
                if names == ("test", "size", "rotation", "ignoreEntities", "status", "errorMessage") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["Option<String>", "Vec3i", "VarInt", "bool", "VarInt", "Option<AnyNbt>"]:
                    return "TestInstanceBlockData"
                if names == ("name", "value") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["String", "VarInt"]:
                    return "LegacyStatEntry"
                if names == ("categoryId", "statisticId", "value") and [
                    map_type(f.get("type"), types, depth + 1) for f in arg
                ] == ["VarInt", "VarInt", "VarInt"]:
                    return "StatEntry"
            raise Unmapped("container 内联结构")
        if op == "switch":
            raise Unmapped("switch 分支结构")
        if op == "void":
            raise Unmapped("void 字段")
        raise Unmapped("未知类型算子 `%s`" % op)
    raise Unmapped("未知类型形态 %r" % (type(t),))


# ───────────────────────────── 生成器 ─────────────────────────────


def trip(s):
    p = [int(x) for x in s.split(".")]
    while len(p) < 3:
        p.append(0)
    return tuple(p[:3])


def v3(t):
    return "%d.%d.%d" % t


def is_release(s):
    lower = s.lower()
    return not any(m in lower for m in ("snapshot", "pre", "rc", "alpha", "beta", "preview", "dev", "nightly", "experimental"))


def to_snake(s):
    if not isinstance(s, str):
        return ""
    s = re.sub(r"[^0-9A-Za-z_]+", "_", s)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", s)
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", s)
    s = re.sub(r"_+", "_", s).strip("_").lower()
    return s


def pascal_of(module):
    out = []
    for part in module.split("_"):
        if part:
            out.append(part[0].upper() + part[1:])
    return "".join(out)


def module_of(name):
    base = name.split(":", 1)[1] if ":" in name else name
    return base.replace("/", "_")


class MdSource:
    """minecraft-data protocol.json 读取器：zip（默认）或目录。"""

    def __init__(self, zip_path=None, dir_path=None):
        self.zip_path = zip_path
        self.dir_path = dir_path
        self._cache = {}
        self._names = None
        if self.zip_path is not None:
            with zipfile.ZipFile(self.zip_path) as z:
                self._names = set(z.namelist())

    def _read(self, fname):
        if self.dir_path is not None:
            p = Path(self.dir_path) / fname
            if not p.exists():
                return None
            return p.read_text(encoding="utf-8")
        if self._names is None or fname not in self._names:
            return None
        with zipfile.ZipFile(self.zip_path) as z:
            return z.read(fname).decode("utf-8")

    def json(self, fname):
        if fname not in self._cache:
            text = self._read(fname)
            self._cache[fname] = None if text is None else json.loads(text)
        return self._cache[fname]

    def md_versions(self):
        prefix, suffix = "md_", "_protocol.json"
        if self.dir_path is not None:
            names = [p.name for p in Path(self.dir_path).glob("md_*_protocol.json")]
        else:
            names = [n for n in self._names if n.startswith(prefix) and n.endswith(suffix)]
        return sorted(n[len(prefix):-len(suffix)] for n in names)


class Generator:
    def __init__(self, repo_root, data_dir, md_source):
        self.repo_root = Path(repo_root)
        self.data_dir = Path(data_dir)
        self.md = md_source
        self.errors = []
        self.mdgen = md_codegen.MdCodegen()
        self._load_axis()
        self._load_data()
        self._load_md_mapping()
        # 为 md_codegen 提供权威回退类型表（26.1 / 协议 775），处理个别 md 版本缺失的命名类型。
        _ref = self.md.json("md_26.1_protocol.json") or self.md.json("md_1.21.11_protocol.json")
        if _ref:
            _ts = dict(_ref.get("types") or {})
            _ts.update((_ref.get("play", {}).get("toClient", {}) or {}).get("types") or {})
            self.mdgen.fallback_types = _ts
        self._extract_md_layouts()
        self._build_layouts()

    # ---- 版本轴与包 ID 表 ----

    def _load_axis(self):
        vj = json.loads((self.repo_root / "crates/data_analysis/qexed_version/version.json").read_text(encoding="utf-8"))
        g2p = {}
        for g, p in vj["game-protocol-version"]:
            if not is_release(g):
                continue
            g2p[trip(g)] = int(p)
        self.axis = sorted(g2p.keys())
        self.axis_idx = {t: i for i, t in enumerate(self.axis)}
        self.axis_str = [v3(t) for t in self.axis]
        self.v2p = g2p
        last = vj["last-version"]
        self.latest = trip(last)

    def _load_data(self):
        p2vs = {}
        combos = defaultdict(list)
        packet_ids = defaultdict(dict)
        for f in sorted(self.data_dir.glob("*.json"), key=lambda p: int(p.stem)):
            j = json.loads(f.read_text(encoding="utf-8"))
            pid = int(j["protocol_id"])
            vs = sorted({trip(v) for v in j["versions"]}, key=lambda t: self.axis_idx[t])
            p2vs[pid] = vs
            for st in STAGES:
                for d in DIRS:
                    for it in j["states"][st][d]:
                        key = (it["name"], st, d)
                        if pid not in combos[key]:
                            combos[key].append(pid)
                        packet_ids[key][pid] = int(it["protocol_id"])
        for k in combos:
            combos[k].sort()
        self.packet_ids = {k: dict(v) for k, v in packet_ids.items()}
        self.p2vs = p2vs
        self.p_first = {p: self.axis_idx[vs[0]] for p, vs in p2vs.items()}
        self.p_last = {p: self.axis_idx[vs[-1]] for p, vs in p2vs.items()}
        for p, vs in p2vs.items():
            idxs = [self.axis_idx[v] for v in vs]
            if idxs != list(range(idxs[0], idxs[-1] + 1)):
                raise SystemExit("protocol %d 的版本在版本轴上不连续：%r" % (p, vs))
            for v in vs:
                if self.v2p.get(v) != p:
                    raise SystemExit("版本 %s 在数据表里属于协议 %d，但 version.json 为 %r" % (v3(v), p, self.v2p.get(v)))
        self.combos = dict(combos)
        self.combo_vidx = {
            k: sorted({self.axis_idx[v] for p in ps for v in p2vs[p]}) for k, ps in self.combos.items()
        }

    # ---- minecraft-data 来源映射 ----

    def _load_md_mapping(self):
        if self.md.zip_path is not None and self.md.dir_path is None and self.md.json("protocolVersions.json") is None:
            raise SystemExit("md_data.zip 缺少 protocolVersions.json")
        pv = self.md.json("protocolVersions.json") or []
        self.bridge = self.md.json("name_bridge_26_1.json") or {}
        stats = self.md.json("name_bridge_26_1_stats.json") or {}
        self.ctx = stats.get("context_overrides", {})
        avail = set(self.md.md_versions())
        proto_mdver = defaultdict(list)
        for e in pv:
            v, g = e.get("version"), e.get("minecraftVersion")
            if isinstance(v, int) and isinstance(g, str) and is_release(g):
                proto_mdver[v].append(g)
        self.proto_md = {}
        for pid in sorted(self.p2vs):
            if pid in MD_PATCH_PROTOCOL_MAP and MD_PATCH_PROTOCOL_MAP[pid] in avail:
                self.proto_md[pid] = MD_PATCH_PROTOCOL_MAP[pid]
                continue
            for ver in proto_mdver.get(pid, []):
                if ver in avail:
                    self.proto_md[pid] = ver
                    break

    # ---- md 字段抽取 ----

    @staticmethod
    def _packet_entries(node, types):
        p = types.get("packet")
        out = []
        if not isinstance(p, list) or len(p) < 2 or p[0] != "container":
            return out
        name_map, params = {}, {}
        for f in p[1]:
            if f.get("name") == "name":
                mt = f.get("type")
                if isinstance(mt, list) and mt[0] == "mapper":
                    name_map = mt[1].get("mappings") or {}
            if f.get("name") == "params":
                st = f.get("type")
                if isinstance(st, list) and st[0] == "switch":
                    params = st[1].get("fields") or {}
        for _hex_id, raw_name in name_map.items():
            body = params.get(raw_name, params.get("default"))
            out.append((raw_name, body))
        return out

    @staticmethod
    def _top_fields(body, types):
        seen = set()
        t = body
        while isinstance(t, str) and t in types and t not in seen:
            seen.add(t)
            t = types[t]
        if t == "void" or t is None:
            return ("void", [])
        if isinstance(t, list) and t and t[0] == "container":
            return ("container", [(f.get("name"), f.get("type"), bool(f.get("anon"))) for f in t[1]])
        return ("other", [("$", t, False)])

    def _extract_md_layouts(self):
        """raw[key][proto] = (kind, fields[(md_name, type_expr, anon)])，仅 md 覆盖的协议。"""
        self.raw = defaultdict(dict)
        for pid in sorted(self.proto_md):
            ver = self.proto_md[pid]
            j = self.md.json("md_%s_protocol.json" % ver)
            root_types = j.get("types") or {}
            for raw_st, dirs in j.items():
                if not isinstance(dirs, dict):
                    continue
                st = MD_STATE_MAP.get(raw_st, raw_st)
                if st not in STAGES:
                    continue
                for raw_d, node in dirs.items():
                    d = MD_DIR_MAP.get(raw_d, raw_d)
                    if d not in DIRS or not isinstance(node, dict):
                        continue
                    types = dict(root_types)
                    types.update(node.get("types") or {})
                    for raw_name, body in self._packet_entries(node, types):
                        bare = raw_name.split(":", 1)[1] if ":" in raw_name else raw_name
                        official = self.ctx.get("%s/%s/%s" % (st, d, bare)) or self.bridge.get(bare) or bare
                        name = official if ":" in official else "minecraft:" + official
                        key = (name, st, d)
                        if key not in self.combos or pid not in self.combos[key]:
                            continue
                        kind, fields = self._top_fields(body, types)
                        self.raw[key][pid] = (kind, fields, types)

    # ---- 单个 md 包体 -> 布局 ----

    def _md_analyze(self, kind, fields, types, key=None):
        """返回 ('empty'|'opaque'|'typed', fields, reason)。fields: [(rust_name, rust_ty, doc)]。"""
        if kind == "void":
            return ("empty", (), None)
        if kind == "other":
            if fields and fields[0][1] == "native":
                return ("empty", (), None)
            return ("opaque", (), "包体不是 container（minecraft-data 原生/未知形态）")
        if key in MD_TYPED_COMBOS:
            def _has_switch(e):
                if isinstance(e, list):
                    return bool(e and e[0] == "switch") or any(_has_switch(v) for v in e)
                if isinstance(e, dict):
                    return any(_has_switch(v) for k, v in e.items() if k not in ("flags", "countFor"))
                return False
            force_body = any(_has_switch(t) for (_n, t, _a) in fields)
            try:
                if force_body:
                    body = self.mdgen.compile_body(fields, types)
                    return ("typed", (("body", body, "由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）"),), None)
                try:
                    return ("typed", tuple(self.mdgen.compile_top_fields(fields, types)), None)
                except ValueError:
                    body = self.mdgen.compile_body(fields, types)
                    return ("typed", (("body", body, "由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）"),), None)
            except Exception as e:
                return ("opaque", (), "md 类型表达式编译失败：%s" % e)
        out = []
        used = Counter()
        for i, (md_name, t, anon) in enumerate(fields):
            base = to_snake(md_name) if isinstance(md_name, str) else ""
            if anon or md_name in (None, "$", "None") or base == "none":
                base = "anon_%d" % i
            if not base:
                base = "field_%d" % i
            if base[0].isdigit():
                base = "_" + base
            if base in RUST_KEYWORDS:
                base = base + "_"
            orig = base
            n = used[orig]
            used[orig] += 1
            if n:
                base = "%s_%d" % (orig, n + 1)
            try:
                rt = map_type(t, types)
            except Unmapped as e:
                return ("opaque", (), "字段 `%s` 无法自动映射：%s" % (md_name, e.reason))
            doc = None
            if isinstance(md_name, str) and md_name != base and md_name not in ("None", "$"):
                doc = "minecraft-data: `%s`" % md_name
            out.append((base, rt, doc))
        return ("typed", tuple(out), None)

    # ---- 覆盖与补丁 ----

    def _build_layouts(self):
        """输出 self.layouts[key][proto] = (tier, fields, reason)；tier ∈ typed/empty/opaque。"""
        self.layouts = {}
        self.tiers = {}
        self.reasons = {}
        self.sources = {}  # key -> dict(proto -> 'md'|'inherit'|'patch'|'override')
        self.partial_opaque = []

        override_combo = {}
        for spec in OVERRIDE_STRUCTS:
            for (stage, d), fdefs in spec["variants"].items():
                key = (spec["packet"], stage, d)
                if key in override_combo:
                    self.errors.append("OVERRIDE 重复定义组合 %r" % (key,))
                override_combo[key] = (spec, fdefs)

        for key in sorted(self.combos):
            protos = self.combos[key]
            src = {}
            if key in override_combo:
                spec, fdefs = override_combo[key]
                lay = {}
                for p in protos:
                    active = []
                    for (fname, ty, vstart, vend, doc) in fdefs:
                        lo = 0 if vstart is None else self._axis_idx_checked(vstart)
                        hi = len(self.axis) - 1 if vend is None else self._axis_idx_checked(vend)
                        pf, pl = self.p_first[p], self.p_last[p]
                        inside = pf >= lo and pl <= hi
                        outside = pl < lo or pf > hi
                        if not inside and not outside:
                            self.errors.append(
                                "OVERRIDE %s 字段 `%s` 的版本区间 [%s, %s] 切割了协议 %d，禁止"
                                % (spec["name"], fname, vstart, vend, p)
                            )
                        if inside:
                            active.append((fname, ty, doc))
                    lay[p] = ("typed", tuple(active), None)
                    src[p] = "override"
                self.layouts[key] = lay
                self.sources[key] = src
                has_fields = any(len(v[1]) > 0 for v in lay.values())
                self.tiers[key] = "typed" if has_fields else "empty"
                self.reasons[key] = None
                continue

            # md 覆盖的协议
            mapped = {}
            raw_key = self.raw.get(key, {})
            for p in protos:
                if p in raw_key:
                    kind, fields, types = raw_key[p]
                    mapped[p] = self._md_analyze(kind, fields, types, key) + (types,)
                    src[p] = "md"
            # 776..779：继承 775 或应用补丁
            for p in protos:
                if p in mapped:
                    continue
                if p not in NO_MD_PROTOCOLS:
                    self.errors.append("组合 %r 的协议 %d 既没有 md 布局也没有补丁" % (key, p))
                    continue
                if key in PATCHES.get(p, {}):
                    spec = PATCHES[p][key]
                    kind = spec[0]
                    if kind == "fields":
                        mapped[p] = ("typed", tuple(spec[1]), None) + (None,)
                    elif kind == "empty":
                        mapped[p] = ("empty", (), None) + (None,)
                    elif kind == "opaque":
                        mapped[p] = ("opaque", (), spec[1]) + (None,)
                    elif kind == "md_body":
                        # ("md_body", 注释, [(md_name, md_type_expr, anon), ...])：由 md_codegen 编译为具名包体 struct
                        body = self.mdgen.compile_body(spec[2], self._md_types_ref())
                        mapped[p] = ("typed", (("body", body, spec[1]),), None) + (None,)
                    else:
                        raise SystemExit("bad patch kind %r" % (kind,))
                    src[p] = "patch"
                else:
                    earlier = [q for q in protos if q < p and q in mapped]
                    if earlier and (775 in mapped or earlier[-1] >= 776):
                        mapped[p] = mapped[earlier[-1]]
                        src[p] = "inherit"
                        continue

                    self.errors.append(
                        "组合 %r 在协议 %d 新增/改名（或 775 无 md 布局），但 PATCHES 没有给出布局（禁止静默留空）" % (key, p)
                    )
                    mapped[p] = ("opaque", (), "缺少补丁") + (None,)
            self.sources[key] = src
            # 组合级 tier：任一协议 opaque -> 整组合 opaque
            tiers = {mapped[p][0] for p in mapped}
            opaque_reason = None
            if "opaque" in tiers:
                tier = "opaque"
                for p in protos:
                    if p in mapped and mapped[p][0] == "opaque":
                        opaque_reason = "协议 %d：%s" % (p, mapped[p][2])
                        break
                # 776+ 补丁显式给出的 OPAQUE 原因（26.x 布局变更）追加在注释里
                extra = []
                for p in protos:
                    if src.get(p) == "patch" and mapped[p][0] == "opaque":
                        extra.append("协议 %d 补丁：%s" % (p, mapped[p][2]))
                if extra:
                    opaque_reason = (opaque_reason + "；" if opaque_reason else "") + "；".join(extra)
            elif all(len(mapped[p][1]) == 0 for p in mapped):
                tier = "empty"
            else:
                tier = "typed"
            lay = {}
            for p in protos:
                if tier == "opaque":
                    lay[p] = ("opaque", (), opaque_reason)
                elif tier == "empty":
                    lay[p] = ("empty", (), None)
                else:
                    k, f, _r = mapped[p][0], mapped[p][1], mapped[p][2]
                    lay[p] = (k, f, None)
            self.layouts[key] = lay
            self.tiers[key] = tier
            self.reasons[key] = opaque_reason

    def _md_types_ref(self):
        """用于 PATCHES 的 md 类型上下文（26.1 / 协议 775，含 Particle / Slot / command_node 等）。"""
        if not hasattr(self, "_md_types_ref_cache"):
            j = self.md.json("md_26.1_protocol.json") or self.md.json("md_1.21.11_protocol.json")
            ts = dict(j.get("types") or {})
            node = (j.get("play", {}).get("toClient", {}) or {})
            ts.update(node.get("types") or {})
            self._md_types_ref_cache = ts
        return self._md_types_ref_cache

    def _axis_idx_checked(self, s):
        t = trip(s)
        if t not in self.axis_idx:
            self.errors.append("版本 %s 不在版本轴上" % s)
            return 0
        return self.axis_idx[t]


# ───────────────────────────── 手写覆盖（14 个流程模块） ─────────────────────────────
#
# 每个 override struct：name = struct 名（合并多组合时沿用既有名字），variants: {(stage, dir): fields}。
# 字段 = (rust 字段名, rust 类型, 起始版本 | None, 结束版本 | None, 注释 | None)。
# 版本区间映射到版本轴上的协议区间（必须整协议覆盖）；区间内字段按声明顺序出现在 wire 上。
# 所有字段名/类型都经过与 minecraft-data / ViaVersion / NeoForge javadoc 的核对，见字段注释。

OVERRIDE_STRUCTS = [
    {
        "name": "Hello",
        "variants": {
            ("login", "serverbound"): [
                ("username", "String", None, None, "minecraft-data 1.7..26.4.1：`username: string`"),
                ("signature", "Option<ChatSignature>", "1.19.0", "1.19.2",
                 "minecraft-data 1.19/1.19.2：`signature: option<{timestamp i64, publicKey buffer, signature buffer}>`"),
                ("player_uuid_opt", "Option<uuid::Uuid>", "1.19.1", "1.20.1",
                 "minecraft-data 1.19.2..1.20.1：`playerUUID: option<UUID>`（1.20.2 起为必填 `player_uuid: UUID`）"),
                ("player_uuid", "uuid::Uuid", "1.20.2", None, "minecraft-data 1.20.2+：`playerUUID: UUID`"),
            ],
            ("login", "clientbound"): [
                ("server_id", "String", None, None, "minecraft-data 1.7..26.3：`serverId: string`"),
                ("public_key_short", "ShortByteArray", None, "1.7.10", "minecraft-data 1.7：`publicKey: buffer{i16}`"),
                ("verify_token_short", "ShortByteArray", None, "1.7.10", "minecraft-data 1.7：`verifyToken: buffer{i16}`"),
                ("public_key", "ByteArray", "1.8.0", None, "minecraft-data 1.8+：`publicKey: buffer{varint}`"),
                ("verify_token", "ByteArray", "1.8.0", None, "minecraft-data 1.8+：`verifyToken: buffer{varint}`"),
                ("should_authenticate", "bool", "1.20.5", None, "minecraft-data 1.20.5+：`shouldAuthenticate: bool`"),
            ],
        },
    },
    {
        "name": "Key",
        "variants": {
            ("login", "serverbound"): [
                ("shared_secret_short", "ShortByteArray", None, "1.7.10", "minecraft-data 1.7：`sharedSecret: buffer{i16}`"),
                ("verify_token_short", "ShortByteArray", None, "1.7.10", "minecraft-data 1.7：`verifyToken: buffer{i16}`"),
                ("shared_secret", "ByteArray", "1.8.0", "26.3.0", "minecraft-data 1.8..26.3：`sharedSecret: buffer{varint}`"),
                ("verify_token_legacy", "ByteArray", "1.8.0", "1.18.2",
                 "minecraft-data 1.8..1.18.2：`verifyToken: buffer{varint}`（1.19 起该槽位改由 has_verify_token/crypto 表达，1.19.3 起恢复为 `verify_token`）"),
                ("crypto", "Either<LegacyVerifyToken, LegacySignature>", "1.19.0", "1.19.2",
                 "minecraft-data 1.19/1.19.2：`hasVerifyToken: bool` + switch(hasVerifyToken) 合并为一个 Either：Left 写 true + verifyToken ByteArray；Right 写 false + salt i64 + messageSignature ByteArray"),
                ("verify_token", "ByteArray", "1.19.3", "26.3.0", "minecraft-data 1.19.3..26.3：`verifyToken: buffer{varint}`"),
                ("client_key", "ByteArray", "26.4.0", None,
                 "26.4 新密钥交换：ServerboundKeyPacket(PublicKey clientKey, byte[] signature)；DER 公钥 = ByteArray（ViaVersion BYTE_ARRAY_PRIMITIVE）"),
                ("signature", "[u8; 32]", "26.4.0", None,
                 "26.4：32 字节签名（ViaVersion KEY_SIGNATURE_BYTES = FixedByteArrayType(32)）"),
            ],
            ("login", "clientbound"): [
                ("salt", "i64", "26.4.0", None, "26.4：ClientboundKeyPacket(long salt, ...)（ViaVersion LONG）"),
                ("server_name", "String", "26.4.0", None,
                 "26.4：ClientboundKeyPacket(..., String serverId, ...)；服务端常量为 \"server\"（ViaVersion DEFAULT_SERVER_NAME）"),
                ("public_key", "ByteArray", "26.4.0", None, "26.4：DER SPKI 公钥（ViaVersion BYTE_ARRAY_PRIMITIVE）"),
                ("should_authenticate", "bool", "26.4.0", None, "26.4：ClientboundKeyPacket(..., boolean shouldAuthenticate)"),
            ],
        },
    },
    {
        "name": "KeepAlive",
        "variants": {
            (st, d): [
                ("id", "i32", None, "1.7.10", "minecraft-data 1.7：`keepAliveId: i32`"),
                ("id", "VarInt", "1.8.0", "1.12.1", "minecraft-data 1.8..1.12.1：`keepAliveId: varint`"),
                ("id", "i64", "1.12.2", None, "minecraft-data 1.12.2+：`keepAliveId: i64`"),
            ]
            for st, d in [
                ("play", "clientbound"),
                ("play", "serverbound"),
                ("configuration", "clientbound"),
                ("configuration", "serverbound"),
            ]
        },
    },
    {
        "name": "Disconnect",
        "variants": {
            (st, "clientbound"): [
                ("reason", "String", None, "1.20.2", "minecraft-data 1.7..1.20.2：`reason: string`（JSON 文本组件）"),
                ("reason", "AnyNbt", "1.20.3", None, "minecraft-data 1.20.3+：`reason: anonymousNbt`（network NBT 文本组件）"),
            ]
            for st in ("configuration", "play")
        },
    },
    {
        "name": "Intention",
        "variants": {
            ("handshake", "serverbound"): [
                ("protocol_version", "VarInt", None, None, "minecraft-data：`protocolVersion: varint`"),
                ("server_address", "String", None, None,
                 "minecraft-data：`serverHost: string`（26.4 起 host 可带 `?query` 参数，wire 仍为 String）"),
                ("server_port", "u16", None, None, "minecraft-data：`serverPort: u16`"),
                ("next_state", "VarInt", None, None, "minecraft-data：`nextState: varint`"),
            ]
        },
    },
    {
        "name": "LoginAcknowledged",
        "variants": {("login", "serverbound"): []},
    },
    {
        "name": "LoginCompression",
        "variants": {
            ("login", "clientbound"): [
                ("threshold", "VarInt", None, None, "minecraft-data 1.8..26.3：`threshold: varint`"),
            ]
        },
    },
    {
        "name": "LoginDisconnect",
        "variants": {
            ("login", "clientbound"): [
                ("reason", "String", None, None, "minecraft-data 1.7..26.4.1：`reason: string`（JSON 文本组件）"),
            ]
        },
    },
    {
        "name": "LoginFinished",
        "variants": {
            ("login", "clientbound"): [
                ("uuid_str", "String", None, "1.15.2",
                 "minecraft-data 1.7..1.15.2：`uuid: string`（旧版为字符串；1.16 起为 UUID，见 `uuid`）"),
                ("uuid", "uuid::Uuid", "1.16.0", "1.18.2", "minecraft-data 1.16..1.18.2：`uuid: UUID`（1.18.2 后并入 game_profile）"),
                ("username", "String", None, "1.18.2", "minecraft-data 1.7..1.18.2：`username: string`"),
                ("game_profile", "GameProfile", "1.19.0", None,
                 "minecraft-data 1.19+：uuid + username + properties（`GameProfile`）；26.4 javadoc：gameProfile"),
                ("strict_error_handling", "bool", "1.20.5", "1.21.1",
                 "minecraft-data 1.20.5/1.20.6/1.21/1.21.1：`strictErrorHandling: bool`"),
                ("session_id", "uuid::Uuid", "26.2.0", None,
                 "26.2+：尾部追加 session_id（ViaVersion Protocol26_1To26_2 :105-110；26.4 javadoc sessionId）"),
                ("options", "u8", "26.4.0", None,
                 "26.4+：尾部再追加 options 字节（ViaVersion Protocol26_3To26_4 :240-246 写 BYTE；javadoc byte options）"),
            ]
        },
    },
    {
        "name": "PingRequest",
        "variants": {
            ("status", "serverbound"): [("time", "i64", None, None, "minecraft-data（Status）：`time: i64`")],
            ("play", "serverbound"): [
                ("id", "i64", None, None, "minecraft-data（Play，1.20.2+）：`id: i64`（与 status 的 time 同为 i64，字段名不同）")
            ],
        },
    },
    {
        "name": "PongResponse",
        "variants": {
            ("status", "clientbound"): [("time", "i64", None, None, "minecraft-data（Status）：`time: i64`")],
            ("play", "clientbound"): [
                ("id", "i64", None, None, "minecraft-data（Play，1.20.2+）：`id: i64`（与 status 的 time 同为 i64，字段名不同）")
            ],
        },
    },
    {
        "name": "SetupCompression",
        "variants": {
            ("login", "clientbound"): [
                ("threshold", "VarInt", None, None,
                 "26.4+（minecraft:login_compression 改名）：ClientboundSetupCompressionPacket(int compressionThreshold)；ViaVersion 26.3→26.4 passthrough VAR_INT"),
            ]
        },
    },
    {
        "name": "StatusRequest",
        "variants": {("status", "serverbound"): []},
    },
    {
        "name": "StatusResponse",
        "variants": {
            ("status", "clientbound"): [
                ("json_response", "String", None, None, "minecraft-data：`response: string`（JSON 状态文本）")
            ]
        },
    },
    {
        # Play/Clientbound `minecraft:login`：minecraft-data 各版本布局本身可映射，但
        # 1.16..1.20.1 的 `dimensionCodec: nbt`、1.19..1.20.1 的 `death: option<{dimensionName, location}>`
        # 与 1.20.5+ 的嵌套 `worldState: SpawnInfo` 使自动 map_type 失败；且 26.x 字段数次变化
        # （776 +onlineMode、777 previousGameType→Optional、778 移除 seed/isDebug）。
        # 这里按协议版本区间显式给出 4..779 的完整 wire 字段（含 26.4.1 真机 golden 61B）；
        # 字段顺序 = 声明顺序，各版本仅激活其区间内字段（见 versioned! 字段级 version(start/end)）。
        "name": "Login",
        "variants": {
            ("play", "clientbound"): [
                ("player_id", "i32", None, None,
                 "1.7.2..26.4.1：minecraft-data `entityId: i32`；26.x `ClientboundLoginPacket.playerId`"),
                ("hardcore", "bool", "1.16.2", None,
                 "minecraft-data `isHardcore`（1.16.2+）；26.x `hardcore`"),
                ("game_mode", "u8", None, "1.20.1",
                 "minecraft-data `gameMode: u8`（1.7.2..1.20.1）"),
                ("previous_game_mode_u8", "u8", "1.16.0", "1.16.5",
                 "minecraft-data `previousGameMode: u8`（1.16.0..1.16.5）"),
                ("previous_game_mode", "i8", "1.17.0", "1.20.1",
                 "minecraft-data `previousGameMode: i8`（1.17..1.20.1，-1 表示无）"),
                ("levels", "Vec<String>", "1.16.0", None,
                 "1.16..26.1 `worldNames` / 1.20.2+ `levels`（VarInt 计数 + String）；26.4.1 golden 1 项 `minecraft:overworld`"),
                ("dimension_id_i8", "i8", None, "1.9.1",
                 "minecraft-data `dimension: i8`（1.7.2..1.9.1）"),
                ("dimension_id_i32", "i32", "1.9.2", "1.15.2",
                 "minecraft-data `dimension: i32`（1.9.2..1.15.2）"),
                ("difficulty", "u8", None, "1.13.2",
                 "minecraft-data `difficulty: u8`（1.7.2..1.13.2）"),
                ("dimension_codec", "AnyNbt", "1.16.0", "1.20.1",
                 "minecraft-data `dimensionCodec: nbt`（1.16..1.20.1；网络 NBT 根复合标签，AnyNbt）"),
                ("dimension_legacy_name", "String", "1.16.0", "1.16.1",
                 "minecraft-data `dimension: string`（1.16.0/1.16.1）"),
                ("dimension_nbt", "AnyNbt", "1.16.2", "1.18.2",
                 "minecraft-data `dimension: nbt`（1.16.2..1.18.2 维度类型 NBT）"),
                ("world_type_old", "String", "1.19.0", "1.20.1",
                 "minecraft-data `worldType: string`（1.19..1.20.1；1.18.2 前该位置为 dimension nbt）"),
                ("world_name_old", "String", "1.16.0", "1.20.1",
                 "minecraft-data `worldName: string`（1.16..1.20.1）"),
                ("hashed_seed_old", "i64", "1.15.0", "1.20.1",
                 "minecraft-data `hashedSeed: i64`（1.15..1.20.1）"),
                ("max_players_u8", "u8", None, "1.16.1",
                 "minecraft-data `maxPlayers: u8`（1.7.2..1.16.1）"),
                ("max_players_legacy", "VarInt", "1.16.2", "1.20.1",
                 "minecraft-data `maxPlayers: varint`（1.16.2..1.20.1）"),
                ("level_type", "String", None, "1.15.2",
                 "minecraft-data `levelType: string`（1.7.2..1.15.2）"),
                ("chunk_radius_old", "VarInt", "1.14.0", "1.20.1",
                 "minecraft-data `viewDistance: varint`（1.14..1.20.1）"),
                ("max_players", "VarInt", "1.20.2", None,
                 "1.20.2+ `maxPlayers`（VarInt）；26.x javadoc maxPlayers"),
                ("chunk_radius", "VarInt", "1.20.2", None,
                 "1.20.2+ `viewDistance` / 26.x `chunkRadius`（VarInt）"),
                ("simulation_distance", "VarInt", "1.18.0", None,
                 "minecraft-data `simulationDistance: varint`（1.18+）"),
                ("reduced_debug_info", "bool", "1.8.0", None,
                 "minecraft-data `reducedDebugInfo: bool`（1.8+）"),
                ("show_death_screen", "bool", "1.15.0", None,
                 "1.15..26.1 `enableRespawnScreen` / 26.x `showDeathScreen`"),
                ("do_limited_crafting", "bool", "1.20.2", None,
                 "minecraft-data `doLimitedCrafting: bool`（1.20.2+）"),
                ("world_type", "String", "1.20.2", "1.20.4",
                 "1.20.2..1.20.4 平铺布局 `worldType: string`（维度类型 ResourceLocation）"),
                ("world_name", "String", "1.20.2", "1.20.4",
                 "1.20.2..1.20.4 平铺布局 `worldName: string`"),
                ("dimension_type", "VarInt", "1.20.5", None,
                 "1.20.5+ CommonPlayerSpawnInfo `dimensionType`（Holder 注册表 ID，VarInt）"),
                ("dimension", "String", "1.20.5", None,
                 "1.20.5+ CommonPlayerSpawnInfo `dimension`（ResourceKey 维度名，String）"),
                ("spawn_hashed_seed", "i64", "1.20.2", "26.3.0",
                 "1.20.2..26.3 `hashedSeed` / `seed: i64`（26.4 移除；见 protocol_legacy LoginLayout.seed_and_debug）"),
                ("game_type", "VarInt", "1.20.2", None,
                 "1.20.2+ `GameType`（VarInt；1.20.2..1.20.4 平铺布局字段名 gameMode；26.4.1 golden gameType=1）"),
                ("previous_game_mode_764", "i8", "1.20.2", "1.20.4",
                 "1.20.2..1.20.4 平铺布局 `previousGameMode: i8`（-1 表示无）"),
                ("previous_game_type_byte", "u8", "1.20.5", "26.2.0",
                 "1.20.5..26.2 `previousGamemode` / `previousGameType` 单字节（26.3 改 Optional<GameType>）"),
                ("previous_game_type", "OptionalVarInt", "26.3.0", None,
                 "26.3+ `Optional<GameType>`（OPTIONAL_VAR_INT：None→0，Some(v)→v+1；26.4.1 golden 0=空）"),
                ("is_debug", "bool", "1.16.0", "26.3.0",
                 "1.16..26.3 `isDebug: bool`（26.2/26.3 保留，26.4 移除；见 LoginLayout.seed_and_debug）"),
                ("is_flat", "bool", "1.16.0", None,
                 "1.16+ `isFlat: bool`"),
                ("last_death_location", "Option<GlobalPos>", "1.19.0", None,
                 "1.19+ `death` / `lastDeathLocation`：Optional<GlobalPos>（bool + dimensionName String + Position）"),
                ("portal_cooldown", "VarInt", "1.20.0", None,
                 "1.20+ `portalCooldown`（VarInt）"),
                ("sea_level", "VarInt", "1.21.2", None,
                 "1.21.2+ `seaLevel: VarInt`（26.4.1 golden 63）"),
                ("online_mode", "bool", "26.2.0", None,
                 "26.2+ `onlineMode: bool`（ViaVersion 26_1→26_2 / protocol_legacy；26.4.1 golden 1）"),
                ("enforces_secure_chat", "bool", "1.20.5", None,
                 "1.20.5+ `enforcesSecureChat: bool`（1.20.2..1.20.4 平铺布局无该字段）"),
            ]
        },
    },
    {
        # Play/Clientbound `minecraft:add_entity`：1.7/1.8 的 `objectData` 与条件速度、
        # 1.19+ 的 headPitch、1.21.9 的 `lpVec3` 速度与字段重排使自动映射失败；
        # 这里显式给出 4..779 全版本 wire 字段（779 与 qexed_play_world golden 一致）。
        "name": "AddEntity",
        "variants": {
            ("play", "clientbound"): [
                ("entity_id", "VarInt", None, None,
                 "1.7.2..26.4.1：minecraft-data `entityId: varint`"),
                ("object_uuid", "uuid::Uuid", "1.9.0", None,
                 "1.9+ `objectUUID: UUID`（1.7/1.8 无 UUID）"),
                ("entity_type_i8", "i8", None, "1.13.2",
                 "1.7.2..1.13.2 `type: i8`（实体类型/对象类型字节）"),
                ("entity_type", "VarInt", "1.14.0", None,
                 "1.14+ `type: varint`（实体类型注册表 ID）"),
                ("x_i32", "i32", None, "1.8.9",
                 "1.7.2..1.8.9 坐标 `x: i32`"),
                ("y_i32", "i32", None, "1.8.9",
                 "1.7.2..1.8.9 坐标 `y: i32`"),
                ("z_i32", "i32", None, "1.8.9",
                 "1.7.2..1.8.9 坐标 `z: i32`"),
                ("x", "f64", "1.9.0", None,
                 "1.9+ 坐标 `x: f64`"),
                ("y", "f64", "1.9.0", None,
                 "1.9+ 坐标 `y: f64`"),
                ("z", "f64", "1.9.0", None,
                 "1.9+ 坐标 `z: f64`"),
                ("pitch_legacy", "i8", None, "1.21.8",
                 "1.7.2..1.21.8 俯仰角 `pitch: i8`（1.21.9 起移到速度之后）"),
                ("yaw_legacy", "i8", None, "1.21.8",
                 "1.7.2..1.21.8 偏航角 `yaw: i8`（1.21.9 起移到速度之后）"),
                ("head_pitch_legacy", "i8", "1.19.0", "1.21.8",
                 "1.19..1.21.8 头部俯仰 `headPitch: i8`"),
                ("object_data_early", "AddEntityObjectData", None, "1.8.9",
                 "1.7.2..1.8.9 `objectData`: i32 数据；数据非 0 时跟 vec3i16 速度（见 AddEntityObjectData）"),
                ("object_data_i32", "i32", "1.9.0", "1.18.2",
                 "1.9..1.18.2 `objectData: i32`"),
                ("object_data_legacy", "VarInt", "1.19.0", "1.21.8",
                 "1.19..1.21.8 `objectData`/`data: varint`"),
                ("velocity_legacy", "Vec3i16", "1.9.0", "1.21.8",
                 "1.9..1.21.8 `velocity: vec3i16`（x/y/z i16）"),
                ("velocity", "LowPrecisionVector", "1.21.9", None,
                 "1.21.9+ `velocity: lpVec3`（LOW_PRECISION_VECTOR，与 add_entity_motion 同编码）"),
                ("pitch", "i8", "1.21.9", None,
                 "1.21.9+ 俯仰角 `pitch: i8`（位于速度之后）"),
                ("yaw", "i8", "1.21.9", None,
                 "1.21.9+ 偏航角 `yaw: i8`（位于速度之后）"),
                ("head_pitch", "i8", "1.21.9", None,
                 "1.21.9+ 头部俯仰 `headPitch: i8`"),
                ("object_data", "VarInt", "1.21.9", None,
                 "1.21.9+ `objectData: varint`（对象数据/实体数据，26.4.1 golden data=0）"),
            ]
        },
    },
    {
        # Play/Clientbound `minecraft:respawn`：1.16+ 维度从 i32→string/NBT→VarInt，
        # 1.20.5+ 嵌套 `SpawnInfo`，26.x 同 login 的 seed/isDebug 移除与 previousGameType Optional 化；
        # 显式给出 4..779 全版本 wire 字段（779 与 qexed_play_world respawn golden 一致）。
        "name": "Respawn",
        "variants": {
            ("play", "clientbound"): [
                ("dimension_id", "i32", None, "1.15.2",
                 "1.7.2..1.15.2 `dimension: i32`"),
                ("difficulty", "u8", None, "1.13.2",
                 "1.7.2..1.13.2 `difficulty: u8`"),
                ("dimension_legacy_name", "String", "1.16.0", "1.16.1",
                 "1.16.0/1.16.1 `dimension: string`"),
                ("dimension_nbt", "AnyNbt", "1.16.2", "1.18.2",
                 "1.16.2..1.18.2 `dimension: nbt`（维度类型 NBT）"),
                ("dimension_legacy_string", "String", "1.19.0", "1.20.4",
                 "1.19..1.20.4 `dimension: string`"),
                ("world_name_old", "String", "1.16.0", "1.20.4",
                 "1.16..1.20.4 `worldName: string`"),
                ("hashed_seed_old", "i64", "1.15.0", "1.20.4",
                 "1.15..1.20.4 `hashedSeed: i64`"),
                ("game_mode", "u8", None, "1.19.0",
                 "1.7.2..1.19.0 `gamemode: u8`"),
                ("game_mode_signed", "i8", "1.19.1", "1.20.4",
                 "1.19.1..1.20.4 `gamemode: i8`"),
                ("level_type", "String", None, "1.15.2",
                 "1.7.2..1.15.2 `levelType: string`"),
                ("previous_gamemode", "u8", "1.16.0", "1.20.4",
                 "1.16..1.20.4 `previousGamemode: u8`"),
                ("dimension_type", "VarInt", "1.20.5", None,
                 "1.20.5+ CommonPlayerSpawnInfo `dimensionType`（注册表 ID，VarInt）"),
                ("dimension", "String", "1.20.5", None,
                 "1.20.5+ CommonPlayerSpawnInfo `dimension`（String）"),
                ("spawn_hashed_seed", "i64", "1.20.5", "26.3.0",
                 "1.20.5..26.3 `hashedSeed`/`seed: i64`（26.4 移除）"),
                ("game_type", "VarInt", "1.20.5", None,
                 "1.20.5+ `GameType`（VarInt）"),
                ("previous_game_type_byte", "u8", "1.20.5", "26.2.0",
                 "1.20.5..26.2 `previousGameType` 单字节"),
                ("previous_game_type", "OptionalVarInt", "26.3.0", None,
                 "26.3+ `Optional<GameType>`（OPTIONAL_VAR_INT：None→0，Some(v)→v+1）"),
                ("is_debug", "bool", "1.16.0", "26.3.0",
                 "1.16..26.3 `isDebug: bool`（26.4 移除）"),
                ("is_flat", "bool", "1.16.0", None,
                 "1.16+ `isFlat: bool`"),
                ("copy_metadata_early", "bool", "1.16.0", "1.20.1",
                 "1.16..1.20.1 `copyMetadata: bool`（位于 lastDeathLocation 之前）"),
                ("last_death_location", "Option<GlobalPos>", "1.19.0", None,
                 "1.19+ `death` / `lastDeathLocation`：Option<GlobalPos>"),
                ("portal_cooldown", "VarInt", "1.20.0", None,
                 "1.20+ `portalCooldown: VarInt`"),
                ("copy_metadata_764", "bool", "1.20.2", "1.20.4",
                 "1.20.2..1.20.4 `copyMetadata: bool`（挪到 portalCooldown 之后）"),
                ("sea_level", "VarInt", "1.21.2", None,
                 "1.21.2+ `seaLevel: VarInt`"),
                ("data_to_keep", "u8", "1.20.5", None,
                 "1.20.5+ `copyMetadata`/`dataToKeep: u8`（1.20.5 起为位掩码 u8；26.4.1 golden dataToKeep=3）"),
            ]
        },
    },
]


OVERRIDE_PACKET_NAMES = {
    "Hello": "minecraft:hello",
    "Key": "minecraft:key",
    "KeepAlive": "minecraft:keep_alive",
    "Disconnect": "minecraft:disconnect",
    "Intention": "minecraft:intention",
    "LoginAcknowledged": "minecraft:login_acknowledged",
    "LoginCompression": "minecraft:login_compression",
    "LoginDisconnect": "minecraft:login_disconnect",
    "LoginFinished": "minecraft:login_finished",
    "Login": "minecraft:login",
    "AddEntity": "minecraft:add_entity",
    "Respawn": "minecraft:respawn",
    "PingRequest": "minecraft:ping_request",
    "PongResponse": "minecraft:pong_response",
    "SetupCompression": "minecraft:setup_compression",
    "StatusRequest": "minecraft:status_request",
    "StatusResponse": "minecraft:status_response",
}
for _spec in OVERRIDE_STRUCTS:
    _spec["packet"] = OVERRIDE_PACKET_NAMES[_spec["name"]]


# ───────────────────────────── 776..779 补丁表 ─────────────────────────────
#
# PATCHES[(proto, key)] 的值：
#   ("fields", [(rust 字段名, rust 类型, 注释), ...])   —— 该协议下整个包体的字段列表（按 wire 顺序）
#   ("empty", None)                                      —— 真空包
#   ("opaque", 原因字符串)                                 —— 整包 OPAQUE（payload: RestBuffer）
# 未列出的 776..779 组合默认继承 775 的布局（仅当该组合在 775 已存在）。
# 依据：ViaVersion 26.x protocol 代码、NeoForge 26.x javadoc（aldak0.ru/javadoc）、minecraft-data 同形包。

# ── 777/778/779 P0 修正（Wiki 26.3/777 + 官方 26.4.1/779 字节码）──
# 依据：
# - `.opencode/docs/wiki_protocol/Java_Edition_protocol_Packets.txt`（26.3 / 协议 777 权威 dissection）；
# - `crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`
#   （`javap -p -c` 官方 26.4.1 / 协议 779 STREAM_CODEC 字节码）；
# - 776（26.2）无官方资料，沿用 775 推导布局；778（26.4）无官方字节码，按 777+779 共同布局推导。
# 审计明细见 `.opencode/docs/qexed_protocol_audit.md`。

_P0_777_BASE = lambda delta, path: {
    # 26.3 Wiki + 26.4.1 ServerboundAcceptTeleportationPacket.STREAM_CODEC：
    # id VAR_INT + x/y/z DOUBLE + yRot/xRot FLOAT
    ("minecraft:accept_teleportation", "play", "serverbound"): ("fields", [
        ("teleport_id", "VarInt", "26.3 Wiki / 26.4.1 官方：确认传送 ID（VarInt）"),
        ("x", "f64", "26.3 Wiki / 26.4.1 官方：结果 X 坐标（Double）"),
        ("y", "f64", "26.3 Wiki / 26.4.1 官方：结果 Y 坐标（Double）"),
        ("z", "f64", "26.3 Wiki / 26.4.1 官方：结果 Z 坐标（Double）"),
        ("yaw", "f32", "26.3 Wiki / 26.4.1 官方：yRot（Float）"),
        ("pitch", "f32", "26.3 Wiki / 26.4.1 官方：xRot（Float）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundMoveEntityPacket$Pos.write：
    # entityId VAR_INT + properties VAR_INT + VecDelta
    ("minecraft:move_entity_pos", "play", "clientbound"): ("fields", [
        ("entity_id", "VarInt", "26.3 Wiki / 26.4.1 官方：实体 ID（VarInt）"),
        ("delta", delta, "26.3 Wiki / 26.4.1 官方 VecDelta：properties VarInt（bit0=OnGround，bits1+=stepCount）+ 定点增量/步进数组"),
    ]),
    ("minecraft:move_entity_pos_rot", "play", "clientbound"): ("fields", [
        ("entity_id", "VarInt", "26.3 Wiki / 26.4.1 官方：实体 ID（VarInt）"),
        ("delta", delta, "26.3 Wiki / 26.4.1 官方 VecDelta：properties VarInt + 定点增量/步进数组"),
        ("yaw", "i8", "26.3 Wiki / 26.4.1 官方：yRot（Angle/Byte，位于位置数据之后）"),
        ("pitch", "i8", "26.3 Wiki / 26.4.1 官方：xRot（Angle/Byte）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundMoveEntityPacket$Rot.write：OnGround 在 Yaw/Pitch 之前
    ("minecraft:move_entity_rot", "play", "clientbound"): ("fields", [
        ("entity_id", "VarInt", "26.3 Wiki / 26.4.1 官方：实体 ID（VarInt）"),
        ("on_ground", "bool", "26.3 Wiki / 26.4.1 官方：On Ground（Boolean，在角度之前）"),
        ("yaw", "i8", "26.3 Wiki / 26.4.1 官方：yRot（Angle/Byte）"),
        ("pitch", "i8", "26.3 Wiki / 26.4.1 官方：xRot（Angle/Byte）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundEntityPositionSyncPacket.STREAM_CODEC
    ("minecraft:entity_position_sync", "play", "clientbound"): ("fields", [
        ("entity_id", "VarInt", "26.3 Wiki / 26.4.1 官方：实体 ID（VarInt）"),
        ("position", path, "26.3 Wiki / 26.4.1 官方 PositionPath：path_type VarInt + Linear(3×Double) / Stepped(步进数组)"),
        ("yaw", "f32", "26.3 Wiki / 26.4.1 官方：yRot（Float，度）"),
        ("pitch", "f32", "26.3 Wiki / 26.4.1 官方：xRot（Float，度）"),
        ("on_ground", "bool", "26.3 Wiki / 26.4.1 官方：On Ground（Boolean）"),
    ]),
    # 26.3 Wiki + 26.4.1 ServerboundSignUpdatePacket：4 行文本在前，Text Slot 在末尾
    ("minecraft:sign_update", "play", "serverbound"): ("fields", [
        ("location", "Position", "26.3 Wiki / 26.4.1 官方：BlockPos"),
        ("text1", "String", "26.3 Wiki / 26.4.1 官方：Line 1（String(384)）"),
        ("text2", "String", "26.3 Wiki / 26.4.1 官方：Line 2（String(384)）"),
        ("text3", "String", "26.3 Wiki / 26.4.1 官方：Line 3（String(384)）"),
        ("text4", "String", "26.3 Wiki / 26.4.1 官方：Line 4（String(384)）"),
        ("text_slot", "VarInt", "26.3 Wiki / 26.4.1 官方 SignTextSlot：0=BACK、1=FRONT（VarInt Enum，在 4 行文本之后）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundOpenSignEditorPacket：is_front_text 改为 SignTextSlot VarInt
    ("minecraft:open_sign_editor", "play", "clientbound"): ("fields", [
        ("location", "Position", "26.3 Wiki / 26.4.1 官方：BlockPos"),
        ("text_slot", "VarInt", "26.3 Wiki / 26.4.1 官方 SignTextSlot：0=BACK、1=FRONT（VarInt Enum；与旧 bool isFrontText 同线格式但语义独立）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundInitializeBorderPacket：speed 为 VarLong
    ("minecraft:initialize_border", "play", "clientbound"): ("fields", [
        ("x", "f64", "26.3 Wiki / 26.4.1 官方：newCenterX（Double）"),
        ("z", "f64", "26.3 Wiki / 26.4.1 官方：newCenterZ（Double）"),
        ("old_diameter", "f64", "26.3 Wiki / 26.4.1 官方：oldSize（Double）"),
        ("new_diameter", "f64", "26.3 Wiki / 26.4.1 官方：newSize（Double）"),
        ("speed", "VarLong", "26.3 Wiki / 26.4.1 官方：lerpTime 为 VarLong（md 的 varint 为历史错误）"),
        ("portal_teleport_boundary", "VarInt", "26.3 Wiki / 26.4.1 官方：newAbsoluteMaxSize（VarInt）"),
        ("warning_blocks", "VarInt", "26.3 Wiki / 26.4.1 官方：warningBlocks（VarInt）"),
        ("warning_time", "VarInt", "26.3 Wiki / 26.4.1 官方：warningTime（VarInt）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundSetBorderLerpSizePacket：speed 为 VarLong
    ("minecraft:set_border_lerp_size", "play", "clientbound"): ("fields", [
        ("old_diameter", "f64", "26.3 Wiki / 26.4.1 官方：oldSize（Double）"),
        ("new_diameter", "f64", "26.3 Wiki / 26.4.1 官方：newSize（Double）"),
        ("speed", "VarLong", "26.3 Wiki / 26.4.1 官方：lerpTime 为 VarLong（md 的 varint 为历史错误）"),
    ]),
    # 26.3 Wiki + 26.4.1 ServerboundSetStructureBlockPacket：seed 为 VarLong
    ("minecraft:set_structure_block", "play", "serverbound"): ("fields", [
        ("location", "Position", "26.3 Wiki / 26.4.1 官方：BlockPos"),
        ("action", "VarInt", "26.3 Wiki / 26.4.1 官方：UpdateType（VarInt Enum）"),
        ("mode", "VarInt", "26.3 Wiki / 26.4.1 官方：StructureMode（VarInt Enum）"),
        ("name", "String", "26.3 Wiki / 26.4.1 官方：name（String）"),
        ("offset_x", "i8", "26.3 Wiki / 26.4.1 官方：offset.x（Byte）"),
        ("offset_y", "i8", "26.3 Wiki / 26.4.1 官方：offset.y（Byte）"),
        ("offset_z", "i8", "26.3 Wiki / 26.4.1 官方：offset.z（Byte）"),
        ("size_x", "i8", "26.3 Wiki / 26.4.1 官方：size.x（Byte）"),
        ("size_y", "i8", "26.3 Wiki / 26.4.1 官方：size.y（Byte）"),
        ("size_z", "i8", "26.3 Wiki / 26.4.1 官方：size.z（Byte）"),
        ("mirror", "VarInt", "26.3 Wiki / 26.4.1 官方：Mirror（VarInt Enum）"),
        ("rotation", "VarInt", "26.3 Wiki / 26.4.1 官方：Rotation（VarInt Enum）"),
        ("metadata", "String", "26.3 Wiki / 26.4.1 官方：data（String(128)）"),
        ("integrity", "f32", "26.3 Wiki / 26.4.1 官方：integrity（Float）"),
        ("seed", "VarLong", "26.3 Wiki / 26.4.1 官方：seed 为 VarLong（md 的 varint 为历史错误）"),
        ("flags", "u8", "26.3 Wiki / 26.4.1 官方：flags（Byte 位掩码）"),
    ]),
    # 26.3 Wiki + 26.4.1 ServerboundCustomClickActionPacket：VarInt 长度前缀 + NBT（TAG_END 表示空）
    ("minecraft:custom_click_action", "configuration", "serverbound"): ("fields", [
        ("id", "String", "26.3 Wiki / 26.4.1 官方：Identifier"),
        ("payload", "LengthPrefixed<OptionalNbt, 65536>",
         "26.3 Wiki / 26.4.1 官方 ByteBufCodecs.optionalTagCodec().lengthPrefixed(65536)：VarInt 长度 + NBT（空为 TAG_END）；md 的 Option<AnyNbt> 多出 bool 前缀"),
    ]),
    ("minecraft:custom_click_action", "play", "serverbound"): ("fields", [
        ("id", "String", "26.3 Wiki / 26.4.1 官方：Identifier"),
        ("payload", "LengthPrefixed<OptionalNbt, 65536>",
         "26.3 Wiki / 26.4.1 官方 ByteBufCodecs.optionalTagCodec().lengthPrefixed(65536)：VarInt 长度 + NBT（空为 TAG_END）"),
    ]),
    # 26.3 Wiki + 26.4.1 ClientboundSwingAnimationPacket：尾字段还原为两个 VarInt（消除 partial opaque）
    ("minecraft:swing_animation", "play", "clientbound"): ("fields", [
        ("entity_id", "VarInt", "26.3 Wiki / 26.4.1 官方：entityId（VarInt）"),
        ("hand", "VarInt", "26.3 Wiki / 26.4.1 官方：InteractionHand（VarInt Enum）"),
        ("animation_type", "VarInt", "26.3 Wiki / 26.4.1 官方：SwingAnimationType（VarInt Enum）"),
        ("duration", "VarInt", "26.3 Wiki / 26.4.1 官方：duration（VarInt）"),
    ]),
}

_P0_777 = _P0_777_BASE("MoveEntityDelta", "PositionPath")
_P0_778 = _P0_777_BASE("MoveEntityDelta", "PositionPath")
_P0_779 = _P0_777_BASE("MoveEntityDelta779", "PositionPath779")
# 26.4.1 官方 ClientboundEntityPositionSyncPacket 增加 yHeadRot（Float）
_P0_779[("minecraft:entity_position_sync", "play", "clientbound")] = ("fields", [
    ("entity_id", "VarInt", "26.4.1 官方：实体 ID（VarInt）"),
    ("position", "PositionPath779", "26.4.1 官方 PositionPath（Stepped 含 start_immediately）"),
    ("yaw", "f32", "26.4.1 官方：yRot（Float）"),
    ("pitch", "f32", "26.4.1 官方：xRot（Float）"),
    ("head_yaw", "f32", "26.4.1 官方：yHeadRot（Float，26.4.1 新增）"),
    ("on_ground", "bool", "26.4.1 官方：On Ground（Boolean）"),
])
# 26.3 Wiki test_instance_block_status：has_size + 3×Optional Double；26.4.1 官方改为 Optional<Vec3i>
_P0_777[("minecraft:test_instance_block_status", "play", "clientbound")] = ("fields", [
    ("status", "AnyNbt", "26.3 Wiki：Status（Text Component/NBT）"),
    ("size", "OptionalVec3f64",
     "26.3 Wiki：Has Size（Boolean）+ 为真时 Size X/Y/Z（3×Optional Double）；26.4.1 官方改为 Optional<Vec3i>"),
])
_P0_778[("minecraft:test_instance_block_status", "play", "clientbound")] = (
    _P0_777[("minecraft:test_instance_block_status", "play", "clientbound")])
_P0_779[("minecraft:test_instance_block_status", "play", "clientbound")] = ("fields", [
    ("status", "AnyNbt", "26.4.1 官方：Component（NBT）"),
    ("size", "Option<Vec3i>", "26.4.1 官方：Optional<Vec3i>（Boolean + 3×VarInt）"),
])


PATCHES = {
    # ── 776 / 26.2 ──
    776: {
        ("minecraft:spectator_action", "play", "serverbound"): ("fields", [
            ("spectate_entity_id", "OptionalVarInt",
             "26.2 改名 spectate_entity→spectator_action，字段由 int 改为 OptionalInt spectateEntityId：NeoForge 26.2 javadoc ServerboundSpectatorActionPacket(OptionalInt spectateEntityId)（26.3/26.4 同）；26.2 ByteBufCodecs 中唯一的 OptionalInt codec 为 OPTIONAL_VAR_INT；mcproto-network protocol 777(26.3) 实现 SpectatorAction.entity_id 文档「0 = 未指向实体，否则目标 entityId + 1」→ qexed OptionalVarInt（None→0，Some(v)→v+1）。注：ViaVersion 26_1→26_2 / 26_2→26_3 / 26_3→26_4 均无 spectator 重写 handler（该包在 VV 26.x 中整体未做重写），故以官方反编译 javadoc + 独立协议实现为准，不以 VV 缺 handler 推断未变；26.1 旧包 spectate_entity 为裸 entityId VarInt"),
        ]),
        # login_finished 的 session_id 追加已由 OVERRIDE_STRUCTS["LoginFinished"] 覆盖。
        # set_player_team：26.2 起按 Wiki 26.3/777 + 26.4.1 官方 ClientboundSetPlayerTeamPacket 字节码：
        # name:String + method:i8；method∈{0,2} 时 Parameters{display_name,player_prefix,player_suffix:NBT,
        # name_tag_visibility:VarInt,collision_rule:VarInt,color:Option<VarInt>(bool 前缀),flags:i8}；
        # method∈{0,3,4} 时 players:VarInt 计数 + String 数组。776 按 777/779 共同布局推导。
        ("minecraft:set_player_team", "play", "clientbound"): ("md_body",
         "Wiki 26.3/777 + 26.4.1 官方字节码类型化包体（776 为推导；color 为 bool 前缀 Option<VarInt>，flags 位于 Parameters 末尾）",
         [
             ("team", "string", False),
             ("method", "i8", False),
             ("parameters", ["switch", {"compareTo": "method", "fields": {
                 "0": ["container", [
                     {"name": "displayName", "type": "anonymousNbt"},
                     {"name": "playerPrefix", "type": "anonymousNbt"},
                     {"name": "playerSuffix", "type": "anonymousNbt"},
                     {"name": "nameTagVisibility", "type": "varint"},
                     {"name": "collisionRule", "type": "varint"},
                     {"name": "color", "type": ["option", "varint"]},
                     {"name": "flags", "type": "i8"},
                 ]],
                 "2": ["container", [
                     {"name": "displayName", "type": "anonymousNbt"},
                     {"name": "playerPrefix", "type": "anonymousNbt"},
                     {"name": "playerSuffix", "type": "anonymousNbt"},
                     {"name": "nameTagVisibility", "type": "varint"},
                     {"name": "collisionRule", "type": "varint"},
                     {"name": "color", "type": ["option", "varint"]},
                     {"name": "flags", "type": "i8"},
                 ]],
             }, "default": "void"}], False),
             ("players", ["switch", {"compareTo": "method", "fields": {
                 "0": ["array", {"countType": "varint", "type": "string"}],
                 "3": ["array", {"countType": "varint", "type": "string"}],
                 "4": ["array", {"countType": "varint", "type": "string"}],
             }, "default": "void"}], False),
         ]),
    },
    # ── 777 / 26.3 ──
    777: {
        ("minecraft:post_effects", "configuration", "clientbound"): ("fields", [
            ("post_effects", "Vec<String>",
             "26.3 新包（config/cb）。NeoForge 26.3 javadoc ClientboundPostEffectsPacket(List<Identifier> postEffects)；Identifier wire = String，列表 = VarInt 计数"),
        ]),
        ("minecraft:post_effects", "play", "clientbound"): ("fields", [
            ("post_effects", "Vec<String>",
             "26.3 新包（play/cb，与 config/cb 同形）。NeoForge 26.3 javadoc ClientboundPostEffectsPacket(List<Identifier> postEffects)"),
        ]),
        ("minecraft:add_transient_block", "play", "clientbound"): ("fields", [
            ("pos", "Position",
             "26.3 新包。NeoForge 26.3 javadoc ClientboundAddTransientBlockPacket(BlockPos pos, BlockState blockState)；BlockPos = Position(64bit)"),
            ("block_state", "VarInt",
             "BlockState = VarInt 注册表 id（与 ClientboundBlockUpdatePacket 同形：minecraft-data block_change = `location: position, type: varint`）"),
        ]),
        ("minecraft:swing_animation", "play", "clientbound"): ("fields", [
            ("entity_id", "VarInt",
             "26.3 新包（取代 clientbound 的 animate/swing 语义）。NeoForge 26.3 javadoc ClientboundSwingAnimationPacket(int entityId, InteractionHand hand, SwingAnimation animation)；entityId = VarInt"),
            ("hand", "VarInt", "InteractionHand = VarInt（与 26.1 `swing` 的 `hand: VarInt` 同编码）"),
            ("animation", "RestBuffer",
             "OPAQUE 尾字段：SwingAnimation{type, duration}（NeoForge 26.3 javadoc SwingAnimation record）的 wire 编码未经确认，整段尾字节原样保存"),
        ]),
        ("minecraft:punch", "play", "serverbound"): ("empty", None),
        # punch：26.3 新包（取代 serverbound `swing`，后者 26.3 删除）；ServerboundPunchPacket() 无任何字段
        # （NeoForge 26.3/26.4 javadoc：record ServerboundPunchPacket() / INSTANCE；mcproto-network: pub struct Punch;）。
        # player_chat / update_recipes：26.3（ViaVersion Protocol26_2To26_3 :167-193 / :219-238）
        # 仅改语义（filterTypeMask BitSet 的 wire 仍为 VarInt 计数 + i64 数组；服务端多下发 2 条配方），
        # 线格式沿用 775 的已类型化布局，故此处不再标 OPAQUE。
    },
    # ── 778 / 26.4 ──
    778: {
        ("minecraft:apply_options", "login", "clientbound"): ("fields", [
            ("options", "u8",
             "26.4 新包。NeoForge 26.4 javadoc ClientboundApplyOptionsPacket(byte options)；位：1=ENCRYPTION、2=COMPRESSION（ViaVersion Protocol26_3To26_4 :95-96）"),
        ]),
        ("minecraft:options_applied", "login", "serverbound"): ("empty", None),
        ("minecraft:add_entity_motion", "play", "clientbound"): ("fields", [
            ("id", "VarInt",
             "26.4 新包。NeoForge 26.4 javadoc ClientboundAddEntityMotionPacket(int id, Vec3 impulse)；entity id = VarInt"),
            ("impulse", "LowPrecisionVector",
             "26.4 LOW_PRECISION_VECTOR（ViaVersion LowPrecisionVectorType / Types.LOW_PRECISION_VECTOR）；wire：首字节 0 = 零向量(1B)，否则 first u8 + second u8 + u32 BE remaining = 6 字节，first&0x04 时再跟 VarInt 扩展；以原始 wire 字节保存以保证无损往返"),
        ]),
        ("minecraft:transfer", "configuration", "clientbound"): ("fields", [
            ("host", "String", "minecraft-data 1.20.5..26.3：`host: string`"),
            ("port", "VarInt", "minecraft-data：`port: varint`"),
            ("properties", "StringMap",
             "26.4+ 追加 properties：Map<String,String>（NeoForge 26.4 javadoc ClientboundTransferPacket(String host, int port, Map<String,String> properties)；Java版26.4 wiki：字符串到字符串的映射；ViaVersion :371-375 写 VAR_INT count；编码 = VarInt 计数 + 每项 key/value 两个 String）"),
        ]),
        ("minecraft:transfer", "play", "clientbound"): ("fields", [
            ("host", "String", "minecraft-data 1.20.5..26.3：`host: string`"),
            ("port", "VarInt", "minecraft-data：`port: varint`"),
            ("properties", "StringMap",
             "26.4+ 追加 properties：Map<String,String>（同 config/cb transfer；ViaVersion :56-57 两者共用 handleTransfer）"),
        ]),
        ("minecraft:commands", "configuration", "clientbound"): ("md_body",
         "26.4 新包（config/cb）：节点结构沿用 777 Wiki / md 26.1 command_node（**推导**；26.4 节点参数编码差异未逐项建模）",
         [
             ("nodes", ["array", {"countType": "varint", "type": "command_node"}], False),
             ("rootIndex", "varint", False),
         ]),
        ("minecraft:explode", "play", "clientbound"): ("md_body",
         "26.4（ViaVersion Protocol26_3To26_4 :172-211 + 26.4.1 官方 ClientboundExplodePacket 字节码）类型化包体（778 为推导）：无 playerKnockback，explosionParticle / explosionSound 改为 bool 前缀 Optional",
         [
             ("center", "vec3f64", False),
             ("radius", "f32", False),
             ("blockCount", "i32", False),
             ("explosionParticle", ["option", "Particle"], False),
             ("explosionSound", ["option", "ItemSoundHolder"], False),
             ("blockParticles", ["array", {"countType": "varint", "type": "ExplosionParticleEntry"}], False),
         ]),
        ("minecraft:set_game_rule", "play", "serverbound"): ("fields", [
            ("entries", "Vec<GameRuleByKey>",
             "26.4：VarInt 计数 + 每项 {rule_key: String, value: String}。依据：ViaVersion Protocol26_4To26_4_1 :44-62 的 registerServerbound 读新客户端(26.4.1) VAR_INT rule_id、写旧服务端(26.4) STRING rule_key（GameRules26_4_1.idToKey 把 26.4.1 的注册表 id 换回 26.4 的字符串键）；26.1 md 的 {name, value} 与 26.4 同形，26.1→26.4 无需该包 handler。NeoForge 26.4 javadoc Entry(Holder<GameRule<?>> gameRule, String value)"),
        ]),
        # commands (play/cb)：26.4 顶层仍为 nodes + rootIndex（官方 26.4.1 字节码确认），
        # 节点内部沿用 777 Wiki / md 26.1 command_node（26.4 参数类型编码差异见审计，标为推导）。
    },
    # ── 779 / 26.4.1 ──
    779: {
        ("minecraft:set_game_rule", "play", "serverbound"): ("fields", [
            ("entries", "Vec<GameRuleById>",
             "26.4.1：VarInt 计数 + 每项 {rule_id: VarInt, value: String}。依据：ViaVersion Protocol26_4To26_4_1 :44-62 的 registerServerbound 读自新客户端(26.4.1) 的 VAR_INT rule_id + STRING value，再写成旧服务端(26.4) 的 STRING rule_key + STRING value；NeoForge 26.4/26.4.1 javadoc Entry(Holder<GameRule<?>> gameRule, String value)"),
        ]),
    },
}

PATCHES[777].update(_P0_777)
PATCHES[778].update(_P0_778)
PATCHES[779].update(_P0_779)


# ───────────────────────────── 声明编译与渲染 ─────────────────────────────


class StructOut:
    def __init__(self, name, combos):
        self.name = name
        self.combos = combos  # [(stage, dir)]
        self.decls = []       # list of dict(name, ty, doc, start, end, stages, dirs)
        self.tier = "typed"
        self.reason = None
        self.opaque_note = None
        self.override_fields = None  # override struct: [(fname, ty, vstart, vend, doc)]


def compile_decls(gen, structs):
    """为每个 struct 生成字段声明（decl），并校验 ``versioned!`` 的同名槽位规则。

    - override struct：直接按 OVERRIDE_STRUCTS 的声明顺序/版本区间生成（保留手写字段名）；
    - 其余 struct：按组合内协议 run（布局签名相同的连续协议段）贪心合并声明：
      同名同型且版本相邻的声明合并成一条，否则新建声明；随后若某同名槽位不能覆盖组合的
      全部版本（macro 要求同名多声明在每个版本恰好命中一个），把多余的声明改名为 ``<name>_vN``。
    """
    for s in structs:
        ms = len({c[0] for c in s.combos}) > 1
        md = len({c[1] for c in s.combos}) > 1
        all_decls = []
        if s.override_fields is not None:
            for (stage, d) in s.combos:
                key = (s.packet_name, stage, d)
                c_first, c_last = gen.p_first[gen.combos[key][0]], gen.p_last[gen.combos[key][-1]]
                for (fname, ty, vstart, vend, doc) in s.override_fields[(stage, d)]:
                    lo = 0 if vstart is None else gen.axis_idx[trip(vstart)]
                    hi = len(gen.axis) - 1 if vend is None else gen.axis_idx[trip(vend)]
                    start, end = max(lo, c_first), min(hi, c_last)
                    if start > end:
                        continue  # 该字段区间与本组合不相交（合并 struct 的另一组合才需要它）
                    all_decls.append({
                        "name": fname, "ty": ty, "doc": doc,
                        "start": start, "end": end,
                        "stages": [stage] if ms else [], "dirs": [d] if md else [],
                        "combo_first": c_first, "combo_last": c_last,
                    })
        else:
            for (stage, d) in s.combos:
                key = (s.packet_name, stage, d)
                protos = gen.combos[key]
                lay = gen.layouts[key]
                runs = []
                for p in protos:
                    sig = tuple((f[0], f[1]) for f in lay[p][1])
                    if runs and runs[-1][2] == sig:
                        runs[-1][1] = p
                    else:
                        runs.append([p, p, sig, lay[p][1]])
                decls = []
                for p_a, p_b, _sig, fields in runs:
                    vstart, vend = gen.p_first[p_a], gen.p_last[p_b]
                    last = -1
                    for (fn, ty, doc) in fields:
                        found = None
                        for i in range(last + 1, len(decls)):
                            dd = decls[i]
                            if dd["name"] == fn and dd["ty"] == ty and dd["end"] + 1 == vstart:
                                found = i
                                break
                        if found is None:
                            decls.append({"name": fn, "ty": ty, "doc": doc, "start": vstart, "end": vend})
                            last = len(decls) - 1
                        else:
                            decls[found]["end"] = vend
                            if decls[found]["doc"] is None and doc is not None:
                                decls[found]["doc"] = doc
                            last = found
                c_first, c_last = gen.p_first[protos[0]], gen.p_last[protos[-1]]
                vidx = gen.combo_vidx[key]
                _fix_slot_names(decls, vidx)
                for dd in decls:
                    dd["stages"] = [stage] if ms else []
                    dd["dirs"] = [d] if md else []
                    dd["combo_first"] = c_first
                    dd["combo_last"] = c_last
                all_decls.extend(decls)
        s.decls = all_decls
        _validate_slots(gen, s)


def _decl_active_version_count(dd, vidx):
    return sum(1 for v in vidx if dd["start"] <= v <= dd["end"])


def _fix_slot_names(decls, vidx):
    """同名多声明若不覆盖组合全部版本：保留覆盖最多的一条，其余改名 ``<name>_vN``。"""
    by_name = defaultdict(list)
    for i, dd in enumerate(decls):
        by_name[dd["name"]].append(i)
    for name, idxs in by_name.items():
        if len(idxs) < 2:
            continue
        bad = False
        for v in vidx:
            hits = sum(1 for i in idxs if decls[i]["start"] <= v <= decls[i]["end"])
            if hits != 1:
                bad = True
                break
        if not bad:
            continue
        keeper = sorted(idxs, key=lambda i: (-_decl_active_version_count(decls[i], vidx), decls[i]["start"]))[0]
        n = 2
        for i in sorted(idxs):
            if i == keeper:
                continue
            new_name = "%s_v%d" % (name, n)
            n += 1
            dd = decls[i]
            dd["name"] = new_name
            note = "同一 wire 槽位的另一版本段声明（原名 `%s`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）" % name
            dd["doc"] = note if not dd.get("doc") else dd["doc"] + "；" + note


def _validate_slots(gen, s):
    """模拟 versioned! 的同名槽位校验：同名多声明须在每个 (version, combo) 恰好命中一个。"""
    by_name = defaultdict(list)
    for dd in s.decls:
        by_name[dd["name"]].append(dd)
    for name, dds in by_name.items():
        if len(dds) < 2:
            continue
        for (stage, d) in s.combos:
            key = (s.packet_name, stage, d)
            for v in gen.combo_vidx[key]:
                hits = 0
                for dd in dds:
                    if not (dd["start"] <= v <= dd["end"]):
                        continue
                    if dd["stages"] and stage not in dd["stages"]:
                        continue
                    if dd["dirs"] and d not in dd["dirs"]:
                        continue
                    hits += 1
                if hits != 1:
                    gen.errors.append(
                        "struct %s 的字段槽 `%s` 在 %s/%s @ %s 命中 %d 个声明（要求恰好 1 个）"
                        % (s.name, name, stage, d, gen.axis_str[v], hits)
                    )


def render_packet_file(gen, module, structs, name):
    """渲染一个 src/packets/<module>.rs 文件内容。"""
    lines = []
    # 组合与 tier 摘要
    combo_lines = []
    for s in structs:
        for (stage, d) in s.combos:
            key = (s.packet_name, stage, d)
            protos = gen.combos[key]
            a = v3(gen.axis[gen.p_first[protos[0]]])
            b = v3(gen.axis[gen.p_last[protos[-1]]])
            tier = s.tier
            extra = ""
            if tier == "opaque" and s.reason:
                extra = "；OPAQUE 原因：%s" % s.reason
            combo_lines.append(
                "//!   - %s / %s：协议 %d..%d（%s..%s），tier = %s%s"
                % (STAGE_PASCAL[stage], DIR_PASCAL[d], protos[0], protos[-1], a, b, tier, extra)
            )
    stages_txt = "、".join(sorted({STAGE_PASCAL[c[0]] for s in structs for c in s.combos}))
    dirs_txt = "、".join(sorted({DIR_PASCAL[c[1]] for s in structs for c in s.combos}))
    lines.append("//! `%s`：%s / %s。" % (name, stages_txt, dirs_txt))
    lines.append("//!")
    lines.append("//! 组合：")
    lines.extend(combo_lines)
    lines.append("//!")
    any_high = any(max(gen.combos[(s.packet_name, st, d)]) >= 776 for s in structs for (st, d) in s.combos)
    lines.append("//! 数据来源：")
    lines.append("//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；")
    lines.append("//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。")
    if any_high:
        lines.append("//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +")
        lines.append("//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。")
    else:
        lines.append("//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。")
    lines.append("//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。")
    lines.append("//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。")
    lines.append("")

    # 收集用到的类型
    used = set()
    if any(s.tier == "opaque" for s in structs):
        used.add("RestBuffer")
    for s in structs:
        for dd in s.decls:
            for tok in re.findall(r"[A-Za-z_][A-Za-z0-9_]*", dd["ty"].replace("uuid::Uuid", "")):
                used.add(tok)
    net = sorted(t for t in used if t in NET_TYPE_IMPORTS)
    extra = sorted(t for t in used if t in EXTRA_TYPE_IMPORTS and t not in gen.mdgen.defs)
    mdgen_types = sorted(t for t in used if t in gen.mdgen.defs or t in gen.mdgen.dynamic_schemas)
    unknown = sorted(t for t in used if t not in NET_TYPE_IMPORTS and t not in EXTRA_TYPE_IMPORTS
                     and t not in mdgen_types and t not in BUILTIN_TYPE_WORDS and t not in ("u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "f64", "bool", "uuid"))
    if unknown:
        raise SystemExit("模块 %s 出现未登记的类型名：%r" % (module, unknown))

    lines.append("use qexed_packet::versioned;")
    def use_line(path, names):
        if len(names) == 1:
            return "use %s::%s;" % (path, names[0])
        return "use %s::{%s};" % (path, ", ".join(names))

    if net:
        lines.append(use_line("qexed_packet::net_types", net))
    if extra:
        lines.append(use_line("crate::net_extra", extra))
    if mdgen_types:
        lines.append(use_line("crate::net_md_generated", mdgen_types))
    lines.append("")
    lines.append("versioned! {")

    for s in structs:
        lines.append("    // ── %s：%s（tier = %s）──" % (
            s.name,
            " + ".join("%s/%s" % (STAGE_PASCAL[st], DIR_PASCAL[d]) for (st, d) in s.combos),
            s.tier,
        ))
        if s.tier == "opaque":
            lines.append("    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节")
            if s.reason:
                lines.append("    // 原因：%s" % s.reason.replace("*/", "* /"))
            lines.append("    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。")
        if s.tier == "empty":
            lines.append("    // 真空包：所有存在版本均无包体字段。")
        if s.opaque_note:
            lines.append("    // OPAQUE FIELD: %s" % s.opaque_note)
        if s.tier == "typed" and any(dd["ty"] == "RestBuffer" and dd.get("doc") and "OPAQUE" in dd["doc"] for dd in s.decls):
            tail_fields = [dd["name"] for dd in s.decls if dd["ty"] == "RestBuffer" and dd.get("doc") and "OPAQUE" in dd["doc"]]
            lines.append("    // 注意：本 struct 含 OPAQUE 尾字段 %s（RestBuffer 原样承载）；其余字段为强类型。" % "、".join("`%s`" % f for f in tail_fields))
        stages = sorted({c[0] for c in s.combos}, key=STAGES.index)
        dirs = sorted({c[1] for c in s.combos}, key=DIRS.index)
        stage_txt = STAGE_PASCAL[stages[0]] if len(stages) == 1 else "[%s]" % ", ".join(STAGE_PASCAL[x] for x in stages)
        dir_txt = DIR_PASCAL[dirs[0]] if len(dirs) == 1 else "[%s]" % ", ".join(DIR_PASCAL[x] for x in dirs)
        lines.append("    #[packet(name = \"%s\", stage = %s, direction = %s)]" % (s.packet_name, stage_txt, dir_txt))
        if s.tier in ("opaque",):
            lines.append("    pub struct %s {" % s.name)
            lines.append("        payload: RestBuffer,")
            lines.append("    }")
        elif s.tier == "empty":
            lines.append("    pub struct %s {}" % s.name)
        else:
            lines.append("    pub struct %s {" % s.name)
            for dd in s.decls:
                if dd.get("doc"):
                    lines.append("        /// %s" % dd["doc"])
                args = []
                args.extend(DIR_PASCAL[x] for x in dd["dirs"])
                args.extend(STAGE_PASCAL[x] for x in dd["stages"])
                vparts = []
                if dd["start"] != dd["combo_first"]:
                    vparts.append('start = "%s"' % gen.axis_str[dd["start"]])
                if dd["end"] != dd["combo_last"]:
                    vparts.append('end = "%s"' % gen.axis_str[dd["end"]])
                if vparts:
                    args.append("version(%s)" % ", ".join(vparts))
                if args:
                    lines.append("        #[packet(%s)]" % ", ".join(args))
                lines.append("        %s: %s," % (dd["name"], dd["ty"]))
            lines.append("    }")
        if s is not structs[-1]:
            lines.append("")
    lines.append("}")
    lines.append("")
    return "\n".join(lines)


def render_packets_mod(modules):
    lines = []
    lines.append("//! 包声明模块清单：由 `tools/gen_packets.py` 生成，请勿手工编辑。")
    lines.append("//! `qexed_protocol/src/lib.rs` 通过 `pub mod packets;` 引入本文件。")
    lines.append("")
    for m in sorted(modules):
        lines.append("pub mod %s;" % m)
    return "\n".join(lines) + "\n"


def render_manifest(gen, order):
    lines = []
    lines.append("//! 全量组合的 layout tier 清单：由 `tools/gen_packets.py` 生成，请勿手工编辑。")
    lines.append("//!")
    lines.append("//! - `typed`：每个版本都有真实字段声明（`FIELDS_DECLARED = true`，实现 `Packet` / `PacketCodec`）；")
    lines.append("//!   少数 typed 组合带 `RestBuffer` 尾字段（见 `PARTIAL_OPAQUE`），但字段名与前置字段仍是强类型。")
    lines.append("//! - `empty`：真空包（全部存在版本均无包体字段）。")
    lines.append("//! - `opaque`：未完全类型化——整包以 `payload: RestBuffer` 无损承载原始字节。")
    lines.append("")
    lines.append("/// 一个 (name, stage, direction) 组合的 layout 分档。")
    lines.append("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    lines.append("pub struct PacketTier {")
    lines.append("    pub name: &'static str,")
    lines.append("    pub stage: &'static str,")
    lines.append("    pub direction: &'static str,")
    lines.append("    /// `typed` | `empty` | `opaque`")
    lines.append("    pub tier: &'static str,")
    lines.append("}")
    lines.append("")
    lines.append("/// 全部 305 个 (name, stage, direction) 组合的 tier。")
    lines.append("pub static PACKET_TIERS: &[PacketTier] = &[")
    for key in order:
        tier = gen.tiers[key]
        lines.append('    PacketTier { name: "%s", stage: "%s", direction: "%s", tier: "%s" },' % (key[0], key[1], key[2], tier))
    lines.append("];")
    lines.append("")
    lines.append("/// 带 `RestBuffer` 尾字段（部分 OPAQUE）的 typed 组合及字段名：`(name, stage, direction, field)`。")
    lines.append("pub static PARTIAL_OPAQUE: &[(&str, &str, &str, &str)] = &[")
    for (name, stage, d, field) in gen.partial_opaque:
        lines.append('    ("%s", "%s", "%s", "%s"),' % (name, stage, d, field))
    lines.append("];")
    lines.append("")
    return "\n".join(lines)


# ───────────────────────────── 主流程 ─────────────────────────────


def build_all(gen):
    # 1) 命名与 struct 分组
    by_module = defaultdict(list)
    for key in sorted(gen.combos):
        by_module[module_of(key[0])].append(key)

    override_by_key = {}
    for spec in OVERRIDE_STRUCTS:
        for (stage, d) in spec["variants"]:
            override_by_key[(spec["packet"], stage, d)] = spec

    structs_by_module = {}
    order = []  # 组合输出顺序（按模块、stage、direction）
    for module in sorted(by_module):
        keys = by_module[module]
        name = keys[0][0]
        for k in keys:
            if k[0] != name:
                gen.errors.append("模块 %s 对应多个包名：%s vs %s" % (module, name, k[0]))
        if not re.match(r"^[a-z_][a-z0-9_]*$", module) or module in RUST_KEYWORDS:
            gen.errors.append("模块名 %s 不是合法 Rust 标识符" % module)
        for k in keys:
            order.append(k)
        # 是否全部组合属于 override（合并 struct）
        specs = []
        seen_specs = []
        plain = []
        for k in keys:
            spec = override_by_key.get(k)
            if spec is not None:
                if spec not in seen_specs:
                    seen_specs.append(spec)
                continue
            plain.append(k)
        if seen_specs and plain:
            gen.errors.append("模块 %s 混用 override 与生成组合" % module)
        for spec in seen_specs:
            specs.append(spec)
        out = []
        if specs:
            if len(specs) != 1:
                gen.errors.append("模块 %s 有多个 override struct" % module)
            spec = specs[0]
            combos = [(st, d) for (st, d) in spec["variants"] if (spec["packet"], st, d) in gen.combos]
            if len(combos) != len(spec["variants"]):
                gen.errors.append("override struct %s 声明的组合在数据表并集里不存在" % spec["name"])
            so = StructOut(spec["name"], combos)
            so.packet_name = spec["packet"]
            so.override_fields = spec["variants"]
            tiers = {gen.tiers[(spec["packet"], st, d)] for (st, d) in combos}
            so.tier = "typed" if "typed" in tiers else ("empty" if tiers == {"empty"} else "opaque")
            out.append(so)
        else:
            p = pascal_of(module)
            for k in plain:
                if len(plain) == 1:
                    sname = p
                else:
                    sname = p + STAGE_PASCAL[k[1]] + DIR_PASCAL[k[2]]
                so = StructOut(sname, [(k[1], k[2])])
                so.packet_name = k[0]
                so.tier = gen.tiers[k]
                so.reason = gen.reasons[k]
                out.append(so)
        structs_by_module[module] = out

    # 2) 编译字段声明
    for module, structs in structs_by_module.items():
        compile_decls(gen, structs)
    return structs_by_module, order


def load_doc_overrides(path):
    """读取人工维护的协议文档覆盖 JSON（包级说明与字段说明）。"""
    if not path.exists():
        raise SystemExit("协议文档覆盖文件不存在：%s" % path)
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception as e:
        raise SystemExit("解析协议文档覆盖文件 %s 失败：%s" % (path, e))
    if not isinstance(data, dict):
        raise SystemExit("协议文档覆盖文件顶层必须是对象：%s" % path)
    return data


def apply_doc_overrides(gen, structs_by_module, overrides):
    """把 `protocol_docs_overrides.json` 合并进生成字段注释与文档说明。

    结构::

        {
          "packets": {
            "minecraft:login": {
              "description": "包级说明（可选）",
              "fields": { "player_id": "字段说明" },
              "combos": {
                "play/clientbound": {
                  "description": "按组合覆盖",
                  "fields": { "online_mode": "仅覆盖该组合" }
                }
              }
            }
          }
        }

    - `fields` 覆盖同名字段声明（跨版本区间全部生效），替换生成的 doc 注释；
    - `combos` 按 `stage/direction` 精细覆盖；
    - 未知包名 / 组合 / 字段会报错，防止拼写错误静默失效。
    """
    gen.packet_descriptions = {}
    packets = overrides.get("packets", {})
    if not isinstance(packets, dict):
        gen.errors.append("文档覆盖：`packets` 必须是对象")
        return
    structs_by_packet = defaultdict(list)
    for structs in structs_by_module.values():
        for s in structs:
            structs_by_packet[s.packet_name].append(s)

    def decl_active(dd, stage, direction):
        stages = dd.get("stages") or []
        dirs = dd.get("dirs") or []
        if stages and stage not in stages:
            return False
        if dirs and direction not in dirs:
            return False
        return True

    def combo_field_names(pname, stage, direction):
        names = set()
        for s in structs_by_packet.get(pname, []):
            if (stage, direction) not in s.combos:
                continue
            for dd in s.decls:
                if decl_active(dd, stage, direction):
                    names.add(dd["name"])
        return names

    def apply_field(pname, stage, direction, fname, doc):
        for s in structs_by_packet.get(pname, []):
            if (stage, direction) not in s.combos:
                continue
            for dd in s.decls:
                if decl_active(dd, stage, direction) and dd["name"] == fname:
                    dd["doc"] = doc

    for pname, spec in packets.items():
        if not isinstance(spec, dict):
            gen.errors.append("文档覆盖：%s 定义必须是对象" % pname)
            continue
        matching = [k for k in gen.combos if k[0] == pname]
        if not matching:
            gen.errors.append("文档覆盖：未知数据包 %s" % pname)
            continue
        default_desc = spec.get("description")
        if default_desc is not None and not isinstance(default_desc, str):
            gen.errors.append("文档覆盖：%s.description 必须是字符串" % pname)
            default_desc = None
        default_fields = spec.get("fields", {})
        if not isinstance(default_fields, dict):
            gen.errors.append("文档覆盖：%s.fields 必须是对象" % pname)
            default_fields = {}
        union_fields = set()
        for key in matching:
            union_fields |= combo_field_names(pname, key[1], key[2])
        for fname, value in default_fields.items():
            if not isinstance(value, str):
                gen.errors.append("文档覆盖：%s.fields.%s 必须是字符串" % (pname, fname))
            elif fname not in union_fields:
                gen.errors.append("文档覆盖：%s 未知字段 `%s`" % (pname, fname))

        combos_spec = spec.get("combos", {})
        if not isinstance(combos_spec, dict):
            gen.errors.append("文档覆盖：%s.combos 必须是对象" % pname)
            combos_spec = {}
        valid_combos = {"%s/%s" % (k[1], k[2]): k for k in matching}
        normalized_combos = {}
        for cname, cspec in combos_spec.items():
            if cname not in valid_combos:
                gen.errors.append(
                    "文档覆盖：%s 未知组合 `%s`（可选：%s）"
                    % (pname, cname, ", ".join(sorted(valid_combos)))
                )
                continue
            if not isinstance(cspec, dict):
                gen.errors.append("文档覆盖：%s.combos.%s 必须是对象" % (pname, cname))
                continue
            cfields = cspec.get("fields", {})
            if not isinstance(cfields, dict):
                gen.errors.append("文档覆盖：%s.combos.%s.fields 必须是对象" % (pname, cname))
                continue
            cfield_names = combo_field_names(
                pname, valid_combos[cname][1], valid_combos[cname][2]
            )
            for fname, value in cfields.items():
                if not isinstance(value, str):
                    gen.errors.append(
                        "文档覆盖：%s.combos.%s.fields.%s 必须是字符串"
                        % (pname, cname, fname)
                    )
                elif fname not in cfield_names:
                    gen.errors.append(
                        "文档覆盖：%s.combos.%s 未知字段 `%s`" % (pname, cname, fname)
                    )
            cdesc = cspec.get("description")
            if cdesc is not None and not isinstance(cdesc, str):
                gen.errors.append(
                    "文档覆盖：%s.combos.%s.description 必须是字符串" % (pname, cname)
                )
            normalized_combos[cname] = cspec

        for key in matching:
            _, stage, direction = key
            cname = "%s/%s" % (stage, direction)
            cspec = normalized_combos.get(cname, {})
            names = combo_field_names(pname, stage, direction)
            desc = cspec.get("description", default_desc)
            if desc:
                gen.packet_descriptions[key] = desc
            merged_fields = {}
            for fname, value in default_fields.items():
                if isinstance(value, str) and fname in names:
                    merged_fields[fname] = value
            for fname, value in cspec.get("fields", {}).items():
                if isinstance(value, str) and fname in names:
                    merged_fields[fname] = value
            for fname, value in merged_fields.items():
                apply_field(pname, stage, direction, fname, value)


def render_packet_docs(gen, structs_by_module, total_fields, partial_opaque):
    """生成机器可读的协议数据包文档元数据（packet_docs.json）。"""
    tier_count = Counter(gen.tiers.values())
    packets = []
    for module in sorted(structs_by_module):
        for s in structs_by_module[module]:
            for (stage, direction) in s.combos:
                key = (s.packet_name, stage, direction)
                protos = gen.combos[key]
                combo_vidx = gen.combo_vidx[key]
                fields = []
                for dd in s.decls:
                    stages = dd.get("stages") or []
                    dirs = dd.get("dirs") or []
                    if stages and stage not in stages:
                        continue
                    if dirs and direction not in dirs:
                        continue
                    lo = 0 if dd["start"] is None else dd["start"]
                    hi = len(gen.axis) - 1 if dd["end"] is None else dd["end"]
                    active = [vi for vi in combo_vidx if lo <= vi <= hi]
                    if not active:
                        continue
                    fdoc = {
                        "name": dd["name"],
                        "ty": dd["ty"],
                        "start": gen.axis_str[min(active)],
                        "end": gen.axis_str[max(active)],
                    }
                    if dd.get("doc"):
                        fdoc["doc"] = dd["doc"]
                    fields.append(fdoc)
                ids = []
                for p in protos:
                    pid = gen.packet_ids.get(key, {}).get(p)
                    if pid is None:
                        gen.errors.append(
                            "文档生成缺少包 ID：%s %s/%s @ 协议 %d"
                            % (key[0], stage, direction, p)
                        )
                        continue
                    ids.append({"protocol": p, "id": pid})
                entry = {
                    "name": key[0],
                    "module": module,
                    "stage": stage,
                    "direction": direction,
                    "tier": gen.tiers[key],
                    "protocols": list(protos),
                    "ids": ids,
                    "fields": fields,
                }
                desc = getattr(gen, "packet_descriptions", {}).get(key)
                if desc:
                    entry["description"] = desc
                if gen.reasons.get(key):
                    entry["reason"] = gen.reasons[key]
                packets.append(entry)
    packets.sort(key=lambda p: (p["name"], p["stage"], p["direction"]))
    doc = {
        "schema_version": 1,
        "generated_by": "qexed_protocol/tools/gen_packets.py",
        "protocols": [
            {"protocol": p, "versions": [v3(v) for v in gen.p2vs[p]]}
            for p in sorted(gen.p2vs)
        ],
        "stages": list(STAGES),
        "directions": list(DIRS),
        "stats": {
            "protocols": len(gen.p2vs),
            "release_versions": len(gen.axis),
            "combos": len(gen.combos),
            "modules": len(structs_by_module),
            "typed": tier_count.get("typed", 0),
            "empty": tier_count.get("empty", 0),
            "opaque": tier_count.get("opaque", 0),
            "field_decls": total_fields,
            "partial_opaque": len(partial_opaque),
        },
        "partial_opaque": [
            {"name": n, "stage": st, "direction": d, "field": f}
            for (n, st, d, f) in partial_opaque
        ],
        "packets": packets,
    }
    return json.dumps(doc, ensure_ascii=False, indent=2) + "\n"


def main(argv=None):
    here = Path(__file__).resolve()
    default_proto = here.parent.parent  # crates/protocol/qexed_protocol
    default_repo = default_proto.parent.parent.parent

    ap = argparse.ArgumentParser(description="Generate qexed_protocol packet definitions for 1.7.2..26.4.1.")
    ap.add_argument("--repo-root", default=str(default_repo))
    ap.add_argument("--data-dir", default=None, help="qexed_packet_id_table/data（默认 <repo>/crates/data_analysis/qexed_packet_id_table/data）")
    ap.add_argument("--md-source", default=None, help="minecraft-data 数据 zip（默认 tools/md_data.zip）")
    ap.add_argument("--md-dir", default=None, help="解包后的 minecraft-data 数据目录（优先于 --md-source）")
    ap.add_argument("--out-dir", default=None, help="输出目录（默认 crates/protocol/qexed_protocol/src/packets）")
    ap.add_argument("--manifest", default=None, help="tier 清单输出路径（默认 src/packets_manifest.rs）")
    ap.add_argument("--docs-json", default=None, help="协议数据包文档 JSON 输出路径（默认 src/packet_docs.json）")
    ap.add_argument("--doc-overrides", default=None, help="人工文档覆盖 JSON（默认 tools/protocol_docs_overrides.json）")
    ap.add_argument("--apply", action="store_true", help="写入文件")
    ap.add_argument("--check", action="store_true", help="检查磁盘与生成结果是否一致；有漂移 exit 1")
    ap.add_argument("--report-json", default=None, help="输出统计 JSON")
    ap.add_argument("--no-write", action="store_true", help="同默认：只打印统计（与 --apply 互斥）")
    args = ap.parse_args(argv)

    repo = Path(args.repo_root)
    data_dir = Path(args.data_dir) if args.data_dir else repo / "crates/data_analysis/qexed_packet_id_table/data"
    out_dir = Path(args.out_dir) if args.out_dir else default_proto / "src/packets"
    manifest_path = Path(args.manifest) if args.manifest else default_proto / "src/packets_manifest.rs"
    docs_path = Path(args.docs_json) if args.docs_json else default_proto / "src/packet_docs.json"
    doc_overrides_path = Path(args.doc_overrides) if args.doc_overrides else default_proto / "tools" / "protocol_docs_overrides.json"
    doc_overrides = load_doc_overrides(doc_overrides_path)
    if args.md_dir:
        md = MdSource(dir_path=args.md_dir)
    else:
        md = MdSource(zip_path=Path(args.md_source) if args.md_source else here.parent / "md_data.zip")

    gen = Generator(repo, data_dir, md)
    if gen.errors:
        print("生成前校验失败：", file=sys.stderr)
        for e in gen.errors:
            print("  - " + e, file=sys.stderr)
        return 2

    structs_by_module, order = build_all(gen)
    # 由 md_codegen 生成的具名类型属于 crate::net_extra 之外的 net_md_generated 模块；
    # 登记到 EXTRA_TYPE_IMPORTS 以通过 render_packet_file 的类型白名单校验。
    EXTRA_TYPE_IMPORTS.update(gen.mdgen.defs.keys())
    apply_doc_overrides(gen, structs_by_module, doc_overrides)

    # partial opaque 统计（typed 组合里的 RestBuffer 字段）
    gen.partial_opaque = []
    for module, structs in structs_by_module.items():
        for s in structs:
            for (st, d) in s.combos:
                key = (s.packet_name, st, d)
                if gen.tiers[key] != "typed":
                    continue
                for dd in s.decls:
                    if dd["ty"] == "RestBuffer" and (not dd["stages"] or st in dd["stages"]) and (not dd["dirs"] or d in dd["dirs"]):
                        # 仅统计补丁/覆盖里显式标 OPAQUE 的 RestBuffer 尾字段（md 的 restBuffer 是正常类型化字段）
                        if dd.get("doc") and "OPAQUE" in dd["doc"]:
                            gen.partial_opaque.append((key[0], st, d, dd["name"]))

    total_fields = sum(len(s.decls) for ss in structs_by_module.values() for s in ss)

    if gen.errors:
        print("生成校验失败：", file=sys.stderr)
        for e in gen.errors:
            print("  - " + e, file=sys.stderr)
        return 2

    # 渲染
    rendered = {}
    for module, structs in structs_by_module.items():
        name = structs[0].packet_name
        try:
            rendered[module] = render_packet_file(gen, module, structs, name)
        except SystemExit as e:
            gen.errors.append(str(e))
    rendered_manifest = render_manifest(gen, order)
    rendered_docs = render_packet_docs(gen, structs_by_module, total_fields, gen.partial_opaque)
    rendered_mod = render_packets_mod(rendered.keys())
    if gen.errors:
        print("渲染失败：", file=sys.stderr)
        for e in gen.errors:
            print("  - " + e, file=sys.stderr)
        return 2

    # 统计
    tier_count = Counter(gen.tiers.values())
    opaque = sorted(k for k, t in gen.tiers.items() if t == "opaque")
    empty = sorted(k for k, t in gen.tiers.items() if t == "empty")
    typed = sorted(k for k, t in gen.tiers.items() if t == "typed")
    per_proto = {}
    for p in sorted(gen.p2vs):
        c = Counter()
        for k, ps in gen.combos.items():
            if p in ps:
                c[gen.tiers[k]] += 1
        per_proto[p] = dict(c)
    total_lines = sum(len(t.splitlines()) for t in rendered.values()) + len(rendered_manifest.splitlines())

    report = {
        "combos": len(gen.combos),
        "modules": len(structs_by_module),
        "tiers": dict(tier_count),
        "typed_list": typed,
        "empty_list": empty,
        "opaque_list": opaque,
        "opaque_reasons": {("%s/%s/%s" % k): gen.reasons[k] for k in opaque},
        "partial_opaque": gen.partial_opaque,
        "per_protocol": {str(p): per_proto[p] for p in sorted(per_proto)},
        "field_decls": total_fields,
        "generated_lines": total_lines,
        "patches_used": sorted("%d:%s/%s/%s" % (p, k[0], k[1], k[2]) for p in PATCHES for k in PATCHES[p]),
        "override_structs": [s["name"] for s in OVERRIDE_STRUCTS],
    }
    if args.report_json:
        Path(args.report_json).write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")

    print("=== gen_packets ===")
    print("协议: %d..%d（版本轴 %d 个）" % (min(gen.p2vs), max(gen.p2vs), len(gen.axis)))
    print("组合总数: %d，模块（文件）数: %d" % (len(gen.combos), len(structs_by_module)))
    print("tier: typed=%d empty=%d opaque=%d" % (tier_count.get("typed", 0), tier_count.get("empty", 0), tier_count.get("opaque", 0)))
    print("字段声明总数: %d，生成代码行数: %d" % (total_fields, total_lines))
    print("empty 组合: %d 个" % len(empty))
    print("partial opaque（typed 组合里的 RestBuffer 字段）: %d" % len(gen.partial_opaque))
    for x in gen.partial_opaque:
        print("  - %s (%s/%s).%s" % x)
    print("opaque 组合: %d 个" % len(opaque))
    for k in opaque:
        print("  - %s (%s/%s) @ %s" % (k[0], k[1], k[2], gen.reasons[k]))
    print("每协议组合数（proto: total/typed/empty/opaque）:")
    for p in sorted(per_proto):
        c = per_proto[p]
        print("  %3d: %3d  typed=%3d empty=%2d opaque=%3d" % (p, sum(c.values()), c.get("typed", 0), c.get("empty", 0), c.get("opaque", 0)))

    # 写盘 / 校验
    expected = {("%s.rs" % m): txt for m, txt in rendered.items()}
    expected["mod.rs"] = rendered_mod
    expected[manifest_path.name] = rendered_manifest
    targets = [(out_dir / ("%s.rs" % m), txt) for m, txt in sorted(rendered.items())]
    targets.append((out_dir / "mod.rs", rendered_mod))
    targets.append((manifest_path, rendered_manifest))
    targets.append((docs_path, rendered_docs))
    targets.append((default_proto / "src" / "net_md_generated.rs", gen.mdgen.render()))

    drift = []
    existing = set()
    if out_dir.is_dir():
        existing = {p.name for p in out_dir.glob("*.rs")}
    for fn in sorted(set(expected) - existing - {manifest_path.name}):
        drift.append("missing: %s" % fn)
    for fn in sorted(existing - set("%s.rs" % m for m in rendered) - {"mod.rs"}):
        drift.append("stale: %s（磁盘存在但数据表并集里没有对应模块）" % fn)
    for path, txt in targets:
        cur = path.read_text(encoding="utf-8") if path.exists() else None
        if cur != txt:
            drift.append("changed: %s" % path.name)

    if args.check:
        if drift:
            print("\nFAIL (--check): 生成结果与磁盘不一致，共 %d 处：" % len(drift))
            for d in drift:
                print("  - " + d)
            print("修复：python tools/gen_packets.py --apply")
            return 1
        print("\nOK (--check): %d 个文件与生成结果一致。" % len(targets))
        return 0

    if args.apply:
        out_dir.mkdir(parents=True, exist_ok=True)
        manifest_path.parent.mkdir(parents=True, exist_ok=True)
        for path, txt in targets:
            path.write_bytes(txt.encode("utf-8"))
        print("\n已写入 %d 个文件（packets、manifest 与 packet_docs.json）。" % len(targets))
    else:
        if drift:
            print("\n漂移（未写入；用 --apply 写入）：%d 处" % len(drift))
            for d in drift[:40]:
                print("  - " + d)
        else:
            print("\n无漂移（未写入）。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
