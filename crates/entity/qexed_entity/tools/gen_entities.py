#!/usr/bin/env python3
"""Deterministic generator for the qexed_entity crate (protocol 779 / MC 26.4.1).

Usage:
    python crates/entity/qexed_entity/tools/gen_entities.py --apply
    python crates/entity/qexed_entity/tools/gen_entities.py --check
    python crates/entity/qexed_entity/tools/gen_entities.py --analyze

Authoritative read-only inputs:
    crates/status/qexed_play_world/data/779/entity_types.tsv   (779 entity registry order)
    crates/status/qexed_play_world/data/779/registry_779.gz     (779 block/item/biome snapshot)
    crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar
        - EntityTypes.<clinit>, EntityType$Builder, EntityDimensions, BlockTags/EntityTypeTags
        - Attributes.<clinit>, DefaultAttributes.<clinit>, every entity createAttributes()
        - data/minecraft/tags/entity_type/*.json
        - data/minecraft/damage_type/*.json + data/minecraft/tags/damage_type/*.json
    crates/status/qexed_translate/data/official/26.4.1.json     (entity name cross-check)
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

from classfile import GAME_VERSION, JAR, PROTOCOL, ClassFile  # noqa: E402
from vm import EntityVM, Obj  # noqa: E402

ROOT = Path(__file__).resolve().parents[4]
CRATE = Path(__file__).resolve().parents[1]
ENTITY_TSV = ROOT / "crates/status/qexed_play_world/data/779/entity_types.tsv"
OFFICIAL_JSON = ROOT / "crates/status/qexed_translate/data/official/26.4.1.json"
OUT_DIR = CRATE / "src/generated"

HEADER = (
    "// GENERATED FILE — DO NOT EDIT.\n"
    "// Regenerate with: python crates/entity/qexed_entity/tools/gen_entities.py --apply\n"
    f"// Sources: 779 entity registry + joined-{GAME_VERSION}.jar (protocol {PROTOCOL}).\n"
)
GEN_ALLOW = "#![allow(clippy::large_const_arrays, clippy::approx_constant, clippy::excessive_precision)]\n"

MOB_CATEGORY = {
    "MONSTER": "Monster",
    "CREATURE": "Creature",
    "AMBIENT": "Ambient",
    "AXOLOTLS": "Axolotls",
    "UNDERGROUND_WATER_CREATURE": "UndergroundWaterCreature",
    "WATER_CREATURE": "WaterCreature",
    "WATER_AMBIENT": "WaterAmbient",
    "MISC": "Misc",
}

SENTIMENT = {"POSITIVE": "Positive", "NEGATIVE": "Negative", "NEUTRAL": "Neutral"}
DAMAGE_SCALING = {
    "when_caused_by_living_non_player": "WhenCausedByLivingNonPlayer",
    "always": "Always",
}
DAMAGE_EFFECTS = {
    "burning": "Burning",
    "drowning": "Drowning",
    "freezing": "Freezing",
    "poking": "Poking",
    "thorns": "Thorns",
}
DEATH_MESSAGE_TYPE = {
    "fall_variants": "FallVariants",
    "intentional_game_design": "IntentionalGameDesign",
}

AI_FLAGS = [
    ("living", "AI_FLAG_LIVING", "is_living_kind"),
    ("mob", "AI_FLAG_MOB", "is_mob_kind"),
    ("hostile", "AI_FLAG_HOSTILE", "is_hostile_kind"),
    ("aggressive", "AI_FLAG_AGGRESSIVE", "is_aggressive_kind"),
    ("passive", "AI_FLAG_PASSIVE", "is_passive_kind"),
    ("aquatic", "AI_FLAG_AQUATIC", "is_aquatic_kind"),
    ("flying", "AI_FLAG_FLYING", "is_flying_kind"),
    ("projectile", "AI_FLAG_PROJECTILE", "is_projectile_kind"),
    ("minecart", "AI_FLAG_MINECART", "is_minecart_kind"),
    ("boat", "AI_FLAG_BOAT", "is_boat_kind"),
    ("item", "AI_FLAG_ITEM", "is_item_kind"),
    ("experience_orb", "AI_FLAG_EXPERIENCE_ORB", "is_experience_orb_kind"),
    ("display", "AI_FLAG_DISPLAY", "is_display_kind"),
    ("player", "AI_FLAG_PLAYER", "is_player_kind"),
    ("undead", "AI_FLAG_UNDEAD", "is_undead_kind"),
    ("arthropod", "AI_FLAG_ARTHROPOD", "is_arthropod_kind"),
    ("illager", "AI_FLAG_ILLAGER", "is_illager_kind"),
    ("raider", "AI_FLAG_RAIDER", "is_raider_kind"),
    ("tameable", "AI_FLAG_TAMEABLE", "is_tameable_kind"),
    ("mount", "AI_FLAG_MOUNT", "is_mount_kind"),
    ("fall_damage_immune", "AI_FLAG_FALL_DAMAGE_IMMUNE", "is_fall_damage_immune_kind"),
    ("burn_in_daylight", "AI_FLAG_BURN_IN_DAYLIGHT", "is_burn_in_daylight_kind"),
    ("boss", "AI_FLAG_BOSS", "is_boss_kind"),
    ("non_living", "AI_FLAG_NON_LIVING", "is_non_living_kind"),
]

FLYING_FALLBACK_IDS = {"bat", "breeze", "ender_dragon", "ghast", "phantom", "vex", "wither"}
BOSS_IDS = {"ender_dragon", "wither", "warden"}


def rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t") + '"'


def fmt_f32(v: float) -> str:
    target = struct.pack(">f", v)
    for digits in range(1, 10):
        s = f"{v:.{digits}g}"
        if struct.pack(">f", float(s)) == target:
            if "." not in s and "e" not in s and "E" not in s:
                s += ".0"
            if s == "-0.0":
                s = "0.0"
            return s
    s = f"{v:.9g}"
    return s if ("." in s or "e" in s or "E" in s) else s + ".0"


def fmt_f64(v: float) -> str:
    v = float(v)
    if v == int(v):
        return f"{int(v)}.0"
    s = repr(v)
    if "e" in s or "E" in s:
        return s
    return s


def pascal(name: str) -> str:
    return "".join(p[:1].upper() + p[1:] for p in name.split("_") if p)


def load_entities() -> list[tuple[int, str]]:
    items: list[tuple[int, str]] = []
    for line in ENTITY_TSV.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        p = line.split("\t")
        items.append((int(p[0]), p[1].removeprefix("minecraft:")))
    assert [i for i, _ in items] == list(range(len(items))), "entity registry ids must be contiguous"
    return items


def expand_tags(z: zipfile.ZipFile, prefix: str) -> dict[str, set[str]]:
    raw: dict[str, list[str]] = {}
    for n in sorted(z.namelist()):
        if not (n.startswith(prefix) and n.endswith(".json")):
            continue
        name = n[len(prefix):-len(".json")]
        data = json.loads(z.read(n).decode("utf-8"))
        vals = data.get("values", [])
        if isinstance(vals, dict):  # forge-style object, not expected in vanilla
            vals = list(vals)
        raw[name] = [v if isinstance(v, str) else v.get("id", "") for v in vals]

    resolved: dict[str, set[str]] = {}

    def resolve(name: str, seen: frozenset[str]) -> set[str]:
        if name in resolved:
            return resolved[name]
        if name in seen:
            return set()
        out: set[str] = set()
        for v in raw.get(name, []):
            if not isinstance(v, str):
                continue
            if v.startswith("#"):
                ref = v[1:].split(":")[-1]
                out |= resolve(ref, seen | {name})
            else:
                out.add(v.split(":")[-1])
        resolved[name] = out
        return out

    for name in raw:
        resolve(name, frozenset())
    return resolved


def extract(z: zipfile.ZipFile, entities: list[tuple[int, str]]) -> dict:
    vm = EntityVM(z)
    vm.run_clinit("net/minecraft/world/entity/EntityTypes")
    vm.run_clinit("net/minecraft/world/entity/ai/attributes/Attributes")
    vm.run_clinit("net/minecraft/world/entity/ai/attributes/DefaultAttributes")
    if vm.unknown:
        raise RuntimeError(f"VM unresolved calls: {vm.unknown[:10]}")

    names = [n for _, n in entities]
    assert vm.entity_order == names, "EntityTypes.<clinit> order differs from entity_types.tsv"

    official = json.loads(OFFICIAL_JSON.read_text(encoding="utf-8"))
    assert official["entities"] == names, "official entities list differs from 779 entity_types.tsv"

    attrs: list[dict] = []
    for name in vm.attribute_order:
        a = vm.attributes[name]
        f = a.fields
        sent = f.get("sentiment")
        sent_name = sent.name if hasattr(sent, "name") else "NEUTRAL"
        attrs.append({
            "name": name,
            "description_id": f.get("description_id", "attribute.name." + name),
            "default": float(f["default"]),
            "min": float(f["min"]),
            "max": float(f["max"]),
            "syncable": bool(f.get("syncable", True)),
            "sentiment": sent_name,
        })
    assert len(attrs) == 40, f"expected 40 attributes, got {len(attrs)}"

    attr_names = [a["name"] for a in attrs]
    suppliers_obj = vm.get_static("net/minecraft/world/entity/ai/attributes/DefaultAttributes", "SUPPLIERS")
    assert isinstance(suppliers_obj, Obj) and isinstance(suppliers_obj.fields.get("entries"), dict)
    raw_suppliers: dict[str, dict[str, float]] = {}
    for entity_name, supplier in suppliers_obj.fields["entries"].items():
        assert isinstance(supplier, Obj), f"missing attributes for {entity_name}"
        entries = supplier.fields.get("entries", {})
        clean = {k: float(v) for k, v in entries.items()}
        for k in clean:
            assert k in attr_names, f"unknown attribute {k} on {entity_name}"
        raw_suppliers[entity_name] = clean
    assert all("max_health" in v for v in raw_suppliers.values())

    entity_tags = expand_tags(z, "data/minecraft/tags/entity_type/")
    damage_tags = expand_tags(z, "data/minecraft/tags/damage_type/")

    damage_types: list[dict] = []
    dmg_prefix = "data/minecraft/damage_type/"
    for n in sorted(x for x in z.namelist() if x.startswith(dmg_prefix) and x.endswith(".json")):
        name = n[len(dmg_prefix):-len(".json")]
        d = json.loads(z.read(n).decode("utf-8"))
        damage_types.append({
            "name": name,
            "message_id": d["message_id"],
            "exhaustion": float(d["exhaustion"]),
            "scaling": d["scaling"],
            "effects": d.get("effects"),
            "death_message_type": d.get("death_message_type"),
        })
    assert len(damage_types) == 51, f"expected 51 damage types, got {len(damage_types)}"

    def class_chain(cls: str) -> list[str]:
        out: list[str] = []
        cur = cls
        seen: set[str] = set()
        while cur and cur not in seen and cur != "java/lang/Object":
            seen.add(cur)
            out.append(cur.split("/")[-1])
            c = vm.cf(cur)
            cur = c.super_name if c else None
        return out

    def class_has_marker(cls: str, marker: bytes) -> bool:
        try:
            return marker in z.read(cls + ".class")
        except KeyError:
            return False

    entity_rows: list[dict] = []
    for eid, name in entities:
        et = vm.entity_types[name]
        f = et.fields
        cls = f.get("factory_class", "")
        if name == "player":
            cls = "net/minecraft/world/entity/player/Player"
        assert cls, f"uncategorised entity class for {name}"
        chain = class_chain(cls)
        simple = set(chain)
        cat = f["category"]
        tags = {tag for tag, members in entity_tags.items() if name in members}
        attrs_map = raw_suppliers.get(name, {})
        dims = f["dimensions"].fields

        flying = (
            class_has_marker(cls, b"FlyingMoveControl")
            or class_has_marker(cls, b"FlyingPathNavigation")
            or name in FLYING_FALLBACK_IDS
        )
        hostile = cat == "MONSTER" or "Monster" in simple or "Enemy" in simple
        aggressive = hostile or "attack_damage" in attrs_map
        aquatic = (
            "aquatic" in tags
            or "WaterAnimal" in simple
            or cat in ("WATER_CREATURE", "WATER_AMBIENT", "UNDERGROUND_WATER_CREATURE", "AXOLOTLS")
        )
        flags = {
            "living": "LivingEntity" in simple,
            "mob": "Mob" in simple,
            "hostile": hostile,
            "aggressive": aggressive,
            "passive": ("Mob" in simple) and not aggressive and not hostile,
            "aquatic": aquatic,
            "flying": flying,
            "projectile": "Projectile" in simple,
            "minecart": "AbstractMinecart" in simple or "Minecart" in simple,
            "boat": "/vehicle/boat/" in cls,
            "item": "ItemEntity" in simple or name == "item",
            "experience_orb": "ExperienceOrb" in simple or name == "experience_orb",
            "display": "Display" in simple or cls.split("/")[-1].startswith("Display$"),
            "player": name == "player",
            "undead": "undead" in tags,
            "arthropod": "arthropod" in tags,
            "illager": "illager" in tags,
            "raider": "raiders" in tags,
            "tameable": "TamableAnimal" in simple,
            "mount": "can_equip_saddle" in tags or "can_float_while_ridden" in tags or "AbstractHorse" in simple,
            "fall_damage_immune": "fall_damage_immune" in tags,
            "burn_in_daylight": "burn_in_daylight" in tags,
            "boss": name in BOSS_IDS,
            "non_living": "LivingEntity" not in simple,
        }
        assert not (flags["player"] and flags["mob"])
        immune = f.get("immune_to")
        immune_id = immune.fields.get("id", "minecraft:default_immune_to") if isinstance(immune, Obj) else "minecraft:default_immune_to"
        if not immune_id.startswith("minecraft:"):
            immune_id = "minecraft:" + immune_id
        update_interval = int(f.get("update_interval", 1))
        entity_rows.append({
            "id": eid,
            "name": name,
            "kind": pascal(name),
            "class": cls,
            "chain": chain,
            "category": cat,
            "width": float(dims["width"]),
            "height": float(dims["height"]),
            "eye_height": float(dims["eye_height"]),
            "fixed_dimensions": bool(dims.get("fixed", False)),
            "fire_immune": bool(f.get("fire_immune", False)),
            "summonable": bool(f.get("summon", True)),
            "serialize": bool(f.get("serialize", True)),
            "can_spawn_far_from_player": bool(f.get("can_spawn_far_from_player", False)),
            "allowed_in_peaceful": bool(f.get("allowed_in_peaceful", True)),
            "track_deltas": bool(f.get("track_deltas", True)),
            "spawn_dimensions_scale": float(f.get("spawn_dimensions_scale", 1.0)),
            "client_tracking_range": int(f.get("client_tracking_range", 8)),
            "update_interval": update_interval,
            "has_update_interval": update_interval != 0x7FFFFFFF,
            "burns_in_daylight": flags["burn_in_daylight"],
            "immune_to": immune_id,
            "attributes": attrs_map,
            "max_health": float(attrs_map.get("max_health", 0.0)),
            "has_attributes": bool(attrs_map),
            "flags": flags,
            "tags": sorted(tags),
        })
    assert len(entity_rows) == 163
    return {
        "entities": entity_rows,
        "attributes": attrs,
        "attribute_order": attr_names,
        "damage_types": damage_types,
        "damage_tags": damage_tags,
        "entity_tags": entity_tags,
    }


def flags_value(row: dict) -> int:
    v = 0
    for bit, (key, _, _) in enumerate(AI_FLAGS):
        if row["flags"][key]:
            v |= 1 << bit
    return v


def emit_registry(data: dict) -> str:
    rows = data["entities"]
    out: list[str] = [HEADER, GEN_ALLOW]
    out.append("use super::attributes::AttributeKind;\n")
    out.append(f"pub const PROTOCOL_VERSION: u32 = {PROTOCOL};")
    out.append(f'pub const GAME_VERSION: &str = "{GAME_VERSION}";')
    out.append(f"pub const ENTITY_COUNT: usize = {len(rows)};")
    out.append("pub const NO_UPDATE_INTERVAL: u32 = 2_147_483_647;")
    out.append("")
    out.append("/// 779 entity registry names in network id order, without the `minecraft:` namespace.")
    out.append(f"pub const ENTITY_TYPE_NAMES: [&str; {len(rows)}] = [")
    line = "    "
    for i, r in enumerate(rows):
        piece = rust_str(r["name"]) + ","
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "    "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("];")
    out.append("")
    out.append("/// 779 entity registry keys (with `minecraft:` namespace) in network id order.")
    out.append(f"pub const ENTITY_TYPE_KEYS: [&str; {len(rows)}] = [")
    line = "    "
    for r in rows:
        piece = rust_str("minecraft:" + r["name"]) + ","
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "    "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("];")
    out.append("")

    out.append("/// 26.4.1 `MobCategory` enum values.")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum MobCategory {")
    for i, (raw, variant) in enumerate(MOB_CATEGORY.items()):
        out.append(f"    {variant} = {i},")
    out.append("}")
    out.append("impl MobCategory {")
    out.append("    pub const ALL: [MobCategory; 8] = [")
    out.append("        " + ", ".join(f"MobCategory::{v}" for v in MOB_CATEGORY.values()) + ",")
    out.append("    ];")
    out.append("    pub const fn name(self) -> &'static str {")
    out.append("        match self {")
    for raw, variant in MOB_CATEGORY.items():
        out.append(f'            MobCategory::{variant} => "{raw}",')
    out.append("        }")
    out.append("    }")
    out.append("    pub const fn is_water(self) -> bool {")
    out.append("        matches!(self, MobCategory::Axolotls | MobCategory::UndergroundWaterCreature | MobCategory::WaterCreature | MobCategory::WaterAmbient)")
    out.append("    }")
    out.append("}")
    out.append("")

    out.append("/// Strongly typed 26.4.1 entity registry kind (variant order == 779 network registry id).")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("#[repr(u16)]")
    out.append("pub enum EntityKind {")
    for r in rows:
        out.append(f"    {r['kind']} = {r['id']},")
    out.append("}")
    out.append("")
    out.append("/// Strongly typed 779 entity type registry id (`0..=162`).")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("pub struct EntityTypeId(u16);")
    out.append("")
    out.append("impl EntityKind {")
    out.append("    pub const ALL: [EntityKind; " + str(len(rows)) + "] = [")
    line = "        "
    for r in rows:
        piece = f"EntityKind::{r['kind']},"
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "        "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("    ];")
    out.append("    pub const fn id(self) -> u16 { self as u16 }")
    out.append("    pub const fn type_id(self) -> EntityTypeId { EntityTypeId::from_kind(self) }")
    out.append("    pub const fn name(self) -> &'static str { ENTITY_TYPE_NAMES[self as usize] }")
    out.append("    pub const fn key(self) -> &'static str { ENTITY_TYPE_KEYS[self as usize] }")
    out.append("    pub const fn meta(self) -> &'static EntityMeta { meta(self) }")
    out.append("    pub fn from_name(name: &str) -> Option<EntityKind> {")
    out.append("        let bare = name.strip_prefix(\"minecraft:\").unwrap_or(name);")
    out.append("        match bare {")
    for r in rows:
        out.append(f"            {rust_str(r['name'])} => Some(EntityKind::{r['kind']}),")
    out.append("            _ => None,")
    out.append("        }")
    out.append("    }")
    out.append("    pub const fn from_id(id: u16) -> Option<EntityKind> {")
    out.append("        match id {")
    for r in rows:
        out.append(f"            {r['id']} => Some(EntityKind::{r['kind']}),")
    out.append("            _ => None,")
    out.append("        }")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("impl EntityTypeId {")
    out.append("    pub const fn from_id(id: u16) -> Option<EntityTypeId> {")
    out.append("        if id < ENTITY_COUNT as u16 { Some(EntityTypeId(id)) } else { None }")
    out.append("    }")
    out.append("    pub const fn from_kind(kind: EntityKind) -> EntityTypeId { EntityTypeId(kind as u16) }")
    out.append("    pub const fn id(self) -> u16 { self.0 }")
    out.append("    pub const fn kind(self) -> EntityKind {")
    out.append("        match self.0 {")
    for r in rows:
        out.append(f"            {r['id']} => EntityKind::{r['kind']},")
    out.append("            _ => EntityKind::Player,")
    out.append("        }")
    out.append("    }")
    out.append("    pub const fn name(self) -> &'static str { self.kind().name() }")
    out.append("    pub const fn meta(self) -> &'static EntityMeta { meta(self.kind()) }")
    out.append("    pub fn from_name(name: &str) -> Option<EntityTypeId> {")
    out.append("        EntityKind::from_name(name).map(EntityTypeId::from_kind)")
    out.append("    }")
    out.append("}")
    out.append("impl From<EntityKind> for EntityTypeId {")
    out.append("    fn from(kind: EntityKind) -> EntityTypeId { EntityTypeId::from_kind(kind) }")
    out.append("}")
    out.append("impl TryFrom<u16> for EntityTypeId {")
    out.append("    type Error = u16;")
    out.append("    fn try_from(id: u16) -> Result<EntityTypeId, u16> { EntityTypeId::from_id(id).ok_or(id) }")
    out.append("}")
    out.append("impl From<EntityTypeId> for u16 {")
    out.append("    fn from(id: EntityTypeId) -> u16 { id.id() }")
    out.append("}")
    out.append("")
    out.append("/// Static facts for one 26.4.1 entity type. All values are generated from joined-26.4.1.jar.")
    out.append("#[derive(Clone, Copy, PartialEq, Debug)]")
    out.append("pub struct EntityMeta {")
    out.append("    pub kind: EntityKind,")
    out.append("    pub id: EntityTypeId,")
    out.append("    pub category: MobCategory,")
    out.append("    pub width: f32,")
    out.append("    pub height: f32,")
    out.append("    pub eye_height: f32,")
    out.append("    pub fixed_dimensions: bool,")
    out.append("    pub fire_immune: bool,")
    out.append("    pub summonable: bool,")
    out.append("    pub serialize: bool,")
    out.append("    pub can_spawn_far_from_player: bool,")
    out.append("    pub allowed_in_peaceful: bool,")
    out.append("    pub track_deltas: bool,")
    out.append("    pub spawn_dimensions_scale: f32,")
    out.append("    pub tracking_range: u8,")
    out.append("    pub client_tracking_range: u8,")
    out.append("    pub update_interval: u32,")
    out.append("    pub has_update_interval: bool,")
    out.append("    pub burns_in_daylight: bool,")
    out.append("    pub immune_to: &'static str,")
    out.append("    pub entity_class: &'static str,")
    out.append("    pub max_health: f64,")
    out.append("    pub has_attributes: bool,")
    out.append("    pub ai_flags: u32,")
    out.append("}")
    out.append("impl EntityMeta {")
    out.append("    pub const fn kind(&self) -> EntityKind { self.kind }")
    out.append("    pub const fn attributes(&self) -> &'static [(AttributeKind, f64)] { super::attributes::default_attribute_values(self.kind) }")
    out.append("    pub const fn name(&self) -> &'static str { self.kind.name() }")
    out.append("}")
    out.append("")
    out.append("pub const ENTITY_METAS: [EntityMeta; " + str(len(rows)) + "] = [")
    for r in rows:
        flag_val = flags_value(r)
        out.append("    EntityMeta {")
        out.append(f"        kind: EntityKind::{r['kind']},")
        out.append(f"        id: EntityTypeId::from_kind(EntityKind::{r['kind']}),")
        out.append(f"        category: MobCategory::{MOB_CATEGORY[r['category']]},")
        out.append(f"        width: {fmt_f32(r['width'])},")
        out.append(f"        height: {fmt_f32(r['height'])},")
        out.append(f"        eye_height: {fmt_f32(r['eye_height'])},")
        out.append(f"        fixed_dimensions: {str(r['fixed_dimensions']).lower()},")
        out.append(f"        fire_immune: {str(r['fire_immune']).lower()},")
        out.append(f"        summonable: {str(r['summonable']).lower()},")
        out.append(f"        serialize: {str(r['serialize']).lower()},")
        out.append(f"        can_spawn_far_from_player: {str(r['can_spawn_far_from_player']).lower()},")
        out.append(f"        allowed_in_peaceful: {str(r['allowed_in_peaceful']).lower()},")
        out.append(f"        track_deltas: {str(r['track_deltas']).lower()},")
        out.append(f"        spawn_dimensions_scale: {fmt_f32(r['spawn_dimensions_scale'])},")
        out.append(f"        tracking_range: {r['client_tracking_range']},")
        out.append(f"        client_tracking_range: {r['client_tracking_range']},")
        out.append(f"        update_interval: {r['update_interval']},")
        out.append(f"        has_update_interval: {str(r['has_update_interval']).lower()},")
        out.append(f"        burns_in_daylight: {str(r['burns_in_daylight']).lower()},")
        out.append(f"        immune_to: {rust_str(r['immune_to'])},")
        out.append(f"        entity_class: {rust_str(r['class'])},")
        out.append(f"        max_health: {fmt_f64(r['max_health'])},")
        out.append(f"        has_attributes: {str(r['has_attributes']).lower()},")
        out.append(f"        ai_flags: {flag_val},")
        out.append("    },")
    out.append("];")
    out.append("")
    out.append("/// O(1) static metadata lookup by kind.")
    out.append("pub const fn meta(kind: EntityKind) -> &'static EntityMeta {")
    out.append("    &ENTITY_METAS[kind as usize]")
    out.append("}")
    out.append("")
    out.append("/// O(1) static metadata lookup by strongly typed registry id.")
    out.append("pub const fn meta_by_id(id: EntityTypeId) -> &'static EntityMeta { meta(id.kind()) }")
    out.append("")
    out.append("/// O(1) static metadata lookup by numeric registry id, `None` when out of range.")
    out.append("pub const fn meta_for_id(id: u16) -> Option<&'static EntityMeta> {")
    out.append("    if id < ENTITY_COUNT as u16 { Some(&ENTITY_METAS[id as usize]) } else { None }")
    out.append("}")
    out.append("")
    return "\n".join(out)


def emit_attributes(data: dict) -> str:
    attrs = data["attributes"]
    rows = data["entities"]
    out: list[str] = [HEADER, GEN_ALLOW]
    out.append("use super::registry::EntityKind;\n")
    out.append(f"pub const ATTRIBUTE_COUNT: usize = {len(attrs)};")
    out.append("")
    out.append('#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]')
    out.append("#[repr(u8)]")
    out.append("pub enum AttributeSentiment { Positive = 0, Negative = 1, Neutral = 2 }")
    out.append("")
    out.append("/// Static metadata of a 26.4.1 attribute (`Attributes.<clinit>` + `RangedAttribute`).")
    out.append("#[derive(Clone, Copy, PartialEq, Debug)]")
    out.append("pub struct AttributeMeta {")
    out.append("    pub name: &'static str,")
    out.append("    pub description_id: &'static str,")
    out.append("    pub default: f64,")
    out.append("    pub min: f64,")
    out.append("    pub max: f64,")
    out.append("    pub syncable: bool,")
    out.append("    pub sentiment: AttributeSentiment,")
    out.append("}")
    out.append("")
    out.append("/// All 40 attributes registered by 26.4.1 `Attributes`.")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum AttributeKind {")
    for i, a in enumerate(attrs):
        out.append(f"    {pascal(a['name'])} = {i},")
    out.append("}")
    out.append("")
    out.append(f"pub const ATTRIBUTE_NAMES: [&str; {len(attrs)}] = [")
    line = "    "
    for a in attrs:
        piece = rust_str(a["name"]) + ","
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "    "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("];")
    out.append("")
    out.append("pub const ATTRIBUTE_METAS: [AttributeMeta; " + str(len(attrs)) + "] = [")
    for a in attrs:
        sent = SENTIMENT.get(a["sentiment"], "Neutral")
        out.append("    AttributeMeta {")
        out.append(f"        name: {rust_str(a['name'])},")
        out.append(f"        description_id: {rust_str(a['description_id'])},")
        out.append(f"        default: {fmt_f64(a['default'])},")
        out.append(f"        min: {fmt_f64(a['min'])},")
        out.append(f"        max: {fmt_f64(a['max'])},")
        out.append(f"        syncable: {str(a['syncable']).lower()},")
        out.append(f"        sentiment: AttributeSentiment::{sent},")
        out.append("    },")
    out.append("];")
    out.append("")
    out.append("impl AttributeKind {")
    out.append("    pub const ALL: [AttributeKind; " + str(len(attrs)) + "] = [")
    line = "        "
    for a in attrs:
        piece = f"AttributeKind::{pascal(a['name'])},"
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "        "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("    ];")
    out.append("    pub const fn id(self) -> u8 { self as u8 }")
    out.append("    pub const fn name(self) -> &'static str { ATTRIBUTE_NAMES[self as usize] }")
    out.append("    pub const fn meta(self) -> &'static AttributeMeta { &ATTRIBUTE_METAS[self as usize] }")
    out.append("    pub const fn default_value(self) -> f64 { self.meta().default }")
    out.append("    pub const fn min_value(self) -> f64 { self.meta().min }")
    out.append("    pub const fn max_value(self) -> f64 { self.meta().max }")
    out.append("    pub const fn syncable(self) -> bool { self.meta().syncable }")
    out.append("    pub const fn sentiment(self) -> AttributeSentiment { self.meta().sentiment }")
    out.append("    pub fn from_name(name: &str) -> Option<AttributeKind> {")
    out.append('        let bare = name.strip_prefix("minecraft:").unwrap_or(name);')
    out.append("        match bare {")
    for a in attrs:
        out.append(f"            {rust_str(a['name'])} => Some(AttributeKind::{pascal(a['name'])}),")
    out.append("            _ => None,")
    out.append("        }")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// Exact 26.4.1 `DefaultAttributes` base values for one living entity kind, keyed by AttributeKind.")
    out.append("pub const fn default_attribute_values(kind: EntityKind) -> &'static [(AttributeKind, f64)] {")
    out.append("    match kind {")
    for r in rows:
        if not r["attributes"]:
            continue
        entries = r["attributes"]
        order = {a["name"]: i for i, a in enumerate(attrs)}
        keys = sorted(entries, key=lambda k: order[k])
        out.append(f"        EntityKind::{r['kind']} => &[")
        line = "            "
        for k in keys:
            piece = f"(AttributeKind::{pascal(k)}, {fmt_f64(entries[k])}), "
            if len(line) + len(piece) > 110:
                out.append(line.rstrip())
                line = "            "
            line += piece
        if line.strip():
            out.append(line.rstrip())
        out.append("        ],")
    out.append("        _ => &[],")
    out.append("    }")
    out.append("}")
    out.append("")
    keys = sorted(data["attribute_order"])
    out.append("/// Sorted entity kinds that have a `DefaultAttributes` supplier.")
    out.append(f"pub const ATTRIBUTE_ENTITY_COUNT: usize = {sum(1 for r in rows if r['has_attributes'])};")
    out.append("")
    return "\n".join(out)


def emit_ai(data: dict) -> str:
    rows = data["entities"]
    out: list[str] = [HEADER, GEN_ALLOW]
    out.append("use super::registry::{EntityKind, meta};\n")
    out.append("/// AI / semantic classification bit flags stored in `EntityMeta::ai_flags`.")
    for bit, (key, const, _) in enumerate(AI_FLAGS):
        out.append(f"/// `{key}`")
        out.append(f"pub const {const}: u32 = 1 << {bit};")
    out.append("")
    out.append("/// Typed view over `EntityMeta::ai_flags`.")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]")
    out.append("pub struct AiFlags(pub u32);")
    out.append("impl AiFlags {")
    out.append("    pub const EMPTY: AiFlags = AiFlags(0);")
    out.append("    pub const ALL: [AiFlags; " + str(len(AI_FLAGS)) + "] = [")
    out.append("        " + ", ".join(f"AiFlags::{key.upper()}" for key, _, _ in AI_FLAGS) + ",")
    out.append("    ];")
    for key, const, _ in AI_FLAGS:
        out.append(f"    pub const {key.upper()}: AiFlags = AiFlags({const});")
    out.append("    pub const fn from_bits(bits: u32) -> AiFlags { AiFlags(bits) }")
    out.append("    pub const fn bits(self) -> u32 { self.0 }")
    out.append("    pub const fn contains(self, flag: u32) -> bool { (self.0 & flag) != 0 }")
    out.append("    pub const fn union(self, other: AiFlags) -> AiFlags { AiFlags(self.0 | other.0) }")
    out.append("    pub const fn intersects(self, other: AiFlags) -> bool { (self.0 & other.0) != 0 }")
    out.append("    pub const fn from_kind(kind: EntityKind) -> AiFlags { AiFlags(meta(kind).ai_flags) }")
    out.append("}")
    out.append("")
    out.append("impl EntityKind {")
    out.append("    pub const fn ai_flags(self) -> u32 { meta(self).ai_flags }")
    out.append("    pub const fn ai(self) -> AiFlags { AiFlags::from_kind(self) }")
    out.append("}")
    out.append("")
    out.append("/// Zero-cost data lookup of a kind's AI flag bitset.")
    out.append("pub const fn ai_flags(kind: EntityKind) -> u32 { meta(kind).ai_flags }")
    out.append("")
    for bit, (key, const, macro) in enumerate(AI_FLAGS):
        members = [r["kind"] for r in rows if r["flags"][key]]
        if not members:
            continue
        out.append(f"/// Compile-time check: entity kind has `{key}` metadata.")
        out.append("#[macro_export]")
        out.append(f"macro_rules! {macro} {{")
        out.append("    ($kind:expr) => {")
        out.append("        matches!($kind,")
        for i, m in enumerate(members):
            prefix = "            " if i == 0 else "            | "
            out.append(prefix + f"$crate::EntityKind::{m}")
        out.append("        )")
        out.append("    };")
        out.append("}")
        out.append("")
    return "\n".join(out)


def emit_damage(data: dict) -> str:
    types = data["damage_types"]
    dtags = data["damage_tags"]
    out: list[str] = [HEADER, GEN_ALLOW]
    out.append(f"pub const DAMAGE_TYPE_COUNT: usize = {len(types)};")
    out.append("")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum DamageScaling { WhenCausedByLivingNonPlayer = 0, Always = 1 }")
    out.append("impl DamageScaling {")
    out.append("    pub const fn name(self) -> &'static str {")
    out.append('        match self { DamageScaling::WhenCausedByLivingNonPlayer => "when_caused_by_living_non_player", DamageScaling::Always => "always" }')
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum DamageEffects { Burning = 0, Drowning = 1, Freezing = 2, Poking = 3, Thorns = 4 }")
    out.append("impl DamageEffects {")
    out.append("    pub const fn name(self) -> &'static str {")
    out.append('        match self { DamageEffects::Burning => "burning", DamageEffects::Drowning => "drowning", DamageEffects::Freezing => "freezing", DamageEffects::Poking => "poking", DamageEffects::Thorns => "thorns" }')
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum DeathMessageType { FallVariants = 0, IntentionalGameDesign = 1 }")
    out.append("impl DeathMessageType {")
    out.append("    pub const fn name(self) -> &'static str {")
    out.append('        match self { DeathMessageType::FallVariants => "fall_variants", DeathMessageType::IntentionalGameDesign => "intentional_game_design" }')
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// All 51 damage types present in 26.4.1 `data/minecraft/damage_type/*.json` (sorted by id).")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum DamageType {")
    for i, t in enumerate(types):
        out.append(f"    {pascal(t['name'])} = {i},")
    out.append("}")
    out.append("")
    out.append(f"pub const DAMAGE_TYPE_NAMES: [&str; {len(types)}] = [")
    line = "    "
    for t in types:
        piece = rust_str(t["name"]) + ","
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "    "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("];")
    out.append("")
    tag_names = sorted(dtags)
    out.append("/// Damage type tag bits stored in `DamageTypeMeta::tags`.")
    for bit, name in enumerate(tag_names):
        out.append(f"pub const DAMAGE_FLAG_{name.upper()}: u64 = 1u64 << {bit};")
    out.append("")
    out.append("/// Static metadata of a 26.4.1 damage type.")
    out.append("#[derive(Clone, Copy, PartialEq, Debug)]")
    out.append("pub struct DamageTypeMeta {")
    out.append("    pub name: &'static str,")
    out.append("    pub message_id: &'static str,")
    out.append("    pub exhaustion: f32,")
    out.append("    pub scaling: DamageScaling,")
    out.append("    pub effects: Option<DamageEffects>,")
    out.append("    pub death_message_type: Option<DeathMessageType>,")
    out.append("    pub tags: u64,")
    out.append("}")
    out.append("")
    tag_bits = {name: 1 << bit for bit, name in enumerate(tag_names)}
    out.append("pub const DAMAGE_TYPE_METAS: [DamageTypeMeta; " + str(len(types)) + "] = [")
    for t in types:
        flag = 0
        for tag, members in dtags.items():
            if t["name"] in members:
                flag |= tag_bits[tag]
        eff = f"Some(DamageEffects::{DAMAGE_EFFECTS[t['effects']]})" if t["effects"] else "None"
        dmt = f"Some(DeathMessageType::{DEATH_MESSAGE_TYPE[t['death_message_type']]})" if t["death_message_type"] else "None"
        out.append("    DamageTypeMeta {")
        out.append(f"        name: {rust_str(t['name'])},")
        out.append(f"        message_id: {rust_str(t['message_id'])},")
        out.append(f"        exhaustion: {fmt_f32(t['exhaustion'])},")
        out.append(f"        scaling: DamageScaling::{DAMAGE_SCALING[t['scaling']]},")
        out.append(f"        effects: {eff},")
        out.append(f"        death_message_type: {dmt},")
        out.append(f"        tags: {flag},")
        out.append("    },")
    out.append("];")
    out.append("")
    out.append("impl DamageType {")
    out.append("    pub const ALL: [DamageType; " + str(len(types)) + "] = [")
    line = "        "
    for t in types:
        piece = f"DamageType::{pascal(t['name'])},"
        if len(line) + len(piece) + 1 > 100:
            out.append(line.rstrip())
            line = "        "
        line += piece + " "
    if line.strip():
        out.append(line.rstrip())
    out.append("    ];")
    out.append("    pub const fn id(self) -> u8 { self as u8 }")
    out.append("    pub const fn name(self) -> &'static str { DAMAGE_TYPE_NAMES[self as usize] }")
    out.append("    pub const fn meta(self) -> &'static DamageTypeMeta { &DAMAGE_TYPE_METAS[self as usize] }")
    out.append("    pub const fn has_flag(self, flag: u64) -> bool { (self.meta().tags & flag) != 0 }")
    out.append("    pub fn from_name(name: &str) -> Option<DamageType> {")
    out.append('        let bare = name.strip_prefix("minecraft:").unwrap_or(name);')
    out.append("        match bare {")
    for t in types:
        out.append(f"            {rust_str(t['name'])} => Some(DamageType::{pascal(t['name'])}),")
    out.append("            _ => None,")
    out.append("        }")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// O(1) static metadata lookup by damage type.")
    out.append("pub const fn damage_meta(kind: DamageType) -> &'static DamageTypeMeta { kind.meta() }")
    out.append("")
    return "\n".join(out)


def emit_mod() -> str:
    out = [
        HEADER,
        "/// Protocol 779 / Minecraft 26.4.1 generated data layer.",
        '#[path = "779/registry.rs"] pub mod registry;',
        '#[path = "779/attributes.rs"] pub mod attributes;',
        '#[path = "779/ai.rs"] pub mod ai;',
        '#[path = "779/damage.rs"] pub mod damage;',
        "pub use attributes::*;",
        "pub use ai::*;",
        "pub use damage::*;",
        "pub use registry::*;",
        "",
    ]
    return "\n".join(out)


def build_files(data: dict) -> dict[Path, str]:
    files = {
        OUT_DIR / "mod.rs": emit_mod(),
        OUT_DIR / "779/registry.rs": emit_registry(data),
        OUT_DIR / "779/attributes.rs": emit_attributes(data),
        OUT_DIR / "779/ai.rs": emit_ai(data),
        OUT_DIR / "779/damage.rs": emit_damage(data),
    }
    return files


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate qexed_entity 779 static data tables")
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--apply", action="store_true", help="write src/generated/")
    g.add_argument("--check", action="store_true", help="verify generated files have no drift")
    g.add_argument("--analyze", action="store_true", help="print extracted summary")
    args = ap.parse_args()

    entities = load_entities()
    with zipfile.ZipFile(JAR) as z:
        data = extract(z, entities)

    if args.analyze:
        rows = data["entities"]
        living = sum(1 for r in rows if r["has_attributes"])
        unknown = [r["name"] for r in rows if not r["has_attributes"]]
        sys.stdout.write(f"entities={len(rows)} attributes={len(data['attributes'])} default_attribute_entities={living}\n")
        sys.stdout.write(f"damage_types={len(data['damage_types'])} damage_tags={len(data['damage_tags'])}\n")
        sys.stdout.write(f"no_default_attributes={len(unknown)}\n")
        sys.stdout.write("flags: " + ", ".join(f"{k}={sum(1 for r in rows if r['flags'][k])}" for k, _, _ in AI_FLAGS) + "\n")
        return 0

    files = build_files(data)
    if args.apply:
        for path, content in files.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            data_bytes = content.encode("utf-8")
            if not path.exists() or path.read_bytes() != data_bytes:
                path.write_bytes(data_bytes)
        sys.stdout.write(f"wrote {len(files)} generated files under {OUT_DIR.relative_to(ROOT)}\n")
        return 0

    drift: list[str] = []
    for path, content in files.items():
        if not path.exists():
            drift.append(f"missing: {path.relative_to(ROOT)}")
        elif path.read_bytes() != content.encode("utf-8"):
            drift.append(f"changed: {path.relative_to(ROOT)}")
    expected = {p.resolve() for p in files}
    for extra in sorted(OUT_DIR.rglob("*")):
        if extra.is_file() and extra.resolve() not in expected:
            drift.append(f"unexpected: {extra.relative_to(ROOT)}")
    if drift:
        for d in drift:
            sys.stdout.write(d + "\n")
        sys.stdout.write("generated data is out of date; run python crates/entity/qexed_entity/tools/gen_entities.py --apply\n")
        return 1
    sys.stdout.write("qexed_entity generated files are up to date\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
