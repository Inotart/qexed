#!/usr/bin/env python3
"""生成 Minecraft 26.4.1 数据注册表文档 JSON（`minecraft_docs.json`）。

数据来源：
- `crates/status/qexed_translate/data/official/26.4.1.json`（官方数据生成器注册表列表）
- `crates/status/qexed_play_world/data/779/*.tsv`（779 精确 ID 表）
- `crates/status/qexed_play_world/src/enchantment.rs`（附魔定义表）
- `crates/status/qexed_play_world/src/effects.rs` / `brewing.rs`（效果/药水顺序校验）

用法：
  python crates/status/qexed_play_world/tools/gen_minecraft_docs.py --apply
  python crates/status/qexed_play_world/tools/gen_minecraft_docs.py --check
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

SCRIPT = Path(__file__).resolve()
PLAY_WORLD = SCRIPT.parents[1]
REPO_ROOT = SCRIPT.parents[4]

OFFICIAL_JSON = (
    REPO_ROOT / "crates/status/qexed_translate/data/official/26.4.1.json"
)
DATA_DIR = PLAY_WORLD / "data/779"
ITEMS_TSV = DATA_DIR / "items.tsv"
BLOCK_STATES_TSV = DATA_DIR / "block_states.tsv"
ENTITY_TYPES_TSV = DATA_DIR / "entity_types.tsv"
BIOMES_TSV = DATA_DIR / "biomes.tsv"
HEIGHTMAPS_TSV = DATA_DIR / "heightmap_types.tsv"
ENCHANTMENT_RS = PLAY_WORLD / "src/enchantment.rs"
EFFECTS_RS = PLAY_WORLD / "src/effects.rs"
BREWING_RS = PLAY_WORLD / "src/brewing.rs"
OUT_PATH = DATA_DIR / "minecraft_docs.json"

SCHEMA_VERSION = 1
GAME_VERSION = "26.4.1"
PROTOCOL = 779


def ensure_ns(name: str) -> str:
    name = name.strip()
    return name if ":" in name else f"minecraft:{name}"


def read_tsv(path: Path) -> list[list[str]]:
    rows: list[list[str]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        rows.append(line.split("\t"))
    return rows


def load_block_states() -> list[tuple[int, str]]:
    return [(int(cols[0]), cols[1]) for cols in read_tsv(BLOCK_STATES_TSV)]


def load_items() -> list[tuple[int, str, int]]:
    return [
        (int(cols[0]), cols[1], int(cols[2])) for cols in read_tsv(ITEMS_TSV)
    ]


def id_name_entries(path: Path) -> list[tuple[int, str]]:
    return [(int(cols[0]), cols[1]) for cols in read_tsv(path)]


def column(key: str, title: str, description: str, code: bool = False) -> dict:
    data = {"key": key, "title": title, "description": description}
    if code:
        data["code"] = True
    return data


def parse_effects_order() -> list[str]:
    text = EFFECTS_RS.read_text(encoding="utf-8")
    match = re.search(
        r"pub const EFFECT_NAMES: \[&str; \d+\] = \[(.*?)\];",
        text,
        re.S,
    )
    if not match:
        raise SystemExit("无法在 effects.rs 中定位 EFFECT_NAMES")
    return re.findall(r'"([^"]+)"', match.group(1))


def parse_potions_order() -> list[str]:
    text = BREWING_RS.read_text(encoding="utf-8")
    match = re.search(
        r"pub const POTION_NAMES: \[&str; \d+\] = \[(.*?)\];",
        text,
        re.S,
    )
    if not match:
        raise SystemExit("无法在 brewing.rs 中定位 POTION_NAMES")
    return re.findall(r'"([^"]+)"', match.group(1))


def parse_enchantments() -> list[tuple[str, int, str, bool]]:
    text = ENCHANTMENT_RS.read_text(encoding="utf-8")
    pattern = re.compile(
        r'EnchantmentDef\s*\{\s*id:\s*"([^"]+)",\s*max_level:\s*(\d+),\s*'
        r"categories:\s*&\[([^\]]*)\],\s*treasure:\s*(true|false)\s*,?\s*\}",
        re.S,
    )
    entries: list[tuple[str, int, str, bool]] = []
    for match in pattern.finditer(text):
        enchant_id, max_level, categories_raw, treasure = match.groups()
        categories = re.findall(r"ItemCategory::(\w+)", categories_raw)
        entries.append(
            (
                enchant_id,
                int(max_level),
                "/".join(categories) if categories else "—",
                treasure == "true",
            )
        )
    if not entries:
        raise SystemExit("无法在 enchantment.rs 中解析 EnchantmentDef")
    return entries


def build_document() -> dict:
    official = json.loads(OFFICIAL_JSON.read_text(encoding="utf-8"))
    block_states = load_block_states()
    items = load_items()
    entities = id_name_entries(ENTITY_TYPES_TSV)
    biomes = id_name_entries(BIOMES_TSV)
    heightmaps = read_tsv(HEIGHTMAPS_TSV)

    # 一致性校验：TSV 与官方数据生成器列表。
    official_items = [ensure_ns(name) for name in official["items"]]
    if [name for _, name, _ in items] != official_items:
        raise SystemExit("items.tsv 与 official/26.4.1.json items 不一致")
    official_block_states = [ensure_ns(name) for name in official["blockstates"]]

    def canonical_state(name: str) -> str:
        if "[" not in name or not name.endswith("]"):
            return name
        base, props = name.split("[", 1)
        props = props[:-1]
        return f"{base}[{','.join(sorted(props.split(',')))}]"

    if len(block_states) != len(official_block_states) or {
        canonical_state(name) for _, name in block_states
    } != {canonical_state(name) for name in official_block_states}:
        raise SystemExit("block_states.tsv 与 official/26.4.1.json blockstates 不一致")
    official_entities = [ensure_ns(name) for name in official["entities"]]
    if [name for _, name in entities] != official_entities:
        raise SystemExit("entity_types.tsv 与 official/26.4.1.json entities 不一致")

    effects_order = parse_effects_order()
    official_effects = [ensure_ns(name) for name in official["mob_effects"]]
    expected_effects = [f"minecraft:{name}" for name in effects_order]
    if official_effects != expected_effects:
        raise SystemExit("effects.rs EFFECT_NAMES 与 official mob_effects 不一致")

    potions_order = parse_potions_order()
    official_potions = [ensure_ns(name) for name in official["potions"]]
    expected_potions = [f"minecraft:{name}" for name in potions_order]
    if official_potions != expected_potions:
        raise SystemExit("brewing.rs POTION_NAMES 与 official potions 不一致")

    block_state_by_id = dict(block_states)
    block_groups: dict[str, list[int]] = {}
    for state_id, state_name in block_states:
        base = state_name.split("[", 1)[0]
        group = block_groups.setdefault(base, [0, state_id])
        group[0] += 1
    official_blocks = [ensure_ns(name) for name in official["blocks"]]
    if set(block_groups) != set(official_blocks):
        raise SystemExit("block_states.tsv 派生方块集合与 official blocks 不一致")

    categories: list[dict] = []

    items_entries = []
    for item_id, name, block_state_id in items:
        items_entries.append(
            [
                str(item_id),
                name,
                str(block_state_id),
                block_state_by_id.get(block_state_id, "—") if block_state_id >= 0 else "—",
            ]
        )
    categories.append(
        {
            "id": "items",
            "title": "物品",
            "registry": "minecraft:item",
            "description": "779 物品注册表：数字 ID、物品标识符以及方块物品的默认方块状态。",
            "source": "data/779/items.tsv + data/779/block_states.tsv",
            "columns": [
                column("id", "ID", "779 物品注册表 ID。"),
                column("name", "标识符", "物品命名空间 ID。", code=True),
                column("block_state_id", "默认方块状态 ID", "方块物品的默认方块状态 ID；非方块物品为 -1。"),
                column("block_state_name", "默认方块状态", "默认方块状态完整名（含属性）；非方块物品为 —。", code=True),
            ],
            "entries": items_entries,
        }
    )

    blocks_entries = []
    for block_id, block_name in enumerate(official_blocks):
        count, first_state = block_groups[block_name]
        blocks_entries.append(
            [str(block_id), block_name, str(count), str(first_state)]
        )
    categories.append(
        {
            "id": "blocks",
            "title": "方块",
            "registry": "minecraft:block",
            "description": "方块注册表（官方顺序）与由方块状态表派生的状态数量、首个状态 ID。",
            "source": "official/26.4.1.json#blocks + data/779/block_states.tsv",
            "columns": [
                column("id", "ID", "官方方块注册表顺序 ID。"),
                column("name", "标识符", "方块命名空间 ID。", code=True),
                column("state_count", "状态数", "该方块拥有的方块状态数量。"),
                column("first_state_id", "首个状态 ID", "该方块第一个方块状态的 779 ID。"),
            ],
            "entries": blocks_entries,
        }
    )

    categories.append(
        {
            "id": "block_states",
            "title": "方块状态",
            "registry": "minecraft:block_state",
            "description": "全部方块状态（0..37839）；方括号内为方块属性，按协议 779 全局状态 ID 排列。",
            "source": "data/779/block_states.tsv",
            "columns": [
                column("id", "状态 ID", "779 全局方块状态 ID（0 起连续）。"),
                column("name", "状态名", "含属性的完整方块状态名。", code=True),
                column("block", "所属方块", "去掉属性后的方块标识符。", code=True),
            ],
            "entries": [
                [str(state_id), state_name, state_name.split("[", 1)[0]]
                for state_id, state_name in block_states
            ],
        }
    )

    categories.append(
        {
            "id": "entities",
            "title": "实体类型",
            "registry": "minecraft:entity_type",
            "description": "26.4.1 实体类型注册表（按 779 实体类型 ID 排列）。",
            "source": "data/779/entity_types.tsv",
            "columns": [
                column("id", "ID", "779 实体类型 ID。"),
                column("name", "标识符", "实体类型命名空间 ID。", code=True),
            ],
            "entries": [[str(entity_id), name] for entity_id, name in entities],
        }
    )

    categories.append(
        {
            "id": "biomes",
            "title": "生物群系",
            "registry": "minecraft:worldgen/biome",
            "description": "26.4.1 生物群系注册表（779 生物群系 ID，按名称字典序）。",
            "source": "data/779/biomes.tsv",
            "columns": [
                column("id", "ID", "779 生物群系 ID。"),
                column("name", "标识符", "生物群系命名空间 ID。", code=True),
            ],
            "entries": [[str(biome_id), name] for biome_id, name in biomes],
        }
    )

    categories.append(
        {
            "id": "mob_effects",
            "title": "状态效果",
            "registry": "minecraft:mob_effect",
            "description": "26.4.1 状态效果注册表（与 `effects.rs::EFFECT_NAMES` 顺序一致）。",
            "source": "official/26.4.1.json#mob_effects",
            "columns": [
                column("id", "ID", "状态效果注册表 ID。"),
                column("name", "标识符", "效果命名空间 ID。", code=True),
            ],
            "entries": [
                [str(effect_id), effect_name]
                for effect_id, effect_name in enumerate(official_effects)
            ],
        }
    )

    categories.append(
        {
            "id": "potions",
            "title": "药水",
            "registry": "minecraft:potion",
            "description": "26.4.1 药水注册表（与 `brewing.rs::POTION_NAMES` 顺序一致，用于 `potion_contents` 组件）。",
            "source": "official/26.4.1.json#potions",
            "columns": [
                column("id", "ID", "药水注册表 ID（`potion_contents` 组件内 VarInt）。"),
                column("name", "标识符", "药水命名空间 ID。", code=True),
            ],
            "entries": [
                [str(potion_id), potion_name]
                for potion_id, potion_name in enumerate(official_potions)
            ],
        }
    )

    enchantments = parse_enchantments()
    categories.append(
        {
            "id": "enchantments",
            "title": "附魔",
            "registry": "minecraft:enchantment",
            "description": "`qexed_play_world::enchantment::ENCHANTMENTS` 附魔定义表（最大等级、适用类别、宝藏标记）。",
            "source": "src/enchantment.rs",
            "columns": [
                column("name", "标识符", "附魔短名（`minecraft:` 命名空间内）。", code=True),
                column("max_level", "最大等级", "该附魔允许的最高等级。"),
                column("categories", "适用类别", "可应用物品类别（Weapon/Tool/Armor/Bow/Trident）。"),
                column("treasure", "宝藏附魔", "是否为宝藏附魔（`true`/`false`）。"),
            ],
            "entries": [
                [name, str(max_level), categories_text, str(treasure).lower()]
                for name, max_level, categories_text, treasure in enchantments
            ],
        }
    )

    categories.append(
        {
            "id": "menus",
            "title": "菜单类型",
            "registry": "minecraft:menu",
            "description": "26.4.1 容器/界面菜单类型注册表（`open_screen` 包的 menu_type 字段）。",
            "source": "official/26.4.1.json#menus",
            "columns": [
                column("id", "ID", "菜单类型 VarInt ID。"),
                column("name", "标识符", "菜单类型命名空间 ID。", code=True),
            ],
            "entries": [
                [str(menu_id), ensure_ns(name)]
                for menu_id, name in enumerate(official["menus"])
            ],
        }
    )

    categories.append(
        {
            "id": "data_components",
            "title": "数据组件类型",
            "registry": "minecraft:data_component_type",
            "description": "26.4.1 物品数据组件类型注册表（`DataComponentPatch` 组件 ID）。",
            "source": "official/26.4.1.json#data_component_type",
            "columns": [
                column("id", "ID", "数据组件类型 ID。"),
                column("name", "标识符", "组件类型命名空间 ID。", code=True),
            ],
            "entries": [
                [str(component_id), ensure_ns(name)]
                for component_id, name in enumerate(official["data_component_type"])
            ],
        }
    )

    categories.append(
        {
            "id": "heightmap_types",
            "title": "高度图类型",
            "registry": "minecraft:heightmap",
            "description": "26.4.1 高度图类型与是否随区块下发（`send_to_client`）。",
            "source": "data/779/heightmap_types.tsv",
            "columns": [
                column("id", "ID", "高度图类型序号。"),
                column("name", "名称", "高度图类型枚举名。", code=True),
                column("send_to_client", "下发客户端", "1 表示随区块同步，0 表示仅服务端使用。"),
            ],
            "entries": [
                [str(int(cols[0])), cols[1], cols[2]] for cols in heightmaps
            ],
        }
    )

    special_official = {
        "blocks",
        "blockstates",
        "items",
        "entities",
        "mob_effects",
        "potions",
        "menus",
        "data_component_type",
    }
    for key in sorted(official):
        if key in special_official:
            continue
        values = official[key]
        if not isinstance(values, list):
            continue
        category_id = key.replace("/", "_")
        entries = []
        for index, raw_name in enumerate(values):
            if not isinstance(raw_name, str):
                continue
            entries.append([str(index), ensure_ns(raw_name)])
        categories.append(
            {
                "id": category_id,
                "title": key,
                "registry": f"minecraft:{key}",
                "description": f"官方 26.4.1 报告注册表列表 `{key}`（条目顺序即注册表顺序）。",
                "source": f"official/26.4.1.json#{key}",
                "columns": [
                    column("id", "顺序 ID", "注册表顺序索引。"),
                    column("name", "标识符", "命名空间 ID。", code=True),
                ],
                "entries": entries,
            }
        )

    return {
        "schema_version": SCHEMA_VERSION,
        "generated_by": "qexed_play_world/tools/gen_minecraft_docs.py",
        "game_version": GAME_VERSION,
        "protocol": PROTOCOL,
        "categories": categories,
    }


def serialize(document: dict) -> str:
    return json.dumps(document, ensure_ascii=False, separators=(",", ":")) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="写入 minecraft_docs.json")
    parser.add_argument(
        "--check", action="store_true", help="仅检查 minecraft_docs.json 是否最新"
    )
    args = parser.parse_args()

    document = build_document()
    text = serialize(document)
    categories = len(document["categories"])
    entries = sum(len(category["entries"]) for category in document["categories"])
    summary = f"{categories} categories / {entries} entries / {len(text.encode('utf-8'))} bytes"

    if args.apply:
        OUT_PATH.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {OUT_PATH.relative_to(REPO_ROOT)}: {summary}")
        return 0

    if args.check:
        if not OUT_PATH.exists():
            print(f"missing {OUT_PATH}", file=sys.stderr)
            return 1
        current = OUT_PATH.read_text(encoding="utf-8")
        if current != text:
            print(
                f"{OUT_PATH} is out of date; run gen_minecraft_docs.py --apply",
                file=sys.stderr,
            )
            return 1
        print(f"ok {OUT_PATH.relative_to(REPO_ROOT)}: {summary}")
        return 0

    print(summary)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
