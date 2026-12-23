#!/usr/bin/env python3
"""离线抽取 779（26.4.1）Mojang server.jar 内的动态注册表与标签数据（纯标准库）。

P0 范围只抽取 779 一份权威注册表；其它版本的降级改写由 qexed_translate 负责。
数据来源：Mojang 官方 server-26.4.1.jar
（``tmp_mc_data/26.4.1/versions/26.4.1/server-26.4.1.jar``）中的
``data/minecraft/**/*.json``；静态注册表 ID 映射取自同版本官方
``gen/reports/registries.json``（用于解析 tags 中的静态条目协议 ID）。

生成方式（参照 qexed-archive-6 的 qexed_registry）：
- 动态注册表清单：直接解析 server jar 内 ``RegistryDataLoader.SYNCHRONIZED_REGISTRIES``
  与 ``Registries`` 常量池（纯标准库 class 文件解析，不依赖 javap，也不硬编码版本清单），
  得到 26.4.1 权威同步动态注册表全集（34 项，含 26.4 新增的 block_sound_set /
  dispense_behavior / decorated_pot_pattern / block_transformer /
  worldgen/block_state_provider / sulfur_cube_archetype）；条目按 entry_id 字典序排序，
  序号即客户端 protocol_id；若 jar 中缺少某项注册表目录，明确记录到 missing_registries 并跳过，
  绝不伪造条目。
- ``registries.json``：每个条目附匿名 NBT Compound 的十六进制线字节（含 0x0A 根标签），
  仅当客户端未选中 minecraft:core 时用于全量 NBT 路径；选中 core 时只发送 entry_id。
  JSON→NBT 规则与 v6 qexed_registry::util::json_to_nbt / qexed_packet::codec::nbt 一致。
- ``tags.json``：动态扫描 jar 中 data/minecraft/tags/ 下全部目录，仅保留可解析出协议
  ID 的注册表（同步动态注册表 + 静态注册表报告），含空标签（客户端 RegistryDataLoader
  要求所有已声明标签都在 update_tags 中被绑定，否则报 "Unbound tags in registry"）；
  解析含 #tag 递归展开与环检测，条目为协议 VarInt ID；并对 minecraft:damage_type
  强制保证 minecraft:is_fire 标签存在（客户端物品组件初始化强依赖，v6 tags.rs:105-127）。

用法：
    python tools/extract_registry.py --check   # 校验落盘数据是否与 jar 内容一致
    python tools/extract_registry.py --apply   # 幂等写入 data/779/{registries.json,tags.json}
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
import zipfile
from pathlib import Path
from typing import Any

# v6 qexed_registry/src/tags.rs:17-25
DAMAGE_TYPE_IS_FIRE = [
    "minecraft:in_fire",
    "minecraft:campfire",
    "minecraft:on_fire",
    "minecraft:lava",
    "minecraft:hot_floor",
    "minecraft:unattributed_fireball",
    "minecraft:fireball",
]

# 每个版本的官方数据源；路径为 None 时按 DEFAULT_MC_DATA/<version>/... 推导。
# 1.21.7 的静态 ID 报告由官方 DataGenerator (`net.minecraft.data.Main --reports`)
# 从 `minecraft-extracted_server.jar` 生成；`dimension` 注册表条目在 1.21.7 由
# `WorldPresets` + `LevelStem.CODEC` 在代码中构建而非 datapack JSON，其网络 NBT
# 通过官方 `HolderLookup`/`RegistryOps` 序列化后由 extra_nbt 提供。
LOOM = Path(r"C:\Users\12198\.gradle\caches\fabric-loom")
MC_DATA = Path(r"C:\Users\12198\WorkBuddy\2026-12-21-16-18-24\tmp_mc_data")


def _obf_version(protocol: int, version: str) -> dict[str, Any]:
    """764..774：混淆 server jar（data JSON 权威）+ 本机 DataGenerator 生成的静态报告。"""
    return {
        "version": version, "protocol": protocol,
        "out_root": "crates/status/qexed_translate/data",
        "jar": LOOM / version / "minecraft-extracted_server.jar",
        "mojang_jar": LOOM / version / "minecraft-extracted_server.jar",
        "report": MC_DATA / f"{version}_gen" / "reports" / "registries.json",
        "extra_nbt": None, "start_marker": "WORLDGEN_REGISTRIES",
        "obfuscated": True,
    }


def _modern_version(protocol: int, version: str) -> dict[str, Any]:
    """775..777：Mojang 命名 server jar + 现成官方报告。"""
    return {
        "version": version, "protocol": protocol,
        "out_root": "crates/status/qexed_translate/data",
        "jar": MC_DATA / version / "versions" / version / f"server-{version}.jar",
        "mojang_jar": MC_DATA / version / "versions" / version / f"server-{version}.jar",
        "report": MC_DATA / version / "gen" / "reports" / "registries.json",
        "extra_nbt": None, "start_marker": "RELOADABLE_REGISTRIES",
        "obfuscated": False,
    }


VERSIONS = [
    {
        "version": "26.4.1", "protocol": 779,
        "out_root": "crates/status/qexed_configuration/data",
        "jar": None, "mojang_jar": None, "report": None, "extra_nbt": None,
        "start_marker": "RELOADABLE_REGISTRIES", "obfuscated": False,
    },
    {
        "version": "1.21.7", "protocol": 772,
        "out_root": "crates/status/qexed_translate/data",
        "jar": LOOM / "1.21.7" / "minecraft-extracted_server.jar",
        "mojang_jar": LOOM / "1.21.7" / "neoforge" / "21.7.0-beta" / "minecraft-merged-mojang.jar",
        "report": MC_DATA / "1.21.7" / "gen" / "reports" / "registries.json",
        "extra_nbt": MC_DATA / "1.21.7" / "gen" / "reports" / "dimension_nbt2.json",
        "start_marker": "WORLDGEN_REGISTRIES", "obfuscated": False,
    },
    _obf_version(764, "1.20.2"), _obf_version(765, "1.20.3"),
    _obf_version(766, "1.20.5"), _obf_version(767, "1.21"),
    _obf_version(768, "1.21.2"), _obf_version(769, "1.21.4"),
    _obf_version(770, "1.21.5"), _obf_version(771, "1.21.6"),
    _obf_version(773, "1.21.9"), _obf_version(774, "1.21.11"),
    {**_modern_version(775, "26.1"), "start_marker": "WORLDGEN_REGISTRIES"},
    {**_modern_version(776, "26.2"), "start_marker": "WORLDGEN_REGISTRIES"},
    _modern_version(777, "26.3"),
]

DEFAULT_MC_DATA = Path(
    r"C:\Users\12198\WorkBuddy\2026-12-21-16-18-24\tmp_mc_data"
)
REPO_ROOT = Path(__file__).resolve().parents[4]

TAG_END = 0
TAG_BYTE = 1
TAG_SHORT = 2
TAG_INT = 3
TAG_LONG = 4
TAG_FLOAT = 5
TAG_DOUBLE = 6
TAG_STRING = 8
TAG_LIST = 9
TAG_COMPOUND = 10


def nbt_string(text: str) -> bytes:
    raw = text.encode("utf-8")
    if len(raw) > 0xFFFF:
        raise ValueError(f"NBT string too long: {len(raw)}")
    return struct.pack(">H", len(raw)) + raw


def nbt_value(value: Any) -> tuple[int, bytes]:
    """按 v6 json_to_nbt 规则把 JSON 值编码为 (tag_id, 裸值字节)。"""
    if value is None:
        return TAG_END, b""
    if isinstance(value, bool):
        return TAG_BYTE, struct.pack(">b", int(value))
    if isinstance(value, int):
        if -(2**31) <= value <= 2**31 - 1:
            return TAG_INT, struct.pack(">i", value)
        if -(2**63) <= value <= 2**63 - 1:
            return TAG_LONG, struct.pack(">q", value)
        raise ValueError(f"NBT integer overflow: {value}")
    if isinstance(value, float):
        if value != value or value in (float("inf"), float("-inf")):
            raise ValueError(f"NBT float not finite: {value}")
        # 1.20.2/1.20.3 的 noise_settings 用 double 表示 Double.MAX_VALUE，
        # 超出 float32 范围；降级为 TAG_DOUBLE 保持线字节数值完整。
        try:
            struct.pack(">f", value)
        except OverflowError:
            return TAG_DOUBLE, struct.pack(">d", value)
        return TAG_FLOAT, struct.pack(">f", value)
    if isinstance(value, str):
        return TAG_STRING, nbt_string(value)
    if isinstance(value, dict):
        parts = []
        for name, child in value.items():
            tag_id, payload = nbt_value(child)
            parts.append(bytes([tag_id]) + nbt_string(name) + payload)
        parts.append(bytes([TAG_END]))
        return TAG_COMPOUND, b"".join(parts)
    if isinstance(value, list):
        if not value:
            return TAG_LIST, bytes([TAG_END]) + struct.pack(">i", 0)
        items = [nbt_value(child) for child in value]
        tag_id = items[0][0]
        if all(item[0] == tag_id for item in items):
            return TAG_LIST, (
                bytes([tag_id]) + struct.pack(">i", len(items)) + b"".join(p for _, p in items)
            )
        wrapped = []
        for item_id, payload in items:
            wrapped.append(bytes([TAG_COMPOUND]) + b"".join([
                bytes([item_id]) + nbt_string("value") + payload,
                bytes([TAG_END]),
            ]))
        return TAG_LIST, (
            bytes([TAG_COMPOUND]) + struct.pack(">i", len(wrapped)) + b"".join(wrapped)
        )
    raise ValueError(f"unsupported JSON value: {type(value).__name__}")


def anonymous_nbt(value: Any) -> str:
    """返回匿名 NBT（tag_id + 裸值）的十六进制字符串。

    26.4 的 ``dispense_behavior`` 与 ``block_transformer`` 元素 codec 顶层是 ListTag，
    因此根标签不一定是 Compound（0x0A）；``ByteBufCodecs.TAG`` 允许任意非 TAG_End 标签。
    """
    tag_id, payload = nbt_value(value)
    assert tag_id != TAG_END, "registry entry root must not be TAG_End"
    return (bytes([tag_id]) + payload).hex()


def entry_id_from_relative(rel: str, registry: str) -> str:
    ident = rel[:-5] if rel.endswith(".json") else rel
    ident = ident.replace("\\", "/")
    if ":" in ident:
        return ident
    if "/" in registry:
        ident = ident.lstrip("/")
    return f"minecraft:{ident}"


def normalize_identifier(value: str) -> str:
    return value if ":" in value else f"minecraft:{value}"


def load_tag_definitions(zf: zipfile.ZipFile, tags_dir: str) -> dict[str, list[tuple[str, str]]]:
    """返回 {tag_name: [(kind, identifier), ...]}，kind 为 'entry' 或 'tag'。"""
    prefix = tags_dir.rstrip("/") + "/"
    definitions: dict[str, list[tuple[str, str]]] = {}
    for info in zf.infolist():
        if not info.filename.startswith(prefix) or not info.filename.endswith(".json"):
            continue
        rel = info.filename[len(prefix):]
        name = f"minecraft:{rel[:-5].replace(chr(92), '/')}"
        data = json.loads(zf.read(info.filename))
        values = data.get("values", [])
        if not isinstance(values, list):
            raise ValueError(f"tag {info.filename}: values must be array")
        parsed = []
        for item in values:
            if isinstance(item, str):
                raw = item
            elif isinstance(item, dict) and isinstance(item.get("id"), str):
                raw = item["id"]
            else:
                continue
            if raw.startswith("#"):
                parsed.append(("tag", normalize_identifier(raw[1:])))
            else:
                parsed.append(("entry", normalize_identifier(raw)))
        definitions[name] = parsed
    return definitions


def resolve_tag_entries(
    name: str,
    definitions: dict[str, list[tuple[str, str]]],
    id_by_name: dict[str, int],
) -> list[int]:
    entries: list[int] = []
    seen: set[int] = set()
    visiting: set[str] = set()

    def visit(current: str) -> None:
        if current in visiting:
            raise ValueError(f"tag cycle at {current}")
        visiting.add(current)
        for kind, ident in definitions.get(current, []):
            if kind == "entry":
                value = id_by_name.get(ident)
                if value is not None and value not in seen:
                    seen.add(value)
                    entries.append(value)
            else:
                visit(ident)
        visiting.remove(current)

    visit(name)
    return entries


def static_id_maps(report_path: Path) -> dict[str, dict[str, int]]:
    report = json.loads(report_path.read_text(encoding="utf-8"))
    maps: dict[str, dict[str, int]] = {}
    for registry, body in report.items():
        if not isinstance(body, dict):
            continue
        entries = body.get("entries")
        if not isinstance(entries, dict):
            continue
        id_map = {}
        for entry, meta in entries.items():
            if isinstance(meta, dict) and isinstance(meta.get("protocol_id"), int):
                id_map[normalize_identifier(entry)] = meta["protocol_id"]
        if id_map:
            maps[registry] = id_map
    return maps


def discover_tag_registries(
    all_json: list[str],
    known_registries: set[str],
) -> tuple[list[str], list[str]]:
    """扫描 jar ``data/minecraft/tags/`` 下全部 JSON，返回 (可映射注册表目录, 跳过的顶层目录)。

    每个标签文件 ``data/minecraft/tags/<registry>/<tag>.json`` 按最长前缀匹配已知注册表
    （同步动态注册表 + static_id_maps），从而自动覆盖 26.4 新增的 dialog / timeline /
    worldgen/biome 等目录，以及 block/mineable 等嵌套标签子目录；无协议 ID 映射的目录
    （如 block_sound_set / villager_trade / worldgen/feature）不进入 update_tags。
    """
    prefix = "data/minecraft/tags/"
    matched: set[str] = set()
    skipped: set[str] = set()
    for name in all_json:
        if not name.startswith(prefix) or not name.endswith(".json"):
            continue
        rel = name[len(prefix):-len(".json")]
        parts = rel.split("/")
        found = None
        for end in range(len(parts) - 1, 0, -1):
            candidate = "/".join(parts[:end])
            if candidate in known_registries:
                found = candidate
                break
        if found is not None:
            matched.add(found)
        else:
            skipped.add("/".join(parts[:-1]))
    return sorted(matched), sorted(skipped)


# JVM class 文件解析（仅用于读取 jar 内同步动态注册表清单，纯标准库）
CP_TAG_NAMES = {
    1: "Utf8", 3: "Integer", 4: "Float", 5: "Long", 6: "Double",
    7: "Class", 8: "String", 9: "Fieldref", 10: "Methodref",
    11: "InterfaceMethodref", 12: "NameAndType", 15: "MethodHandle",
    16: "MethodType", 17: "Dynamic", 18: "InvokeDynamic",
    19: "Module", 20: "Package",
}

# JVM 指令固定操作数长度表（变长指令 tableswitch/lookupswitch/wide 单独处理）
_OPCODE_OPERAND_LEN: dict[int, int] = {op: 0 for op in range(0x00, 0x10)}
_OPCODE_OPERAND_LEN.update({0x10: 1, 0x11: 2, 0x12: 1, 0x13: 2, 0x14: 2})
for _op in range(0x15, 0x1A):
    _OPCODE_OPERAND_LEN[_op] = 1
for _op in range(0x1A, 0x36):
    _OPCODE_OPERAND_LEN[_op] = 0
for _op in range(0x36, 0x3B):
    _OPCODE_OPERAND_LEN[_op] = 1
for _op in range(0x3B, 0x84):
    _OPCODE_OPERAND_LEN[_op] = 0
_OPCODE_OPERAND_LEN[0x84] = 2
for _op in range(0x85, 0x99):
    _OPCODE_OPERAND_LEN[_op] = 0
for _op in range(0x99, 0xA9):
    _OPCODE_OPERAND_LEN[_op] = 2
_OPCODE_OPERAND_LEN[0xA9] = 1
for _op in range(0xAC, 0xB2):
    _OPCODE_OPERAND_LEN[_op] = 0
for _op in range(0xB2, 0xB9):
    _OPCODE_OPERAND_LEN[_op] = 2
_OPCODE_OPERAND_LEN.update({
    0xB9: 4, 0xBA: 4, 0xBB: 2, 0xBC: 1, 0xBD: 2,
    0xBE: 0, 0xBF: 0, 0xC0: 2, 0xC1: 2, 0xC2: 0, 0xC3: 0,
    0xC5: 3, 0xC6: 2, 0xC7: 2, 0xC8: 4, 0xC9: 4,
})


def _parse_class_clinit(data: bytes) -> tuple[list[Any], bytes]:
    """解析 class 常量池与 <clinit> 字节码；返回 (resolve(index), code)。"""
    pos = 8
    cp_count = struct.unpack_from(">H", data, pos)[0]
    pos += 2
    cp: list[Any] = [None] * cp_count
    i = 1
    while i < cp_count:
        tag = data[pos]
        pos += 1
        kind = CP_TAG_NAMES[tag]
        if tag == 1:
            length = struct.unpack_from(">H", data, pos)[0]
            pos += 2
            cp[i] = ("Utf8", data[pos:pos + length].decode("utf-8", "replace"))
            pos += length
        elif tag in (3, 4):
            cp[i] = (kind, data[pos:pos + 4])
            pos += 4
        elif tag in (5, 6):
            cp[i] = (kind, data[pos:pos + 8])
            pos += 8
            i += 1  # Long / Double 占两个常量池槽
        elif tag in (7, 8, 16, 19, 20):
            cp[i] = (kind, struct.unpack_from(">H", data, pos)[0])
            pos += 2
        elif tag in (9, 10, 11, 12, 17, 18):
            cp[i] = (kind, struct.unpack_from(">HH", data, pos))
            pos += 4
        elif tag == 15:
            cp[i] = (kind, struct.unpack_from(">BH", data, pos))
            pos += 3
        else:
            raise ValueError(f"unsupported constant pool tag {tag}")
        i += 1

    def resolve(index: int) -> Any:
        entry = cp[index] if 0 <= index < len(cp) else None
        if not entry:
            return None
        kind, value = entry
        if kind == "Utf8":
            return value
        if kind == "String":
            return resolve(value)
        if kind == "Class":
            return resolve(value)
        if kind in ("Fieldref", "Methodref", "InterfaceMethodref"):
            class_idx, name_type_idx = value
            name_type = cp[name_type_idx]
            return (resolve(class_idx), resolve(name_type[1][0]), resolve(name_type[1][1]))
        return None

    pos += 6  # access_flags, this_class, super_class
    interfaces_count = struct.unpack_from(">H", data, pos)[0]
    pos += 2 + 2 * interfaces_count

    def skip_attributes(cursor: int) -> tuple[int, list[tuple[str, bytes]]]:
        count = struct.unpack_from(">H", data, cursor)[0]
        cursor += 2
        attrs = []
        for _ in range(count):
            name = resolve(struct.unpack_from(">H", data, cursor)[0])
            length = struct.unpack_from(">I", data, cursor + 2)[0]
            attrs.append((name, data[cursor + 6:cursor + 6 + length]))
            cursor += 6 + length
        return cursor, attrs

    fields_count = struct.unpack_from(">H", data, pos)[0]
    pos += 2
    for _ in range(fields_count):
        pos, _ = skip_attributes(pos + 6)
    methods_count = struct.unpack_from(">H", data, pos)[0]
    pos += 2
    clinit = None
    for _ in range(methods_count):
        name = resolve(struct.unpack_from(">H", data, pos + 2)[0])
        pos, attrs = skip_attributes(pos + 6)
        if name == "<clinit>":
            for attr_name, body in attrs:
                if attr_name == "Code":
                    _, _, code_len = struct.unpack_from(">HHI", body, 0)
                    clinit = body[8:8 + code_len]
    if clinit is None:
        raise ValueError("class has no <clinit> Code attribute")
    return resolve, clinit


def _clinit_events(code: bytes, resolve: Any) -> list[tuple[str, Any]]:
    """只抽取 ldc/getstatic/putstatic/invokestatic 事件，其余指令按长度跳过。"""
    events: list[tuple[str, Any]] = []
    pos = 0
    while pos < len(code):
        op = code[pos]
        pos += 1
        if op == 0xAA:  # tableswitch
            base = pos + (4 - (pos % 4)) % 4
            low, high = struct.unpack_from(">ii", code, base + 4)
            pos = base + 12 + (high - low + 1) * 4
        elif op == 0xAB:  # lookupswitch
            base = pos + (4 - (pos % 4)) % 4
            _, pairs = struct.unpack_from(">ii", code, base)
            pos = base + 8 + pairs * 8
        elif op == 0xC4:  # wide
            sub = code[pos]
            pos += 3 if sub == 0x84 else 2
        elif op in _OPCODE_OPERAND_LEN:
            width = _OPCODE_OPERAND_LEN[op]
            arg = code[pos:pos + width]
            pos += width
            if op in (0x12, 0x13):  # ldc / ldc_w
                index = arg[0] if op == 0x12 else struct.unpack(">H", arg)[0]
                events.append(("ldc", resolve(index)))
            elif op in (0xB2, 0xB3, 0xB8):  # getstatic / putstatic / invokestatic
                index = struct.unpack(">H", arg)[0]
                name = {0xB2: "getstatic", 0xB3: "putstatic", 0xB8: "invokestatic"}[op]
                events.append((name, resolve(index)))
        else:
            raise ValueError(f"unknown JVM opcode 0x{op:02x} at {pos - 1}")
    return events


def discover_synchronized_registries(
    zf: zipfile.ZipFile,
    start_marker: str = "RELOADABLE_REGISTRIES",
) -> list[str]:
    """从 jar 字节码提取 ``RegistryDataLoader.SYNCHRONIZED_REGISTRIES`` 全部键名。

    ``Registries.<clinit>`` 按 ``ldc "<key>"; invokestatic createRegistryKey;
    putstatic <FIELD>`` 建立字段名→注册表键名映射；``RegistryDataLoader.<clinit>``
    在 ``putstatic <start_marker>`` 与 ``putstatic SYNCHRONIZED_REGISTRIES``
    之间按 vanilla 顺序列出全部同步（动态）注册表。26.4.1 起始标记为
    ``RELOADABLE_REGISTRIES``，1.21.7 为 ``WORLDGEN_REGISTRIES``。
    这样新增/删除动态注册表时无需修改本脚本，直接跟随 Mojang jar。
    """
    registries_class = "net/minecraft/core/registries/Registries.class"
    loader_class = "net/minecraft/resources/RegistryDataLoader.class"
    resolve_reg, code_reg = _parse_class_clinit(zf.read(registries_class))
    events_reg = _clinit_events(code_reg, resolve_reg)
    field_to_key: dict[str, str] = {}
    for pos, (op, arg) in enumerate(events_reg):
        if op != "ldc" or not isinstance(arg, str) or pos + 2 >= len(events_reg):
            continue
        call, put = events_reg[pos + 1], events_reg[pos + 2]
        if (
            call[0] == "invokestatic"
            and isinstance(call[1], tuple)
            and call[1][1] == "createRegistryKey"
            and put[0] == "putstatic"
            and isinstance(put[1], tuple)
        ):
            field_to_key[put[1][1]] = arg
    if not field_to_key:
        raise ValueError(f"cannot resolve registry keys from {registries_class}")

    resolve_loader, code_loader = _parse_class_clinit(zf.read(loader_class))
    events_loader = _clinit_events(code_loader, resolve_loader)

    def putstatic_field(name: str) -> int:
        for idx, (op, arg) in enumerate(events_loader):
            if op == "putstatic" and isinstance(arg, tuple) and arg[1] == name:
                return idx
        raise ValueError(f"cannot find putstatic {name} in {loader_class}")

    start = putstatic_field(start_marker)
    end = putstatic_field("SYNCHRONIZED_REGISTRIES")
    result: list[str] = []
    for op, arg in events_loader[start + 1:end]:
        if (
            op == "getstatic"
            and isinstance(arg, tuple)
            and arg[0] == "net/minecraft/core/registries/Registries"
            and arg[1] in field_to_key
        ):
            result.append(field_to_key[arg[1]])
    if not result:
        raise ValueError(f"cannot resolve SYNCHRONIZED_REGISTRIES from {loader_class}")
    return result


def discover_synchronized_registries_obf(zf: zipfile.ZipFile) -> list[str]:
    """从混淆 server jar 解析 SYNCHRONIZED_REGISTRIES（纯标准库，无 Mojang 命名 jar 时）。

    与 772 的字节码路径等价，已在 1.21.7 上验证输出与官方命名 jar 完全一致（22 项）：
    1) Registries 类 = 常量池同时含 worldgen/biome + damage_type + chat_type 的类；
    2) field_to_key = ldc "<key>"; invokestatic; putstatic <field> 序列；
    3) RegistryDataLoader 类 = 含 >=2 个 putstatic self <Ljava/util/List;> 且
       getstatic Registries 字段数最多的类；
    4) 取第一个与最后一个 List putstatic 之间的 getstatic Registries 字段，
       顺序即协议顺序（含 dimension + dimension_type，与 772 口径一致）。
    """
    class_names = [
        n[:-6] for n in zf.namelist()
        if n.endswith(".class") and "$" not in n and "/" not in n
    ]
    registries_cls = None
    for cls in class_names:
        data = zf.read(cls + ".class")
        if (b"worldgen/biome" in data and b"damage_type" in data
                and b"chat_type" in data):
            registries_cls = cls
            break
    if registries_cls is None:
        raise ValueError("cannot locate obfuscated Registries class")

    res_reg, code_reg = _parse_class_clinit(zf.read(registries_cls + ".class"))
    events_reg = _clinit_events(code_reg, res_reg)
    field_to_key: dict[str, str] = {}
    for i, (op, arg) in enumerate(events_reg):
        if op == "ldc" and isinstance(arg, str) and i + 2 < len(events_reg):
            call, put = events_reg[i + 1], events_reg[i + 2]
            if (call[0] == "invokestatic" and isinstance(call[1], tuple)
                    and put[0] == "putstatic" and isinstance(put[1], tuple)
                    and put[1][0] == registries_cls):
                field_to_key[put[1][1]] = arg
    if not field_to_key:
        raise ValueError("cannot resolve registry keys from obfuscated Registries")

    loader_cls, best_count = None, 0
    for cls in class_names:
        try:
            res, code = _parse_class_clinit(zf.read(cls + ".class"))
            events = _clinit_events(code, res)
        except Exception:
            continue
        if sum(1 for op, a in events if op == "putstatic" and isinstance(a, tuple)
               and a[0] == cls and a[2].endswith("List;")) < 2:
            continue
        count = sum(1 for op, a in events if op == "getstatic" and isinstance(a, tuple)
                    and a[0] == registries_cls and a[1] in field_to_key)
        if count > best_count:
            best_count, loader_cls = count, cls
    if loader_cls is None:
        raise ValueError("cannot locate obfuscated RegistryDataLoader class")

    res_ld, code_ld = _parse_class_clinit(zf.read(loader_cls + ".class"))
    events_ld = _clinit_events(code_ld, res_ld)
    list_puts = [
        i for i, (op, arg) in enumerate(events_ld)
        if op == "putstatic" and isinstance(arg, tuple)
        and arg[0] == loader_cls and arg[2].endswith("List;")
    ]
    if len(list_puts) < 2:
        raise ValueError("cannot locate synchronized registry list boundaries")
    # 收集每个 List putstatic 之前的 getstatic Registries 字段块
    blocks: list[list[str]] = []
    buf: list[str] = []
    for op, arg in events_ld:
        if (op == "getstatic" and isinstance(arg, tuple)
                and arg[0] == registries_cls and arg[1] in field_to_key):
            buf.append(field_to_key[arg[1]])
        elif (op == "putstatic" and isinstance(arg, tuple)
              and arg[0] == loader_cls and arg[2].endswith("List;")):
            blocks.append(buf)
            buf = []
    if len(blocks) >= 3:
        # 1.20.5+：field a=WORLDGEN, b=DIMENSION, c=SYNCHRONIZED；772 口径取 b+c
        result = blocks[1] + blocks[2]
    elif len(blocks) == 2:
        # 1.20.2/1.20.3：无独立 SYNCHRONIZED，动态表 = WORLDGEN(a) + DIMENSION(b)
        result = blocks[0] + blocks[1]
    else:
        result = blocks[0]
    if not result:
        raise ValueError("cannot resolve SYNCHRONIZED_REGISTRIES from obfuscated jar")
    return result


def extract_version(
    cfg: dict[str, Any],
    mc_data: Path,
    overrides: dict[str, Path] | None = None,
) -> dict[str, dict[str, Any]]:
    """按 cfg 抽取指定版本的权威注册表与标签快照。"""
    overrides = overrides or {}
    version = cfg["version"]
    protocol = cfg["protocol"]
    jar_path = overrides.get("jar") or cfg.get("jar") or (
        mc_data / version / "versions" / version / f"server-{version}.jar"
    )
    mojang_jar = overrides.get("mojang_jar") or cfg.get("mojang_jar") or jar_path
    report_path = overrides.get("report") or cfg.get("report") or (
        mc_data / version / "gen" / "reports" / "registries.json"
    )
    extra_nbt_path = overrides.get("extra_nbt") or cfg.get("extra_nbt")
    if not jar_path.is_file():
        raise FileNotFoundError(f"missing server jar: {jar_path}")
    if not mojang_jar.is_file():
        raise FileNotFoundError(f"missing Mojang-named jar: {mojang_jar}")
    if not report_path.is_file():
        raise FileNotFoundError(f"missing static registries report: {report_path}")

    extra_nbt: dict[str, dict[str, str]] = {}
    if extra_nbt_path is not None:
        if not extra_nbt_path.is_file():
            raise FileNotFoundError(f"missing extra NBT source: {extra_nbt_path}")
        extra_nbt = json.loads(extra_nbt_path.read_text(encoding="utf-8"))
        # 兼容扁平 {entry_id: hex}（1.21.7 的 dimension 注册表）与按注册表嵌套两种格式
        if all(isinstance(v, str) for v in extra_nbt.values()):
            extra_nbt = {"minecraft:dimension": extra_nbt}
        for reg_id, entries in extra_nbt.items():
            for entry_id, nbt_hex in entries.items():
                if bytes.fromhex(nbt_hex)[0] != TAG_COMPOUND:
                    raise ValueError(f"extra NBT must be anonymous compound: {reg_id}/{entry_id}")

    source = (
        f"Mojang official server-{version}.jar (data/minecraft/**/*.json) + "
        f"gen/reports/registries.json; generated by tools/extract_registry.py"
    )
    if extra_nbt:
        source = source[:-len("; generated by tools/extract_registry.py")] + (
            f" + code-defined {', '.join(sorted(extra_nbt))} NBT "
            f"(official HolderLookup/LevelStem.CODEC); generated by tools/extract_registry.py"
        )
    static_maps = static_id_maps(report_path)
    jar_sha256 = hashlib.sha256(jar_path.read_bytes()).hexdigest()

    with zipfile.ZipFile(jar_path) as zf, zipfile.ZipFile(mojang_jar) as mojang_zf:
        all_json = [
            info.filename
            for info in zf.infolist()
            if info.filename.startswith("data/minecraft/") and info.filename.endswith(".json")
        ]

        if cfg.get("obfuscated"):
            synchronized = discover_synchronized_registries_obf(mojang_zf)
        else:
            synchronized = discover_synchronized_registries(mojang_zf, cfg.get("start_marker", "RELOADABLE_REGISTRIES"))
        registries: dict[str, list[list[Any]]] = {}
        missing_registries: list[str] = []
        dynamic_id_maps: dict[str, dict[str, int]] = {}
        total_entries = 0
        total_full_nbt = 0

        for registry in synchronized:
            prefix = f"data/minecraft/{registry}/"
            paths = [name for name in all_json if name.startswith(prefix)]
            entries = []
            for name in paths:
                rel = name[len(prefix):]
                entry_id = entry_id_from_relative(rel, registry)
                nbt_hex = anonymous_nbt(json.loads(zf.read(name)))
                entries.append([entry_id, nbt_hex])
            registry_id = f"minecraft:{registry}"
            extra = extra_nbt.get(registry_id, {})
            if not paths and not extra:
                missing_registries.append(registry)
                continue
            for entry_id, nbt_hex in extra.items():
                if any(existing[0] == entry_id for existing in entries):
                    raise ValueError(f"duplicate extra NBT entry: {registry_id}/{entry_id}")
                entries.append([entry_id, nbt_hex])
            entries.sort(key=lambda item: item[0])
            total_full_nbt += sum(len(nbt_hex) // 2 for _, nbt_hex in entries)
            registries[registry_id] = entries
            dynamic_id_maps[registry] = {eid: idx for idx, (eid, _) in enumerate(entries)}
            total_entries += len(entries)

        # tags：扫描 jar 中 data/minecraft/tags/ 下全部目录，按协议 ID 映射能力筛选
        known_registries = set(synchronized) | {
            key[len("minecraft:"):]
            for key in static_maps
            if key.startswith("minecraft:")
        }
        tag_registries, skipped_tag_dirs = discover_tag_registries(all_json, known_registries)
        tag_groups: dict[str, list[list[Any]]] = {}
        missing_tag_registries = [
            registry for registry in synchronized if registry not in tag_registries
        ]
        for registry in tag_registries:
            tags_dir = f"data/minecraft/tags/{registry}"
            definitions = load_tag_definitions(zf, tags_dir)
            if registry in dynamic_id_maps:
                id_by_name = dynamic_id_maps[registry]
            else:
                id_by_name = static_maps.get(f"minecraft:{registry}", {})
            if registry == "damage_type":
                if "minecraft:is_fire" not in definitions:
                    injected = [
                        (name, id_by_name[name])
                        for name in DAMAGE_TYPE_IS_FIRE
                        if name in id_by_name
                    ]
                    if injected:
                        definitions["minecraft:is_fire"] = [
                            ("entry", name) for name, _ in injected
                        ]
            resolved = []
            # 空标签必须保留：客户端按 tag_name 绑定 update_tags，缺失会报
            # "Unbound tags in registry"（如 26.4.1 dialog 的 pause_screen_additions / quick_actions）。
            for tag_name in sorted(definitions):
                resolved.append([tag_name, resolve_tag_entries(tag_name, definitions, id_by_name)])
            if resolved:
                tag_groups[f"minecraft:{registry}"] = resolved

    registries_doc = {
        "source": source,
        "generator": "tools/extract_registry.py",
        "version": version,
        "protocol": protocol,
        "server_jar_sha256": jar_sha256,
        "static_id_report": str(report_path.name),
        "registry_source": "RegistryDataLoader.SYNCHRONIZED_REGISTRIES (server jar bytecode)",
        "registry_count": len(registries),
        "entry_count": total_entries,
        "full_nbt_bytes": total_full_nbt,
        "missing_registries": missing_registries,
        "registries": registries,
    }
    tags_doc = {
        "source": source,
        "generator": "tools/extract_registry.py",
        "version": version,
        "protocol": protocol,
        "static_id_report": str(report_path.name),
        "missing_tag_registries": missing_tag_registries,
        "unmapped_tag_dirs": skipped_tag_dirs,
        "registries": tag_groups,
    }
    return {"registries.json": registries_doc, "tags.json": tags_doc}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mc-data", type=Path, default=DEFAULT_MC_DATA,
                        help="Mojang 数据根目录（默认 tmp_mc_data）")
    parser.add_argument("--out", type=Path, default=None,
                        help="输出根目录（默认按版本写入各自 out_root）")
    parser.add_argument("--only", default="",
                        help="仅处理指定协议号（逗号分隔，如 772）")
    parser.add_argument("--jar", type=Path, default=None, help="覆盖主 server jar 路径")
    parser.add_argument("--mojang-jar", type=Path, default=None, help="覆盖 Mojang 命名 jar 路径")
    parser.add_argument("--report", type=Path, default=None, help="覆盖静态 ID 报告路径")
    parser.add_argument("--extra-nbt", type=Path, default=None, help="覆盖代码定义注册表 NBT JSON 路径")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--check", action="store_true", help="只校验落盘数据是否与 jar 一致")
    group.add_argument("--apply", action="store_true", help="幂等写入生成的数据文件")
    args = parser.parse_args()
    check_only = args.check and not args.apply

    only = {int(x) for x in args.only.split(",") if x.strip()}
    overrides = {
        key: value
        for key, value in (
            ("jar", args.jar), ("mojang_jar", args.mojang_jar),
            ("report", args.report), ("extra_nbt", args.extra_nbt),
        )
        if value is not None
    }

    failures = []
    for cfg in VERSIONS:
        version, protocol = cfg["version"], cfg["protocol"]
        if only and protocol not in only:
            continue
        docs = extract_version(cfg, args.mc_data, overrides)
        out_root = args.out or (REPO_ROOT / cfg.get("out_root", "qexed_configuration/data"))
        out_dir = out_root / str(protocol)
        for filename, doc in docs.items():
            expected = json.dumps(doc, ensure_ascii=False, separators=(",", ":")) + "\n"
            target = out_dir / filename
            if check_only:
                if not target.is_file():
                    failures.append(f"missing {target}")
                elif target.read_text(encoding="utf-8") != expected:
                    failures.append(f"outdated {target}")
            else:
                out_dir.mkdir(parents=True, exist_ok=True)
                if not target.is_file() or target.read_text(encoding="utf-8") != expected:
                    target.write_text(expected, encoding="utf-8")
        reg = docs["registries.json"]
        tags = docs["tags.json"]
        fire = next(
            (t for t in tags["registries"].get("minecraft:damage_type", []) if t[0] == "minecraft:is_fire"),
            None,
        )
        print(
            f"{version} (protocol {protocol}): registries={reg['registry_count']} "
            f"entries={reg['entry_count']} tag_groups={len(tags['registries'])} "
            f"is_fire={len(fire[1]) if fire else 0} "
            f"missing={reg['missing_registries']}"
        )

    if failures:
        for failure in failures:
            print(f"CHECK FAILED: {failure}", file=sys.stderr)
        return 1
    print("CHECK OK" if check_only else "APPLY OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
