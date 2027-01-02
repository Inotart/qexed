#!/usr/bin/env python3
"""Deterministic generator for the qexed_item crate (protocol 779 / MC 26.4.1).

Usage:
    python crates/item/qexed_item/tools/gen_items.py --apply    # regenerate src/generated/
    python crates/item/qexed_item/tools/gen_items.py --check    # verify no drift (exit 1 on drift)
    python crates/item/qexed_item/tools/gen_items.py --analyze  # print extracted facts

Authoritative read-only inputs:
    crates/status/qexed_play_world/data/779/registry_779.gz   (item IDs + block state IDs)
    crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar
        - tools/ItemDump.java bootstraps the vanilla 26.4.1 classes and dumps item
          component facts (stack size, durability, food, tool, weapon, equippable,
          attributes, rarity, fuel, ...), item classes and enchantment IDs.
        - Registry orders (formerly official/26.4.1.json) are exported from the same
          jar's BuiltInRegistries by ItemDump.java under the "official" key.
        - item/block/damage_type/entity_type tags and cooking fuel providers are
          read directly from the jar JSON resources.
"""

from __future__ import annotations

import argparse
import glob
import gzip
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

CRATE = Path(__file__).resolve().parents[1]
ROOT = Path(__file__).resolve().parents[4]
REGISTRY_GZ = ROOT / "crates/status/qexed_play_world/data/779/registry_779.gz"
JAR = ROOT / "crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar"
RUNTIME_LIBS = JAR.parent
DUMP_JAVA = CRATE / "tools/ItemDump.java"
OUT_DIR = CRATE / "src/generated"

GAME_VERSION = "26.4.1"
PROTOCOL = 779
HEADER = (
    "// GENERATED FILE — DO NOT EDIT.\n"
    "// Regenerate with: python crates/item/qexed_item/tools/gen_items.py --apply\n"
    f"// Sources: registry_779.gz + official/26.4.1.json + joined-{GAME_VERSION}.jar (protocol {PROTOCOL}).\n"
)
GEN_ALLOW = "#![allow(clippy::large_const_arrays)]\n"

RUST_KEYWORDS = {
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe",
    "use", "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do",
    "final", "macro", "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
}


def pascal(s: str) -> str:
    parts = re.split(r"[^0-9a-zA-Z]+", s)
    out = "".join(p[:1].upper() + p[1:] for p in parts if p)
    if not out or out[0].isdigit():
        out = "V" + out
    if out in RUST_KEYWORDS:
        out += "_"
    return out


def rust_str(s: str) -> str:
    return json.dumps(s, ensure_ascii=False)


def fmt_f32(v: float) -> str:
    if v > 3.4028234663852886e38:
        return "f32::MAX"
    if v < -3.4028234663852886e38:
        return "f32::MIN"
    target = struct.pack(">f", v)
    for digits in range(1, 10):
        s = f"{v:.{digits}g}"
        try:
            if struct.pack(">f", float(s)) != target:
                continue
        except OverflowError:
            continue
        if "." not in s and "e" not in s and "E" not in s:
            s += ".0"
        s = s.replace("E", "e").replace("e+", "e")
        return s
    s = f"{v:.9g}".replace("E", "e").replace("e+", "e")
    if "." not in s and "e" not in s:
        s += ".0"
    return s


def fmt_f64(v: float) -> str:
    if v == 0.0 and str(v).startswith("-"):
        return "-0.0"
    s = repr(float(v)).replace("E", "e").replace("e+", "e")
    if "." not in s and "e" not in s:
        s += ".0"
    return s


# ---------------------------------------------------------------------------
# Inputs
# ---------------------------------------------------------------------------

def load_registry_items() -> list[tuple[int, str, int]]:
    text = gzip.open(REGISTRY_GZ, "rt", encoding="utf-8").read()
    sec = None
    items: list[tuple[int, str, int]] = []
    for line in text.splitlines():
        if line.startswith("#"):
            sec = line[1:]
            continue
        if sec != "items":
            continue
        p = line.split("\t")
        items.append((int(p[0]), p[1], int(p[2])))
    assert [i for i, _, _ in items] == list(range(len(items)))
    assert len(items) == 1686, len(items)
    return items


def load_official(dump: dict) -> dict:
    """Registry orders exported from joined-26.4.1.jar's BuiltInRegistries.

    Normalized to bare (namespace-stripped) names, matching the former
    official/26.4.1.json schema so generated output is byte-identical.
    """
    raw = dump["official"]
    official = {key: [strip_ns(n) for n in raw[key]] for key in (
        "items", "entities", "attributes", "creative_mode_tab", "potions", "data_component_type")}
    assert len(official["items"]) == 1686
    assert len(official["attributes"]) == 40
    assert len(official["data_component_type"]) == 123
    return official


def find_jdk() -> Path:
    candidates: list[Path] = []
    if os.environ.get("JAVA_HOME"):
        candidates.append(Path(os.environ["JAVA_HOME"]))
    home = Path.home()
    for pattern in (
        str(home / ".jdks" / "*"),
        str(home / ".gradle" / "jdks" / "*"),
        str(home / ".gradle" / "jdks" / "*" / "*"),
        "C:/Program Files/Java/*",
        "C:/Program Files/Eclipse Adoptium/*",
        "C:/Program Files/Microsoft/*",
    ):
        for d in sorted(glob.glob(pattern), reverse=True):
            candidates.append(Path(d))
    for jdk in candidates:
        javac = jdk / "bin" / "javac.exe" if os.name == "nt" else jdk / "bin" / "javac"
        java = jdk / "bin" / "java.exe" if os.name == "nt" else jdk / "bin" / "java"
        if not (javac.exists() and java.exists()):
            continue
        try:
            proc = subprocess.run([str(javac), "-version"], capture_output=True, text=True, timeout=15)
            out = proc.stderr + proc.stdout
        except Exception:
            continue
        m = re.search(r"javac\s+(\d+)", out)
        if m and int(m.group(1)) >= 25:
            return jdk
    raise RuntimeError("JDK 25+ not found (needed to run ItemDump against joined-26.4.1.jar)")


def run_item_dump() -> dict:
    jdk = find_jdk()
    javac = jdk / "bin" / ("javac.exe" if os.name == "nt" else "javac")
    java = jdk / "bin" / ("java.exe" if os.name == "nt" else "java")
    with tempfile.TemporaryDirectory(prefix="qexed_item_dump_") as tmp:
        tmp_path = Path(tmp)
        out_json = tmp_path / "items.json"
        cp = f"{RUNTIME_LIBS / '*'}"
        compile_proc = subprocess.run(
            [str(javac), "-encoding", "UTF-8", "-cp", cp, "-d", str(tmp_path), str(DUMP_JAVA)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp_path),
        )
        if compile_proc.returncode != 0:
            raise RuntimeError(f"javac ItemDump failed:\n{compile_proc.stdout}\n{compile_proc.stderr}")
        run_proc = subprocess.run(
            [str(java), "-cp", f"{tmp_path}{os.pathsep}{cp}", "ItemDump", str(out_json)],
            capture_output=True, text=True, timeout=300, cwd=str(tmp_path),
        )
        if run_proc.returncode != 0 or not out_json.exists():
            raise RuntimeError(f"ItemDump failed:\n{run_proc.stdout}\n{run_proc.stderr}")
        return json.loads(out_json.read_text(encoding="utf-8"))


def load_tag_names(z: zipfile.ZipFile, kind: str) -> list[str]:
    prefix = f"data/minecraft/tags/{kind}/"
    names = sorted(
        n[len(prefix):-len(".json")]
        for n in z.namelist()
        if n.startswith(prefix) and n.endswith(".json")
    )
    assert names, kind
    return names


def load_enchantments(z: zipfile.ZipFile) -> list[str]:
    prefix = "data/minecraft/enchantment/"
    names = sorted(
        n[len(prefix):-len(".json")]
        for n in z.namelist()
        if n.startswith(prefix) and n.endswith(".json") and "/" not in n[len(prefix):]
    )
    assert len(names) >= 40, len(names)
    return names


def strip_ns(s: str) -> str:
    return s.split(":", 1)[1] if ":" in s else s


def resolve_provider_ref(z: zipfile.ZipFile, raw, kind: str, depth: int = 0):
    """Resolve an int/float provider resource, following references and the
    default (non-fast-cooking) branch of conditional providers."""
    assert depth < 16, "provider recursion too deep"
    if isinstance(raw, (int, float)):
        return raw
    if isinstance(raw, str):
        ns_path = strip_ns(raw) if raw.startswith("minecraft:") else raw
        for base in ("context_int_provider", "context_float_provider"):
            p = f"data/minecraft/{base}/{ns_path}.json"
            if p in z.namelist():
                data = json.loads(z.read(p))
                return resolve_provider_ref(z, data, base, depth + 1)
        raise ValueError(f"missing provider {raw}")
    if isinstance(raw, dict):
        t = strip_ns(str(raw.get("type", "")))
        if t == "constant":
            return raw["value"]
        if t == "div":
            left = resolve_provider_ref(z, raw["left"], kind, depth + 1)
            right = resolve_provider_ref(z, raw["right"], kind, depth + 1)
            return int(left // right) if isinstance(left, int) and isinstance(right, int) else left / right
        if t == "conditional":
            # Vanilla default state: fast_cooking condition is false.
            return resolve_provider_ref(z, raw["on_false"], kind, depth + 1)
        if t == "mul":
            return resolve_provider_ref(z, raw["left"], kind, depth + 1) * resolve_provider_ref(z, raw["right"], kind, depth + 1)
        if t == "add":
            return resolve_provider_ref(z, raw["left"], kind, depth + 1) + resolve_provider_ref(z, raw["right"], kind, depth + 1)
        raise ValueError(f"unsupported provider type {t}")
    raise ValueError(f"bad provider {raw}")


def provider_value(z: zipfile.ZipFile, key: str) -> int | float:
    path = strip_ns(key)
    for base in ("context_int_provider", "context_float_provider"):
        p = f"data/minecraft/{base}/{path}.json"
        if p in z.namelist():
            return resolve_provider_ref(z, json.loads(z.read(p)), base)
    raise ValueError(f"missing cooking provider {key}")


# ---------------------------------------------------------------------------
# Rust emitters
# ---------------------------------------------------------------------------

def emit_enum(name: str, values: list[str], doc: str, as_str_values: list[str] | None = None,
              include_all: bool = True) -> str:
    as_str_values = as_str_values or values
    assert len(values) == len(as_str_values)
    variants = [pascal(v) for v in values]
    assert len(set(variants)) == len(variants), f"variant collision in {name}: {values}"
    out = [f"/// {doc}\n", "#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]\n",
           "#[repr(u16)]\n", f"pub enum {name} {{\n"]
    for v in variants:
        out.append(f"    {v},\n")
    out.append("}\n\n")
    out.append(f"impl {name} {{\n")
    if include_all:
        out.append("    pub const ALL: &'static [Self] = &[\n")
        out.append("        " + ", ".join(f"Self::{v}" for v in variants) + ",\n")
        out.append("    ];\n")
    out.append("    pub const fn as_str(self) -> &'static str {\n        match self {\n")
    for v, s in zip(variants, as_str_values):
        out.append(f"            {name}::{v} => {rust_str(s)},\n")
    out.append("        }\n    }\n")
    out.append("    pub fn from_name(name: &str) -> Option<Self> {\n")
    out.append("        let short = name.strip_prefix(\"minecraft:\").unwrap_or(name);\n")
    out.append("        match short {\n")
    for v, s in zip(variants, as_str_values):
        out.append(f"            {rust_str(s)} => Some(Self::{v}),\n")
    out.append("            _ => None,\n        }\n    }\n}\n\n")
    return "".join(out)


def emit_registry(reg_items: list[tuple[int, str, int]]) -> str:
    out = [HEADER, "\n", GEN_ALLOW, "\n"]
    out.append(f"pub const PROTOCOL_VERSION: u32 = {PROTOCOL};\n")
    out.append(f"pub const GAME_VERSION: &str = {rust_str(GAME_VERSION)};\n")
    out.append(f"pub const ITEM_COUNT: usize = {len(reg_items)};\n\n")
    out.append("/// Strongly typed 26.4.1 item registry ID.\n")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]\n")
    out.append("#[repr(u16)]\n")
    out.append("pub enum ItemKind {\n")
    for i, name, _ in reg_items:
        out.append(f"    {pascal(strip_ns(name))} = {i},\n")
    out.append("}\n\n")
    out.append("pub const AIR: ItemKind = ItemKind::Air;\n\n")
    out.append("pub const ITEM_NAMES: [&str; ITEM_COUNT] = [\n")
    for i, name, _ in reg_items:
        out.append(f"    {rust_str(strip_ns(name))},\n")
    out.append("];\n\n")
    out.append("pub const ITEM_BLOCK_STATE: [i32; ITEM_COUNT] = [\n")
    for _, _, bsid in reg_items:
        out.append(f"    {bsid},\n")
    out.append("];\n\n")
    out.append("pub const ITEM_KINDS: [ItemKind; ITEM_COUNT] = [\n")
    for i, name, _ in reg_items:
        out.append(f"    ItemKind::{pascal(strip_ns(name))},\n")
    out.append("];\n\n")
    out.append("impl ItemKind {\n")
    out.append("    pub const fn to_id(self) -> u16 {\n        self as u16\n    }\n")
    out.append("    pub const fn as_str(self) -> &'static str {\n        ITEM_NAMES[self as usize]\n    }\n")
    out.append("    pub const fn from_id(id: u16) -> Option<Self> {\n")
    out.append("        if (id as usize) < ITEM_COUNT { Some(ITEM_KINDS[id as usize]) } else { None }\n    }\n")
    out.append("    pub const fn block_state_id(self) -> Option<u32> {\n")
    out.append("        let id = ITEM_BLOCK_STATE[self as usize];\n")
    out.append("        if id < 0 { None } else { Some(id as u32) }\n    }\n")
    out.append("    pub fn from_name(name: &str) -> Option<Self> {\n")
    out.append("        let short = name.strip_prefix(\"minecraft:\").unwrap_or(name);\n")
    out.append("        ITEM_NAMES.iter().position(|n| *n == short).and_then(|i| Self::from_id(i as u16))\n    }\n}\n")
    return "".join(out)


def emit_enums(data: dict) -> str:
    dump_items = data["dump"]["items"]
    official = data["official"]
    out = [HEADER, "\n", GEN_ALLOW, "\n"]
    out.append(emit_enum(
        "Rarity", ["common", "uncommon", "rare", "epic"],
        "Item rarity (26.4.1 `Rarity`, serialized order)."))
    classes = sorted({i["class"] for i in dump_items})
    out.append(emit_enum("ItemClass", classes, "Concrete vanilla item class (26.4.1 `Items` registry)."))
    out.append(emit_enum(
        "EquipmentSlot",
        ["mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle"],
        "Equipment slot (`net.minecraft.world.entity.EquipmentSlot`)."))
    out.append(emit_enum(
        "EquipmentSlotGroup",
        ["any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body", "saddle"],
        "Equipment slot group (`EquipmentSlotGroup`)."))
    out.append(emit_enum(
        "AttributeKind", list(official["attributes"]),
        "Attribute type, official 26.4.1 `attributes` registry order."))
    out.append(emit_enum(
        "AttributeOperation",
        ["add_value", "add_multiplied_base", "add_multiplied_total"],
        "Attribute modifier operation (`AttributeModifier.Operation`)."))
    out.append(emit_enum(
        "AttributeDisplayKind",
        ["default", "hidden", "override"],
        "Attribute modifier tooltip display kind."))
    out.append(emit_enum(
        "ItemUseAnimation",
        ["none", "eat", "drink", "block", "bow", "trident", "crossbow", "spyglass",
         "toot_horn", "brush", "bundle", "spear"],
        "Item use animation (`ItemUseAnimation`)."))
    out.append(emit_enum(
        "CreativeTab", list(official["creative_mode_tab"]),
        "Creative mode tab registry, official 26.4.1 `creative_mode_tab` order."))
    out.append(emit_enum(
        "PotionKind", list(official["potions"]),
        "Potion registry, official 26.4.1 `potions` order."))
    out.append(emit_enum(
        "EnchantmentKind", data["enchantments"],
        "Data-driven 26.4.1 enchantments shipped by the vanilla jar."))
    for enum_name, tag_kind, doc in (
        ("BlockTag", "block", "Block tag path (`data/minecraft/tags/block/**`)."),
        ("ItemTag", "item", "Item tag path (`data/minecraft/tags/item/**`)."),
        ("DamageTypeTag", "damage_type", "Damage type tag path (`data/minecraft/tags/damage_type/**`)."),
        ("EntityTypeTag", "entity_type", "Entity type tag path (`data/minecraft/tags/entity_type/**`)."),
    ):
        out.append(emit_enum(enum_name, data["tags"][tag_kind], doc))
    return "".join(out)


def emit_component_types(official: dict) -> str:
    names = list(official["data_component_type"])
    out = [HEADER, "\n", GEN_ALLOW, "\n"]
    out.append(f"pub const DATA_COMPONENT_TYPE_COUNT: usize = {len(names)};\n\n")
    variants = [pascal(n) for n in names]
    assert len(set(variants)) == len(variants)
    out.append("/// 26.4.1 data component type registry, official registry order.\n")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]\n")
    out.append("#[repr(u16)]\n")
    out.append("pub enum DataComponentType {\n")
    for i, (n, v) in enumerate(zip(names, variants)):
        out.append(f"    {v} = {i},\n")
    out.append("}\n\n")
    out.append("pub const DATA_COMPONENT_TYPES: [DataComponentType; DATA_COMPONENT_TYPE_COUNT] = [\n")
    for v in variants:
        out.append(f"    DataComponentType::{v},\n")
    out.append("];\n\n")
    out.append("impl DataComponentType {\n")
    out.append("    pub const fn protocol_id(self) -> u16 {\n        self as u16\n    }\n")
    out.append("    pub const fn from_id(id: u16) -> Option<Self> {\n")
    out.append("        if (id as usize) < DATA_COMPONENT_TYPE_COUNT { Some(DATA_COMPONENT_TYPES[id as usize]) } else { None }\n    }\n")
    out.append("    pub const fn as_str(self) -> &'static str {\n        match self {\n")
    for n, v in zip(names, variants):
        out.append(f"            DataComponentType::{v} => {rust_str(n)},\n")
    out.append("        }\n    }\n")
    out.append("    pub fn from_name(name: &str) -> Option<Self> {\n")
    out.append("        let short = name.strip_prefix(\"minecraft:\").unwrap_or(name);\n")
    out.append("        match short {\n")
    for n, v in zip(names, variants):
        out.append(f"            {rust_str(n)} => Some(Self::{v}),\n")
    out.append("            _ => None,\n        }\n    }\n}\n")
    return "".join(out)


def enum_variant(enum_name: str, value: str) -> str:
    return f"{enum_name}::{pascal(strip_ns(value))}"


def opt_str(v) -> str:
    return "None" if v is None else f"Some({rust_str(str(v))})"


def opt_u32(v) -> str:
    return "None" if v is None else f"Some({int(v)})"


def opt_i32(v) -> str:
    return "None" if v is None else f"Some({int(v)})"


def emit_meta(data: dict) -> str:
    reg_items = data["reg_items"]
    dump_items = data["dump"]["items"]
    assert len(reg_items) == len(dump_items) == 1686
    by_id: dict[int, dict] = {it["id"]: it for it in dump_items}
    official_names = data["official"]["items"]
    assert [strip_ns(n) for n in official_names] == [strip_ns(n) for _, n, _ in reg_items]
    names_set = {strip_ns(n) for _, n, _ in reg_items}

    out = [HEADER, "\n", GEN_ALLOW, "\n"]
    out.append("use super::enums::*;\n")
    out.append("use super::registry::{ItemKind, ITEM_COUNT};\n\n")
    out.append("""/// Food component facts (`minecraft:food`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FoodMeta {
    pub nutrition: u32,
    pub saturation: f32,
    pub can_always_eat: bool,
}

/// Consumable component facts (`minecraft:consumable`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ConsumableMeta {
    pub consume_seconds: f32,
    pub animation: ItemUseAnimation,
    pub sound: Option<&'static str>,
    pub has_consume_particles: bool,
    pub effect_count: u8,
}

/// Block predicate of a tool rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockSetMeta {
    Tag(BlockTag),
    Blocks(&'static [&'static str]),
}

/// One `Tool.Rule` entry (26.4.1 data-driven tool component).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ToolRuleMeta {
    pub blocks: BlockSetMeta,
    pub speed: Option<f32>,
    pub correct_for_drops: Option<bool>,
}

/// Tool component facts (`minecraft:tool`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ToolMeta {
    pub rules: &'static [ToolRuleMeta],
    pub default_mining_speed: f32,
    pub damage_per_block: u32,
    pub can_destroy_blocks_in_creative: bool,
}

/// Weapon component facts (`minecraft:weapon`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WeaponMeta {
    pub item_damage_per_attack: u32,
    pub disable_blocking_for_seconds: f32,
}

/// Allowed entity predicate of an equippable component.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntitySetMeta {
    Tag(EntityTypeTag),
    Entities(&'static [&'static str]),
}

/// Equippable component facts (`minecraft:equippable`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EquippableMeta {
    pub slot: EquipmentSlot,
    pub equip_sound: Option<&'static str>,
    pub asset_id: Option<&'static str>,
    pub camera_overlay: Option<&'static str>,
    pub allowed_entities: Option<EntitySetMeta>,
    pub dispensable: bool,
    pub swappable: bool,
    pub damage_on_hurt: bool,
    pub equip_on_interact: bool,
    pub can_be_sheared: bool,
    pub shearing_sound: Option<&'static str>,
}

/// One attribute modifier applied by an item by default.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AttributeModifierMeta {
    pub attribute: AttributeKind,
    pub id: &'static str,
    pub amount: f64,
    pub operation: AttributeOperation,
    pub slot: EquipmentSlotGroup,
    pub display: AttributeDisplayKind,
}

/// Armor values derived from default attribute modifiers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ArmorMeta {
    pub defense: f32,
    pub toughness: f32,
    pub knockback_resistance: f32,
}

/// Repair ingredient predicate (`minecraft:repairable`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepairableMeta {
    Tag(ItemTag),
    Items(&'static [ItemKind]),
}

/// Remaining item after use (`minecraft:use_remainder`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UseRemainderMeta {
    pub item: ItemKind,
    pub count: u16,
}

/// Shield-like blocking facts (`minecraft:blocks_attacks`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BlocksAttacksMeta {
    pub block_delay_seconds: f32,
    pub disable_cooldown_scale: f32,
    pub damage_reduction_count: u8,
}

/// Complete static facts for one item, all values sourced from 26.4.1 data.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ItemMeta {
    pub id: u16,
    pub class: ItemClass,
    pub stack_size: u16,
    pub max_damage: Option<u32>,
    pub rarity: Rarity,
    pub fire_resistant: bool,
    pub damage_resistant_tags: &'static [DamageTypeTag],
    pub food: Option<FoodMeta>,
    pub consumable: Option<ConsumableMeta>,
    pub tool: Option<ToolMeta>,
    pub weapon: Option<WeaponMeta>,
    pub equippable: Option<EquippableMeta>,
    pub equip_slot: Option<EquipmentSlot>,
    pub armor: Option<ArmorMeta>,
    pub attribute_modifiers: &'static [AttributeModifierMeta],
    pub fuel_ticks: Option<u32>,
    pub fuel_speed_multiplier: Option<f32>,
    pub block_state_id: Option<u32>,
    pub creative_tab: Option<CreativeTab>,
    pub repair_cost: Option<i32>,
    pub enchantability: Option<u16>,
    pub repairable: Option<RepairableMeta>,
    pub glider: bool,
    pub death_protection: bool,
    pub stored_enchantments: bool,
    pub enchantment_glint_override: Option<bool>,
    pub use_remainder: Option<UseRemainderMeta>,
    pub use_cooldown_seconds: Option<f32>,
    pub use_cooldown_group: Option<&'static str>,
    pub blocks_attacks: Option<BlocksAttacksMeta>,
    pub has_potion_contents: bool,
    pub instrument: Option<&'static str>,
    pub jukebox_song: Option<&'static str>,
    pub component_count: u8,
}

""")

    def tag_enum(enum_name: str, full: str) -> str:
        return enum_variant(enum_name, strip_ns(full))

    def block_set(v: dict) -> str:
        if "tag" in v:
            return f"BlockSetMeta::Tag({tag_enum('BlockTag', v['tag'])})"
        items = v.get("items", [])
        return "BlockSetMeta::Blocks(&[" + ", ".join(rust_str(strip_ns(x)) for x in items) + "])"

    def entity_set(v: dict) -> str:
        if "tag" in v:
            return f"EntitySetMeta::Tag({tag_enum('EntityTypeTag', v['tag'])})"
        items = v.get("items", [])
        return "EntitySetMeta::Entities(&[" + ", ".join(rust_str(strip_ns(x)) for x in items) + "])"

    out.append("pub static ITEM_META: [ItemMeta; ITEM_COUNT] = [\n")
    for i, full_name, _ in reg_items:
        it = by_id[i]
        assert it["name"] == full_name
        block_state = data["reg_items"][i][2]
        parts = []
        parts.append(f"id: {i}u16")
        parts.append(f"class: {enum_variant('ItemClass', it['class'])}")
        parts.append(f"stack_size: {int(it['stack_size'])}u16")
        parts.append(f"max_damage: {opt_u32(it.get('max_damage'))}")
        parts.append(f"rarity: {enum_variant('Rarity', it['rarity'])}")
        resistant = it.get("damage_resistant")
        resistant_tags: list[str] = []
        fire_resistant = False
        if resistant and "tag" in resistant:
            tag = strip_ns(resistant["tag"])
            resistant_tags.append(tag_enum("DamageTypeTag", resistant["tag"]))
            if tag == "is_fire":
                fire_resistant = True
        parts.append(f"fire_resistant: {'true' if fire_resistant else 'false'}")
        parts.append("damage_resistant_tags: &[" + ", ".join(resistant_tags) + "]")
        food = it.get("food")
        if food:
            parts.append(
                "food: Some(FoodMeta { nutrition: %d, saturation: %s, can_always_eat: %s })" % (
                    int(food["nutrition"]), fmt_f32(float(food["saturation"])),
                    "true" if food["can_always_eat"] else "false"))
        else:
            parts.append("food: None")
        cons = it.get("consumable")
        if cons:
            parts.append(
                "consumable: Some(ConsumableMeta { consume_seconds: %s, animation: %s, sound: %s, has_consume_particles: %s, effect_count: %d })" % (
                    fmt_f32(float(cons["consume_seconds"])),
                    enum_variant("ItemUseAnimation", cons["animation"]),
                    opt_str(cons.get("sound")),
                    "true" if cons["has_consume_particles"] else "false",
                    int(cons.get("effect_count", 0))))
        else:
            parts.append("consumable: None")
        tool = it.get("tool")
        if tool:
            rules = []
            for r in tool["rules"]:
                speed = r.get("speed")
                cfd = r.get("correct_for_drops")
                rules.append(
                    "ToolRuleMeta { blocks: %s, speed: %s, correct_for_drops: %s }" % (
                        block_set(r["blocks"]),
                        "None" if speed is None else f"Some({fmt_f32(float(speed))})",
                        "None" if cfd is None else ("Some(true)" if cfd else "Some(false)")))
            parts.append(
                "tool: Some(ToolMeta { rules: &[%s], default_mining_speed: %s, damage_per_block: %d, can_destroy_blocks_in_creative: %s })" % (
                    ", ".join(rules), fmt_f32(float(tool["default_mining_speed"])),
                    int(tool["damage_per_block"]),
                    "true" if tool["can_destroy_blocks_in_creative"] else "false"))
        else:
            parts.append("tool: None")
        weapon = it.get("weapon")
        if weapon:
            parts.append(
                "weapon: Some(WeaponMeta { item_damage_per_attack: %d, disable_blocking_for_seconds: %s })" % (
                    int(weapon["item_damage_per_attack"]),
                    fmt_f32(float(weapon["disable_blocking_for_seconds"]))))
        else:
            parts.append("weapon: None")
        eq = it.get("equippable")
        equip_slot = None
        if eq:
            equip_slot = eq["slot"]
            allowed = eq.get("allowed_entities")
            parts.append(
                "equippable: Some(EquippableMeta { slot: %s, equip_sound: %s, asset_id: %s, camera_overlay: %s, allowed_entities: %s, dispensable: %s, swappable: %s, damage_on_hurt: %s, equip_on_interact: %s, can_be_sheared: %s, shearing_sound: %s })" % (
                    enum_variant("EquipmentSlot", eq["slot"]),
                    opt_str(eq.get("equip_sound")),
                    opt_str(eq.get("asset_id")),
                    opt_str(eq.get("camera_overlay")),
                    "None" if not allowed else f"Some({entity_set(allowed)})",
                    "true" if eq["dispensable"] else "false",
                    "true" if eq["swappable"] else "false",
                    "true" if eq["damage_on_hurt"] else "false",
                    "true" if eq["equip_on_interact"] else "false",
                    "true" if eq["can_be_sheared"] else "false",
                    opt_str(eq.get("shearing_sound"))))
        else:
            parts.append("equippable: None")
        parts.append(f"equip_slot: {'None' if equip_slot is None else 'Some(' + enum_variant('EquipmentSlot', equip_slot) + ')'}")

        attrs = it.get("attribute_modifiers") or []
        attr_strs = []
        totals = {"armor": 0.0, "armor_toughness": 0.0, "knockback_resistance": 0.0}
        for a in attrs:
            attr_name = strip_ns(a["attribute"])
            if attr_name in totals:
                totals[attr_name] += float(a["amount"])
            attr_strs.append(
                "AttributeModifierMeta { attribute: %s, id: %s, amount: %s, operation: %s, slot: %s, display: %s }" % (
                    enum_variant("AttributeKind", attr_name),
                    rust_str(a["id"]),
                    fmt_f64(float(a["amount"])),
                    enum_variant("AttributeOperation", a["operation"]),
                    enum_variant("EquipmentSlotGroup", a["slot"]),
                    enum_variant("AttributeDisplayKind", a["display"])))
        parts.append("attribute_modifiers: &[" + ", ".join(attr_strs) + "]")
        if any(abs(v) > 0.0 for v in totals.values()):
            parts.append(
                "armor: Some(ArmorMeta { defense: %s, toughness: %s, knockback_resistance: %s })" % (
                    fmt_f32(totals["armor"]), fmt_f32(totals["armor_toughness"]),
                    fmt_f32(totals["knockback_resistance"])))
        else:
            parts.append("armor: None")
        fuel = it.get("cooking_fuel")
        if fuel:
            ticks = data["fuel_cache"][fuel["burn_key"]]
            speed = data["speed_cache"].get(fuel.get("speed_key"), 1.0)
            parts.append(f"fuel_ticks: Some({int(ticks)}u32)")
            parts.append(f"fuel_speed_multiplier: Some({fmt_f32(float(speed))})")
        else:
            parts.append("fuel_ticks: None")
            parts.append("fuel_speed_multiplier: None")
        parts.append("block_state_id: " + ("None" if block_state < 0 else f"Some({block_state}u32)"))
        parts.append("creative_tab: None")
        parts.append(f"repair_cost: {opt_i32(it.get('repair_cost'))}")
        en = it.get("enchantable")
        parts.append(f"enchantability: {'None' if en is None else 'Some(' + str(int(en)) + 'u16)'}")
        rep = it.get("repairable")
        if rep:
            if "tag" in rep:
                parts.append(f"repairable: Some(RepairableMeta::Tag({tag_enum('ItemTag', rep['tag'])}))")
            else:
                items = [enum_variant("ItemKind", x) for x in rep.get("items", []) if strip_ns(x) in names_set]
                parts.append("repairable: Some(RepairableMeta::Items(&[" + ", ".join(items) + "]))")
        else:
            parts.append("repairable: None")
        parts.append(f"glider: {'true' if it.get('glider') else 'false'}")
        parts.append(f"death_protection: {'true' if it.get('death_protection') else 'false'}")
        parts.append(f"stored_enchantments: {'true' if it.get('stored_enchantments') else 'false'}")
        glint = it.get("enchantment_glint_override")
        parts.append("enchantment_glint_override: " + ("None" if glint is None else ("Some(true)" if glint else "Some(false)")))
        rem = it.get("use_remainder")
        if rem:
            parts.append(
                "use_remainder: Some(UseRemainderMeta { item: %s, count: %du16 })" % (
                    enum_variant("ItemKind", rem["item"]), int(rem["count"])))
        else:
            parts.append("use_remainder: None")
        cd = it.get("use_cooldown")
        if cd:
            parts.append(f"use_cooldown_seconds: Some({fmt_f32(float(cd['seconds']))})")
            parts.append(f"use_cooldown_group: {opt_str(cd.get('group'))}")
        else:
            parts.append("use_cooldown_seconds: None")
            parts.append("use_cooldown_group: None")
        ba = it.get("blocks_attacks")
        if ba:
            parts.append(
                "blocks_attacks: Some(BlocksAttacksMeta { block_delay_seconds: %s, disable_cooldown_scale: %s, damage_reduction_count: %d })" % (
                    fmt_f32(float(ba["block_delay_seconds"])),
                    fmt_f32(float(ba["disable_cooldown_scale"])),
                    int(ba["damage_reduction_count"])))
        else:
            parts.append("blocks_attacks: None")
        parts.append(f"has_potion_contents: {'true' if it.get('potion_contents') else 'false'}")
        parts.append(f"instrument: {opt_str(it.get('instrument'))}")
        parts.append(f"jukebox_song: {opt_str(it.get('jukebox_song'))}")
        parts.append(f"component_count: {int(it.get('component_count', 0))}u8")
        out.append(f"    // {full_name}\n")
        out.append("    ItemMeta { " + ", ".join(parts) + " },\n")
    out.append("];\n\n")
    out.append("""/// Static facts for one item kind.
pub const fn meta(kind: ItemKind) -> ItemMeta {
    ITEM_META[kind as usize]
}

/// Static facts by raw registry ID.
pub const fn meta_by_id(id: u16) -> Option<ItemMeta> {
    match ItemKind::from_id(id) {
        Some(kind) => Some(meta(kind)),
        None => None,
    }
}

/// Furnace burn ticks for an item, if it has a `minecraft:cooking_fuel` component.
pub const fn fuel_ticks(kind: ItemKind) -> Option<u32> {
    meta(kind).fuel_ticks
}

impl ItemKind {
    pub const fn meta(self) -> ItemMeta {
        meta(self)
    }
}
""")
    return "".join(out)


def emit_generated_mod() -> str:
    return HEADER + "\n#![allow(clippy::large_const_arrays)]\n\n" + """/// Protocol 779 / Minecraft 26.4.1 generated data layer.
#[path = "779/registry.rs"]
pub mod registry;
#[path = "779/enums.rs"]
pub mod enums;
#[path = "779/components.rs"]
pub mod components;
#[path = "779/meta.rs"]
pub mod meta;

pub use components::*;
pub use enums::*;
pub use meta::*;
pub use registry::*;
"""


def load_all() -> dict:
    reg_items = load_registry_items()
    dump = run_item_dump()
    official = load_official(dump)
    with zipfile.ZipFile(JAR) as z:
        tags = {
            "block": load_tag_names(z, "block"),
            "item": load_tag_names(z, "item"),
            "damage_type": load_tag_names(z, "damage_type"),
            "entity_type": load_tag_names(z, "entity_type"),
        }
        enchantments = load_enchantments(z)
        fuel_cache: dict[str, int] = {}
        speed_cache: dict[str, float] = {}
        for item in dump["items"]:
            fuel = item.get("cooking_fuel")
            if fuel:
                bk = fuel.get("burn_key")
                sk = fuel.get("speed_key")
                if bk and bk not in fuel_cache:
                    val = provider_value(z, bk)
                    if not isinstance(val, int):
                        val = int(val)
                    fuel_cache[bk] = val
                if sk and sk not in speed_cache:
                    speed_cache[sk] = float(provider_value(z, sk))
    return dict(reg_items=reg_items, official=official, dump=dump, tags=tags,
                enchantments=enchantments, fuel_cache=fuel_cache, speed_cache=speed_cache)


def build_files() -> tuple[dict[str, str], dict]:
    data = load_all()
    files = {
        "mod.rs": emit_generated_mod(),
        "779/registry.rs": emit_registry(data["reg_items"]),
        "779/enums.rs": emit_enums(data),
        "779/components.rs": emit_component_types(data["official"]),
        "779/meta.rs": emit_meta(data),
    }
    return files, data


def analyze(data: dict) -> None:
    items = data["dump"]["items"]
    lines = [
        f"items={len(items)} block_states_linked={sum(1 for i in items if data['reg_items'][i['id']][2] >= 0)}",
        f"food={sum(1 for i in items if i.get('food'))} tool={sum(1 for i in items if i.get('tool'))} "
        f"weapon={sum(1 for i in items if i.get('weapon'))} equippable={sum(1 for i in items if i.get('equippable'))} "
        f"fuel={sum(1 for i in items if i.get('cooking_fuel'))}",
        f"attributes={len(data['official']['attributes'])} components={len(data['official']['data_component_type'])} "
        f"enchantments={len(data['enchantments'])}",
        f"tags: block={len(data['tags']['block'])} item={len(data['tags']['item'])} "
        f"damage_type={len(data['tags']['damage_type'])} entity_type={len(data['tags']['entity_type'])}",
    ]
    sys.stdout.write("\n".join(lines) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--apply", action="store_true", help="write src/generated/")
    mode.add_argument("--check", action="store_true", help="verify no drift")
    mode.add_argument("--analyze", action="store_true", help="print extracted facts")
    args = parser.parse_args()

    files, data = build_files()
    if args.analyze:
        analyze(data)
        return 0
    if args.apply:
        for rel, content in files.items():
            dest = OUT_DIR / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(content.encode("utf-8"))
        shutil.rmtree(CRATE / "tools" / "__pycache__", ignore_errors=True)
        sys.stdout.write(f"wrote {len(files)} generated files under {OUT_DIR}\n")
        return 0
    drift = []
    for rel, content in files.items():
        dest = OUT_DIR / rel
        if not dest.exists():
            drift.append(f"missing {rel}")
        elif dest.read_bytes() != content.encode("utf-8"):
            drift.append(f"drift {rel}")
    shutil.rmtree(CRATE / "tools" / "__pycache__", ignore_errors=True)
    if drift:
        sys.stderr.write("\n".join(drift) + "\n")
        return 1
    sys.stdout.write(f"ok: {len(files)} generated files match (protocol {PROTOCOL}, MC {GAME_VERSION})\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
