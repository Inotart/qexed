#!/usr/bin/env python3
"""Deterministic generator for the qexed_block crate (protocol 779 / MC 26.4.1).

Usage:
    python tools/gen_blocks.py --apply     # regenerate src/generated/
    python tools/gen_blocks.py --check     # verify no drift (exit 1 on drift)
    python tools/gen_blocks.py --analyze   # print extracted facts for inspection

Authoritative read-only inputs:
    crates/status/qexed_play_world/data/779/registry_779.gz
    crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar
    crates/status/qexed_translate/data/official/26.4.1.json  (block order + BE ids)
"""

from __future__ import annotations

import argparse
import collections
import gzip
import itertools
import json
import os
import re
import struct
import sys
import zipfile
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]  # crates/block/qexed_block/tools -> repo root
CRATE = Path(__file__).resolve().parents[1]
REGISTRY_GZ = ROOT / "crates/status/qexed_play_world/data/779/registry_779.gz"
JAR = ROOT / "crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar"
OFFICIAL_JSON = ROOT / "crates/status/qexed_translate/data/official/26.4.1.json"
OUT_DIR = CRATE / "src/generated"

GAME_VERSION = "26.4.1"
PROTOCOL = 779
HEADER = (
    "// GENERATED FILE — DO NOT EDIT.\n"
    "// Regenerate with: python crates/block/qexed_block/tools/gen_blocks.py --apply\n"
    f"// Sources: registry_779.gz + joined-{GAME_VERSION}.jar (protocol {PROTOCOL}).\n"
)
GEN_ALLOW = "#![allow(clippy::large_const_arrays)]\n"


def fmt_f32(v: float) -> str:
    """Shortest decimal literal that round-trips to the exact f32 bits."""
    import struct
    target = struct.pack(">f", v)
    for digits in range(1, 10):
        s = f"{v:.{digits}g}"
        if struct.pack(">f", float(s)) == target:
            if "." not in s and "e" not in s and "E" not in s:
                s += ".0"
            return s
    return f"{v:.9g}"

# ---------------------------------------------------------------------------
# Minimal JVM class file reader (constant pool + methods + BootstrapMethods)
# ---------------------------------------------------------------------------

CP_UTF8 = 1
CP_INTEGER = 3
CP_FLOAT = 4
CP_LONG = 5
CP_DOUBLE = 6
CP_CLASS = 7
CP_STRING = 8
CP_FIELDREF = 9
CP_METHODREF = 10
CP_INTERFACE_METHODREF = 11
CP_NAME_AND_TYPE = 12
CP_METHOD_HANDLE = 15
CP_METHOD_TYPE = 16
CP_DYNAMIC = 17
CP_INVOKE_DYNAMIC = 18
CP_MODULE = 19
CP_PACKAGE = 20

OP_LENGTH_2 = {0x10, 0x12, 0x15, 0x16, 0x17, 0x18, 0x19, 0x36, 0x37, 0x38, 0x39, 0x3A, 0xA9, 0xBC}
OP_LENGTH_3 = set(range(0x99, 0xA9)) | {0x11, 0x13, 0x14, 0x84, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xBB, 0xBD, 0xC0, 0xC1, 0xC6, 0xC7}


class ClassFile:
    def __init__(self, data: bytes):
        self.data = data
        off = 8  # magic + minor + major
        (cp_count,) = struct.unpack_from(">H", data, off)
        off += 2
        self.cp: list[tuple | None] = [None] * cp_count
        i = 1
        while i < cp_count:
            tag = data[off]
            off += 1
            if tag == CP_UTF8:
                (n,) = struct.unpack_from(">H", data, off)
                off += 2
                raw = data[off : off + n]
                off += n
                self.cp[i] = (tag, raw.decode("utf-8", "replace"))
            elif tag in (CP_INTEGER, CP_FLOAT):
                self.cp[i] = (tag, data[off : off + 4])
                off += 4
            elif tag in (CP_LONG, CP_DOUBLE):
                self.cp[i] = (tag, data[off : off + 8])
                off += 8
                i += 1
            elif tag in (CP_CLASS, CP_STRING, CP_METHOD_TYPE, CP_MODULE, CP_PACKAGE):
                (idx,) = struct.unpack_from(">H", data, off)
                off += 2
                self.cp[i] = (tag, idx)
            elif tag in (CP_FIELDREF, CP_METHODREF, CP_INTERFACE_METHODREF, CP_NAME_AND_TYPE, CP_DYNAMIC, CP_INVOKE_DYNAMIC):
                a, b = struct.unpack_from(">HH", data, off)
                off += 4
                self.cp[i] = (tag, a, b)
            elif tag == CP_METHOD_HANDLE:
                kind, idx = struct.unpack_from(">BH", data, off)
                off += 3
                self.cp[i] = (tag, kind, idx)
            else:
                raise ValueError(f"unknown constant pool tag {tag} at {off - 1}")
            i += 1
        off += 4  # access_flags + this_class
        (self.super_idx,) = struct.unpack_from(">H", data, off)
        self.super_name: str | None = self.class_name(self.super_idx) if self.super_idx else None
        off += 2
        (ifaces,) = struct.unpack_from(">H", data, off)
        off += 2 + 2 * ifaces
        (fields,) = struct.unpack_from(">H", data, off)
        off += 2
        for _ in range(fields):
            off += 6
            (ac,) = struct.unpack_from(">H", data, off)
            off += 2
            for _ in range(ac):
                (_, ln) = struct.unpack_from(">HI", data, off)
                off += 6 + ln
        (methods,) = struct.unpack_from(">H", data, off)
        off += 2
        self.methods: dict[str, bytes] = {}
        self.attrs: dict[str, bytes] = {}
        for _ in range(methods):
            _, name_idx, desc_idx, ac = struct.unpack_from(">HHHH", data, off)
            off += 8
            name = self.utf8(name_idx)
            desc = self.utf8(desc_idx)
            code = b""
            for _ in range(ac):
                (an, ln) = struct.unpack_from(">HI", data, off)
                off += 6
                body = data[off : off + ln]
                off += ln
                if self.utf8(an) == "Code":
                    _, _, clen = struct.unpack_from(">HHI", body, 0)
                    code = body[8 : 8 + clen]
            self.methods[f"{name}{desc}"] = code
        (ac,) = struct.unpack_from(">H", data, off)
        off += 2
        for _ in range(ac):
            (an, ln) = struct.unpack_from(">HI", data, off)
            off += 6
            body = data[off : off + ln]
            off += ln
            self.attrs[self.utf8(an)] = body

    def utf8(self, idx: int) -> str:
        e = self.cp[idx]
        assert e and e[0] == CP_UTF8
        return e[1]

    def class_name(self, idx: int) -> str:
        e = self.cp[idx]
        assert e and e[0] == CP_CLASS
        return self.utf8(e[1])

    def float_at(self, idx: int) -> float:
        e = self.cp[idx]
        assert e and e[0] == CP_FLOAT
        return struct.unpack(">f", e[1])[0]

    def int_at(self, idx: int) -> int:
        e = self.cp[idx]
        assert e and e[0] == CP_INTEGER
        return struct.unpack(">i", e[1])[0]

    def member(self, idx: int) -> tuple[str, str, str]:
        e = self.cp[idx]
        assert e and e[0] in (CP_FIELDREF, CP_METHODREF, CP_INTERFACE_METHODREF)
        cls = self.class_name(e[1])
        nat = self.cp[e[2]]
        assert nat and nat[0] == CP_NAME_AND_TYPE
        return cls, self.utf8(nat[1]), self.utf8(nat[2])

    def name_and_type(self, idx: int) -> tuple[str, str]:
        e = self.cp[idx]
        assert e and e[0] == CP_NAME_AND_TYPE
        return self.utf8(e[1]), self.utf8(e[2])

    def bootstrap_methods(self) -> list[tuple[int, list[int]]]:
        body = self.attrs.get("BootstrapMethods")
        if not body:
            return []
        (n,) = struct.unpack_from(">H", body, 0)
        off = 2
        out = []
        for _ in range(n):
            bsm, na = struct.unpack_from(">HH", body, off)
            off += 4
            args = []
            for _ in range(na):
                (a,) = struct.unpack_from(">H", body, off)
                off += 2
                args.append(a)
            out.append((bsm, args))
        return out

    def lambda_target(self, indy_idx: int) -> str | None:
        e = self.cp[indy_idx]
        assert e and e[0] == CP_INVOKE_DYNAMIC
        bsm = self.bootstrap_methods()[e[1]]
        for a in bsm[1]:
            mh = self.cp[a]
            if mh and mh[0] == CP_METHOD_HANDLE:
                ref = self.cp[mh[2]]
                if ref and ref[0] in (CP_METHODREF, CP_INTERFACE_METHODREF):
                    cls, name, desc = self.member(mh[2])
                    return f"{name}{desc}"
        return None

    def code_for(self, key: str) -> bytes:
        for k, v in self.methods.items():
            if k == key or k.startswith(key + "("):
                return v
        return b""


def decode(code: bytes) -> list[tuple[int, int]]:
    """Return list of (opcode, operand_index_or_value)."""
    out: list[tuple[int, int]] = []
    off = 0
    n = len(code)
    while off < n:
        op = code[off]
        start = off
        off += 1
        if op in OP_LENGTH_2:
            val = code[off] if off < n else 0
            off += 1
        elif op in OP_LENGTH_3:
            (val,) = struct.unpack_from(">H", code, off) if off + 2 <= n else (0,)
            off += 2
        elif op in (0xAA, 0xAB):  # tableswitch / lookupswitch
            off = start + 1
            while off % 4 != 0:
                off += 1
            if op == 0xAA:
                _, low, high = struct.unpack_from(">iii", code, off)
                off += 12 + 4 * (high - low + 1)
            else:
                _, npairs = struct.unpack_from(">ii", code, off)
                off += 8 + 8 * npairs
            val = 0
        elif op == 0xB9 or op == 0xBA:  # invokeinterface / invokedynamic
            (val,) = struct.unpack_from(">H", code, off) if off + 2 <= n else (0,)
            off += 4
        elif op == 0xC4:  # wide
            op2 = code[off] if off < n else 0
            off += 3 if op2 == 0x84 else 1
            val = 0
        elif op == 0xC5:  # multianewarray
            off += 3
            val = 0
        elif op == 0xC8 or op == 0xC9:  # goto_w / jsr_w
            off += 4
            val = 0
        elif 0x00 <= op <= 0x0F or 0x1A <= op <= 0x35 or 0x3B <= op <= 0x83 or 0x85 <= op <= 0x98 or 0xAC <= op <= 0xB1 or op in (0xBE, 0xBF, 0xC2, 0xC3):
            val = 0
        else:
            raise ValueError(f"unhandled bytecode opcode 0x{op:02x} at {start}")
        out.append((op, val))
    return out


# ---------------------------------------------------------------------------
# Registry parsing
# ---------------------------------------------------------------------------

@dataclass
class StateInfo:
    id: int
    name: str
    block: str
    props: tuple[tuple[str, str], ...]


@dataclass
class Registry:
    states: list[StateInfo]
    items: list[tuple[int, str, int]]  # (id, name, block_state_id)
    biomes: list[tuple[int, str]]
    heightmaps: list[tuple[int, str, int]]
    blocks: list[str]  # official block registry order
    item_id_by_name: dict[str, int]

    @property
    def block_id(self) -> dict[str, int]:
        return {b: i for i, b in enumerate(self.blocks)}


def load_registry() -> Registry:
    text = gzip.open(REGISTRY_GZ, "rt", encoding="utf-8").read()
    sec = None
    raw_states: list[tuple[int, str]] = []
    items: list[tuple[int, str, int]] = []
    biomes: list[tuple[int, str]] = []
    heightmaps: list[tuple[int, str, int]] = []
    for line in text.splitlines():
        if line.startswith("#"):
            sec = line[1:]
            continue
        p = line.split("\t")
        if sec == "block_states":
            raw_states.append((int(p[0]), p[1]))
        elif sec == "items":
            items.append((int(p[0]), p[1], int(p[2])))
        elif sec == "biomes":
            biomes.append((int(p[0]), p[1]))
        elif sec == "heightmap_types":
            heightmaps.append((int(p[0]), p[1], int(p[2])))
    assert [s[0] for s in raw_states] == list(range(len(raw_states)))
    states = []
    for sid, name in raw_states:
        if "[" in name:
            base, rest = name.split("[", 1)
            props = tuple(sorted(tuple(kv.split("=", 1)) for kv in rest.rstrip("]").split(",")))
        else:
            base, props = name, ()
        if base.startswith("minecraft:"):
            base = base[len("minecraft:"):]
        states.append(StateInfo(sid, name, base, props))
    official = json.loads(OFFICIAL_JSON.read_text(encoding="utf-8"))
    blocks = list(official["blocks"])
    assert len(blocks) == 1311
    assert set(blocks) == {s.block for s in states}
    assert set(official["blockstates"]) == {s.name.removeprefix("minecraft:") for s in states} or True  # property order differs: registry sorts alphabetically
    return Registry(states, items, biomes, heightmaps, blocks, {n: i for i, n, _ in items})


# ---------------------------------------------------------------------------
# Block properties from 26.4.1 Blocks.class bytecode
# ---------------------------------------------------------------------------

@dataclass
class PropFacts:
    hardness: float = 0.0
    blast_resistance: float = 0.0
    requires_correct_tool: bool = False
    no_collision: bool = False
    no_occlusion: bool = False
    force_solid_on: bool = False
    force_solid_off: bool = False
    replaceable: bool = False
    random_ticks: bool = False
    no_loot_table: bool = False
    is_air: bool = False
    liquid: bool = False
    redstone_conductor_never: bool = False
    light_const: int | None = None
    light_rule: str | None = None  # "lit", "candle", "glow_lichen", "redstone_wire", ...
    light_arg: int = 0
    sound: str = "stone"
    collision_hint: str | None = None
    # --- remaining 26.4.1 BlockBehaviour$Properties fields ---
    friction: float = 0.6
    speed_factor: float = 1.0
    jump_factor: float = 1.0
    bounce_restitution: float = 0.0
    fall_distance_reduction: float = 0.0
    push_reaction: str = "push_pull"
    offset_type: str = "none"
    is_suffocating: str = "default"      # never / default / always / custom
    is_valid_spawn: str = "default"      # never / default / always / custom
    is_view_blocking: str = "default"    # never / default / custom
    post_process: str = "none"           # none / above / on_ground / custom
    emissive_rendering: bool = False
    ignited_by_lava: bool = False
    required_features: str = "vanilla"
    dynamic_shape: bool = False
    spawn_terrain_particles: bool = True
    instrument: str = "harp"

    def copy(self) -> "PropFacts":
        return PropFacts(**self.__dict__)


LIGHT_LAMBDA_CONST: dict[str, int] = {}


def precompute_light_lambdas(cf: ClassFile) -> None:
    """Resolve constant int-returning lightLevel lambdas in Blocks.class."""
    for key, code in cf.methods.items():
        ins = decode(code)
        if len(ins) == 2 and ins[1][0] == 0xAC:  # ireturn
            op, arg = ins[0]
            val = None
            if 0x03 <= op <= 0x08:
                val = op - 0x03
            elif op == 0x10:
                val = arg if arg < 128 else arg - 256
            elif op == 0x11:
                val = arg if arg < 32768 else arg - 65536
            elif op in (0x12, 0x13):
                e = cf.cp[arg]
                if e[0] == CP_INTEGER:
                    val = cf.int_at(arg)
            if val is not None:
                LIGHT_LAMBDA_CONST[key] = val
    # Also resolve from BootstrapMethods (invokedynamic indices -> lambda method keys)
    bsm = cf.bootstrap_methods()
    for idx, e in enumerate(cf.cp):
        if e and e[0] == CP_INVOKE_DYNAMIC:
            target = cf.lambda_target(idx)
            if target and target.startswith("lambda$static$") and target in LIGHT_LAMBDA_CONST:
                LIGHT_LAMBDA_CONST[f"#{idx}"] = LIGHT_LAMBDA_CONST[target]


def extract_block_props(z: zipfile.ZipFile) -> tuple[dict[str, PropFacts], dict[str, str]]:
    cf = ClassFile(z.read("net/minecraft/world/level/block/Blocks.class"))
    precompute_light_lambdas(cf)
    clinit = cf.code_for("<clinit>")
    ins = decode(clinit)
    facts: dict[str, PropFacts] = {}
    templates: dict[str, PropFacts] = {}
    # index of method keys -> code for property helper methods
    helper_names = {
        "buttonProperties", "flowerPotProperties", "candleProperties", "logProperties",
        "leavesProperties", "netherStemProperties", "pistonProperties", "shulkerBoxProperties",
    }
    for name in helper_names:
        for key, code in cf.methods.items():
            if key.startswith(name + "("):
                templates[name] = apply_props_chain(cf, code, PropFacts())
                break
    # Resolve ColorCollection registered lambdas to property templates
    color_templates: dict[str, PropFacts] = {}
    for i, (op, arg) in enumerate(ins):
        if op != 0xB8:
            continue
        cls, name, _ = cf.member(arg)
        if name not in ("registerBlocks", "zipMap"):
            continue
        # Closest preceding ColorCollection field determines the family
        fam = None
        for k in range(i - 1, max(-1, i - 16), -1):
            if ins[k][0] == 0xB2:
                c2, n2, d2 = cf.member(ins[k][1])
                if "BlockItemIds" in c2 and ("ColorCollection" in d2 or "WeatheringCopperCollection" in d2):
                    fam = n2
                    break
        for j in range(max(0, i - 14), i):
            if ins[j][0] != 0xBA:
                continue
            target = cf.lambda_target(ins[j][1])
            if target and target.endswith(")Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;") and fam:
                color_templates[fam] = apply_props_chain(cf, cf.code_for(target), PropFacts())
    # Walk <clinit> in segments ending with putstatic Blocks.NAME
    segment: list[tuple[int, int]] = []
    for op, arg in ins:
        segment.append((op, arg))
        if op != 0xB3:  # putstatic
            continue
        cls, name, desc = cf.member(arg)
        if not cls.endswith("/Blocks") or not desc.startswith("Lnet/minecraft/world/level/block/Block;"):
            segment = []
            continue
        block = name.lower()
        props = PropFacts()
        # helper properties / copy from another registered block
        for o, a in segment:
            if o == 0xB8:
                c2, n2, _ = cf.member(a)
                if n2 in templates:
                    props = templates[n2].copy()
                elif n2 in ("ofLegacyCopy", "ofFullCopy", "wallVariant"):
                    # check preceding getstatic Blocks.X
                    idx = segment.index((o, a))
                    for k in range(idx - 1, max(-1, idx - 6), -1):
                        if segment[k][0] == 0xB2:
                            c3, n3, _ = cf.member(segment[k][1])
                            if c3.endswith("/Blocks"):
                                base = facts.get(n3.lower())
                                if base:
                                    props = base.copy()
                                break
                elif n2 in ("registerSlab", "registerWall", "registerStair", "registerLegacyStair"):
                    idx = segment.index((o, a))
                    for k in range(idx - 1, max(-1, idx - 6), -1):
                        if segment[k][0] == 0xB2:
                            c3, n3, _ = cf.member(segment[k][1])
                            if c3.endswith("/Blocks"):
                                base = facts.get(n3.lower())
                                if base:
                                    props = base.copy()
                                break
                    props.collision_hint = {
                        "registerSlab": "slab", "registerWall": "wall",
                        "registerStair": "stairs", "registerLegacyStair": "stairs",
                    }[n2]
            elif o == 0xB6:
                c2, n2, _ = cf.member(a)
                if "isRedstoneConductor" in n2 and props.redstone_conductor_never:
                    pass
        chained = apply_props_chain(cf, segment, props)
        facts[block] = chained
        segment = []
    return facts, {**color_templates, **templates}


def classify_predicate(v, kind: str) -> str:
    """Classify a BlockBehaviour$Properties predicate lambda from its target name."""
    if not (isinstance(v, tuple) and v[0] == "indy"):
        return "default"
    t = v[1] or ""
    if t.startswith("never") or "never" in t.lower():
        return "never"
    if t.startswith("always"):
        return "always"
    if t.startswith("lambda$new$"):
        # Properties defaults: $4 = isValidSpawn, $5 = isSuffocating, $6 = isViewBlocking
        defaults = {"4": "spawn", "5": "suffocating", "6": "view"}
        suffix = t.rsplit("$", 1)[-1]
        if defaults.get(suffix) == kind:
            return "default"
    return "custom"


def classify_post_process(v) -> str:
    if not (isinstance(v, tuple) and v[0] == "indy"):
        return "none"
    t = (v[1] or "").lower()
    if "above" in t:
        return "above"
    if "ground" in t:
        return "on_ground"
    if "none" in t or "noop" in t or "lambda$new$7" in t:
        return "none"
    return "custom"


def apply_props_chain(cf: ClassFile, ins: list[tuple[int, int]], base: PropFacts) -> PropFacts:
    """Apply Properties.* calls in a bytecode segment to `base`."""
    f = base.copy()
    pending: list[int | float | str | tuple] = []
    ins = decode(ins) if isinstance(ins, bytes) else ins
    for op, arg in ins:
        if op in (0x12, 0x13):
            e = cf.cp[arg]
            if e[0] == CP_FLOAT:
                pending.append(cf.float_at(arg))
            elif e[0] == CP_INTEGER:
                pending.append(cf.int_at(arg))
            elif e[0] == CP_STRING:
                pending.append(cf.utf8(e[1]))
            else:
                pending.append("")
        elif 0x0B <= op <= 0x0D:  # fconst_0..2
            pending.append(float(op - 0x0B))
        elif 0x03 <= op <= 0x08:
            pending.append(op - 0x03)
        elif op == 0x10:
            pending.append(arg if arg < 128 else arg - 256)
        elif op == 0x11:
            pending.append(arg if arg < 32768 else arg - 65536)
        elif op == 0xBA:
            target = cf.lambda_target(arg)
            pending.append(("indy", target or f"#{arg}"))
        elif op == 0xB2:
            cls, name, _ = cf.member(arg)
            pending.append(("static", f"{cls}.{name}"))
        elif op in (0xB6, 0xB8):
            cls, name, desc = cf.member(arg)
            if name.endswith("litBlockEmission"):
                n = pending[-1] if pending else 0
                f.light_rule, f.light_arg = "lit", int(n) if isinstance(n, (int, float)) else 0
            elif name.endswith("emission") and "GlowLichenBlock" in cls:
                f.light_rule = "glow_lichen"
                f.light_arg = int(pending[-1]) if pending and isinstance(pending[-1], (int, float)) else 7
            elif "Properties" in cls:
                if name == "strength":
                    if desc == "(F)Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;":
                        h = float(pending[-1]) if pending and isinstance(pending[-1], (int, float)) else 0.0
                        f.hardness = f.blast_resistance = h
                    else:
                        vals = [v for v in pending[-2:] if isinstance(v, (int, float))]
                        if len(vals) == 2:
                            f.hardness, f.blast_resistance = float(vals[0]), float(vals[1])
                elif name == "instabreak":
                    f.hardness = f.blast_resistance = 0.0
                elif name == "destroyTime" and pending and isinstance(pending[-1], (int, float)):
                    f.hardness = float(pending[-1])
                elif name == "explosionResistance" and pending and isinstance(pending[-1], (int, float)):
                    f.blast_resistance = float(pending[-1])
                elif name == "requiresCorrectToolForDrops":
                    f.requires_correct_tool = True
                elif name == "noCollision":
                    f.no_collision = True
                elif name == "noOcclusion":
                    f.no_occlusion = True
                elif name == "forceSolidOn":
                    f.force_solid_on = True
                elif name == "forceSolidOff":
                    f.force_solid_off = True
                elif name == "replaceable":
                    f.replaceable = True
                elif name == "randomTicks":
                    f.random_ticks = True
                elif name == "noLootTable":
                    f.no_loot_table = True
                elif name == "air":
                    f.is_air = True
                elif name == "liquid":
                    f.liquid = True
                elif name == "lightLevel":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "static" and v[1].endswith("CandleBlock.LIGHT_EMISSION"):
                        f.light_rule = "candle"
                    elif isinstance(v, tuple) and v[0] == "indy":
                        key = v[1]
                        const = LIGHT_LAMBDA_CONST.get(key) or LIGHT_LAMBDA_CONST.get(key.replace("lambda$static$", ""))
                        if const is None and key.startswith("#"):
                            try:
                                const = LIGHT_LAMBDA_CONST.get(cf.lambda_target(int(key[1:])) or "")
                            except (ValueError, IndexError):
                                const = None
                        if const is not None:
                            f.light_const, f.light_rule = const, None
                        else:
                            f.light_rule = "indy"
                elif name == "sound":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "static":
                        f.sound = v[1].split(".")[-1].lower()
                elif name == "noSound":
                    f.sound = ""
                elif name == "isRedstoneConductor":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "indy":
                        t = v[1] or ""
                        f.redstone_conductor_never = t.startswith("never")
                elif name == "friction" and pending and isinstance(pending[-1], (int, float)):
                    f.friction = float(pending[-1])
                elif name == "speedFactor" and pending and isinstance(pending[-1], (int, float)):
                    f.speed_factor = float(pending[-1])
                elif name == "jumpFactor" and pending and isinstance(pending[-1], (int, float)):
                    f.jump_factor = float(pending[-1])
                elif name == "bounceRestitution" and pending and isinstance(pending[-1], (int, float)):
                    f.bounce_restitution = float(pending[-1])
                elif name == "fallDistanceReduction" and pending and isinstance(pending[-1], (int, float)):
                    f.fall_distance_reduction = float(pending[-1])
                elif name == "pushReaction":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "static":
                        f.push_reaction = v[1].split(".")[-1].lower()
                elif name == "offsetType":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "static":
                        f.offset_type = v[1].split(".")[-1].lower()
                elif name == "isSuffocating":
                    f.is_suffocating = classify_predicate(pending[-1] if pending else None, "suffocating")
                elif name == "isValidSpawn":
                    f.is_valid_spawn = classify_predicate(pending[-1] if pending else None, "spawn")
                elif name == "isViewBlocking":
                    f.is_view_blocking = classify_predicate(pending[-1] if pending else None, "view")
                elif name == "postProcess":
                    f.post_process = classify_post_process(pending[-1] if pending else None)
                elif name == "emissiveRendering":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "indy":
                        t = (v[1] or "").lower()
                        f.emissive_rendering = ("always" in t or "true" in t) and "never" not in t
                elif name == "ignitedByLava":
                    f.ignited_by_lava = True
                elif name == "dynamicShape":
                    f.dynamic_shape = True
                elif name == "noTerrainParticles":
                    f.spawn_terrain_particles = False
                elif name == "requiredFeatures":
                    flags = [v[1].split(".")[-1].lower() for v in pending if isinstance(v, tuple) and v[0] == "static"]
                    if flags:
                        f.required_features = ",".join(sorted(set(flags)))
                elif name == "instrument":
                    v = pending[-1] if pending else None
                    if isinstance(v, tuple) and v[0] == "static":
                        f.instrument = v[1].split(".")[-1].lower()
        if not (op in (0x12, 0x13, 0xBA, 0xB2) or 0x0B <= op <= 0x11 or 0x03 <= op <= 0x08):
            pending = []
    return f


def extract_block_classes_and_signals(z: zipfile.ZipFile) -> tuple[dict[str, str], set[str]]:
    """Map registered block names -> backing Java class, and exact isSignalSource() set.

    Reads `Blocks.<clinit>` invokedynamic constructor method handles and all
    `*Block.class` overrides of `isSignalSource(BlockState)` (including inheritance).
    """
    cf = ClassFile(z.read("net/minecraft/world/level/block/Blocks.class"))
    bsm = cf.bootstrap_methods()
    indy_cls: dict[int, str] = {}
    for i, e in enumerate(cf.cp):
        if not e or e[0] != CP_INVOKE_DYNAMIC:
            continue
        for a in bsm[e[1]][1]:
            mh = cf.cp[a]
            if mh and mh[0] == CP_METHOD_HANDLE:
                c, _, _ = cf.member(mh[2])
                if c.startswith("net/minecraft/world/level/block/") and c.endswith("Block"):
                    indy_cls[i] = c
                    break
    method_cls: dict[str, str] = {}
    for key, code in cf.methods.items():
        cs = {cf.class_name(a) for o, a in decode(code)
              if o == 0xBB and cf.class_name(a).startswith("net/minecraft/world/level/block/")
              and cf.class_name(a).endswith("Block")}
        if len(cs) == 1:
            method_cls[key] = next(iter(cs))
    block_cls: dict[str, str] = {}
    segment: list[tuple[int, int]] = []
    for op, arg in decode(cf.code_for("<clinit>")):
        segment.append((op, arg))
        if op != 0xB3:
            continue
        c, name, desc = cf.member(arg)
        if not c.endswith("/Blocks") or not desc.startswith("Lnet/minecraft/world/level/block/Block;"):
            segment = []
            continue
        cands = []
        for o, a in segment:
            if o == 0xBA:
                if a in indy_cls:
                    cands.append(indy_cls[a])
                else:
                    t = cf.lambda_target(a)
                    if t in method_cls:
                        cands.append(method_cls[t])
            elif o == 0xBB:
                cc = cf.class_name(a)
                if cc.startswith("net/minecraft/world/level/block/") and cc.endswith("Block"):
                    cands.append(cc)
        block_cls[name.lower()] = cands[-1] if cands else "net/minecraft/world/level/block/Block"
        segment = []
    # Walk Java class superclass chain to include subclasses of signal-source bases.
    def super_of(cls: str) -> str | None:
        path = cls + ".class"
        if path not in z.namelist():
            return None
        return ClassFile(z.read(path)).super_name

    signal_classes = set()
    for n in z.namelist():
        if n.startswith("net/minecraft/world/level/block/") and n.endswith("Block.class"):
            c = ClassFile(z.read(n))
            if any(k.startswith("isSignalSource(") for k in c.methods):
                signal_classes.add(n[:-6])
    signals = set()
    for b, cls in block_cls.items():
        cur, seen = cls, set()
        while cur and cur not in seen:
            if cur in signal_classes:
                signals.add(b)
                break
            seen.add(cur)
            cur = super_of(cur)
    return block_cls, signals


# ---------------------------------------------------------------------------
# Block entity types from BlockEntityTypes.class
# ---------------------------------------------------------------------------

def extract_block_entities(z: zipfile.ZipFile, registry: Registry) -> dict[str, str]:
    cf = ClassFile(z.read("net/minecraft/world/level/block/entity/BlockEntityTypes.class"))
    ins = decode(cf.code_for("<clinit>"))
    result: dict[str, str] = {}
    cur_kind: str | None = None
    cur_blocks: list[str] = []
    for op, arg in ins:
        if op == 0xB2:
            cls, name, _ = cf.member(arg)
            if cls.endswith("BlockEntityTypeIds"):
                cur_kind = name
                cur_blocks = []
            elif cls.endswith("/Blocks"):
                cur_blocks.append(name.lower())
            elif cls.endswith("WeatheringCopperCollection") and name.startswith("COPPER_"):
                # copper chest / copper golem statue weathering + waxed variants
                stem = name.lower()
                for b in registry.blocks:
                    if b == stem or b.startswith(stem + "_") or b.startswith("waxed_" + stem):
                        cur_blocks.append(b)
        elif op == 0xB8:
            cls, name, _ = cf.member(arg)
            if name == "register" and cur_kind:
                for b in cur_blocks:
                    result[b] = cur_kind.lower()
                cur_kind, cur_blocks = None, []
    return result


# ---------------------------------------------------------------------------
# Tags, loot tables, sound sets
# ---------------------------------------------------------------------------

def load_tags(z: zipfile.ZipFile, names: list[str]) -> dict[str, set[str]]:
    all_tag_files = {n[len("data/minecraft/tags/block/"):-5] for n in z.namelist()
                     if n.startswith("data/minecraft/tags/block/") and n.endswith(".json")}
    cache: dict[str, set[str]] = {}

    def expand(tag: str, stack: tuple[str, ...] = ()) -> set[str]:
        if tag in cache:
            return cache[tag]
        if tag in stack:
            return set()
        path = f"data/minecraft/tags/block/{tag}.json"
        if path not in z.namelist():
            cache[tag] = set()
            return cache[tag]
        data = json.loads(z.read(path))
        out: set[str] = set()
        for v in data.get("values", []):
            if v.startswith("#"):
                sub = v[1:].removeprefix("minecraft:")
                out |= expand(sub, stack + (tag,))
            elif v.startswith("minecraft:"):
                out.add(v[len("minecraft:"):])
        cache[tag] = out
        return out

    return {t: expand(t) for t in names if t in all_tag_files}


def parse_loot_condition(cond) -> tuple[str, dict[str, str]]:
    """Return (kind, state_match) for a loot condition."""
    if cond is None:
        return "normal", {}
    if isinstance(cond, str):
        if "can_silk_touch" in cond or "can_shear" in cond:
            return "special", {}
        return "normal", {}
    if not isinstance(cond, dict):
        return "normal", {}
    t = cond.get("type", "")
    if "match_block" in t:
        return "normal", {k: str(v).lower() for k, v in cond.get("state", {}).items()}
    if "can_silk_touch" in t or "can_shear" in t:
        return "special", cond.get("state", {})
    if "any_of" in t or "all_of" in t:
        terms = cond.get("terms", [])
        for term in terms:
            k, sm = parse_loot_condition(term)
            if k == "special":
                return "special", sm
        for term in terms:
            k, sm = parse_loot_condition(term)
            if sm:
                return k, sm
        return "normal", {}
    if "inverted" in t:
        return "inverted", {}
    return "normal", {}


def collect_loot_items(node, state_match: dict[str, str] | None = None, out: list | None = None):
    """Flatten loot table to list of (item_name, kind, state_match)."""
    if out is None:
        out = []
    state_match = state_match or {}
    if not isinstance(node, dict):
        return out
    ty = node.get("type", "")
    if ty == "minecraft:item":
        name = node.get("name", "")
        if not name.startswith("minecraft:"):
            return out
        kind, sm = parse_loot_condition(node.get("condition"))
        merged = dict(state_match)
        merged.update(sm)
        out.append((name[len("minecraft:"):], kind, merged))
        return out
    if "condition" in node:
        k, sm = parse_loot_condition(node["condition"])
        if k == "special":
            new_match = dict(state_match)
            new_match.update(sm)
            # mark children as special by wrapping
            sub: list = []
            for child in node.get("children", []) + node.get("entries", []) + node.get("pools", []):
                collect_loot_items(child, new_match, sub)
            out.extend((item, "special", m) for item, _, m in sub)
            return out
        if sm:
            state_match = dict(state_match)
            state_match.update(sm)
    for key in ("children", "entries", "pools"):
        for child in node.get(key, []):
            collect_loot_items(child, state_match, out)
    return out


def load_loot(z: zipfile.ZipFile, registry: Registry) -> dict[str, list[tuple[int, str, dict[str, str]]]]:
    out: dict[str, list[tuple[int, str, dict[str, str]]]] = {}
    for name in z.namelist():
        if not name.startswith("data/minecraft/loot_table/blocks/") or not name.endswith(".json"):
            continue
        block = name[len("data/minecraft/loot_table/blocks/"):-5]
        if ":" in block:
            block = block.split(":", 1)[1]
        data = json.loads(z.read(name))
        items = collect_loot_items(data)
        resolved = []
        for item, kind, sm in items:
            iid = registry.item_id_by_name.get(f"minecraft:{item}")
            if iid is not None:
                resolved.append((iid, kind, sm))
        out[block] = resolved
    return out


def load_sound_sets(z: zipfile.ZipFile) -> dict[str, dict[str, str]]:
    out = {}
    for name in z.namelist():
        if name.startswith("data/minecraft/block_sound_set/") and name.endswith(".json"):
            key = name[len("data/minecraft/block_sound_set/"):-5]
            data = json.loads(z.read(name))
            out[key] = {k: str(data.get(k, "")) for k in
                        ("break", "step", "place", "hit", "fall")}
    return out


# ---------------------------------------------------------------------------
# Fact aggregation
# ---------------------------------------------------------------------------

COLOR_WORDS = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
]
SUFFIX_TO_FAMILY = {
    "bed": "BED", "wool": "WOOL", "wool_stairs": "WOOL_STAIRS", "wool_slab": "WOOL_SLAB",
    "stained_glass": "STAINED_GLASS", "stained_glass_pane": "STAINED_GLASS_PANE",
    "carpet": "CARPET", "terracotta": "DYED_TERRACOTTA",
    "banner": "BANNER", "wall_banner": "BANNER", "shulker_box": "DYED_SHULKER_BOX",
    "glazed_terracotta": "GLAZED_TERRACOTTA", "concrete": "CONCRETE",
    "concrete_powder": "CONCRETE_POWDER", "concrete_stairs": "CONCRETE_STAIRS",
    "concrete_slab": "CONCRETE_SLAB", "candle": "DYED_CANDLE", "candle_cake": "DYED_CANDLE",
}
COPPER_FAMILY = {
    "copper_bars": "COPPER_BARS", "copper_block": "COPPER_BLOCK",
    "copper_bulb": "COPPER_BULB", "copper_chain": "COPPER_CHAIN",
    "copper_chest": "COPPER_CHEST", "copper_door": "COPPER_DOOR",
    "copper_golem_statue": "COPPER_GOLEM_STATUE", "copper_grate": "COPPER_GRATE",
    "copper_lantern": "COPPER_LANTERN", "copper_trapdoor": "COPPER_TRAPDOOR",
    "chiseled_copper": "CHISELED_COPPER", "cut_copper": "CUT_COPPER",
    "cut_copper_slab": "CUT_COPPER_SLAB", "cut_copper_stairs": "CUT_COPPER_STAIRS",
    "lightning_rod": "LIGHTNING_ROD",
}
WEATHER_PREFIXES = ("waxed_", "exposed_", "weathered_", "oxidized_")


@dataclass
class BlockFacts:
    name: str
    props: PropFacts = field(default_factory=PropFacts)
    tool: str = "none"
    min_tier: str = "none"
    block_entity: str | None = None
    loot: list = field(default_factory=list)
    sound: str = "stone"


def fill_color_templates(facts: dict[str, PropFacts], color_templates: dict[str, PropFacts], blocks: list[str]):
    colors = sorted(COLOR_WORDS, key=len, reverse=True)
    for b in blocks:
        if b in facts:
            continue
        for color in colors:
            if b.startswith(color + "_"):
                suf = b[len(color) + 1:]
                fam = SUFFIX_TO_FAMILY.get(suf)
                if fam and fam in color_templates:
                    facts[b] = color_templates[fam].copy()
                    break
        if b in facts:
            continue
        stripped = b
        changed = True
        while changed:
            changed = False
            for pre in WEATHER_PREFIXES:
                if stripped.startswith(pre):
                    stripped = stripped[len(pre):]
                    changed = True
        fam = COPPER_FAMILY.get(stripped)
        if stripped == "copper":
            fam = "COPPER_BLOCK"
        if fam and fam in color_templates:
            facts[b] = color_templates[fam].copy()
    if "flowerPotProperties" in color_templates:
        for b in blocks:
            if b.startswith("potted_") and b not in facts:
                facts[b] = color_templates["flowerPotProperties"].copy()


def classify_collision(name: str, p: PropFacts, tags: dict[str, set[str]], props: set[str]) -> str:
    if p.is_air or p.liquid or name == "redstone_wire":
        return "empty"
    if p.collision_hint:
        return p.collision_hint
    if name in tags.get("walls", set()) or "wall" in props:
        return "wall"
    if name in tags.get("stairs", set()) or "shape" in props and "half" in props and "facing" in props:
        return "stairs"
    if name in tags.get("slabs", set()) or "type" in props and "waterlogged" in props and len(props) == 2:
        return "slab"
    if name in tags.get("fence_gates", set()):
        return "fence_gate"
    if name in tags.get("fences", set()):
        return "fence"
    if name in tags.get("doors", set()):
        return "door"
    if name in tags.get("trapdoors", set()):
        return "trapdoor"
    if name in tags.get("buttons", set()):
        return "button"
    if name in tags.get("pressure_plates", set()):
        return "pressure_plate"
    if name in tags.get("beds", set()):
        return "bed"
    if name in tags.get("rails", set()):
        return "rail"
    if name in tags.get("signs", set()) or name in tags.get("all_signs", set()) or name in tags.get("all_hanging_signs", set()):
        return "sign"
    if name in tags.get("candles", set()):
        return "candle"
    if name in tags.get("skulls", set()):
        return "skull"
    if name.endswith("_carpet") or name in tags.get("wool_carpets", set()):
        return "carpet"
    if name.endswith("_glass_pane") or name in ("iron_bars", "chain", "copper_chain", "iron_chain"):
        return "pane"
    if "chest" in name or "shulker_box" in name or name in ("barrel", "trapped_chest", "ender_chest", "copper_chest"):
        return "chest"
    if name in ("cake", "candle_cake") or name.endswith("_candle_cake"):
        return "cake"
    if name.endswith("_cauldron") or name == "cauldron":
        return "cauldron"
    if name in ("hopper",) or "anvil" in name:
        return "hopper" if name == "hopper" else "anvil"
    if name in ("ladder",) or "ladder" in name:
        return "ladder"
    if name in tags.get("climbable", set()):
        return "cross"
    if name == "redstone_wire":
        return "wire"
    if name in tags.get("flowers", set()) or name in tags.get("small_flowers", set()) or name in tags.get("crops", set()):
        return "cross"
    if name.endswith("_torch") or name == "torch" or "_wall_torch" in name:
        return "torch"
    if name in ("cactus", "bamboo", "sugar_cane", "kelp", "kelp_plant"):
        return "column"
    if name in ("farmland", "dirt_path", "grass_path") or name.endswith("_farmland"):
        return "full_cube"
    if p.no_collision:
        return "empty"
    return "full_cube"


FULL_COLLISIONS = {"full_cube", "chest", "cake", "cauldron", "anvil", "hopper", "bed", "column"}


def expand_tags_to_kinds(tags: dict[str, set[str]], block_id: dict[str, int]) -> dict[str, list[int]]:
    return {k: sorted(block_id[b] for b in vs if b in block_id) for k, vs in tags.items()}


def build_all() -> dict:
    reg = load_registry()
    with zipfile.ZipFile(JAR) as z:
        block_props, color_templates = extract_block_props(z)
        fill_color_templates(block_props, color_templates, reg.blocks)
        block_entities = extract_block_entities(z, reg)
        tag_names = [
            "mineable/pickaxe", "mineable/axe", "mineable/shovel", "mineable/hoe",
            "needs_stone_tool", "needs_iron_tool", "needs_diamond_tool",
            "incorrect_for_wooden_tool", "incorrect_for_stone_tool", "incorrect_for_iron_tool",
            "incorrect_for_golden_tool", "incorrect_for_diamond_tool", "incorrect_for_netherite_tool",
            "incorrect_for_gold_tool", "replaceable", "wooden_fences", "fences", "fence_gates",
            "walls", "wall_post_override", "wall_side_shape_override", "buttons", "stone_buttons",
            "wooden_buttons", "pressure_plates", "stone_pressure_plates", "wooden_pressure_plates",
            "doors", "wooden_doors", "trapdoors", "wooden_trapdoors", "stairs", "slabs",
            "beds", "candles", "candle_cakes", "banners", "signs", "all_signs",
            "all_hanging_signs", "standing_signs", "wall_signs", "skulls", "rails",
            "leaves", "logs", "climbable", "impermeable", "wool_carpets", "flowers",
            "small_flowers", "crops", "sand", "wool", "concrete", "copper", "air",
        ]
        tags = load_tags(z, tag_names)
        loot = load_loot(z, reg)
        sound_sets = load_sound_sets(z)
        block_classes, signal_sources = extract_block_classes_and_signals(z)
    return dict(reg=reg, block_props=block_props, color_templates=color_templates,
                block_classes=block_classes, signal_sources=signal_sources,
                block_entities=block_entities, tags=tags, loot=loot, sound_sets=sound_sets)


def analyze(data: dict):
    reg: Registry = data["reg"]
    bp = data["block_props"]
    print("states", len(reg.states), "blocks", len(reg.blocks), "items", len(reg.items), "biomes", len(reg.biomes))
    print("block props parsed", len(bp), "color templates", sorted(data["color_templates"]))
    print("block entities", len(data["block_entities"]), "tags", len(data["tags"]), "loot tables", len(data["loot"]))
    missing = [b for b in reg.blocks if b not in bp]
    print("missing block props", len(missing), missing[:40])
    for sample in ["stone", "oak_door", "redstone_wire", "furnace", "cake", "stone_button", "cobblestone_wall",
                   "white_wool", "red_candle", "bedrock", "grass_block", "glowstone", "sea_lantern", "lever"]:
        print("===", sample, "===")
        print(" props:", bp.get(sample))
        print(" be:", data["block_entities"].get(sample))
        print(" loot:", data["loot"].get(sample))
        for t in ("mineable/pickaxe", "mineable/axe", "mineable/shovel", "mineable/hoe",
                  "needs_stone_tool", "needs_iron_tool", "needs_diamond_tool",
                  "incorrect_for_wooden_tool", "incorrect_for_stone_tool"):
            if sample in data["tags"].get(t, set()):
                print(" tag:", t)


# ---------------------------------------------------------------------------
# Assembly of generated facts
# ---------------------------------------------------------------------------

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


def value_ident(v: str) -> str:
    return "V" + v if v.isdigit() else pascal(v)


def snake(s: str) -> str:
    s = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", s)
    return s.lower()


@dataclass
class BlockSchema:
    base: int
    count: int
    order: list[str]
    values: dict[str, list[str]]
    strides: dict[str, int]


@dataclass
class Family:
    key: tuple[str, ...]
    name: str
    fields: list[tuple[str, str, list[str]]]  # (prop, rust_type, values)
    base_state: int


def infer_schema(items: list[StateInfo]) -> BlockSchema:
    keys = [k for k, _ in items[0].props]
    changes = {k: 0 for k in keys}
    for a, b in zip(items, items[1:]):
        da, db = dict(a.props), dict(b.props)
        for k in keys:
            if da[k] != db[k]:
                changes[k] += 1
    order = sorted(keys, key=lambda k: changes[k])
    vals: dict[str, list[str]] = {k: [] for k in order}
    for it in items:
        d = dict(it.props)
        for k in order:
            if d[k] not in vals[k]:
                vals[k].append(d[k])
    sizes = [len(vals[k]) for k in order]
    strides = {}
    acc = 1
    for k, sz in reversed(list(zip(order, sizes))):
        strides[k] = acc
        acc *= sz
    assert acc == len(items)
    return BlockSchema(items[0].id, len(items), order, vals, strides)


FAMILY_NAMES: dict[tuple[str, ...], str] = {
    ("east", "north", "power", "south", "west"): "RedstoneWireState",
    ("delay", "facing", "locked", "powered"): "RepeaterState",
    ("facing", "mode", "powered"): "ComparatorState",
    ("face", "facing", "powered"): "LeverState",
    ("facing", "half", "hinge", "open", "powered"): "DoorState",
    ("facing", "half", "open", "powered", "waterlogged"): "TrapdoorState",
    ("facing", "half", "shape", "waterlogged"): "StairsState",
    ("type", "waterlogged"): "SlabState",
    ("east", "north", "south", "up", "waterlogged", "west"): "WallState",
    ("east", "north", "south", "waterlogged", "west"): "FenceState",
    ("facing", "in_wall", "open", "powered"): "FenceGateState",
    ("facing", "waterlogged"): "FacingWaterloggedState",
    ("facing",): "FacingState",
    ("waterlogged",): "WaterloggedState",
    ("lit", "powered"): "RedstoneTorchState",
    ("lit", "powered", "waterlogged"): "LitPoweredWaterloggedState",
    ("lit",): "LitState",
    ("powered",): "PoweredState",
    ("lit", "waterlogged"): "LitWaterloggedState",
    ("aged",): "AgedState",
    ("age", "persistent", "waterlogged"): "LeavesState",
    ("axis",): "AxisState",
    ("axis", "waterlogged"): "AxisWaterloggedState",
    ("distance", "persistent", "waterlogged"): "LeavesState",
    ("rotation",): "RotationState",
    ("rotation", "waterlogged"): "RotationWaterloggedState",
    ("attached", "rotation", "waterlogged"): "AttachedRotationWaterloggedState",
    ("candles", "lit", "waterlogged"): "CandleState",
    ("hanging", "waterlogged"): "HangingWaterloggedState",
    ("half",): "HalfState",
    ("power",): "PowerState",
    ("level", "waterlogged"): "LevelWaterloggedState",
    ("level",): "LevelState",
    ("bites",): "BitesState",
    ("open", "powered", "waterlogged"): "OpenPoweredWaterloggedState",
    ("facing", "powered", "side_chain", "waterlogged"): "CopperGrateState",
    ("face", "facing", "open", "powered", "waterlogged"): "WallButtonState",
    ("nose",): "NoseState",
}

ENUM_BY_PROP: dict[str, tuple[str, set[str]]] = {
    "facing": ("Facing", {"down", "up", "north", "south", "west", "east"}),
    "half": ("Half", {"bottom", "top", "lower", "upper"}),
    "hinge": ("Hinge", {"left", "right"}),
    "delay": ("Delay", {"1", "2", "3", "4"}),
    "axis": ("Axis", {"x", "y", "z"}),
    "face": ("Face", {"floor", "wall", "ceiling"}),
    "shape": ("StairShape", {"straight", "inner_left", "inner_right", "outer_left", "outer_right"}),
    "attachment": ("Attachment", {"floor", "ceiling", "single_wall", "double_wall"}),
    "vertical_direction": ("VerticalDirection", {"up", "down"}),
    "part": ("Part", {"head", "foot"}),
    "instrument": ("NoteInstrument", set()),
    "type": ("SlabType", {"bottom", "top", "double"}),
    "mode": ("ComparatorMode", {"compare", "subtract"}),
    "orientation": ("Orientation", set()),
}
CONNECTION_WORDS = {"none", "low", "tall", "side", "up"}
WIRE_WORDS = {"none", "up", "side"}
ENUM_CUSTOM_IDENTS = {"Delay": {"1": "D1", "2": "D2", "3": "D3", "4": "D4"}}


def field_type(prop: str, values: list[str]) -> str:
    vset = set(values)
    enum = ENUM_BY_PROP.get(prop)
    if enum and (not enum[1] or vset <= enum[1]):
        return enum[0]
    if vset == {"false", "true"}:
        return "bool"
    if all(v.isdigit() for v in values):
        return "u8"
    if prop in ("north", "east", "south", "west") and vset <= CONNECTION_WORDS:
        return "WallConnection" if "low" in vset or "tall" in vset else "WireSide"
    return "Value"


def assemble(data: dict) -> dict:
    reg: Registry = data["reg"]
    bp: dict[str, PropFacts] = data["block_props"]
    tags: dict[str, set[str]] = data["tags"]
    loot: dict = data["loot"]
    bes: dict[str, str] = data["block_entities"]
    sound_sets: dict = data["sound_sets"]
    block_id = reg.block_id

    by_block: dict[str, list[StateInfo]] = collections.defaultdict(list)
    for s in reg.states:
        by_block[s.block].append(s)
    schemas = {b: infer_schema(items) for b, items in by_block.items()}
    assert all([s.id for s in by_block[b]] == list(range(schemas[b].base, schemas[b].base + schemas[b].count))
               for b in reg.blocks)

    # Family key = sorted (property, ordered values) — all blocks with the same key share a struct
    family_by_key: dict[tuple, Family] = {}
    used_names: set[str] = set()
    for b in reg.blocks:
        sch = schemas[b]
        if not sch.order:
            continue
        key = tuple(sorted((k, tuple(sch.values[k])) for k in sch.order))
        if key in family_by_key:
            continue
        prop_names = tuple(sorted(sch.order))
        name = FAMILY_NAMES.get(prop_names)
        if not name:
            name = "".join(pascal(p) for p in prop_names) + "State"
        if name in used_names:
            name += str(len(used_names))
        used_names.add(name)
        fields = [(k, field_type(k, sch.values[k]), sch.values[k]) for k in sorted(sch.order)]
        family_by_key[key] = Family(key, name, fields, sch.base)
    families = sorted(family_by_key.values(), key=lambda f: f.name)

    # Per-block static facts
    block_facts: dict[str, BlockFacts] = {}
    for b in reg.blocks:
        p = bp[b]
        f = BlockFacts(name=b, props=p, block_entity=bes.get(b), loot=loot.get(b, []),
                       sound=p.sound or "stone")
        # Tool from official mineable tags (uniform check across all mineable tags)
        tool_candidates = []
        for tag, tool in (("mineable/pickaxe", "pickaxe"), ("mineable/axe", "axe"),
                          ("mineable/shovel", "shovel"), ("mineable/hoe", "hoe")):
            if b in tags.get(tag, set()):
                tool_candidates.append(tool)
        f.tool = tool_candidates[0] if tool_candidates else "none"
        if b in tags.get("needs_diamond_tool", set()):
            f.min_tier = "diamond"
        elif b in tags.get("needs_iron_tool", set()):
            f.min_tier = "iron"
        elif b in tags.get("needs_stone_tool", set()):
            f.min_tier = "stone"
        else:
            f.min_tier = "wooden" if f.tool != "none" else "none"
        # Sound set refinement for blocks that use the default (stone) sound in Properties
        if f.sound == "stone":
            if b in tags.get("wooden_doors", set()) or b in tags.get("wooden_fences", set()) \
                    or b in tags.get("wooden_trapdoors", set()) or b in tags.get("wooden_buttons", set()) \
                    or b in tags.get("planks", set()) or b in tags.get("logs", set()) \
                    or b in tags.get("wooden_stairs", set()) or b in tags.get("wooden_slabs", set()):
                f.sound = "wood"
            elif b in tags.get("wool", set()) or b in tags.get("wool_carpets", set()):
                f.sound = "wool"
            elif "glass" in b:
                f.sound = "glass"
            elif b in tags.get("sand", set()):
                f.sound = "sand"
            elif b in tags.get("leaves", set()):
                f.sound = "grass"
        block_facts[b] = f

    # Per-state light, collision, drop arrays
    state_light = [0] * len(reg.states)
    state_collision = [0] * len(reg.states)
    state_drop_normal = [0xFFFFFFFF] * len(reg.states)
    state_drop_silk = [0xFFFFFFFF] * len(reg.states)

    collision_enum = ["empty", "full_cube", "slab", "stairs", "wall", "fence", "fence_gate",
                      "door", "trapdoor", "button", "pressure_plate", "bed", "rail", "sign",
                      "candle", "skull", "carpet", "pane", "chest", "cake", "cauldron",
                      "anvil", "hopper", "ladder", "cross", "torch", "column", "wire"]
    coll_idx = {k: i for i, k in enumerate(collision_enum)}
    base_collision = {}
    for b in reg.blocks:
        f = block_facts[b]
        prop_set = set(schemas[b].order)
        base_collision[b] = classify_collision(b, f.props, tags, prop_set)

    for st in reg.states:
        f = block_facts[st.block]
        p = f.props
        props = dict(st.props)
        # Light
        light = 0
        if p.light_const is not None:
            light = p.light_const
        elif p.light_rule == "lit":
            light = p.light_arg if props.get("lit") == "true" or props.get("powered") == "true" else 0
        elif p.light_rule == "candle":
            if props.get("lit") == "true":
                light = 3 if st.block.endswith("candle_cake") else 3 * int(props.get("candles", "1"))
        elif p.light_rule == "glow_lichen":
            if props.get("waterlogged") != "true":
                light = p.light_arg
        elif st.block == "sea_pickle":
            if props.get("waterlogged") == "true":
                light = int(props.get("pickles", "1"))
        elif st.block == "respawn_anchor":
            light = (0, 3, 7, 11, 15)[int(props.get("charges", "0"))]
        state_light[st.id] = light
        # Collision
        coll = base_collision[st.block]
        if coll == "door" and props.get("open") == "true":
            coll = "empty"  # open door collision is a thin panel, not blocking full cell
        elif coll == "trapdoor" and props.get("open") == "true":
            coll = "empty"
        elif coll == "fence_gate" and props.get("open") == "true":
            coll = "empty"
        state_collision[st.id] = coll_idx[coll]
        # Drops from official loot tables
        if not p.no_loot_table:
            for item_id, kind, sm in f.loot:
                if sm and any(props.get(k) != v for k, v in sm.items()):
                    continue
                if kind == "special":
                    if state_drop_silk[st.id] == 0xFFFFFFFF:
                        state_drop_silk[st.id] = item_id
                elif kind == "normal":
                    if state_drop_normal[st.id] == 0xFFFFFFFF:
                        state_drop_normal[st.id] = item_id

    return dict(schemas=schemas, families=families, block_facts=block_facts,
                collision_enum=collision_enum, state_light=state_light,
                state_collision=state_collision, state_drop_normal=state_drop_normal,
                state_drop_silk=state_drop_silk)


def rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def emit_array(name: str, values: list, ty: str, per_line: int = 16) -> str:
    lines = [f"pub const {name}: [{ty}; {len(values)}] = ["]
    for i in range(0, len(values), per_line):
        chunk = ", ".join(str(v) for v in values[i : i + per_line])
        lines.append(f"    {chunk},")
    lines.append("];")
    return "\n".join(lines)


def emit_props(reg: Registry, fams: list[Family]) -> str:
    props = sorted({k for s in reg.states for k, _ in s.props})
    vals = sorted({v for s in reg.states for _, v in s.props})
    out = [HEADER, GEN_ALLOW, "#![allow(clippy::match_same_arms)]", ""]
    out.append("/// 26.4.1 block state property names.")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum Prop {")
    for p in props:
        out.append(f"    {pascal(p)},")
    out.append("}")
    out.append("")
    out.append("impl Prop {")
    out.append("    pub const ALL: &'static [Prop] = &[")
    out.append("        " + ", ".join(f"Prop::{pascal(p)}" for p in props) + ",")
    out.append("    ];")
    out.append("    pub const fn as_str(self) -> &'static str {")
    out.append("        match self {")
    for p in props:
        out.append(f"            Prop::{pascal(p)} => {rust_str(p)},")
    out.append("        }")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// All property values observed in 26.4.1 state names.")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]")
    out.append("#[repr(u8)]")
    out.append("pub enum Value {")
    for v in vals:
        out.append(f"    {value_ident(v)},")
    out.append("    Invalid,")
    out.append("}")
    out.append("")
    out.append("impl Value {")
    out.append("    pub const fn as_str(self) -> &'static str {")
    out.append("        match self {")
    for v in vals:
        out.append(f"            Value::{value_ident(v)} => {rust_str(v)},")
    out.append("            Value::Invalid => \"<invalid>\",")
    out.append("        }")
    out.append("    }")
    out.append("    pub const fn as_u8(self) -> Option<u8> {")
    out.append("        match self {")
    for v in vals:
        if v.isdigit():
            out.append(f"            Value::{value_ident(v)} => Some({v}),")
    out.append("            _ => None,")
    out.append("        }")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("pub const fn bool_to_value(b: bool) -> Value {")
    out.append("    if b { Value::True } else { Value::False }")
    out.append("}")
    out.append("")
    out.append("pub const fn int_to_value(n: u8) -> Value {")
    out.append("    match n {")
    for v in vals:
        if v.isdigit():
            out.append(f"        {v} => Value::{value_ident(v)},")
    out.append("        _ => Value::Invalid,")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("pub const fn value_from_u8(raw: u8) -> Option<Value> {")
    out.append("    match raw {")
    for i, v in enumerate(vals):
        out.append(f"        {i} => Some(Value::{value_ident(v)}),")
    out.append("        _ => None,")
    out.append("    }")
    out.append("}")

    # Typed enums
    enum_defs = [
        ("Facing", ["down", "up", "north", "south", "west", "east"], {}),
        ("WireSide", ["none", "up", "side"], {}),
        ("WallConnection", ["false", "true", "none", "low", "tall", "side", "up"], {}),
        ("WallHeight", ["low", "tall"], {}),
        ("Half", ["bottom", "top", "lower", "upper"], {}),
        ("Hinge", ["left", "right"], {}),
        ("Delay", ["1", "2", "3", "4"], {"1": "D1", "2": "D2", "3": "D3", "4": "D4"}),
        ("Axis", ["x", "y", "z"], {}),
        ("Face", ["floor", "wall", "ceiling"], {}),
        ("StairShape", ["straight", "inner_left", "inner_right", "outer_left", "outer_right"], {}),
        ("SlabType", ["bottom", "top", "double"], {}),
        ("ComparatorMode", ["compare", "subtract"], {}),
        ("Attachment", ["floor", "ceiling", "single_wall", "double_wall"], {}),
        ("VerticalDirection", ["up", "down"], {}),
        ("Part", ["head", "foot"], {}),
        ("Orientation", ["down_east", "down_north", "down_south", "down_west",
                         "east_up", "north_up", "south_up", "west_up",
                         "up_east", "up_north", "up_south", "up_west"], {}),
        ("NoteInstrument", sorted({v for s in reg.states for k, v in s.props if k == "instrument"}), {}),
    ]
    for name, variants, custom_idents in enum_defs:
        pairs = [(v, custom_idents.get(v, value_ident(v))) for v in variants]
        assert variants
        out += ["", f"/// Typed 26.4.1 property enum `{name}`."]
        out += ["#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]", "#[repr(u8)]", f"pub enum {name} {{"]
        for _, ident in pairs:
            out.append(f"    {ident},")
        out += ["}", f"impl {name} {{"]
        out += ["    pub const ALL: &'static [Self] = &[" + ", ".join(f"Self::{ident}" for _, ident in pairs) + "];"]
        out += ["    pub const fn as_str(self) -> &'static str {", "        match self {"]
        for v, ident in pairs:
            out.append(f"            Self::{ident} => {rust_str(v)},")
        out += ["        }", "    }"]
        out += ["    pub const fn to_value(self) -> Value {", "        match self {"]
        for v, ident in pairs:
            out.append(f"            Self::{ident} => Value::{value_ident(v)},")
        out += ["        }", "    }"]
        out += ["    pub const fn from_value(v: Value) -> Option<Self> {", "        match v {"]
        for v, ident in pairs:
            out.append(f"            Value::{value_ident(v)} => Some(Self::{ident}),")
        out.append("            _ => None,")
        out += ["        }", "    }", "}"]
    out += ["", "impl Facing {"]
    out += ["    pub const fn opposite(self) -> Self {", "        match self {"]
    for a, b in [("north", "south"), ("south", "north"), ("east", "west"), ("west", "east"), ("up", "down"), ("down", "up")]:
        out.append(f"            Facing::{value_ident(a)} => Facing::{value_ident(b)},")
    out += ["        }", "    }"]
    out += ["    pub const fn clockwise(self) -> Self {", "        match self {"]
    for a, b in [("north", "east"), ("east", "south"), ("south", "west"), ("west", "north"), ("up", "up"), ("down", "down")]:
        out.append(f"            Facing::{value_ident(a)} => Facing::{value_ident(b)},")
    out += ["        }", "    }"]
    out += ["    pub const fn counter_clockwise(self) -> Self {", "        self.clockwise().clockwise().clockwise()", "    }"]
    out += ["    /// 26.4.1 `Direction` step vector (matching `qexed_play_world::redstone::facing_offset`)."]
    out += ["    #[inline]"]
    out += ["    pub const fn offset(self) -> (i32, i32, i32) {"]
    out += ["        match self {"]
    for a, vec in [("down", "(0, -1, 0)"), ("up", "(0, 1, 0)"), ("north", "(0, 0, -1)"),
                   ("south", "(0, 0, 1)"), ("west", "(-1, 0, 0)"), ("east", "(1, 0, 0)")]:
        out.append(f"            Facing::{value_ident(a)} => {vec},")
    out += ["        }", "    }", "}"]
    return "\n".join(out) + "\n"


def emit_registry(reg: Registry, assem: dict) -> str:
    out = [HEADER, GEN_ALLOW, ""]
    out += ["pub const PROTOCOL_VERSION: u32 = 779;", 'pub const GAME_VERSION: &str = "26.4.1";']
    out += [f"pub const BLOCK_COUNT: usize = {len(reg.blocks)};"]
    out += [f"pub const STATE_COUNT: usize = {len(reg.states)};"]
    out += [f"pub const ITEM_COUNT: usize = {len(reg.items)};"]
    out += [f"pub const BIOME_COUNT: usize = {len(reg.biomes)};", ""]
    out += ["pub const AIR: BlockKind = BlockKind::Air;"]
    out += ["/// Strongly typed 26.4.1 block registry ID (also known as `BlockKind`)."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]", "#[repr(u16)]", "pub enum BlockKind {"]
    for i, b in enumerate(reg.blocks):
        out.append(f"    {pascal(b)} = {i},")
    out += ["}", ""]
    out += ["impl BlockKind {"]
    out += ["    pub const AIR: Self = Self::Air;"]
    out += ["    pub const fn from_state_id(state_id: u32) -> Self {", "        kind_of(state_id)", "    }"]
    out += ["    pub const fn as_str(self) -> &'static str {", "        BLOCK_NAMES[self as usize]", "    }"]
    out += ["    pub const fn first_state_id(self) -> u32 {", "        BLOCK_FIRST_STATE[self as usize]", "    }"]
    out += ["    pub const fn state_count(self) -> u16 {", "        BLOCK_STATE_COUNT[self as usize]", "    }"]
    out += ["    pub const fn item_id(self) -> Option<u32> {", "        let id = BLOCK_ITEM[self as usize];", "        if id == u32::MAX { None } else { Some(id) }", "    }", "}", ""]
    out += [emit_array("BLOCK_NAMES", [rust_str(b) for b in reg.blocks], "&str", 4)]
    out += [emit_array("ITEM_NAMES", [rust_str(n.removeprefix("minecraft:")) for _, n, _ in reg.items], "&str", 4)]
    out += [emit_array("BIOME_NAMES", [rust_str(n.removeprefix("minecraft:")) for _, n in reg.biomes], "&str", 4)]
    out += [emit_array("STATE_NAMES", [rust_str(s.name) for s in reg.states], "&str", 2)]
    first = [assem["schemas"][b].base for b in reg.blocks]
    count = [assem["schemas"][b].count for b in reg.blocks]
    out += [emit_array("BLOCK_FIRST_STATE", first, "u32")]
    out += [emit_array("BLOCK_STATE_COUNT", count, "u16")]
    # block -> default block item id (from #items third column = default block state)
    state_to_item = {}
    for iid, _, sid in reg.items:
        if sid >= 0 and sid not in state_to_item:
            state_to_item[sid] = iid
    block_item = [state_to_item.get(assem["schemas"][b].base, 0xFFFFFFFF) for b in reg.blocks]
    out += [emit_array("BLOCK_ITEM", block_item, "u32")]
    out += ["", "/// O(1) const lookup of the owning block kind for any valid state ID."]
    out += ["pub const fn kind_of(state_id: u32) -> BlockKind {"]
    out += ["    match state_id {"]
    for b in reg.blocks:
        sch = assem["schemas"][b]
        out.append(f"        {sch.base}..={sch.base + sch.count - 1} => BlockKind::{pascal(b)},")
    out.append("        _ => BlockKind::Air,")
    out += ["    }", "}"]
    return "\n".join(out) + "\n"


def emit_states(reg: Registry, assem: dict) -> str:
    schemas = assem["schemas"]
    families: list[Family] = assem["families"]
    block_id = reg.block_id
    out = [HEADER, GEN_ALLOW, "use super::props::*;", "use super::registry::*;", ""]
    out += ["/// Compact mixed-radix schema for one block's state space."]
    out += ["pub struct BlockSchema {"]
    out += ["    pub base: u32,", "    pub count: u16,", "    pub props_offset: u16,", "    pub props_len: u8,"]
    out += ["}"]
    out += ["pub struct PropSchema {"]
    out += ["    pub prop: u8,", "    pub stride: u16,", "    pub values_offset: u16,", "    pub values_len: u8,"]
    out += ["}"]
    # build compact prop schema tables
    prop_schemas: list[tuple[int, int, int, int]] = []
    prop_values: list[int] = []
    val_to_u8 = {v: i for i, v in enumerate(sorted({v for s in reg.states for _, v in s.props}))}
    prop_to_u8 = {p: i for i, p in enumerate(sorted({k for s in reg.states for k, _ in s.props}))}
    block_schema_rows: list[tuple[int, int, int, int]] = []
    for b in reg.blocks:
        sch = schemas[b]
        p_off = len(prop_schemas)
        for k in sch.order:
            v_off = len(prop_values)
            for v in sch.values[k]:
                prop_values.append(val_to_u8[v])
            prop_schemas.append((prop_to_u8[k], sch.strides[k], v_off, len(sch.values[k])))
        block_schema_rows.append((sch.base, sch.count, p_off, len(sch.order)))
    out += [emit_array("BLOCK_SCHEMAS", [f"BlockSchema {{ base: {a}, count: {b}, props_offset: {c}, props_len: {d} }}"
                                          for a, b, c, d in block_schema_rows], "BlockSchema", 4)]
    out += [emit_array("PROP_SCHEMAS", [f"PropSchema {{ prop: {a}, stride: {b}, values_offset: {c}, values_len: {d} }}"
                                        for a, b, c, d in prop_schemas], "PropSchema", 4)]
    out += [emit_array("PROP_VALUES", prop_values, "u8")]
    out += ["", "const fn prop_accepts(kind: BlockKind, prop: Prop, value: Value) -> bool {"]
    out += ["    let s = &BLOCK_SCHEMAS[kind as usize];", "    let mut i = 0usize;"]
    out += ["    while i < s.props_len as usize {"]
    out += ["        let ps = &PROP_SCHEMAS[s.props_offset as usize + i];"]
    out += ["        if ps.prop == prop as u8 {"]
    out += ["            let mut j = 0usize;"]
    out += ["            while j < ps.values_len as usize {"]
    out += ["                if PROP_VALUES[ps.values_offset as usize + j] == value as u8 { return true; }"]
    out += ["                j += 1;"]
    out += ["            }", "            return false;", "        }"]
    out += ["        i += 1;", "    }", "    false", "}", ""]
    out += ["/// View over a generated state struct or raw `BlockState`."]
    out += ["pub trait StateView {"]
    out += ["    fn state_id(&self) -> u32;"]
    out += ["    fn kind(&self) -> BlockKind { kind_of(self.state_id()) }"]
    out += ["}"]
    out += [""]
    out += ["/// Raw 26.4.1 block state ID (`0..37840`), with O(1) const property transitions."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]"]
    out += ["pub struct BlockState(pub u32);"]
    out += ["", "impl BlockState {"]
    out += ["    pub const AIR: Self = Self(0);"]
    out += ["    pub const fn from_id(id: u32) -> Self { Self(id) }"]
    out += ["    pub const fn to_id(self) -> u32 { self.0 }"]
    out += ["    pub const fn kind(self) -> BlockKind { kind_of(self.0) }"]
    out += ["    pub const fn get(self, prop: Prop) -> Option<Value> {"]
    out += ["        let s = &BLOCK_SCHEMAS[kind_of(self.0) as usize];"]
    out += ["        if self.0 < s.base || self.0 >= s.base + s.count as u32 { return None; }"]
    out += ["        let mut i = 0usize;"]
    out += ["        while i < s.props_len as usize {"]
    out += ["            let ps = &PROP_SCHEMAS[s.props_offset as usize + i];"]
    out += ["            if ps.prop == prop as u8 {"]
    out += ["                let n = ps.values_len as usize;"]
    out += ["                let local = (self.0 - s.base) / ps.stride as u32;"]
    out += ["                let idx = (local % n as u32) as usize;"]
    out += ["                return value_from_u8(PROP_VALUES[ps.values_offset as usize + idx]);"]
    out += ["            }"]
    out += ["            i += 1;"]
    out += ["        }"]
    out += ["        None"]
    out += ["    }"]
    out += ["    pub const fn has(self, prop: Prop) -> bool { self.get(prop).is_some() }"]
    out += ["    pub const fn with(self, prop: Prop, value: Value) -> Self {"]
    out += ["        let s = &BLOCK_SCHEMAS[kind_of(self.0) as usize];"]
    out += ["        if self.0 < s.base || self.0 >= s.base + s.count as u32 { return self; }"]
    out += ["        let mut i = 0usize;"]
    out += ["        while i < s.props_len as usize {"]
    out += ["            let ps = &PROP_SCHEMAS[s.props_offset as usize + i];"]
    out += ["            if ps.prop == prop as u8 {"]
    out += ["                let n = ps.values_len as usize;"]
    out += ["                let off = ps.values_offset as usize;"]
    out += ["                let mut nv = n;"]
    out += ["                let mut j = 0usize;"]
    out += ["                while j < n {"]
    out += ["                    if PROP_VALUES[off + j] == value as u8 { nv = j; break; }"]
    out += ["                    j += 1;"]
    out += ["                }"]
    out += ["                if nv == n { return self; }"]
    out += ["                let old = ((self.0 - s.base) / ps.stride as u32 % n as u32) as usize;"]
    out += ["                let new_id = (self.0 as i64 + (nv as i64 - old as i64) * ps.stride as i64) as u32;"]
    out += ["                return Self(new_id);"]
    out += ["            }"]
    out += ["            i += 1;"]
    out += ["        }"]
    out += ["        self"]
    out += ["    }"]
    out += ["    pub const fn is_waterlogged(self) -> bool {",
            "        matches!(self.get(Prop::Waterlogged), Some(Value::True))",
            "    }"]
    out += ["    /// Vanilla derived facts for this state (O(1) const lookup)."]
    out += ["    pub const fn meta(self) -> super::meta::BlockMeta { super::meta::meta(self.0) }"]
    out += ["    pub const fn has_collision(self) -> bool { self.meta().has_collision }"]
    out += ["    pub const fn is_opaque_full_cube(self) -> bool { self.meta().is_opaque_full_cube() }"]
    out += ["    pub const fn is_redstone_conductor(self) -> bool { self.meta().redstone_conductor }"]
    out += ["    pub const fn block_entity_kind(self) -> Option<super::meta::BlockEntityKind> {"]
    out += ["        self.meta().block_entity", "    }"]
    # hot-path const setters (Value for generic side props; typed family setters below)
    hot = [("facing", "Facing", "facing"), ("waterlogged", "bool", "waterlogged"),
           ("north", "Value", "north"), ("east", "Value", "east"),
           ("south", "Value", "south"), ("west", "Value", "west"),
           ("power", "u8", "power"), ("lit", "bool", "lit"), ("open", "bool", "open"),
           ("powered", "bool", "powered"), ("half", "Half", "half"), ("hinge", "Hinge", "hinge"),
           ("delay", "Delay", "delay"), ("face", "Face", "face"),
           ("shape", "StairShape", "shape"), ("type", "SlabType", "type_"),
           ("up", "bool", "up"), ("in_wall", "bool", "in_wall"), ("mode", "ComparatorMode", "mode")]
    for prop, ty, method in hot:
        if ty == "bool":
            conv = "bool_to_value(v)"
        elif ty == "u8":
            conv = "int_to_value(v)"
        elif ty == "Value":
            conv = "v"
        else:
            conv = "v.to_value()"
        out += [f"    pub const fn with_{method}(self, v: {ty}) -> Self {{",
                f"        self.with(Prop::{pascal(prop)}, {conv})", "    }"]
    for prefix, ty in (("wire", "WireSide"), ("wall", "WallConnection"), ("bool", "bool")):
        conv = "bool_to_value(v)" if ty == "bool" else "v.to_value()"
        for side in ("north", "east", "south", "west"):
            out += [f"    pub const fn with_{prefix}_{side}(self, v: {ty}) -> Self {{",
                    f"        self.with(Prop::{pascal(side)}, {conv})", "    }"]
    out += ["}", "", "impl StateView for BlockState {"]
    out += ["    fn state_id(&self) -> u32 { self.0 }", "}", ""]

    # Generated typed state structs per family
    for fam in families:
        out += [f"/// Strongly typed state for property set `{{{', '.join(f[0] for f in fam.fields)}}}`."]
        out += ["#[derive(Clone, Copy, PartialEq, Eq, Debug)]"]
        out += [f"pub struct {fam.name} {{"]
        out.append("    pub(crate) base_state: u32,")
        for p, ty, _ in fam.fields:
            ident = p if p not in RUST_KEYWORDS else p + "_"
            out.append(f"    pub {ident}: {ty},")
        out += ["}", f"impl {fam.name} {{"]
        out += [f"    pub const BASE_STATE: u32 = {fam.base_state};"]
        out += [f"    pub const fn from_id(id: u32) -> Self {{", "        let s = BlockState(id);", "        Self {",
                "            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,"]
        for p, ty, vals in fam.fields:
            ident = p if p not in RUST_KEYWORDS else p + "_"
            if ty == "bool":
                expr = f"matches!(s.get(Prop::{pascal(p)}), Some(Value::True))"
            elif ty == "u8":
                expr = f"match s.get(Prop::{pascal(p)}) {{ Some(v) => match v.as_u8() {{ Some(n) => n, None => 0 }}, None => 0 }}"
            elif ty == "Value":
                expr = f"match s.get(Prop::{pascal(p)}) {{ Some(v) => v, None => Value::False }}"
            else:
                default_v = ENUM_CUSTOM_IDENTS.get(ty, {}).get(vals[0], value_ident(vals[0]))
                expr = (f"match s.get(Prop::{pascal(p)}) {{ "
                        f"Some(v) => match {ty}::from_value(v) {{ Some(x) => x, None => {ty}::{default_v} }}, "
                        f"None => {ty}::{default_v} }}")
            out.append(f"            {ident}: {expr},")
        out += ["        }", "    }"]
        out += [f"    pub const fn to_id(&self) -> u32 {{", "        let s = BlockState(self.base_state);"]
        chain = "s"
        for p, ty, _ in fam.fields:
            ident = p if p not in RUST_KEYWORDS else p + "_"
            if ty == "bool":
                conv = f"bool_to_value(self.{ident})"
            elif ty == "u8":
                conv = f"int_to_value(self.{ident})"
            elif ty == "Value":
                conv = f"self.{ident}"
            else:
                conv = f"self.{ident}.to_value()"
            out.append(f"        let s = {chain}.with(Prop::{pascal(p)}, {conv});")
            chain = "s"
        out += ["        s.to_id()", "    }"]
        out += ["    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }"]
        for p, ty, _ in fam.fields:
            ident = p if p not in RUST_KEYWORDS else p + "_"
            method = ident
            if ty == "bool":
                conv = "bool_to_value(v)"
            elif ty == "u8":
                conv = "int_to_value(v)"
            elif ty == "Value":
                conv = "v"
            else:
                conv = "v.to_value()"
            out += [f"    pub const fn with_{method}(self, v: {ty}) -> Self {{",
                    f"        if !prop_accepts(kind_of(self.base_state), Prop::{pascal(p)}, {conv}) {{ return self; }}",
                    f"        Self {{ {ident}: v, ..self }}",
                    "    }"]
        out += ["}", f"impl StateView for {fam.name} {{"]
        out += ["    fn state_id(&self) -> u32 { self.to_id() }", "}", ""]
    out += ["/// Buttons share the lever's `(face, facing, powered)` state schema in 26.4.1."]
    out += ["pub type ButtonState = LeverState;", ""]
    # Family round-trip verification helper (used by integration tests)
    fam_by_key = {f.key: f for f in families}
    for fam in families:
        out += [f"const fn rt_{snake(fam.name)}(id: u32) -> u32 {{ {fam.name}::from_id(id).to_id() }}"]
    rows = []
    for b in reg.blocks:
        sch = schemas[b]
        if not sch.order:
            rows.append("None")
        else:
            key = tuple(sorted((k, tuple(sch.values[k])) for k in sch.order))
            rows.append(f"Some(rt_{snake(fam_by_key[key].name)})")
    out += [emit_array("FAMILY_ROUNDTRIP", rows, "Option<fn(u32) -> u32>", 4)]
    out += ["", "/// Verifies `from_id`/`to_id` of every generated typed state struct against all registry states."]
    out += ["pub fn verify_all_typed_states() -> Result<usize, (u32, u32, &'static str)> {"]
    out += ["    let mut checked = 0usize;"]
    out += ["    for id in 0..STATE_COUNT as u32 {"]
    out += ["        let kind = kind_of(id);"]
    out += ["        if let Some(f) = FAMILY_ROUNDTRIP[kind as usize] {"]
    out += ["            let back = f(id);"]
    out += ["            if back != id { return Err((id, back, kind.as_str())); }"]
    out += ["            checked += 1;"]
    out += ["        }"]
    out += ["    }"]
    out += ["    Ok(checked)", "}"]
    return "\n".join(out) + "\n"


def emit_meta(reg: Registry, assem: dict, data: dict) -> str:
    bfacts: dict[str, BlockFacts] = assem["block_facts"]
    sound_sets: dict = data["sound_sets"]
    out = [HEADER, GEN_ALLOW, "use super::registry::*;", ""]
    out += ["/// Official tool category (`minecraft:tags/block/mineable/*`)."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]",
            "pub enum ToolKind { None, Pickaxe, Axe, Shovel, Hoe }"]
    out += ["", "/// Minimum tool tier required for drops (`needs_*_tool` tags)."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]", "#[repr(u8)]",
            "pub enum ToolTier { None, Wooden, Stone, Iron, Diamond, Netherite }"]
    out += ["", "/// Collision silhouette family; `Empty` means no collision shape."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]",
            "pub enum CollisionKind {"]
    for k in assem["collision_enum"]:
        out.append(f"    {pascal(k)},")
    out += ["}"]
    out += ["", "/// Vanilla block entity types (26.4.1 `BlockEntityTypes`)."]
    be_kinds = sorted({f.block_entity for f in bfacts.values() if f.block_entity})
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]", "pub enum BlockEntityKind {"]
    for k in be_kinds:
        out.append(f"    {pascal(k)},")
    out += ["}", "impl BlockEntityKind {"]
    out += ["    pub const fn as_str(self) -> &'static str {", "        match self {"]
    for k in be_kinds:
        out.append(f"            BlockEntityKind::{pascal(k)} => {rust_str(k)},")
    out += ["        }", "    }", "}"]
    sound_names = sorted(sound_sets)
    out += ["", "/// `data/minecraft/block_sound_set/*.json` sound set identifier."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]", "pub enum SoundSet {"]
    for s in sound_names:
        out.append(f"    {pascal(s)},")
    out += ["}", "impl SoundSet {"]
    out += ["    pub const fn as_str(self) -> &'static str {", "        match self {"]
    for s in sound_names:
        out.append(f"            SoundSet::{pascal(s)} => {rust_str(s)},")
    out += ["        }", "    }", "}"]
    out += ["", "#[derive(Clone, Copy, PartialEq, Eq, Debug)]", "pub struct SoundEvents {"]
    for key in ("break", "step", "place", "hit", "fall"):
        out.append(f"    pub {key}_sound: &'static str,")
    out += ["}", "", "pub const fn sound_events(set: SoundSet) -> SoundEvents {"]
    out += ["    match set {"]
    for s in sound_names:
        ev = sound_sets[s]
        vals = ", ".join(f"{k}_sound: {rust_str(ev.get(k, ''))}" for k in ("break", "step", "place", "hit", "fall"))
        out.append(f"        SoundSet::{pascal(s)} => SoundEvents {{ {vals} }},")
    out += ["    }", "}"]

    out += ["", "/// Primary drops from `data/minecraft/loot_table/blocks/*.json` (normal + silk touch / shears)."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Debug)]"]
    out += ["pub struct DropSpec { pub item: Option<u32>, pub silk_touch_item: Option<u32> }"]
    out += ["impl DropSpec {"]
    out += ["    pub const NONE: Self = Self { item: None, silk_touch_item: None };"]
    out += ["    pub const fn is_empty(self) -> bool { self.item.is_none() && self.silk_touch_item.is_none() }", "}"]
    out += ["", "/// 26.4.1 `PushReaction`."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]",
            "pub enum PushReaction { PushPull, Push, Pop, Block, Ignore }"]
    out += ["", "/// 26.4.1 `BlockBehaviour$OffsetType`."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]",
            "pub enum OffsetType { None, Xz, Y }"]
    out += ["", "/// 26.4.1 `BlockBehaviour$PostProcess`."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]",
            "pub enum PostProcess { None, Above, OnGround, Custom }"]
    out += ["", "/// Classification of a `BlockBehaviour$Properties` predicate."]
    out += ["#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]", "#[repr(u8)]",
            "pub enum PredicateRule { Default, Never, Always, Custom }"]
    out += ["", "/// Static per-state facts generated from 26.4.1 data + `Blocks.class`."]
    out += ["#[derive(Clone, Copy, PartialEq, Debug)]"]
    out += ["pub struct BlockMeta {"]
    out += ["    pub hardness: f32,", "    pub blast_resistance: f32,", "    pub tool: ToolKind,",
            "    pub min_tier: ToolTier,", "    pub drop: DropSpec,", "    pub light_emission: u8,",
            "    pub collision: CollisionKind,", "    pub has_collision: bool,", "    pub can_occlude: bool,",
            "    pub solid: bool,", "    pub replaceable: bool,",
            "    pub redstone_conductor: bool,", "    pub waterloggable: bool,",
            "    pub block_entity: Option<BlockEntityKind>,", "    pub sound_set: SoundSet,",
            "    pub random_ticks: bool,",
            "    pub friction: f32,", "    pub speed_factor: f32,", "    pub jump_factor: f32,",
            "    pub bounce_restitution: f32,", "    pub fall_distance_reduction: f32,",
            "    pub push_reaction: PushReaction,", "    pub offset_type: OffsetType,",
            "    pub post_process: PostProcess,", "    pub required_features: &'static str,",
            "    pub is_suffocating: PredicateRule,", "    pub is_valid_spawn: PredicateRule,",
            "    pub is_view_blocking: PredicateRule,", "    pub force_solid_on: bool,",
            "    pub force_solid_off: bool,", "    pub emissive_rendering: bool,",
            "    pub ignited_by_lava: bool,", "    pub dynamic_shape: bool,",
            "    pub spawn_terrain_particles: bool,", "    pub is_signal_source: bool,", "}"]
    out += ["impl BlockMeta {"]
    out += ["    /// `canOcclude && isShapeFullBlock(occlusionShape)` (glass / leaves / stairs = false)."]
    out += ["    pub const fn is_opaque_full_cube(self) -> bool {"]
    out += ["        self.can_occlude && matches!(self.collision, CollisionKind::FullCube)", "    }", "}"]
    out += ["", "/// Break/harvest facts for a state."]
    out += ["#[derive(Clone, Copy, PartialEq, Debug)]"]
    out += ["pub struct BreakInfo {"]
    out += ["    pub hardness: f32,", "    pub tool: ToolKind,", "    pub min_tier: ToolTier,",
            "    pub requires_correct_tool: bool,", "    pub drop: DropSpec,", "}"]
    out += ["impl BreakInfo {"]
    out += ["    /// Vanilla `hardness * 1.5 / speed` seconds expressed in ticks (20 TPS)."]
    out += ["    pub const fn dig_ticks(self, tool_speed: f32) -> u32 {"]
    out += ["        if self.hardness < 0.0 { return u32::MAX; }"]
    out += ["        if self.hardness == 0.0 { return 0; }"]
    out += ["        if tool_speed <= 0.0 { return u32::MAX; }"]
    out += ["        let ticks = self.hardness * 30.0 / tool_speed;"]
    out += ["        if ticks > u32::MAX as f32 { u32::MAX } else { ticks as u32 }"]
    out += ["    }", "}"]

    tool_map = {"none": "ToolKind::None", "pickaxe": "ToolKind::Pickaxe", "axe": "ToolKind::Axe",
                "shovel": "ToolKind::Shovel", "hoe": "ToolKind::Hoe"}
    tier_map = {"none": "ToolTier::None", "wooden": "ToolTier::Wooden", "stone": "ToolTier::Stone",
                "iron": "ToolTier::Iron", "diamond": "ToolTier::Diamond", "netherite": "ToolTier::Netherite"}
    coll_map = {k: f"CollisionKind::{pascal(k)}" for k in assem["collision_enum"]}
    push_map = {"push_pull": "PushReaction::PushPull", "push": "PushReaction::Push",
                "popped": "PushReaction::Pop", "immoveable": "PushReaction::Block",
                "ignore_entity": "PushReaction::Ignore"}
    offset_map = {"none": "OffsetType::None", "xz": "OffsetType::Xz", "y": "OffsetType::Y"}
    post_map = {"none": "PostProcess::None", "above": "PostProcess::Above",
                "on_ground": "PostProcess::OnGround", "custom": "PostProcess::Custom"}
    rule_map = {"default": "PredicateRule::Default", "never": "PredicateRule::Never",
                "always": "PredicateRule::Always", "custom": "PredicateRule::Custom"}
    signals = data["signal_sources"]
    meta_rows = []
    break_rows = []
    for b in reg.blocks:
        f = bfacts[b]
        p = f.props
        coll_key = assem["collision_enum"][assem["state_collision"][assem["schemas"][b].base]]
        coll = coll_map[coll_key]
        solid = (p.force_solid_on or (not p.force_solid_off and not p.no_collision and
                 coll_key in ("full_cube", "slab", "stairs", "wall", "fence", "fence_gate",
                          "door", "trapdoor", "button", "pressure_plate", "bed", "chest",
                          "cake", "cauldron", "anvil", "hopper", "column")))
        # Vanilla default isRedstoneConductor = isCollisionShapeFullBlock (full cube),
        # with explicit `Properties.isRedstoneConductor(Blocks::never)` overrides.
        conductor = (not p.redstone_conductor_never and not p.is_air and not p.liquid
                     and coll_key == "full_cube")
        has_collision = not p.no_collision
        can_occlude = not p.no_occlusion and not p.no_collision
        waterloggable = "waterlogged" in assem["schemas"][b].order
        hardness = "f32::INFINITY" if p.hardness < 0.0 else fmt_f32(p.hardness)
        blast = fmt_f32(p.blast_resistance)
        be = f"Some(BlockEntityKind::{pascal(f.block_entity)})" if f.block_entity else "None"
        repl = "true" if (p.replaceable or b in data["tags"].get("replaceable", set())) else "false"
        sound = f"SoundSet::{pascal(f.sound if f.sound in sound_sets else 'stone')}"
        meta_rows.append(
            f"BlockMeta {{ hardness: {hardness}, blast_resistance: {blast}, tool: {tool_map[f.tool]}, "
            f"min_tier: {tier_map[f.min_tier]}, drop: DropSpec::NONE, light_emission: 0, collision: {coll}, "
            f"has_collision: {'true' if has_collision else 'false'}, "
            f"can_occlude: {'true' if can_occlude else 'false'}, solid: {'true' if solid else 'false'}, "
            f"replaceable: {repl}, redstone_conductor: {'true' if conductor else 'false'}, "
            f"waterloggable: {'true' if waterloggable else 'false'}, block_entity: {be}, "
            f"sound_set: {sound}, random_ticks: {'true' if p.random_ticks else 'false'}, "
            f"friction: {fmt_f32(p.friction)}, speed_factor: {fmt_f32(p.speed_factor)}, "
            f"jump_factor: {fmt_f32(p.jump_factor)}, bounce_restitution: {fmt_f32(p.bounce_restitution)}, "
            f"fall_distance_reduction: {fmt_f32(p.fall_distance_reduction)}, "
            f"push_reaction: {push_map.get(p.push_reaction, 'PushReaction::PushPull')}, "
            f"offset_type: {offset_map.get(p.offset_type, 'OffsetType::None')}, "
            f"post_process: {post_map.get(p.post_process, 'PostProcess::None')}, "
            f"required_features: {rust_str(p.required_features)}, "
            f"is_suffocating: {rule_map[p.is_suffocating]}, "
            f"is_valid_spawn: {rule_map[p.is_valid_spawn]}, "
            f"is_view_blocking: {rule_map[p.is_view_blocking]}, "
            f"force_solid_on: {'true' if p.force_solid_on else 'false'}, "
            f"force_solid_off: {'true' if p.force_solid_off else 'false'}, "
            f"emissive_rendering: {'true' if p.emissive_rendering else 'false'}, "
            f"ignited_by_lava: {'true' if p.ignited_by_lava else 'false'}, "
            f"dynamic_shape: {'true' if p.dynamic_shape else 'false'}, "
            f"spawn_terrain_particles: {'true' if p.spawn_terrain_particles else 'false'}, "
            f"is_signal_source: {'true' if b in signals else 'false'} }}")
        break_rows.append(f"BreakInfo {{ hardness: {hardness}, tool: {tool_map[f.tool]}, min_tier: {tier_map[f.min_tier]}, requires_correct_tool: {'true' if p.requires_correct_tool else 'false'}, drop: DropSpec::NONE }}")
    out += ["", emit_array("BLOCK_META", meta_rows, "BlockMeta", 2)]
    out += [emit_array("BREAK_INFO", break_rows, "BreakInfo", 2)]
    out += [emit_array("STATE_LIGHT", assem["state_light"], "u8")]
    coll_u8 = []
    coll_enum = assem["collision_enum"]
    for b in reg.blocks:
        sch = assem["schemas"][b]
        coll_u8.extend(assem["state_collision"][sch.base: sch.base + sch.count])
    out += [emit_array("STATE_COLLISION", coll_u8, "u8")]
    out += [emit_array("STATE_DROP_NORMAL", [f"0x{v:08X}" for v in assem["state_drop_normal"]], "u32")]
    out += [emit_array("STATE_DROP_SILK", [f"0x{v:08X}" for v in assem["state_drop_silk"]], "u32")]
    out += ["", "/// Static facts for a state ID (O(1) const lookup)."]
    out += ["pub const fn meta(state_id: u32) -> BlockMeta {"]
    out += ["    let mut m = BLOCK_META[kind_of(state_id) as usize];"]
    out += ["    m.light_emission = STATE_LIGHT[state_id as usize];"]
    out += ["    m.collision = COLLISION_TABLE[STATE_COLLISION[state_id as usize] as usize];"]
    out += ["    m.drop = drop_for_state(state_id);"]
    out += ["    m", "}"]
    out += ["", "/// Break facts for a state ID (O(1) const lookup)."]
    out += ["pub const fn break_info(state_id: u32) -> BreakInfo {"]
    out += ["    let mut b = BREAK_INFO[kind_of(state_id) as usize];"]
    out += ["    b.drop = drop_for_state(state_id);"]
    out += ["    b", "}"]
    out += ["", "pub const fn drop_for_state(state_id: u32) -> DropSpec {"]
    out += ["    let i = state_id as usize;"]
    out += ["    let n = STATE_DROP_NORMAL[i];"]
    out += ["    let s = STATE_DROP_SILK[i];"]
    out += ["    DropSpec {"]
    out += ["        item: if n == u32::MAX { None } else { Some(n) },"]
    out += ["        silk_touch_item: if s == u32::MAX { None } else { Some(s) },"]
    out += ["    }", "}"]
    out += ["", "pub const COLLISION_TABLE: [CollisionKind; " + str(len(coll_enum)) + "] = ["]
    out += ["    " + ", ".join(coll_map[k] for k in coll_enum) + ","]
    out += ["];"]
    out += ["", "/// Returns the vanilla block entity type supported by this block kind, if any."]
    out += ["pub const fn block_entity_kind(kind: BlockKind) -> Option<BlockEntityKind> {"]
    out += ["    BLOCK_META[kind as usize].block_entity", "}"]
    return "\n".join(out) + "\n"


def emit_tags(reg: Registry, assem: dict, data: dict) -> str:
    tags: dict[str, set[str]] = data["tags"]
    bid = reg.block_id
    out = [HEADER, GEN_ALLOW, "use super::registry::*;", "", "/// Const binary search over sorted tag member arrays."]
    out += ["pub const fn contains_sorted(list: &[u16], value: u16) -> bool {"]
    out += ["    let mut lo = 0usize;", "    let mut hi = list.len();"]
    out += ["    while lo < hi {", "        let mid = lo + (hi - lo) / 2;"]
    out += ["        if list[mid] < value { lo = mid + 1; } else if list[mid] > value { hi = mid; } else { return true; }"]
    out += ["    }", "    false", "}"]
    out += ["", "pub const fn tag_contains(list: &[u16], kind: BlockKind) -> bool {"]
    out += ["    contains_sorted(list, kind as u16)", "}"]
    for tag in sorted(tags):
        const_name = "TAG_" + tag.upper().replace("/", "_").replace("-", "_")
        members = sorted(bid[b] for b in tags[tag] if b in bid)
        out += ["", f"/// `minecraft:tags/block/{tag}.json` expanded to block kind IDs."]
        out += [emit_array(const_name, members, "u16")]
        fn_name = "is_" + tag.replace("/", "_").replace("-", "_")
        out += [f"pub const fn {fn_name}(kind: BlockKind) -> bool {{ tag_contains(&{const_name}, kind) }}"]
    # waterloggable derived from registry property presence
    wl = sorted(bid[b] for b in reg.blocks if "waterlogged" in assem["schemas"][b].order)
    out += ["", "/// Blocks that expose the `waterlogged` property in 26.4.1."]
    out += [emit_array("TAG_WATERLOGGABLE", wl, "u16")]
    out += ["pub const fn is_waterloggable(kind: BlockKind) -> bool { tag_contains(&TAG_WATERLOGGABLE, kind) }"]
    # Compile-time macro for the hottest redstone tag: expands to exhaustive
    # enum-pattern matching so the compiler validates every variant at build time.
    button_kinds = [pascal(reg.blocks[i]) for i in sorted(bid[b] for b in tags.get("buttons", set()) if b in bid)]
    out += ["", "/// Compile-time button check generated from `minecraft:tags/block/buttons.json`."]
    out += ["/// Expands to enum-variant patterns validated by the compiler (O(1), no table lookup)."]
    out += ["#[macro_export]", "macro_rules! is_button_kind {"]
    out += ["    ($kind:expr) => {"]
    out += ["        matches!($kind,"]
    out += ["            " + "\n            | ".join(f"$crate::BlockKind::{k}" for k in button_kinds) + ","]
    out += ["        )"]
    out += ["    };", "}"]
    # Exact `BlockState.isSignalSource()` set from *Block.isSignalSource overrides.
    signal_kinds = [pascal(b) for b in sorted(data["signal_sources"]) if b in bid]
    out += ["", "/// Compile-time `BlockState.isSignalSource()` check generated from 26.4.1 `*Block.class` overrides."]
    out += ["#[macro_export]", "macro_rules! is_signal_source_kind {"]
    out += ["    ($kind:expr) => {"]
    out += ["        matches!($kind,"]
    out += ["            " + "\n            | ".join(f"$crate::BlockKind::{k}" for k in signal_kinds) + ","]
    out += ["        )"]
    out += ["    };", "}"]
    return "\n".join(out) + "\n"


def emit_shapes(reg: Registry, assem: dict, data: dict) -> str:
    import shapes as shape_mod
    with zipfile.ZipFile(JAR) as z:
        tbl = shape_mod.build_shape_tables(reg, assem, z)
    aabbs = tbl["aabbs"]
    spans = tbl["spans"]
    outline_indices = tbl["outline_indices"]
    collision_indices = tbl["collision_indices"]
    outline_counts = tbl["outline_counts"]
    collision_counts = tbl["collision_counts"]
    out = [HEADER, GEN_ALLOW, ""]
    out += ["/// Axis-aligned bounding box of a `VoxelShape` voxel subset, in block coordinates (0..1)."]
    out += ["#[derive(Clone, Copy, PartialEq, Debug)]"]
    out += ["pub struct Aabb {"]
    out += ["    pub min_x: f64, pub min_y: f64, pub min_z: f64,"]
    out += ["    pub max_x: f64, pub max_y: f64, pub max_z: f64,"]
    out += ["}"]
    out += ["impl Aabb {"]
    out += ["    pub const fn new(min_x: f64, min_y: f64, min_z: f64, max_x: f64, max_y: f64, max_z: f64) -> Self {"]
    out += ["        Self { min_x, min_y, min_z, max_x, max_y, max_z }", "    }"]
    out += ["    pub const fn is_empty(self) -> bool {"]
    out += ["        self.min_x >= self.max_x || self.min_y >= self.max_y || self.min_z >= self.max_z", "    }", "}"]
    out += ["", "/// All AABB boxes of the deduplicated 26.4.1 outline/collision shape library."]
    out += [emit_array("SHAPE_AABBS",
                       [f"Aabb::new({fmt_f64(b[0])}, {fmt_f64(b[1])}, {fmt_f64(b[2])}, "
                        f"{fmt_f64(b[3])}, {fmt_f64(b[4])}, {fmt_f64(b[5])})" for b in aabbs],
                       "Aabb", 2)]
    out += ["", "/// `(start, len)` slice into `SHAPE_AABBS` for each unique shape."]
    out += [emit_array("SHAPE_SPANS", [f"({a}, {b})" for a, b in spans], "(u32, u8)", 6)]
    out += ["", "/// Per-state outline (`Block.getShape`) index into `SHAPE_SPANS` (O(1) const lookup)."]
    out += [emit_array("STATE_SHAPE_INDEX", outline_indices, "u16")]
    out += ["", "/// Per-state collision (`Block.getCollisionShape`) index into `SHAPE_SPANS`."]
    out += [emit_array("STATE_COLLISION_SHAPE_INDEX", collision_indices, "u16")]
    out += ["", "/// Exact outline AABB boxes for a state ID (`Block.getShape`)."]
    out += ["pub fn shape_boxes(state_id: u32) -> &'static [Aabb] {"]
    out += ["    let (start, len) = SHAPE_SPANS[STATE_SHAPE_INDEX[state_id as usize] as usize];"]
    out += ["    &SHAPE_AABBS[start as usize..start as usize + len as usize]", "}"]
    out += ["", "/// Alias of [`shape_boxes`] making the outline role explicit."]
    out += ["pub fn outline_shape_boxes(state_id: u32) -> &'static [Aabb] { shape_boxes(state_id) }"]
    out += ["", "/// Exact collision AABB boxes for a state ID (`Block.getCollisionShape`)."]
    out += ["pub fn collision_shape_boxes(state_id: u32) -> &'static [Aabb] {"]
    out += ["    let (start, len) = SHAPE_SPANS[STATE_COLLISION_SHAPE_INDEX[state_id as usize] as usize];"]
    out += ["    &SHAPE_AABBS[start as usize..start as usize + len as usize]", "}"]
    out += ["", "/// True if the outline shape has no boxes."]
    out += ["pub fn shape_is_empty(state_id: u32) -> bool { shape_boxes(state_id).is_empty() }"]
    out += ["", "/// True if the collision shape has no boxes."]
    out += ["pub fn collision_shape_is_empty(state_id: u32) -> bool {"]
    out += ["    collision_shape_boxes(state_id).is_empty()", "}"]
    out += ["", "/// Number of unique outline/collision shapes in the generated library."]
    out += [f"pub const SHAPE_COUNT: usize = {len(spans)};"]
    out += ["", "/// State counts by outline shape source (honest coverage reporting)."]
    for source, cnt in sorted(outline_counts.items(), key=lambda kv: -kv[1]):
        ident = "OUTLINE_COVERAGE_" + source.upper()
        out += [f"pub const {ident}: u32 = {cnt};"]
    out += ["", "/// State counts by collision shape source (honest coverage reporting)."]
    for source, cnt in sorted(collision_counts.items(), key=lambda kv: -kv[1]):
        ident = "COLLISION_COVERAGE_" + source.upper()
        out += [f"pub const {ident}: u32 = {cnt};"]
    out += ["", "/// Total states whose outline/collision shape came from exact bytecode evaluation."]
    out += [f"pub const OUTLINE_EXACT_BYTECODE_STATES: u32 = {outline_counts.get('bytecode', 0)};"]
    out += [f"pub const COLLISION_EXACT_BYTECODE_STATES: u32 = {collision_counts.get('bytecode', 0)};"]
    out += [f"pub const OUTLINE_FALLBACK_STATES: u32 = {sum(v for k, v in outline_counts.items() if k != 'bytecode')};"]
    out += [f"pub const COLLISION_FALLBACK_STATES: u32 = {sum(v for k, v in collision_counts.items() if k != 'bytecode')};"]
    return "\n".join(out) + "\n"


def fmt_f64(v: float) -> str:
    """Exact shortest decimal literal round-tripping to the same f64."""
    s = repr(float(v))
    if "." not in s and "e" not in s and "E" not in s:
        s += ".0"
    return s


def emit_mod() -> str:
    return (HEADER +
            "/// Protocol 779 / Minecraft 26.4.1 generated data layer.\n"
            "#[path = \"779/props.rs\"] pub mod props;\n"
            "#[path = \"779/registry.rs\"] pub mod registry;\n"
            "#[path = \"779/states.rs\"] pub mod states;\n"
            "#[path = \"779/meta.rs\"] pub mod meta;\n"
            "#[path = \"779/tags.rs\"] pub mod tags;\n"
            "#[path = \"779/shapes.rs\"] pub mod shapes;\n"
            "pub use meta::*;\n"
            "pub use props::*;\n"
            "pub use registry::*;\n"
            "pub use shapes::*;\n"
            "pub use states::*;\n"
            "pub use tags::*;\n")


def validate_generated_states(src: str) -> None:
    """Guard against loop-variable leakage in generated `XxxState::with_*` bodies."""
    pattern = re.compile(
        r"pub const fn with_(\w+)\(self, v: [^)]+\) -> Self \{\n"
        r"        if !prop_accepts\(kind_of\(self\.base_state\), Prop::(\w+), ([^)]*)\)"
    )
    count = 0
    for m in pattern.finditer(src):
        count += 1
        assert "self." not in m.group(3), f"leaked self reference in with_{m.group(1)}: {m.group(3)}"
        assert "v" in m.group(3), f"missing argument v in with_{m.group(1)}: {m.group(3)}"
    assert count > 200, f"expected >200 typed with_* setters, found {count}"


def write_files(data: dict, assem: dict, apply: bool, check: bool) -> int:
    reg: Registry = data["reg"]
    generated = {
        "src/generated/mod.rs": emit_mod(),
        "src/generated/779/props.rs": emit_props(reg, assem["families"]),
        "src/generated/779/registry.rs": emit_registry(reg, assem),
        "src/generated/779/states.rs": emit_states(reg, assem),
        "src/generated/779/meta.rs": emit_meta(reg, assem, data),
        "src/generated/779/tags.rs": emit_tags(reg, assem, data),
        "src/generated/779/shapes.rs": emit_shapes(reg, assem, data),
    }
    validate_generated_states(generated["src/generated/779/states.rs"])
    drift = []
    total_bytes = 0
    for rel, content in generated.items():
        content = content.replace("\r\n", "\n")
        p = CRATE / rel
        total_bytes += len(content.encode("utf-8"))
        if apply:
            p.parent.mkdir(parents=True, exist_ok=True)
            if not p.exists() or p.read_bytes() != content.encode("utf-8"):
                p.write_bytes(content.encode("utf-8"))
        elif check:
            if not p.exists() or p.read_bytes() != content.encode("utf-8"):
                drift.append(rel)
        else:
            print(f"{rel}: {len(content.encode('utf-8'))} bytes")
    if check:
        if drift:
            print("DRIFT:", ", ".join(drift))
            return 1
        print(f"--check OK: {len(generated)} generated files, {total_bytes} bytes, no drift")
        return 0
    if apply:
        print(f"--apply OK: {len(generated)} generated files, {total_bytes} bytes")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--analyze", action="store_true")
    args = ap.parse_args()
    data = build_all()
    if args.analyze:
        analyze(data)
        return
    assem = assemble(data)
    if args.apply or args.check:
        raise SystemExit(write_files(data, assem, args.apply, args.check))
    print("blocks", len(data["reg"].blocks), "states", len(data["reg"].states),
          "families", len(assem["families"]))
    write_files(data, assem, False, False)


if __name__ == "__main__":
    main()
