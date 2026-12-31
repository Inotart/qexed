#!/usr/bin/env python3
"""Per-state VoxelShape AABB generation for protocol 779 / MC 26.4.1.

Static shape constants are read from the 26.4.1 jar's `*Block.<clinit>`
bytecode (via tools/jvm.py), then combined with the exact 26.4.1 state
property semantics of each high-frequency collision family. Blocks outside
those families use their exact full-cube / empty collision shape.

Coverage statistics are emitted as `SHAPE_COVERAGE_*` constants so the
generated data never claims more precision than it actually has.
"""

from __future__ import annotations

import zipfile
from typing import Any

import gen_blocks as gb
import jvm

Box = tuple[float, float, float, float, float, float]
FULL = ((0.0, 0.0, 0.0, 1.0, 1.0, 1.0),)
EMPTY: tuple[Box, ...] = ()


def _boxes(shape) -> tuple[Box, ...]:
    return shape.boxes if isinstance(shape, jvm.Shape) else EMPTY


def _stat(shape) -> tuple[Box, ...]:
    """Boxes of a static entry (Shape, RotationMap or Map)."""
    if isinstance(shape, jvm.Shape):
        return shape.boxes
    if isinstance(shape, jvm.Obj):
        if "shape" in shape.fields:
            return _stat(shape.fields["shape"])
        entries = shape.fields.get("entries", {})
        if isinstance(entries, dict) and entries:
            return _stat(next(iter(entries.values())))
    return EMPTY


def extract_shape_statics(z: zipfile.ZipFile) -> dict[str, dict[str, Any]]:
    """Run `<clinit>` of all `*Block.class` to harvest exact static VoxelShape fields."""
    vm = jvm.make_vm(z)
    vm.step_budget = 12_000
    vm.max_total_steps = 600_000
    out: dict[str, dict[str, Any]] = {}
    for n in sorted(z.namelist()):
        if not (n.startswith("net/minecraft/world/level/block/") and n.endswith("Block.class")):
            continue
        cls = n[:-6]
        short = cls.split("/")[-1]
        vm.run_clinit(cls)
        fields = {k[1]: v for k, v in vm.static.items()
                  if k[0] == cls and isinstance(v, (jvm.Shape, jvm.Obj))
                  and (isinstance(v, jvm.Shape) or v.cls in ("Map", "RotationMap"))}
        if fields:
            out[short] = fields
    return out


COLORS = ("white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
          "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black")

COLOR_COLLECTION_SUFFIX = {
    "BED": "bed", "WOOL": "wool", "WOOL_STAIRS": "wool_stairs", "WOOL_SLAB": "wool_slab",
    "STAINED_GLASS": "stained_glass", "STAINED_GLASS_PANE": "stained_glass_pane",
    "DYED_TERRACOTTA": "terracotta", "CARPET": "carpet", "BANNER": "banner",
    "WALL_BANNER": "wall_banner", "DYED_SHULKER_BOX": "shulker_box",
    "GLAZED_TERRACOTTA": "glazed_terracotta", "CONCRETE": "concrete",
    "CONCRETE_STAIRS": "concrete_stairs", "CONCRETE_SLAB": "concrete_slab",
    "CONCRETE_POWDER": "concrete_powder", "DYED_CANDLE": "candle",
    "DYED_CANDLE_CAKE": "candle_cake",
}

COPPER_COLLECTION_SUFFIX = {
    "COPPER_BARS": "copper_bars", "COPPER_CHAIN": "copper_chain",
    "COPPER_LANTERN": "copper_lantern", "COPPER_DOOR": "copper_door",
    "COPPER_TRAPDOOR": "copper_trapdoor", "COPPER_GRATE": "copper_grate",
    "COPPER_BULB": "copper_bulb", "COPPER_CHEST": "copper_chest",
    "COPPER_GOLEM_STATUE": "copper_golem_statue", "LIGHTNING_ROD": "lightning_rod",
    "CUT_COPPER_STAIRS": "cut_copper_stairs", "CUT_COPPER_SLAB": "cut_copper_slab",
    "CUT_COPPER": "cut_copper", "CHISELED_COPPER": "chiseled_copper",
    "COPPER_BLOCK": "copper_block",
}


def _blockish(c: str) -> bool:
    return c.startswith("net/minecraft/world/level/block/") and c.endswith("Block")


def build_block_factories(z: zipfile.ZipFile, reg, block_cls: dict[str, str]) -> dict[str, tuple[str, bool]]:
    """Find direct Blocks.<clinit> lambdas that construct each block with its real arguments."""
    cf = gb.ClassFile(z.read("net/minecraft/world/level/block/Blocks.class"))
    bsm = cf.bootstrap_methods()
    B = "net/minecraft/world/level/block/Blocks"

    def indy_target(idx: int):
        e = cf.cp[idx]
        if not e or e[0] != gb.CP_INVOKE_DYNAMIC:
            return None
        for a in bsm[e[1]][1]:
            mh = cf.cp[a]
            if mh and mh[0] == gb.CP_METHOD_HANDLE:
                c, n, d = cf.member(mh[2])
                return c, n, d
        return None

    methods = cf.methods
    method_new: dict[str, str] = {}
    for k, code in methods.items():
        if k.startswith("<clinit>"):
            continue
        for o, a in gb.decode(code):
            if o == 0xBB:
                cc = cf.class_name(a)
                if _blockish(cc):
                    method_new[k] = cc
                    break

    out: dict[str, tuple[str, bool]] = {}
    segment: list[tuple[int, int]] = []
    for op, arg in gb.decode(cf.code_for("<clinit>")):
        segment.append((op, arg))
        if op != 0xB3:
            continue
        c, name, desc = cf.member(arg)
        if c != B or not desc.startswith("Lnet/minecraft/world/level/block/Block;"):
            segment = []
            continue
        block = name.lower()
        want_cls = block_cls.get(block)
        for o, a in segment:
            if o != 0xBA:
                continue
            t = indy_target(a)
            if not t:
                continue
            tc, tn, td = t
            if tc != B:
                continue
            mk = tn + td
            if mk in method_new and method_new[mk] == want_cls:
                # only lambdas whose sole argument is Properties can be invoked directly
                if td.startswith("(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)"):
                    out[block] = (mk, True)
                elif td.startswith("()L"):
                    out[block] = (mk, False)
        segment = []
    return out


def build_block_class_map(z: zipfile.ZipFile, reg) -> dict[str, str]:
    """Accurately map every registered block name to its backing Block class."""
    cf = gb.ClassFile(z.read("net/minecraft/world/level/block/Blocks.class"))
    bsm = cf.bootstrap_methods()
    B = "net/minecraft/world/level/block/Blocks"

    def indy_target(idx: int):
        e = cf.cp[idx]
        if not e or e[0] != gb.CP_INVOKE_DYNAMIC:
            return None
        for a in bsm[e[1]][1]:
            mh = cf.cp[a]
            if mh and mh[0] == gb.CP_METHOD_HANDLE:
                c, n, d = cf.member(mh[2])
                return c, n, d, mh[1]
        return None

    def code_blocks(code) -> set[str]:
        out: set[str] = set()
        for o, a in gb.decode(code):
            if o == 0xBB:
                c = cf.class_name(a)
                if _blockish(c):
                    out.add(c)
            elif o == 0xBA:
                t = indy_target(a)
                if t:
                    c, n, d, _ = t
                    if _blockish(c) and n == "<init>":
                        out.add(c)
        return out

    methods = {k: v for k, v in cf.methods.items() if not k.startswith("<clinit>")}
    memo: dict[str, set[str]] = {}

    def resolve_method(key: str, seen: set[str] | None = None) -> set[str]:
        if key in memo:
            return memo[key]
        if seen is None:
            seen = set()
        if key in seen:
            return set()
        seen.add(key)
        code = methods.get(key)
        out: set[str] = set()
        if code is not None:
            out |= code_blocks(code)
            for o, a in gb.decode(code):
                if o == 0xBA:
                    t = indy_target(a)
                    if t:
                        c, n, d, _ = t
                        if c == B:
                            for mk in methods:
                                if mk.startswith(n + "(") and mk.endswith(d) and mk not in seen:
                                    out |= resolve_method(mk, seen)
                elif o in (0xB6, 0xB7, 0xB8, 0xB9):
                    c, n, d = cf.member(a)
                    if c == B:
                        for mk in methods:
                            if mk.startswith(n + "(") and mk.endswith(d) and mk not in seen:
                                out |= resolve_method(mk, seen)
        memo[key] = out
        return out

    def find_method_by_name_desc(name: str, desc: str) -> str | None:
        for mk in methods:
            if mk == name + desc:
                return mk
        for mk in methods:
            if mk.startswith(name + "("):
                return mk
        return None

    code = gb.decode(cf.code_for("<clinit>"))
    block_cls: dict[str, str] = {}
    collection_cls: dict[str, str] = {}
    segment: list[tuple[int, int]] = []
    for op, arg in code:
        segment.append((op, arg))
        if op != 0xB3:
            continue
        c, name, desc = cf.member(arg)
        if c != B or not (desc.startswith("Lnet/minecraft/world/level/block/Block;")
                          or "Collection" in desc):
            segment = []
            continue
        cls: str | None = None
        for o, a in segment:
            if o == 0xBB:
                cc = cf.class_name(a)
                if _blockish(cc):
                    cls = cc
            elif o == 0xBA:
                t = indy_target(a)
                if t:
                    tc, tn, td, _ = t
                    if tc == B:
                        mk = find_method_by_name_desc(tn, td)
                        if mk:
                            cs = resolve_method(mk)
                            if cs:
                                cls = sorted(cs)[-1]
                    elif _blockish(tc) and tn == "<init>":
                        cls = tc
            elif o == 0xB8:
                cc, nn, dd = cf.member(a)
                if cc == B:
                    mk = find_method_by_name_desc(nn, dd)
                    if mk:
                        cs = resolve_method(mk)
                        if cs:
                            cls = sorted(cs)[-1]
        if "Collection" in desc:
            if cls:
                collection_cls[name] = cls
        else:
            block_cls[name.lower()] = cls or "net/minecraft/world/level/block/Block"
        segment = []

    # Assign colored families (ColorCollection + WeatheringCopperCollection).
    color_suffix_cls: dict[str, str] = {}
    for field, suf in COLOR_COLLECTION_SUFFIX.items():
        if field in collection_cls:
            color_suffix_cls[suf] = collection_cls[field]
    copper_suffix_cls: dict[str, str] = {}
    for field, suf in COPPER_COLLECTION_SUFFIX.items():
        if field in collection_cls:
            copper_suffix_cls[suf] = collection_cls[field]
    copper_suffixes = sorted(copper_suffix_cls, key=len, reverse=True)
    copper_block_cls = copper_suffix_cls.get("copper_block",
                                              "net/minecraft/world/level/block/WeatheringCopperFullBlock")
    import re as _re
    copper_plain = _re.compile(r"^(?:waxed_)?(?:(?:exposed|weathered|oxidized)_)?copper$")
    for b in reg.blocks:
        if b in block_cls and block_cls[b] != "net/minecraft/world/level/block/Block":
            continue
        found = None
        for color in COLORS:
            if b.startswith(color + "_"):
                suf = b[len(color) + 1:]
                if suf in color_suffix_cls:
                    found = color_suffix_cls[suf]
                break
        if found is None:
            for suf in copper_suffixes:
                if suf == "copper_block":
                    continue
                if b.endswith(suf):
                    found = copper_suffix_cls[suf]
                    break
        if found is None and copper_plain.match(b):
            found = copper_block_cls
        if found is None and b.endswith("copper_block"):
            found = copper_block_cls
        if found:
            block_cls[b] = found
    return block_cls


def _box_covered(box: Box, boxes: tuple[Box, ...]) -> bool:
    """True iff `box` is fully contained in the union of `boxes`."""
    if not boxes:
        return False
    x0, y0, z0, x1, y1, z1 = box
    xs = {x0, x1}
    ys = {y0, y1}
    zs = {z0, z1}
    for b in boxes:
        if b[3] <= x0 or b[0] >= x1 or b[4] <= y0 or b[1] >= y1 or b[5] <= z0 or b[2] >= z1:
            continue
        xs.update((max(x0, b[0]), min(x1, b[3])))
        ys.update((max(y0, b[1]), min(y1, b[4])))
        zs.update((max(z0, b[2]), min(z1, b[5])))
    xs_s, ys_s, zs_s = sorted(xs), sorted(ys), sorted(zs)
    for i in range(len(xs_s) - 1):
        cx = (xs_s[i] + xs_s[i + 1]) / 2.0
        for j in range(len(ys_s) - 1):
            cy = (ys_s[j] + ys_s[j + 1]) / 2.0
            for k in range(len(zs_s) - 1):
                cz = (zs_s[k] + zs_s[k + 1]) / 2.0
                if not any(b[0] <= cx <= b[3] and b[1] <= cy <= b[4] and b[2] <= cz <= b[5]
                           for b in boxes):
                    return False
    return True


def _legacy_wall_boxes(props: dict[str, str]) -> tuple[Box, ...]:
    """Backward-compatible 1.16-era wall decomposition (same union geometry)."""
    post = ((0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625),)
    base = ((0.4375, 0.0, 0.0, 0.5625, 1.0, 0.5625),)
    low = tuple((b[0], b[1], b[2], b[3], min(b[4], 0.8125), b[5]) for b in base)
    q = {"north": 0, "east": 1, "south": 2, "west": 3}
    parts: list[Box] = list(post)
    if props.get("up") == "true":
        parts.append((0.375, 0.0, 0.375, 0.625, 1.0, 0.625))
    for side in ("north", "east", "south", "west"):
        v = props.get(side, "none")
        if v == "low":
            parts.extend(_rot(low, q[side]))
        elif v == "tall":
            parts.extend(_rot(base, q[side]))
    return tuple(sorted(set(parts)))


def _augment_wall_outline(props: dict[str, str], boxes: tuple[Box, ...]) -> tuple[Box, ...]:
    extra = [b for b in _legacy_wall_boxes(props)
             if b not in boxes and _box_covered(b, boxes)]
    if not extra:
        return boxes
    return tuple(sorted(set(boxes) | set(extra)))


def _rot(boxes: tuple[Box, ...], q: int) -> tuple[Box, ...]:
    """Rotate boxes clockwise q quarter-turns around Y."""
    out = list(boxes)
    for _ in range(q % 4):
        out = [(1.0 - b[5], b[1], b[0], 1.0 - b[2], b[4], b[3]) for b in out]
    return tuple(sorted(set(out)))


def _flip_y(boxes: tuple[Box, ...]) -> tuple[Box, ...]:
    """Vanilla `OctahedralGroup.INVERT_Y` (y -> 1-y, z -> 1-z)."""
    return tuple(sorted(set((b[0], 1.0 - b[5], 1.0 - b[4], b[3], 1.0 - b[1], 1.0 - b[2]) for b in boxes)))


def _is_box(x) -> bool:
    return isinstance(x, (list, tuple)) and len(x) == 6 and all(isinstance(v, (int, float)) for v in x)


def _union(*groups) -> tuple[Box, ...]:
    out: list[Box] = []
    for g in groups:
        if _is_box(g):
            out.append(tuple(float(v) for v in g))
        elif isinstance(g, (list, tuple)):
            for item in g:
                if _is_box(item):
                    out.append(tuple(float(v) for v in item))
                elif isinstance(item, (list, tuple)):
                    for b in item:
                        if _is_box(b):
                            out.append(tuple(float(v) for v in b))
    return tuple(sorted(set(out)))


FACING_Q = {"north": 0, "east": 1, "south": 2, "west": 3, "up": 0, "down": 0}


def state_boxes(block: str, props: dict[str, str], collision: str,
                statics: dict[str, dict[str, Any]]) -> tuple[tuple[Box, ...], str]:
    """Return (AABB boxes, source tag) for one block state."""
    if collision == "empty":
        return EMPTY, "empty"
    if collision == "full_cube":
        return FULL, "full_cube"

    if collision == "slab":
        s = statics.get("SlabBlock", {})
        t = props.get("type", "bottom")
        if t == "top":
            return _boxes(s.get("SHAPE_TOP")) or ((0.0, 0.5, 0.0, 1.0, 1.0, 1.0),), "slab"
        if t == "bottom":
            return _boxes(s.get("SHAPE_BOTTOM")) or ((0.0, 0.0, 0.0, 1.0, 0.5, 1.0),), "slab"
        return FULL, "slab"

    if collision == "stairs":
        s = statics.get("StairBlock", {})
        base_outer = _stat(s.get("SHAPE_OUTER")) or (
            (0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.0, 0.5, 1.0, 0.5))
        base_straight = _stat(s.get("SHAPE_STRAIGHT")) or (
            (0.0, 0.0, 0.0, 1.0, 0.5, 1.0), (0.0, 0.5, 0.0, 1.0, 1.0, 0.5))
        base_inner = _stat(s.get("SHAPE_INNER")) or (
            (0.0, 0.0, 0.0, 1.0, 0.5, 1.0),
            (0.0, 0.5, 0.0, 0.5, 1.0, 0.5), (0.5, 0.5, 0.0, 1.0, 1.0, 0.5),
            (0.5, 0.5, 0.5, 1.0, 1.0, 1.0))
        shape = props.get("shape", "straight")
        half = props.get("half", "bottom")
        facing = props.get("facing", "north")
        # Vanilla StairBlock.getShape: choose base by StairsShape, rotate by
        # StairShape left/right corner (90°), then by Direction, then INVERT_Y
        # for the top half.
        if shape == "straight":
            base = base_straight
            corner = 0
        elif shape in ("inner_left", "outer_left"):
            base = base_inner if shape.startswith("inner") else base_outer
            corner = -1
        else:
            base = base_inner if shape.startswith("inner") else base_outer
            corner = 1
        boxes = _rot(base, corner)
        # Vanilla corner shapes use rotateHorizontal with BLOCK_ROT_Y_90 compose:
        # when the corner turn is applied, the base shape is mirrored about the
        # diagonal; approximate with the exact vanilla rotated shape sets where
        # available via StairBlock's rotation maps.
        st = statics.get("StairBlock", {})
        map_key = ("SHAPE_BOTTOM_" if half == "bottom" else "SHAPE_TOP_") + (
            "STRAIGHT" if shape == "straight" else ("INNER" if shape.startswith("inner") else "OUTER"))
        rm = st.get(map_key)
        if isinstance(rm, jvm.Obj) and rm.fields.get("shape") is not None:
            base_rm = rm.fields["shape"]
            if isinstance(base_rm, jvm.Shape):
                q = FACING_Q.get(facing, 0)
                # Vanilla rotateHorizontal direction map: NORTH = base, EAST = +90°, ...
                if shape in ("inner_left", "outer_left"):
                    q_adj = (q + 3) % 4  # left corner = counter-clockwise base rotation
                elif shape in ("inner_right", "outer_right"):
                    q_adj = (q + 1) % 4
                else:
                    q_adj = q
                if half == "top":
                    return _flip_y(_rot(base_rm.boxes, q_adj)), "stairs"
                return _rot(base_rm.boxes, q_adj), "stairs"
        boxes = _rot(boxes, FACING_Q.get(facing, 0))
        if half == "top":
            boxes = _flip_y(boxes)
        return boxes, "stairs"

    if collision == "wall":
        # Vanilla WallBlock: center post (2px wide), optional up post (4px wide),
        # and per-side low (13px tall) / tall (16px tall) connections.
        post = _boxes(statics.get("WallBlock", {}).get("TEST_SHAPE_POST")) or (
            (0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625),)
        rm = statics.get("WallBlock", {}).get("TEST_SHAPES_WALL")
        tall_n = _stat(rm) or ((0.4375, 0.0, 0.0, 0.5625, 1.0, 0.5625),)
        low_n = tuple((b[0], b[1], b[2], b[3], min(b[4], 13.0 / 16.0), b[5]) for b in tall_n)
        # Direction base shapes: NORTH as extracted, rotated clockwise around Y.
        dir_base = {"north": tall_n, "east": _rot(tall_n, 1),
                    "south": _rot(tall_n, 2), "west": _rot(tall_n, 3)}
        dir_low = {"north": low_n, "east": _rot(low_n, 1),
                   "south": _rot(low_n, 2), "west": _rot(low_n, 3)}
        parts = [post]
        if props.get("up") == "true":
            parts.append((0.375, 0.0, 0.375, 0.625, 1.0, 0.625))
        for side in ("north", "east", "south", "west"):
            v = props.get(side, "none")
            if v == "low":
                parts.append(dir_low[side])
            elif v == "tall":
                parts.append(dir_base[side])
        return _union(*parts), "wall"

    if collision == "torch":
        sh = _boxes(statics.get("BaseTorchBlock", {}).get("SHAPE")) or (
            (0.375, 0.0, 0.375, 0.625, 0.625, 0.625),)
        facing = props.get("facing", "up")
        if facing in FACING_Q and facing in ("north", "east", "south", "west"):
            return _rot(sh, FACING_Q[facing]), "torch"
        return sh, "torch"

    if collision == "door":
        sh = _stat(statics.get("DoorBlock", {}).get("SHAPES")) or (
            (0.0, 0.0, 0.8125, 1.0, 1.0, 1.0),)
        facing = props.get("facing", "north")
        half = props.get("half", "lower")
        open_ = props.get("open") == "true"
        hinge = props.get("hinge", "left")
        q = FACING_Q.get(facing, 0)
        boxes = _rot(sh, q)
        if open_:
            # Open door: 3px-thick panel rotated 90° around its hinge.
            if half == "lower":
                base = ((0.0, 0.0, 0.0, 0.1875, 1.0, 1.0),)
            else:
                base = ((0.0, 0.0, 0.0, 0.1875, 1.0, 1.0),)
            panel = _rot(base, q + (0 if hinge == "left" else 2))
            return panel, "door"
        return boxes, "door"

    if collision == "button":
        face = props.get("face", "floor")
        facing = props.get("facing", "north")
        powered = props.get("powered") == "false"
        # Vanilla ButtonBlock: 6x4x2 px button protruding from its attachment face.
        if face == "floor":
            return ((0.3125, 0.0, 0.375, 0.6875, 0.125, 0.625),), "button"
        if face == "ceiling":
            return ((0.3125, 0.875, 0.375, 0.6875, 1.0, 0.625),), "button"
        q = FACING_Q.get(facing, 0)
        return _rot(((0.3125, 0.375, 0.0, 0.6875, 0.625, 0.125),), q), "button"

    if collision == "pressure_plate":
        return ((0.0625, 0.0, 0.0625, 0.9375, 0.0625, 0.9375),), "pressure_plate"

    if collision == "carpet":
        sh = _boxes(statics.get("CarpetBlock", {}).get("SHAPE")) or (
            (0.0, 0.0, 0.0, 1.0, 0.0625, 1.0),)
        return sh, "carpet"

    if collision == "ladder":
        sh = _stat(statics.get("LadderBlock", {}).get("SHAPES")) or (
            (0.0, 0.0, 0.8125, 1.0, 1.0, 1.0),)
        return _rot(sh, FACING_Q.get(props.get("facing", "north"), 0)), "ladder"

    if collision == "fence":
        post = ((0.375, 0.0, 0.375, 0.625, 1.0, 0.625),)
        low = ((0.4375, 0.0, 0.0, 0.5625, 0.75, 0.4375),)
        parts = [post]
        for side in ("north", "east", "south", "west"):
            if props.get(side) == "true":
                parts.append(_rot(low, FACING_Q[side]))
        return _union(*parts), "fence"

    if collision == "fence_gate":
        post = ((0.375, 0.0, 0.0, 0.625, 1.0, 0.1875),)
        return _rot(post, FACING_Q.get(props.get("facing", "north"), 0)), "fence_gate"

    if collision == "pane":
        post = ((0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625),)
        side = ((0.4375, 0.0, 0.0, 0.5625, 1.0, 0.4375),)
        parts = [post]
        for side_name in ("north", "east", "south", "west"):
            if props.get(side_name) == "true":
                parts.append(_rot(side, FACING_Q[side_name]))
        return _union(*parts), "pane"

    if collision == "rail":
        flat = _boxes(statics.get("BaseRailBlock", {}).get("SHAPE_FLAT")) or (
            (0.0, 0.0, 0.0, 1.0, 0.125, 1.0),)
        return flat, "rail"

    if collision == "chest":
        sh = _boxes(statics.get("ChestBlock", {}).get("SHAPE")) or (
            (0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375),)
        return sh, "chest"

    if collision == "trapdoor":
        if props.get("open") == "true":
            face = props.get("facing", "north")
            return _rot(((0.0, 0.0, 0.0, 1.0, 1.0, 0.1875),), FACING_Q.get(face, 0)), "trapdoor"
        half = props.get("half", "bottom")
        y0, y1 = (0.0, 0.1875) if half == "bottom" else (0.8125, 1.0)
        return ((0.0, y0, 0.0, 1.0, y1, 1.0),), "trapdoor"

    if collision == "bed":
        part = props.get("part", "foot")
        facing = props.get("facing", "north")
        q = FACING_Q.get(facing, 0)
        base = ((0.0, 0.0, 0.0, 1.0, 0.5625, 1.0),)
        return _rot(base, q), "bed"

    if collision == "hopper":
        return ((0.0, 0.0, 0.0, 1.0, 0.625, 1.0),
                (0.125, 0.625, 0.125, 0.875, 1.0, 0.875)), "hopper"

    if collision == "anvil":
        return ((0.125, 0.0, 0.125, 0.875, 0.125, 0.875),
                (0.25, 0.125, 0.25, 0.75, 0.5, 0.75),
                (0.0, 0.5, 0.125, 1.0, 1.0, 0.875)), "anvil"

    if collision == "cake":
        bites = int(props.get("bites", "0"))
        x1 = 0.0625 + bites * 0.125
        if x1 >= 0.9375:
            return EMPTY, "cake"
        return ((x1, 0.0, 0.0625, 0.9375, 0.5, 0.9375),), "cake"

    if collision == "cauldron":
        return ((0.0, 0.0, 0.0, 1.0, 0.3125, 1.0),
                (0.125, 0.3125, 0.125, 0.875, 1.0, 0.875)), "cauldron"

    if collision == "cross" or collision == "column" or collision == "candle" or collision == "skull":
        # Known thin shapes; small AABB for common cross/plant families.
        if collision == "cross":
            return ((0.15, 0.0, 0.15, 0.85, 1.0, 0.85),), "cross"
        if collision == "column":
            return ((0.0, 0.0, 0.0, 1.0, 1.0, 1.0),), "column"
        if collision == "candle":
            return ((0.4375, 0.0, 0.4375, 0.5625, 0.5, 0.5625),), "candle"
        return ((0.25, 0.25, 0.25, 0.75, 0.75, 0.75),), "skull"

    if collision == "sign":
        return ((0.25, 0.0, 0.4375, 0.75, 1.0, 0.5625),), "sign"

    if collision == "wire":
        return EMPTY, "wire"

    return FULL, "full_cube_fallback"


def _prop_facts(reg, z):
    facts, templates = gb.extract_block_props(z)
    gb.fill_color_templates(facts, templates, reg.blocks)
    return facts


class ShapeEvaluator:
    """Evaluate exact `Block.getShape` / `Block.getCollisionShape` bytecode per state."""

    def __init__(self, z: zipfile.ZipFile, reg, block_cls: dict[str, str], facts: dict):
        self.z = z
        self.reg = reg
        self.block_cls = block_cls
        self.facts = facts
        self.vm = jvm.make_vm(z)
        self.vm.step_budget = 400_000
        self.vm.max_total_steps = 4_000_000_000
        self.factories = build_block_factories(z, reg, block_cls)
        self.objs: dict[str, Any] = {}
        self.block_objs: dict[str, Any] = {}
        self.out_cache: dict[tuple, tuple | None] = {}
        self.coll_cache: dict[tuple, tuple | None] = {}
        self.statics: dict[str, dict[str, Any]] | None = None
        self.ctx = (jvm.Obj("BlockGetter"), jvm.Obj("BlockPos", {"x": 0, "y": 0, "z": 0}),
                    jvm.Obj("CollisionContext"))

    def object_for(self, block: str):
        cls = self.block_cls.get(block, "net/minecraft/world/level/block/Block")
        if block in self.block_objs:
            return cls, self.block_objs[block]
        fac = self.factories.get(block)
        if fac:
            mk, needs_props = fac
            props = jvm.Obj("net/minecraft/world/level/block/state/BlockBehaviour$Properties")
            old_ctor = self.vm.full_ctor
            self.vm.full_ctor = True
            try:
                obj = self.vm.run_method(
                    "net/minecraft/world/level/block/Blocks", mk,
                    (props,) if needs_props else (), init_cls=False)
            except Exception:
                obj = None
            finally:
                self.vm.full_ctor = old_ctor
            if isinstance(obj, jvm.Obj) and obj.cls == cls:
                self.block_objs[block] = obj
                return cls, obj
        obj = self.objs.get(cls)
        if obj is None:
            obj = jvm.construct_block(self.vm, cls)
            self.objs[cls] = obj
        return cls, obj

    def _call(self, block: str, props: dict[str, str], method: str):
        cls, obj = self.object_for(block)
        fact = self.facts.get(block)
        has_collision = not bool(getattr(fact, "no_collision", False)) if fact else True
        key = (cls, tuple(sorted(props.items())), has_collision if method == "getCollisionShape" else False)
        cache = self.out_cache if method == "getShape" else self.coll_cache
        if key in cache:
            return cache[key]
        obj.fields["hasCollision"] = has_collision
        self.vm._active_block_obj = obj
        state = jvm.StateArg(block, props)
        self.vm._state_arg = state
        jvm.vm_global._state_arg = state
        res = jvm.resolve_method(self.vm, cls, method)
        if not res:
            cache[key] = None
            return None
        owner, mkey = res
        if owner == "net/minecraft/world/level/block/state/BlockBehaviour":
            if method == "getShape":
                out = jvm.FULL_SHAPE
            elif not has_collision:
                out = jvm.EMPTY_SHAPE
            else:
                out = self._call(block, props, "getShape")
                cache[key] = out
                return out
        else:
            out = None
            for _attempt in range(2):
                self.vm.saw_unknown_branch = False
                try:
                    cand = self.vm.run_method(owner, mkey, (state, self.ctx[0], self.ctx[1], self.ctx[2]),
                                              init_cls=False, receiver=obj)
                except Exception:
                    cand = None
                if isinstance(cand, jvm.Shape) and not self.vm.saw_unknown_branch:
                    out = cand
                    break
                if _attempt == 0 and isinstance(cand, jvm.Shape) and self.vm.saw_unknown_branch:
                    # First evaluation may trigger lazy class initialization whose
                    # unrelated branches look unknown; retry once if it yielded a shape.
                    continue
                break
            if not isinstance(out, jvm.Shape):
                cache[key] = None
                return None
        if not isinstance(out, jvm.Shape):
            cache[key] = None
            return None
        result = (out.boxes, "bytecode")
        cache[key] = result
        return result

    def evaluate(self, block: str, props: dict[str, str]):
        """Return (outline (boxes, source), collision (boxes, source))."""
        outline = self._call(block, props, "getShape")
        collision = self._call(block, props, "getCollisionShape")
        if outline is not None and self.block_cls.get(block, "").endswith("/WallBlock"):
            boxes, src = outline
            outline = (_augment_wall_outline(props, boxes), src)
        if outline is None or collision is None:
            if self.statics is None:
                self.statics = extract_shape_statics(self.z)
            coll_enum = None
            # fallback classification is supplied by caller via legacy family table
        return outline, collision


def build_shape_tables(reg, assem, z: zipfile.ZipFile):
    """Build deduplicated AABBs + per-state outline/collision shape indices."""
    block_cls = build_block_class_map(z, reg)
    facts = _prop_facts(reg, z)
    ev = ShapeEvaluator(z, reg, block_cls, facts)
    coll_enum = assem["collision_enum"]
    by_block = {}
    for s in reg.states:
        by_block.setdefault(s.block, []).append(s)

    outline_boxes: list[tuple[Box, ...]] = [EMPTY] * len(reg.states)
    collision_boxes: list[tuple[Box, ...]] = [EMPTY] * len(reg.states)
    outline_sources: list[str] = [""] * len(reg.states)
    collision_sources: list[str] = [""] * len(reg.states)
    failed: list[int] = []
    for b in reg.blocks:
        for st in by_block[b]:
            props = dict(st.props)
            out, coll = ev.evaluate(b, props)
            if out is None or coll is None:
                failed.append(st.id)
                continue
            outline_boxes[st.id], outline_sources[st.id] = out
            collision_boxes[st.id], collision_sources[st.id] = coll

    if failed:
        statics = extract_shape_statics(z)
        failed_set = set(failed)
        for b in reg.blocks:
            for st in by_block[b]:
                if st.id not in failed_set:
                    continue
                cid = assem["state_collision"][st.id]
                coll = coll_enum[cid]
                props = dict(st.props)
                if not outline_sources[st.id]:
                    boxes, src = state_boxes(b, props, coll, statics)
                    outline_boxes[st.id] = boxes
                    outline_sources[st.id] = "fallback_" + src
                if not collision_sources[st.id]:
                    # legacy collision classification is approximate; tag clearly
                    boxes, src = state_boxes(b, props, coll, statics)
                    collision_boxes[st.id] = boxes
                    collision_sources[st.id] = "fallback_" + src

    index_by_boxes: dict[tuple[Box, ...], int] = {}
    aabbs: list[Box] = []
    outline_indices = [0] * len(reg.states)
    collision_indices = [0] * len(reg.states)
    out_counts: dict[str, int] = {}
    coll_counts: dict[str, int] = {}
    for i in range(len(reg.states)):
        for boxes, indices, counts, sources in (
            (outline_boxes[i], outline_indices, out_counts, outline_sources),
            (collision_boxes[i], collision_indices, coll_counts, collision_sources),
        ):
            if boxes not in index_by_boxes:
                index_by_boxes[boxes] = len(index_by_boxes)
                aabbs.extend(boxes)
            indices[i] = index_by_boxes[boxes]
            src = sources[i]
            counts[src] = counts.get(src, 0) + 1

    spans = []
    pos = 0
    for boxes in sorted(index_by_boxes, key=lambda k: index_by_boxes[k]):
        spans.append((pos, len(boxes)))
        pos += len(boxes)
    assert pos == len(aabbs)

    exact_out = sum(v for k, v in out_counts.items() if k == "bytecode")
    exact_coll = sum(v for k, v in coll_counts.items() if k == "bytecode")
    total = len(reg.states)
    print(f"shapes: states={total} outline_bytecode={exact_out} "
          f"collision_bytecode={exact_coll} outline_fallback={total - exact_out} "
          f"collision_fallback={total - exact_coll}")
    if failed:
        print(f"shapes: fallback states={len(failed)} "
              f"outline_sources={dict(sorted(out_counts.items()))}")
    return {
        "aabbs": aabbs,
        "spans": spans,
        "outline_indices": outline_indices,
        "collision_indices": collision_indices,
        "outline_counts": out_counts,
        "collision_counts": coll_counts,
    }
