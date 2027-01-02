#!/usr/bin/env python3
"""Deterministic data extractor for `qexed_pathfinding` (MC 26.4.1 / protocol 779).

Usage:
    python crates/entity/qexed_pathfinding/tools/gen_pathfinding.py --apply
    python crates/entity/qexed_pathfinding/tools/gen_pathfinding.py --check

Read-only authoritative inputs (never modified):
    crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar
        - net/minecraft/world/level/pathfinder/PathType.<clinit> (malus + block tags)
        - net/minecraft/world/level/pathfinder/{PathFinder,WalkNodeEvaluator,Node,Target}.class
        - net/minecraft/world/entity/ai/goal/{Goal,Goal$Flag,GoalSelector,WrappedGoal}.class
        - net/minecraft/world/entity/ai/navigation/*.class
        - net/minecraft/world/entity/ai/attributes/Attributes.<clinit>
        - net/minecraft/world/entity/ai/attributes/DefaultAttributes.<clinit>
        - every mob class `createNavigation()` / `registerGoals()` / helper goal methods
        - every goal class constructor `setFlags(EnumSet<Goal$Flag>)`
    crates/status/qexed_play_world/data/779/entity_types.tsv (779 registry order)
    crates/entity/qexed_entity/tools/{classfile,vm}.py (read-only JVM helpers)

Output (`data/779/`):
    node_evaluator_rules.json  -- PathType table, constants, flags, rule provenance
    attributes.json            -- 40 vanilla attributes + navigation-relevant mob overrides
    mob_goals.json             -- per-mob navigation type, attributes, registerGoals priorities + flags

`--check` recomputes all three documents and verifies byte-for-byte equality with
the checked-in JSON files (no writes).
"""

from __future__ import annotations

import argparse
import json
import re
import struct
import sys
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True

CRATE = Path(__file__).resolve().parents[1]
ROOT = CRATE.parents[2]
ENTITY_TOOLS = ROOT / "crates/entity/qexed_entity/tools"
if str(ENTITY_TOOLS) not in sys.path:
    sys.path.insert(0, str(ENTITY_TOOLS))

from classfile import CP_CLASS, CP_DOUBLE, CP_FLOAT, CP_INTEGER, CP_STRING, JAR, ClassFile  # noqa: E402
from vm import Obj, decode_full, EntityVM  # noqa: E402

ENTITY_TSV = ROOT / "crates/status/qexed_play_world/data/779/entity_types.tsv"
OUT_DIR = CRATE / "data/779"

FLAG_ORDER = ["MOVE", "LOOK", "JUMP", "TARGET"]
GOAL_CATEGORIES = [
    "Wander",
    "LookAt",
    "MeleeAttack",
    "RangedAttack",
    "FollowOwner",
    "AvoidTarget",
    "Water",
    "TargetHurtBy",
    "TargetNearest",
    "Panic",
    "BreedTempt",
    "Custom",
]
GOAL_CLASS_CATEGORY: dict[str, str] = {}


def classify_goal(cls: str) -> str:
    if cls in GOAL_CLASS_CATEGORY:
        return GOAL_CLASS_CATEGORY[cls]
    simple = cls.split("$")[-1]
    if simple.endswith("TargetGoal") and ("HurtBy" in simple or "HurtTarget" in simple):
        return "TargetHurtBy"
    if "NearestAttackable" in simple or "LookForPlayer" in simple or "AttackPlayers" in simple:
        return "TargetNearest"
    if "Panic" in simple:
        return "Panic"
    if "Tempt" in simple or "Breed" in simple:
        return "BreedTempt"
    if "Avoid" in simple or "Flee" in simple or "Sun" in simple or "SeekShelter" in simple:
        return "AvoidTarget"
    if "Follow" in simple or "Caravan" in simple:
        return "FollowOwner"
    if (
        "Stroll" in simple
        or "Wander" in simple
        or "Patrol" in simple
        or "RandomMove" in simple
        or "RandomDirection" in simple
        or "Village" in simple
        or "RandomMovement" in simple
    ):
        return "Wander"
    if "LookAt" in simple or "LookAround" in simple or "LookGoal" in simple:
        return "LookAt"
    if (
        "Float" in simple
        or "Swim" in simple
        or "Water" in simple
        or "Liquid" in simple
        or "BreathAir" in simple
        or "Dive" in simple
    ):
        return "Water"
    if (
        "Bow" in simple
        or "Crossbow" in simple
        or "Ranged" in simple
        or "Spear" in simple
        or "Spell" in simple
        or "Shoot" in simple
    ):
        return "RangedAttack"
    if "Attack" in simple or "Pounce" in simple or "Charge" in simple or "Swell" in simple:
        return "MeleeAttack"
    return "Custom"
PATHFINDING_TAGS = [
    "avoid_in_air",
    "damage_cautious",
    "damaging",
    "drop_down",
    "leaves",
    "open",
    "powder_snow",
    "rails",
    "sticky",
]
EXTRA_BLOCK_TAGS = [
    "campfires",
    "climbable",
    "fences",
    "fire",
    "walls",
    "wooden_doors",
    "fence_gates",
    "trapdoors",
    "pressure_plates",
    "impermeable",
]
NAV_CLASSES = [
    "GroundPathNavigation",
    "WaterBoundPathNavigation",
    "AmphibiousPathNavigation",
    "FlyingPathNavigation",
    "WallClimberNavigation",
]
NAV_RELEVANT_ATTRS = ["movement_speed", "jump_strength", "step_height", "follow_range"]


def dump_json(doc: dict) -> str:
    return json.dumps(doc, indent=2, ensure_ascii=False, sort_keys=False) + "\n"


def field_constant_values(cf: ClassFile) -> dict[str, float | int | str]:
    """Read `ConstantValue` attributes of static final fields from a parsed class."""
    data = cf.data
    off = 8
    (cp_count,) = struct.unpack_from(">H", data, off)
    off += 2
    i = 1
    while i < cp_count:
        tag = data[off]
        off += 1
        if tag == 1:
            (n,) = struct.unpack_from(">H", data, off)
            off += 2 + n
        elif tag in (3, 4):
            off += 4
        elif tag in (5, 6):
            off += 8
            i += 1
        elif tag in (7, 8, 16, 19, 20):
            off += 2
        elif tag in (9, 10, 11, 12, 17, 18):
            off += 4
        elif tag == 15:
            off += 3
        else:
            raise ValueError(f"unknown cp tag {tag}")
        i += 1
    off += 4
    off += 2  # super_class
    (ifaces,) = struct.unpack_from(">H", data, off)
    off += 2 + 2 * ifaces
    (fields,) = struct.unpack_from(">H", data, off)
    off += 2
    out: dict[str, float | int | str] = {}
    for _ in range(fields):
        _, name_idx, _, ac = struct.unpack_from(">HHHH", data, off)
        off += 8
        name = cf.utf8(name_idx)
        for _ in range(ac):
            (an, ln) = struct.unpack_from(">HI", data, off)
            off += 6
            body = data[off : off + ln]
            off += ln
            if cf.utf8(an) == "ConstantValue":
                (ci,) = struct.unpack_from(">H", body, 0)
                e = cf.cp[ci]
                assert e is not None
                if e[0] == CP_FLOAT:
                    out[name] = struct.unpack(">f", e[1])[0]
                elif e[0] == CP_INTEGER:
                    out[name] = struct.unpack(">i", e[1])[0]
                elif e[0] == CP_DOUBLE:
                    out[name] = struct.unpack(">d", e[1])[0]
                elif e[0] == CP_STRING:
                    out[name] = cf.utf8(e[1])
    return out


def cf_of(z: zipfile.ZipFile, class_name: str) -> ClassFile | None:
    try:
        return ClassFile(z.read(class_name + ".class"))
    except KeyError:
        return None


def numeric_operand(cf: ClassFile, op: int, val: int) -> float | None:
    if op in (0x03, 0x04, 0x05, 0x06, 0x07, 0x08):  # iconst_m1..iconst_5
        return float(op - 0x03)
    if op in (0x0B, 0x0C, 0x0D):  # fconst_0..2
        return float(op - 0x0B)
    if op in (0x0E, 0x0F):  # dconst_0, dconst_1
        return float(op - 0x0E)
    if op in (0x10, 0x11):  # bipush, sipush (decode_full already decoded the signed int)
        return float(val)
    if op in (0x12, 0x13):  # ldc, ldc_w
        e = cf.cp[val]
        assert e is not None
        if e[0] == CP_INTEGER:
            return float(struct.unpack(">i", e[1])[0])
        if e[0] == CP_FLOAT:
            return float(struct.unpack(">f", e[1])[0])
        return None
    if op == 0x14:  # ldc2_w
        e = cf.cp[val]
        assert e is not None
        if e[0] == CP_DOUBLE:
            return float(struct.unpack(">d", e[1])[0])
    return None


def extract_path_types(z: zipfile.ZipFile) -> list[dict]:
    cf = cf_of(z, "net/minecraft/world/level/pathfinder/PathType")
    assert cf is not None
    code = cf.methods["<clinit>()V"]
    ins = decode_full(code)
    out: list[dict] = []
    name = ""
    malus = 0.0
    tag: str | None = None
    for _, (op, val) in sorted(ins.items()):
        if op in (0x12, 0x13):  # ldc / ldc_w
            e = cf.cp[val]
            if e is not None and e[0] == CP_STRING:
                s = cf.utf8(e[1])
                if re.fullmatch(r"[A-Z][A-Z0-9_]*", s):
                    name = s
                    tag = None
        num = numeric_operand(cf, op, val)
        if num is not None and op not in (0x10, 0x11) and name:
            malus = num
        if op == 0xB2:  # getstatic
            cls, field, _ = cf.member(val)
            if field.startswith("PATHFINDING_") or "TAGS" in field:
                tag = field
        if op == 0xB3:  # putstatic
            cls, field, _ = cf.member(val)
            if cls.endswith("/PathType") and field == name:
                out.append({"name": name, "ordinal": len(out), "malus": malus, "block_tag": tag})
                name = ""
                malus = 0.0
                tag = None
    assert len(out) == 27, f"expected 27 PathType entries, got {len(out)}"
    return out


def extract_block_tags(z: zipfile.ZipFile) -> dict[str, list[str]]:
    """Recursively expand official vanilla block tags to bare block names."""
    prefix = "data/minecraft/tags/block/"
    raw: dict[str, list[str]] = {}
    for n in z.namelist():
        if n.startswith(prefix) and n.endswith(".json"):
            tag = n[len(prefix) : -len(".json")]
            raw[tag] = [str(v) for v in json.loads(z.read(n).decode("utf-8")).get("values", [])]

    def expand(tag: str, stack: tuple[str, ...]) -> list[str]:
        if tag in stack:
            return []
        out: list[str] = []
        for v in raw.get(tag, []):
            if v.startswith("#"):
                child = v[1:].removeprefix("minecraft:")
                out.extend(expand(child, stack + (tag,)))
            else:
                bare = v.removeprefix("minecraft:")
                if "pathfinding" not in bare and "/" not in bare:
                    out.append(bare)
        return sorted(set(out))

    requested = [f"pathfinding/{t}" for t in PATHFINDING_TAGS] + EXTRA_BLOCK_TAGS
    return {t: expand(t, ()) for t in requested}


def extract_node_evaluator_rules(z: zipfile.ZipFile) -> dict:
    path_types = extract_path_types(z)
    finder = cf_of(z, "net/minecraft/world/level/pathfinder/PathFinder")
    walk = cf_of(z, "net/minecraft/world/level/pathfinder/WalkNodeEvaluator")
    nav = cf_of(z, "net/minecraft/world/entity/ai/navigation/PathNavigation")
    goal_flag = cf_of(z, "net/minecraft/world/entity/ai/goal/Goal$Flag")
    assert finder and walk and nav and goal_flag
    pf_const = field_constant_values(finder)
    walk_const = field_constant_values(walk)
    nav_const = field_constant_values(nav)
    flags = [f for f, _ in field_constant_values(goal_flag).items() if f.isupper() and f in FLAG_ORDER]
    if not flags:
        # Goal$Flag enum constants have no ConstantValue attribute; read <clinit> putstatic order.
        for _, (op, val) in sorted(decode_full(goal_flag.methods["<clinit>()V"]).items()):
            if op == 0xB3:
                _, field, _ = goal_flag.member(val)
                if field in FLAG_ORDER:
                    flags.append(field)
    assert flags == FLAG_ORDER, f"unexpected Goal$Flag order: {flags}"
    return {
        "protocol": 779,
        "game_version": "26.4.1",
        "source": "joined-26.4.1.jar (net.minecraft.world.level.pathfinder + ai.goal + ai.navigation)",
        "path_types": path_types,
        "constants": {
            "path_finder_fudging": float(pf_const["FUDGING"]),
            "walk_default_mob_jump_height": float(walk_const["DEFAULT_MOB_JUMP_HEIGHT"]),
            "walk_space_between_wall_posts": float(walk_const["SPACE_BETWEEN_WALL_POSTS"]),
            "path_navigation_max_time_recompute": int(nav_const["MAX_TIME_RECOMPUTE"]),
            "path_navigation_stuck_check_interval": int(nav_const["STUCK_CHECK_INTERVAL"]),
            "path_navigation_stuck_threshold_distance_factor": float(
                nav_const["STUCK_THRESHOLD_DISTANCE_FACTOR"]
            ),
        },
        "goal_flags": flags,
        "block_tags": extract_block_tags(z),
        "node_rules": {
            "start": "WalkNodeEvaluator.getStart: floor(getX()), floor(getY()+0.5) ... via getStartNode / canStartAt; AmphibiousNodeEvaluator uses AABB.minY+0.5 when in water; SwimNodeEvaluator uses AABB.min+0.5",
            "neighbor_walk": "4 horizontal directions then 4 diagonals via Direction.Plane.HORIZONTAL; diagonal requires both orthogonal neighbors non-null, non-closed, same-or-lower y and no WALKABLE_DOOR corner",
            "neighbor_swim": "6 axis directions then 4 horizontal diagonals when both orthogonal neighbors have costMalus >= 0",
            "neighbor_amphibious": "WalkNodeEvaluator.getNeighbors plus vertical UP/DOWN nodes of type WATER; shallow-swimming penalty +1 for WATER nodes below seaLevel-10 when prefersShallowSwimming",
            "accepted_node": "floorLevel(next) - floorLevel(current) <= max(1.125, maxUpStep); malus >= 0; WALKABLE or (amphibious && WATER) returned immediately",
            "partial_collision": "FENCE / DOOR_WOOD_CLOSED / DOOR_IRON_CLOSED require canReachWithoutCollision swept AABB check",
            "floor_level": "below.y + (below.collisionShape.isEmpty() ? 0 : below.collisionShape.max(Axis.Y)); canFloat/amphibious floatable fluid yields y + 0.5",
            "path_type_state": "PathType tag order -> fluid LAVA -> isBurningBlock -> DoorBlock -> FENCES/WALLS/closed FenceGate -> !isPathfindable(LAND) -> WATER -> OPEN",
            "path_type_at_pos": "y <= minY+1 && type==OPEN -> OPEN; else block below maps DAMAGING/FIRE/STICKY/ON_TOP_OF_POWDER_SNOW/DAMAGE_CAUTIOUS/ON_TOP_OF_DROP_DOWN; else checkNeighbourBlocks(3x3x3) for DAMAGING/FIRE|LAVA/WATER/DAMAGE_CAUTIOUS",
            "astar": "openSet BinaryHeap by f; start.h=bestH(start), neighbor.h=bestH(neighbor)*FUDGING(1.5); g=parent.g+distance(parent,neighbor)+neighbor.costMalus; distance=Euclidean 3D; stop when all targets reached within manhattan<=reachRange or visited > maxVisitedNodes*maxDistance",
            "target_selection": "reached targets: min path length (tie -> min distToTarget); unreached: min distToTarget then min path length",
        },
    }


def class_chain(z: zipfile.ZipFile, cls: str) -> list[str]:
    out: list[str] = []
    cur = cls
    seen: set[str] = set()
    while cur and cur not in seen and cur != "java/lang/Object":
        seen.add(cur)
        out.append(cur)
        cf = cf_of(z, cur)
        cur = cf.super_name if cf else None
    return out


def detect_navigation(z: zipfile.ZipFile, chain: list[str]) -> dict:
    navigation = "GroundPathNavigation"
    for cls in chain:
        cf = cf_of(z, cls)
        if cf is None:
            continue
        for key, code in cf.methods.items():
            if not key.startswith("createNavigation("):
                continue
            for _, (op, val) in sorted(decode_full(code).items()):
                if op == 0xBB:  # new
                    e = cf.cp[val]
                    assert e is not None
                    cname = cf.utf8(e[1]).split("/")[-1]
                    if cname in NAV_CLASSES:
                        navigation = cname
                if navigation != "GroundPathNavigation":
                    return {"class": navigation, "can_navigate_ground": navigation != "WaterBoundPathNavigation"}
    return {"class": navigation, "can_navigate_ground": navigation != "WaterBoundPathNavigation"}


def goal_flags_for_class(z: zipfile.ZipFile, goal_class: str, cache: dict[str, list[str]]) -> list[str]:
    if goal_class in cache:
        return cache[goal_class]
    found: list[str] = []
    for cls in class_chain(z, goal_class):
        cf = cf_of(z, cls)
        if cf is None:
            continue
        for key, code in cf.methods.items():
            if not key.startswith("<init>"):
                continue
            pending_flags: list[str] = []
            enum_set: list[str] | None = None
            for _, (op, val) in sorted(decode_full(code).items()):
                if op == 0xB2:  # getstatic
                    owner, field, _ = cf.member(val)
                    if owner.endswith("/Goal$Flag") and field in FLAG_ORDER:
                        pending_flags.append(field)
                elif op == 0xB8:  # invokestatic
                    owner, method, _ = cf.member(val)
                    if owner == "java/util/EnumSet" and method in ("of", "allOf", "range", "copyOf"):
                        enum_set = list(FLAG_ORDER) if method == "allOf" else pending_flags
                        pending_flags = []
                elif op == 0xB6:  # invokevirtual
                    owner, method, _ = cf.member(val)
                    if method == "setFlags" and enum_set is not None:
                        for f in enum_set:
                            if f not in found:
                                found.append(f)
                        enum_set = None
            if found:
                break
        if found:
            break
    found = [f for f in FLAG_ORDER if f in found]
    cache[goal_class] = found
    return found


def default_attr_map(vm: EntityVM) -> dict[str, dict[str, float]]:
    suppliers = vm.get_static("net/minecraft/world/entity/ai/attributes/DefaultAttributes", "SUPPLIERS")
    assert isinstance(suppliers, Obj)
    entries = suppliers.fields["entries"]
    assert isinstance(entries, dict)
    out: dict[str, dict[str, float]] = {}
    for name, supplier in entries.items():
        assert isinstance(supplier, Obj)
        out[name] = {k: float(v) for k, v in supplier.fields.get("entries", {}).items()}
    return out


def extract_mob_goals(z: zipfile.ZipFile, entities: list[tuple[int, str]], vm: EntityVM) -> dict:
    flag_cache: dict[str, list[str]] = {}
    defaults = default_attr_map(vm)
    rows: list[dict] = []
    for _, name in entities:
        et = vm.entity_types.get(name)
        if et is None:
            continue
        cls = str(et.fields.get("factory_class", ""))
        if not cls:
            continue
        chain = class_chain(z, cls)
        if "net/minecraft/world/entity/Mob" not in chain:
            continue
        nav = detect_navigation(z, chain)
        attrs_raw = defaults.get(name, {})
        attrs = {k: float(attrs_raw[k]) for k in NAV_RELEVANT_ATTRS if k in attrs_raw}
        goals: list[dict] = []
        seen: set[tuple] = set()
        # Walk derived -> base so subclass overrides register earlier in the table.
        for owner_cls in chain:
            cf = cf_of(z, owner_cls)
            if cf is None:
                continue
            for key, code in cf.methods.items():
                if "Goal" not in key and key != "<init>()V":
                    continue
                ins = sorted(decode_full(code).items())
                last_selector = ""
                pending_priority = -1
                pending_new = ""
                for idx, (_, (op, val)) in enumerate(ins):
                    if op in (0xB2, 0xB4):  # getstatic / getfield
                        _, field, _ = cf.member(val)
                        if field in ("goalSelector", "targetSelector"):
                            last_selector = field
                    elif op == 0xBB:  # new GoalClass -- priority is the immediately preceding int push
                        e = cf.cp[val]
                        assert e is not None
                        cname = cf.utf8(e[1])
                        if "/ai/goal/" in cname or "Goal" in cname.split("/")[-1]:
                            pending_new = cname
                            pending_priority = -1
                            for back_off, (back_op, back_val) in reversed(ins[:idx]):
                                if back_op in (0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x10, 0x11):
                                    num = numeric_operand(cf, back_op, back_val)
                                    if num is not None and 0 <= num <= 100:
                                        pending_priority = int(num)
                                    break
                                if back_op in (0xBB, 0xB6, 0xB7, 0xB8, 0xB4, 0xB2):
                                    break
                    elif op == 0xB6:  # invokevirtual
                        mcls, method, _ = cf.member(val)
                        if method == "addGoal" and mcls.endswith("/GoalSelector"):
                            goal_class = pending_new
                            rec = {
                                "priority": pending_priority,
                                "selector": last_selector,
                                "goal_class": goal_class.split("/")[-1] if goal_class else "",
                                "goal_owner": goal_class,
                                "category": classify_goal(goal_class) if goal_class else "Custom",
                                "flags": goal_flags_for_class(z, goal_class, flag_cache) if goal_class else [],
                                "source_class": owner_cls.split("/")[-1],
                                "source_method": key.split("(")[0],
                            }
                            sig = (rec["priority"], rec["selector"], rec["goal_owner"])
                            if sig not in seen and rec["selector"] and rec["priority"] >= 0:
                                seen.add(sig)
                                goals.append(rec)
                            pending_priority = -1
                            pending_new = ""
        goals.sort(key=lambda g: (g["priority"], g["selector"], g["goal_class"]))
        rows.append({
            "name": name,
            "class": cls,
            "navigation": nav,
            "attributes": attrs,
            "goals": goals,
        })
    return {
        "protocol": 779,
        "game_version": "26.4.1",
        "source": "joined-26.4.1.jar (DefaultAttributes + mob createNavigation/registerGoals + Goal.<init> setFlags)",
        "note": "Goals are collected across each mob's class hierarchy (derived -> base), including targetSelector goals. Only statically decodable GoalSelector.addGoal(priority, new Goal(...)) registrations and EnumSet<Goal$Flag> flags are represented.",
        "mobs": rows,
    }


def extract_attributes(vm: EntityVM) -> dict:
    attrs = []
    for a in vm.attribute_order:
        f = vm.attributes[a].fields
        attrs.append({
            "name": a,
            "default": float(f["default"]),
            "min": float(f["min"]),
            "max": float(f["max"]),
            "syncable": bool(f.get("syncable", True)),
            "description_id": f.get("description_id", "attribute.name." + a),
        })
    assert len(attrs) == 40, f"expected 40 attributes, got {len(attrs)}"
    overrides = []
    for name, raw in sorted(default_attr_map(vm).items()):
        subset = {k: float(raw[k]) for k in NAV_RELEVANT_ATTRS if k in raw}
        if subset:
            overrides.append({"entity": name, "attributes": subset})
    return {
        "protocol": 779,
        "game_version": "26.4.1",
        "source": "joined-26.4.1.jar (Attributes.<clinit>, DefaultAttributes.<clinit>)",
        "attributes": attrs,
        "navigation_attribute_overrides": overrides,
    }


def pascal(s: str) -> str:
    return "".join(part[:1].upper() + part[1:].lower() for part in s.split("_"))


def rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def emit_rust_tables(docs: dict[str, dict]) -> str:
    ne = docs["node_evaluator_rules.json"]
    at = docs["attributes.json"]
    mg = docs["mob_goals.json"]
    c = ne["constants"]
    flag_bits = {f: 1 << i for i, f in enumerate(FLAG_ORDER)}
    out = [
        "// GENERATED FILE — DO NOT EDIT.",
        "// Regenerate with: python crates/entity/qexed_pathfinding/tools/gen_pathfinding.py --apply",
        "// Sources: joined-26.4.1.jar (protocol 779) + data/779/*.json.",
        "",
        "#![allow(clippy::large_const_arrays, clippy::approx_constant, clippy::excessive_precision)]",
        "",
        "use crate::{GoalCategory, GoalSelectorKind, NavigationKind, PathType};",
        "",
        "/// `PathType` enum declaration order in 26.4.1 `PathType.<clinit>`.",
        "pub const PATH_TYPE_NAMES: [&str; 27] = [",
    ]
    for p in ne["path_types"]:
        out.append(f"    {rust_str(p['name'])}, // ordinal {p['ordinal']}")
    out.append("];")
    out.append("")
    out.append("/// Malus of each `PathType` (-1.0 = impassable).")
    out.append("pub const PATH_TYPE_MALUS: [f32; 27] = [")
    out.append("    " + ", ".join(f"{p['malus']:.1f}" for p in ne["path_types"]) + ",")
    out.append("];")
    out.append("")
    out.append("/// Vanilla `BlockTags` used by `PathType.isForState` (in declaration order).")
    out.append("pub const PATH_TYPE_TAGS: [Option<&str>; 27] = [")
    for p in ne["path_types"]:
        out.append(f"    {('Some(' + rust_str(p['block_tag']) + ')') if p['block_tag'] else 'None'},")
    out.append("];")
    out.append("")
    out.append("/// `PathFinder.FUDGING` (heuristic multiplier for expanded nodes).")
    out.append(f"pub const FUDGING: f32 = {c['path_finder_fudging']:.1f};")
    out.append("/// `WalkNodeEvaluator.DEFAULT_MOB_JUMP_HEIGHT`.")
    out.append(f"pub const DEFAULT_MOB_JUMP_HEIGHT: f64 = {c['walk_default_mob_jump_height']:.3f};")
    out.append("/// `WalkNodeEvaluator.SPACE_BETWEEN_WALL_POSTS`.")
    out.append(f"pub const SPACE_BETWEEN_WALL_POSTS: f64 = {c['walk_space_between_wall_posts']:.1f};")
    out.append("/// `PathNavigation.MAX_TIME_RECOMPUTE`.")
    out.append(f"pub const MAX_TIME_RECOMPUTE: i32 = {c['path_navigation_max_time_recompute']};")
    out.append("/// `PathNavigation.STUCK_CHECK_INTERVAL`.")
    out.append(f"pub const STUCK_CHECK_INTERVAL: i32 = {c['path_navigation_stuck_check_interval']};")
    out.append("/// `PathNavigation.STUCK_THRESHOLD_DISTANCE_FACTOR`.")
    out.append(f"pub const STUCK_THRESHOLD_DISTANCE_FACTOR: f32 = {c['path_navigation_stuck_threshold_distance_factor']:.2f};")
    out.append("")
    out.append("/// `Goal$Flag` declaration order in 26.4.1 (no UNOBSTRUCTED flag).")
    out.append(f"pub const GOAL_FLAG_ORDER: [&str; {len(ne['goal_flags'])}] = [")
    out.append("    " + ", ".join(rust_str(f) for f in ne["goal_flags"]) + ",")
    out.append("];")
    out.append("")
    out.append("/// Expanded vanilla block tags (bare block names) from `joined-26.4.1.jar`.")
    out.append("pub const BLOCK_TAGS: &[(&str, &[&str])] = &[")
    for tag, members in ne["block_tags"].items():
        out.append(f"    ({rust_str(tag)}, &[" + ", ".join(rust_str(m) for m in members) + "]),")
    out.append("];")
    out.append("")
    out.append("/// Member block names of an expanded vanilla block tag.")
    out.append("pub const fn block_tag_members(tag: &str) -> &'static [&'static str] {")
    out.append("    let mut i = 0;")
    out.append("    while i < BLOCK_TAGS.len() {")
    out.append("        if eq_str(BLOCK_TAGS[i].0, tag) { return BLOCK_TAGS[i].1; }")
    out.append("        i += 1;")
    out.append("    }")
    out.append("    &[]")
    out.append("}")
    out.append("")
    out.append("pub const fn eq_str(a: &str, b: &str) -> bool {")
    out.append("    let a = a.as_bytes(); let b = b.as_bytes();")
    out.append("    if a.len() != b.len() { return false; }")
    out.append("    let mut i = 0;")
    out.append("    while i < a.len() { if a[i] != b[i] { return false; } i += 1; }")
    out.append("    true")
    out.append("}")
    out.append("")
    out.append("/// 26.4.1 `Attributes.<clinit>`: (name, default, min, max, syncable).")
    out.append(f"pub const ATTRIBUTE_DEFAULTS: [(&str, f64, f64, f64, bool); {len(at['attributes'])}] = [")
    for a in at["attributes"]:
        out.append(
            f"    ({rust_str(a['name'])}, {a['default']:.17e}, {a['min']:.17e}, "
            f"{a['max']:.17e}, {'true' if a['syncable'] else 'false'}),"
        )
    out.append("];")
    out.append("")
    out.append("/// Per-mob navigation kind, movement-relevant attributes and goal slice.")
    out.append("#[derive(Clone, Copy, PartialEq, Debug)]")
    out.append("pub struct MobProfile {")
    out.append("    pub name: &'static str,")
    out.append("    pub navigation: NavigationKind,")
    out.append("    pub movement_speed: f64,")
    out.append("    pub jump_strength: f64,")
    out.append("    pub step_height: f64,")
    out.append("    pub follow_range: f64,")
    out.append("    pub goal_start: u32,")
    out.append("    pub goal_end: u32,")
    out.append("}")
    out.append("")
    out.append("/// One statically decoded `GoalSelector.addGoal` registration.")
    out.append("#[derive(Clone, Copy, PartialEq, Debug)]")
    out.append("pub struct MobGoalRow {")
    out.append("    pub mob_index: u16,")
    out.append("    pub priority: u8,")
    out.append("    pub selector: GoalSelectorKind,")
    out.append("    pub category: GoalCategory,")
    out.append("    pub flags: u8,")
    out.append("    pub class_name: &'static str,")
    out.append("}")
    out.append("")
    out.append("/// `PathType` lookup by 26.4.1 enum ordinal.")
    out.append("pub const fn path_type_by_ordinal(ordinal: usize) -> PathType {")
    out.append("    match ordinal {")
    for p in ne["path_types"]:
        out.append(f"        {p['ordinal']} => PathType::{pascal(p['name'])},")
    out.append("        _ => PathType::Blocked,")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("pub const MOB_PROFILES: &[MobProfile] = &[")
    rows = mg["mobs"]
    goal_rows: list[str] = []
    for idx, m in enumerate(rows):
        a = m["attributes"]
        mov = a.get("movement_speed", 0.7)
        jump = a.get("jump_strength", 0.42)
        step = a.get("step_height", 0.6)
        follow = a.get("follow_range", 16.0)
        start = len(goal_rows)
        for g in m["goals"]:
            bits = 0
            for f in g["flags"]:
                bits |= flag_bits[f]
            goal_rows.append(
                "    MobGoalRow { "
                f"mob_index: {idx}, priority: {g['priority']}, "
                f"selector: GoalSelectorKind::{'Target' if g['selector'] == 'targetSelector' else 'Action'}, "
                f"category: GoalCategory::{g['category']}, "
                f"flags: {bits}, class_name: {rust_str(g['goal_class'])} }},"
            )
        end = len(goal_rows)
        nav = "NavigationKind::" + m["navigation"]["class"].removesuffix("Navigation").removesuffix("Path")
        out.append(
            f"    MobProfile {{ name: {rust_str(m['name'])}, navigation: {nav}, "
            f"movement_speed: {mov:.17e}, jump_strength: {jump:.17e}, "
            f"step_height: {step:.17e}, follow_range: {follow:.17e}, "
            f"goal_start: {start}, goal_end: {end} }},"
        )
    out.append("];")
    out.append("")
    out.append(f"pub const MOB_GOALS: [MobGoalRow; {len(goal_rows)}] = [")
    out.extend(goal_rows)
    out.append("];")
    return "\n".join(out) + "\n"


def build(z: zipfile.ZipFile) -> dict[str, dict]:
    entities = []
    for line in ENTITY_TSV.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        eid, name = line.split("\t")
        entities.append((int(eid), name.split(":")[-1]))
    vm = EntityVM(z)
    vm.run_clinit("net/minecraft/world/entity/EntityTypes")
    vm.run_clinit("net/minecraft/world/entity/ai/attributes/Attributes")
    vm.run_clinit("net/minecraft/world/entity/ai/attributes/DefaultAttributes")
    assert vm.entity_order == [n for _, n in entities], "entity_types.tsv order drift"
    return {
        "node_evaluator_rules.json": extract_node_evaluator_rules(z),
        "attributes.json": extract_attributes(vm),
        "mob_goals.json": extract_mob_goals(z, entities, vm),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate/verify qexed_pathfinding data tables")
    ap.add_argument("--apply", action="store_true", help="write generated JSON into data/779")
    ap.add_argument("--check", action="store_true", help="verify checked-in JSON matches extractor output")
    args = ap.parse_args()
    if args.apply == args.check:
        ap.error("exactly one of --apply or --check is required")
    with zipfile.ZipFile(JAR) as z:
        docs = build(z)
    if args.apply:
        OUT_DIR.mkdir(parents=True, exist_ok=True)
        for name, doc in docs.items():
            p = OUT_DIR / name
            p.write_text(dump_json(doc), encoding="utf-8", newline="\n")
        rs = CRATE / "src/generated/779/tables.rs"
        rs.parent.mkdir(parents=True, exist_ok=True)
        rs.write_text(emit_rust_tables(docs), encoding="utf-8", newline="\n")
        return 0
    drift = []
    for name, doc in docs.items():
        p = OUT_DIR / name
        want = dump_json(doc)
        if not p.exists() or p.read_text(encoding="utf-8") != want:
            drift.append(name)
    rs = CRATE / "src/generated/779/tables.rs"
    if not rs.exists() or rs.read_text(encoding="utf-8") != emit_rust_tables(docs):
        drift.append("src/generated/779/tables.rs")
    if drift:
        sys.stderr.write("DRIFT detected in: " + ", ".join(drift) + "\n")
        sys.stderr.write("Regenerate with: python crates/entity/qexed_pathfinding/tools/gen_pathfinding.py --apply\n")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
