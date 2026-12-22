#!/usr/bin/env python3
"""独立自检 772（1.21.7）权威注册表与标签快照（纯标准库）。

用法：
    python tools/check_registry_772.py
"""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

DATA_DIR = Path(__file__).resolve().parent.parent / "data" / "772"

VALID_TAG_TYPES = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12}
PAYLOAD_LEN = {1: 1, 2: 2, 3: 4, 4: 8, 5: 4, 6: 8, 7: 1, 8: None, 11: 4, 12: 8}


def parse_payload(raw: bytes, pos: int, tag_type: int, depth: int = 0) -> int:
    if depth > 64:
        raise ValueError("NBT nesting too deep")
    if tag_type in PAYLOAD_LEN:
        width = PAYLOAD_LEN[tag_type]
        if width is None:  # TAG_String: u16 length + UTF-8 bytes
            if pos + 2 > len(raw):
                raise ValueError("truncated string length")
            length = struct.unpack_from(">H", raw, pos)[0]
            pos += 2
            if pos + length > len(raw):
                raise ValueError("truncated string payload")
            raw[pos:pos + length].decode("utf-8")
            return pos + length
        if pos + width > len(raw):
            raise ValueError("truncated primitive payload")
        if tag_type in (5, 6):
            val = struct.unpack_from(">f", raw, pos)[0] if tag_type == 5 else struct.unpack_from(">d", raw, pos)[0]
            if val != val or val in (float("inf"), float("-inf")):
                raise ValueError("non-finite float in NBT")
        return pos + width
    if tag_type == 9:  # TAG_List
        if pos + 5 > len(raw):
            raise ValueError("truncated list header")
        elem_type, count = struct.unpack_from(">Bi", raw, pos)
        pos += 5
        if elem_type not in VALID_TAG_TYPES or count < 0:
            raise ValueError(f"invalid list header type={elem_type} count={count}")
        for _ in range(count):
            pos = parse_payload(raw, pos, elem_type, depth + 1)
        return pos
    if tag_type == 10:  # TAG_Compound
        while True:
            if pos + 1 > len(raw):
                raise ValueError("truncated compound")
            child_type = raw[pos]
            pos += 1
            if child_type == 0:
                return pos
            if child_type not in VALID_TAG_TYPES:
                raise ValueError(f"invalid compound child type {child_type}")
            if pos + 2 > len(raw):
                raise ValueError("truncated key length")
            key_len = struct.unpack_from(">H", raw, pos)[0]
            pos += 2
            if pos + key_len > len(raw):
                raise ValueError("truncated key")
            raw[pos:pos + key_len].decode("utf-8")
            pos += key_len
            pos = parse_payload(raw, pos, child_type, depth + 1)
    raise ValueError(f"unsupported tag type {tag_type}")


def check_nbt_hex(nbt_hex: str, where: str) -> None:
    if not isinstance(nbt_hex, str) or len(nbt_hex) % 2:
        raise ValueError(f"{where}: invalid hex string")
    if not nbt_hex.startswith("0a"):
        raise ValueError(f"{where}: root tag must be 0a (TAG_Compound), got {nbt_hex[:2]}")
    raw = bytes.fromhex(nbt_hex)
    end = parse_payload(raw, 1, 10)  # 匿名 NBT：0x0A 根类型 + 复合字段（与 779 快照格式一致）
    if end != len(raw):
        raise ValueError(f"{where}: trailing bytes ({len(raw) - end})")


def main() -> int:
    reg_path = DATA_DIR / "registries.json"
    tags_path = DATA_DIR / "tags.json"
    reg = json.loads(reg_path.read_text(encoding="utf-8"))
    tags = json.loads(tags_path.read_text(encoding="utf-8"))

    assert reg["protocol"] == 772 and reg["version"] == "1.21.7"
    assert tags["protocol"] == 772 and tags["version"] == "1.21.7"
    assert reg["registry_count"] == 22, reg["registry_count"]
    assert len(reg["registries"]) == 22
    assert len(tags["registries"]) == 13, len(tags["registries"])
    assert reg["missing_registries"] == []
    # 无 tags 目录的动态注册表不算错误（与 779 快照一致），但必须确实是同步动态注册表
    assert all(f"minecraft:{r}" in reg["registries"] and f"minecraft:{r}" not in tags["registries"]
               for r in tags["missing_tag_registries"])

    id_maps: dict[str, dict[str, int]] = {}
    total_entries = 0
    total_nbt_bytes = 0
    for reg_id, entries in reg["registries"].items():
        assert isinstance(entries, list)
        names = [e[0] for e in entries]
        assert names == sorted(names), f"{reg_id}: entries not lexicographically sorted"
        assert len(names) == len(set(names)), f"{reg_id}: duplicate entry_id"
        id_maps[reg_id] = {name: idx for idx, name in enumerate(names)}
        for idx, (entry_id, nbt_hex) in enumerate(entries):
            check_nbt_hex(nbt_hex, f"{reg_id}/{entry_id}")
            total_nbt_bytes += len(nbt_hex) // 2
        total_entries += len(entries)
    assert total_entries == reg["entry_count"]
    assert total_nbt_bytes == reg["full_nbt_bytes"]

    tag_count = 0
    empty_tags = []
    for reg_id, tag_list in tags["registries"].items():
        assert reg_id in id_maps, f"unknown tag registry {reg_id}"
        max_id = len(id_maps[reg_id]) - 1
        names = [t[0] for t in tag_list]
        assert names == sorted(names), f"{reg_id}: tags not sorted"
        for tag_name, ids in tag_list:
            assert isinstance(ids, list)
            for value in ids:
                assert isinstance(value, int) and not isinstance(value, bool), f"{reg_id}/{tag_name}: non-int id"
                assert 0 <= value <= max_id, f"{reg_id}/{tag_name}: id {value} out of range [0,{max_id}]"
            assert len(ids) == len(set(ids)), f"{reg_id}/{tag_name}: duplicate ids"
            if not ids:
                empty_tags.append(f"{reg_id}/{tag_name}")
            tag_count += 1

    fire = next(
        (ids for name, ids in tags["registries"]["minecraft:damage_type"] if name == "minecraft:is_fire"),
        None,
    )
    assert fire is not None and len(fire) == 7, f"damage_type/minecraft:is_fire missing or wrong: {fire}"
    assert len(empty_tags) > 0, "no empty tags preserved"

    print(
        f"SELF-CHECK OK: registries={len(reg['registries'])} entries={total_entries} "
        f"full_nbt_bytes={total_nbt_bytes} tag_groups={len(tags['registries'])} "
        f"tags={tag_count} empty_tags={len(empty_tags)} is_fire={len(fire)}"
    )
    print("empty_tags=" + ", ".join(empty_tags))
    return 0


if __name__ == "__main__":
    sys.exit(main())
