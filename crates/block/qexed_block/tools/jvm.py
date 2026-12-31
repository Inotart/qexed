#!/usr/bin/env python3
"""Minimal symbolic JVM interpreter for 26.4.1 static data extraction.

Used by gen_blocks.py to read authoritative facts out of joined-26.4.1.jar:
  - `Blocks.<clinit>` -> exact `BlockBehaviour$Properties` per registered block,
    plus the concrete Java `*Block` class backing each registry entry.
  - `*Block.getShape` / `getCollisionShape` -> exact `VoxelShape` AABB sets.

Only the bytecode subset needed by those methods is implemented. Any unsupported
instruction produces `UNKNOWN`, which callers treat as "not covered" rather than
silently inventing a value.
"""

from __future__ import annotations

import re
import struct
import zipfile
from dataclasses import dataclass, field
from typing import Any

# Reuse the constant-pool reader from gen_blocks without duplicating it.
from gen_blocks import (
    CP_CLASS,
    CP_DOUBLE,
    CP_FLOAT,
    CP_INTEGER,
    CP_INVOKE_DYNAMIC,
    CP_LONG,
    CP_METHOD_HANDLE,
    CP_METHOD_TYPE,
    CP_NAME_AND_TYPE,
    CP_STRING,
    ClassFile,
    JAR,
)


@dataclass(frozen=True)
class Unknown:
    reason: str = ""


UNKNOWN = Unknown()


@dataclass(frozen=True)
class EnumVal:
    cls: str
    name: str
    ordinal: int = -1


@dataclass(frozen=True)
class Lambda:
    """An invokedynamic lambda (or method reference) bound to its target method."""
    target: str  # e.g. "lambda$static$45" or "isCollisionShapeFullBlock"
    cls: str = ""
    captured: tuple = ()
    kind: int = 0  # JVM MethodHandle reference kind (5=virtual, 6=static, 7=special, 8=new, 9=interface)


@dataclass(frozen=True)
class Shape:
    """Union of axis-aligned boxes (x1, y1, z1, x2, y2, z2), in block coordinates."""
    boxes: tuple[tuple[float, float, float, float, float, float], ...]

    @staticmethod
    def make(boxes) -> "Shape":
        norm = []
        for b in boxes:
            t = tuple(float(x) for x in b)
            if t[0] < t[3] and t[1] < t[4] and t[2] < t[5]:
                norm.append(t)
        return Shape(tuple(sorted(set(norm))))

    def union(self, other: "Shape") -> "Shape":
        return Shape.make(self.boxes + other.boxes)

    def translate(self, dx: float, dy: float, dz: float) -> "Shape":
        return Shape.make([(b[0] + dx, b[1] + dy, b[2] + dz,
                            b[3] + dx, b[4] + dy, b[5] + dz) for b in self.boxes])

    def rotate_y(self, quarter_turns: int) -> "Shape":
        """Rotate 90° clockwise around Y about the block centre (0.5, 0.5)."""
        q = quarter_turns % 4
        out = list(self.boxes)
        for _ in range(q):
            nxt = [(1.0 - b[5], b[1], b[0], 1.0 - b[2], b[4], b[3]) for b in out]
            out = nxt
        return Shape.make(out)

    def rotate_x(self, quarter_turns: int) -> "Shape":
        q = quarter_turns % 4
        out = list(self.boxes)
        for _ in range(q):
            nxt = [(b[0], 1.0 - b[5], b[2], b[3], 1.0 - b[2], b[5]) for b in out]
            out = nxt
        return Shape.make(out)

    def rotate_z(self, quarter_turns: int) -> "Shape":
        q = quarter_turns % 4
        out = list(self.boxes)
        for _ in range(q):
            nxt = [(1.0 - b[4], b[0], b[2], 1.0 - b[1], b[3], b[5]) for b in out]
            out = nxt
        return Shape.make(out)


EMPTY_SHAPE = Shape(())
FULL_SHAPE = Shape.make([(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)])
BOOLEAN_OPS = {"OR", "AND", "XOR", "ONLY_FIRST", "ONLY_SECOND", "NOT_AND"}


def boolean_shapes(a: Shape, b: Shape, op: str) -> Shape:
    """Exact voxel-set boolean operation via coordinate grid decomposition."""
    op = op.upper()
    if op not in BOOLEAN_OPS:
        return UNKNOWN
    xs = sorted({c for box in a.boxes + b.boxes for c in (box[0], box[3])})
    ys = sorted({c for box in a.boxes + b.boxes for c in (box[1], box[4])})
    zs = sorted({c for box in a.boxes + b.boxes for c in (box[2], box[5])})
    if len(xs) * len(ys) * len(zs) > 4096:
        return UNKNOWN
    def in_shape(box_set, x, y, z):
        for bx1, by1, bz1, bx2, by2, bz2 in box_set:
            if bx1 <= x and bx2 >= x and by1 <= y and by2 >= y and bz1 <= z and bz2 >= z:
                return True
        return False
    nx, ny, nz = len(xs) - 1, len(ys) - 1, len(zs) - 1
    occ = [[[False] * nz for _ in range(ny)] for _ in range(nx)]
    for i in range(nx):
        cx = (xs[i] + xs[i + 1]) / 2
        for j in range(ny):
            cy = (ys[j] + ys[j + 1]) / 2
            for k in range(nz):
                cz = (zs[k] + zs[k + 1]) / 2
                ia, ib = in_shape(a.boxes, cx, cy, cz), in_shape(b.boxes, cx, cy, cz)
                occ[i][j][k] = {
                    "OR": ia or ib,
                    "AND": ia and ib,
                    "XOR": ia != ib,
                    "ONLY_FIRST": ia and not ib,
                    "ONLY_SECOND": ib and not ia,
                    "NOT_AND": not (ia and ib),
                }[op]
    # Greedy exact box decomposition (merges adjacent voxel cells).
    used = [[[False] * nz for _ in range(ny)] for _ in range(nx)]
    cells = []
    for i in range(nx):
        for j in range(ny):
            for k in range(nz):
                if not occ[i][j][k] or used[i][j][k]:
                    continue
                i2 = i
                while i2 + 1 < nx and occ[i2 + 1][j][k] and not used[i2 + 1][j][k]:
                    i2 += 1
                k2 = k
                while k2 + 1 < nz and all(occ[ii][j][k2 + 1] and not used[ii][j][k2 + 1]
                                          for ii in range(i, i2 + 1)):
                    k2 += 1
                j2 = j
                while j2 + 1 < ny and all(occ[ii][j2 + 1][kk] and not used[ii][j2 + 1][kk]
                                          for ii in range(i, i2 + 1) for kk in range(k, k2 + 1)):
                    j2 += 1
                for ii in range(i, i2 + 1):
                    for jj in range(j, j2 + 1):
                        for kk in range(k, k2 + 1):
                            used[ii][jj][kk] = True
                cells.append((xs[i], ys[j], zs[k], xs[i2 + 1], ys[j2 + 1], zs[k2 + 1]))
    return Shape.make(cells)
IDENTITY_GROUP = ((0, 1, 2), (False, False, False))


def compose_groups(outer, inner):
    """Return (perm, sign) for outer ∘ inner on centred coordinates."""
    op, os = outer
    ip, isg = inner
    perm = tuple(ip[op[i]] for i in range(3))
    sign = tuple(os[i] ^ isg[op[i]] for i in range(3))
    return perm, sign


def apply_group(shape: Shape, group) -> Shape:
    """Apply an OctahedralGroup transform (perm + axis inversions) to a Shape."""
    if isinstance(group, Obj):
        group = (group.fields.get("perm", (0, 1, 2)), group.fields.get("invert", (False, False, False)))
    if group is None:
        group = IDENTITY_GROUP
    perm, sign = group
    out = []
    for b in shape.boxes:
        lo = [b[0] - 0.5, b[1] - 0.5, b[2] - 0.5]
        hi = [b[3] - 0.5, b[4] - 0.5, b[5] - 0.5]
        nlo, nhi = [], []
        for i in range(3):
            j = perm[i]
            a, d = -hi[j] if sign[i] else lo[j], -lo[j] if sign[i] else hi[j]
            nlo.append(a + 0.5)
            nhi.append(d + 0.5)
        out.append((nlo[0], nlo[1], nlo[2], nhi[0], nhi[1], nhi[2]))
    return Shape.make(out)


def rot_y_group(quarters: int):
    """OctahedralGroup for clockwise quarter turns around Y (centred coords)."""
    q = quarters % 4
    return (
        ((0, 1, 2), (False, False, False)),
        ((2, 1, 0), (True, False, False)),
        ((0, 1, 2), (True, False, True)),
        ((2, 1, 0), (False, False, True)),
    )[q]


@dataclass
class Obj:
    cls: str
    fields: dict[str, Any] = field(default_factory=dict)


@dataclass
class Arr:
    items: list
    elem: str = ""


@dataclass
class StateArg:
    """Concrete BlockState passed as argument 0 to `getShape`."""
    block: str
    props: dict[str, str]


# ---------------------------------------------------------------------------
# Full bytecode decoding with instruction offsets and switch tables
# ---------------------------------------------------------------------------

OP_LENGTH_2 = {0x10, 0x12, 0x15, 0x16, 0x17, 0x18, 0x19, 0x36, 0x37, 0x38, 0x39, 0x3A, 0xA9, 0xBC}
OP_LENGTH_3 = set(range(0x99, 0xA9)) | {0x11, 0x13, 0x14, 0x84, 0xB2, 0xB3, 0xB4, 0xB5,
                                        0xB6, 0xB7, 0xB8, 0xBB, 0xBD, 0xC0, 0xC1, 0xC6, 0xC7}


def desc_params(desc: str) -> list[str]:
    """Parse JVM method parameter descriptors (arrays/objects count once)."""
    if "(" not in desc or ")" not in desc:
        return []
    s = desc[desc.index("(") + 1:desc.index(")")]
    out: list[str] = []
    i = 0
    n = len(s)
    while i < n:
        start = i
        while i < n and s[i] == "[":
            i += 1
        if i >= n:
            break
        if s[i] == "L":
            j = s.find(";", i)
            i = n if j < 0 else j + 1
        else:
            i += 1
        out.append(s[start:i])
    return out


def param_count(desc: str) -> int:
    """Count JVM method parameters from a descriptor (excluding return type)."""
    return len(desc_params(desc))


def decode_full(code: bytes) -> dict[int, tuple[int, Any]]:
    """Map byte offset -> (op, operand). Switch operands are (default, [(key, target)])."""
    out: dict[int, tuple[int, Any]] = {}
    off = 0
    n = len(code)
    while off < n:
        start = off
        op = code[off]
        off += 1
        if op in OP_LENGTH_2:
            val = code[off] if off < n else 0
            if op == 0x10 and val >= 128:
                val -= 256
            off += 1
        elif op in OP_LENGTH_3:
            (raw,) = struct.unpack_from(">H", code, off) if off + 2 <= n else (0,)
            val = raw - 65536 if (0x99 <= op <= 0xA8 or op in (0xC6, 0xC7)) and raw >= 32768 else raw
            if op == 0x11 and raw >= 32768:
                val = raw - 65536
            if op == 0x84:
                val = raw >> 8  # local variable index; increment byte read at pc+2
            off += 2
        elif op in (0xAA, 0xAB):  # tableswitch / lookupswitch
            while off % 4 != 0:
                off += 1
            if op == 0xAA:
                default, low, high = struct.unpack_from(">iii", code, off)
                off += 12
                pairs = [(k, start + struct.unpack_from(">i", code, off + 4 * i)[0])
                         for i, k in enumerate(range(low, high + 1))]
                off += 4 * (high - low + 1)
            else:
                default, npairs = struct.unpack_from(">ii", code, off)
                off += 8
                pairs = []
                for i in range(npairs):
                    k, t = struct.unpack_from(">ii", code, off)
                    pairs.append((k, start + t))
                    off += 8
            val = (start + default, pairs)
        elif op in (0xB9, 0xBA):  # invokeinterface / invokedynamic
            (val,) = struct.unpack_from(">H", code, off) if off + 2 <= n else (0,)
            off += 4
        elif op == 0xC4:  # wide
            op2 = code[off]
            if op2 == 0x84:
                (idx,) = struct.unpack_from(">H", code, off + 1)
                (c,) = struct.unpack_from(">h", code, off + 3)
                off += 5
                val = (op2, idx, c)
            else:
                (idx,) = struct.unpack_from(">H", code, off + 1)
                off += 3
                val = (op2, idx)
            out[start] = (0xC4, val)
            continue
        elif op == 0xC5:  # multianewarray
            off += 3
            val = 0
        elif op in (0xC8, 0xC9):  # goto_w / jsr_w
            (val,) = struct.unpack_from(">i", code, off)
            off += 4
        elif (0x00 <= op <= 0x0F or 0x1A <= op <= 0x35 or 0x3B <= op <= 0x83
              or 0x85 <= op <= 0x98 or 0xAC <= op <= 0xB1 or op in (0xBE, 0xBF, 0xC2, 0xC3)):
            val = 0
        else:
            raise ValueError(f"unhandled opcode 0x{op:02x} at {start}")
        out[start] = (op, val)
    return out


def signed8(v: int) -> int:
    return v - 256 if v >= 128 else v


def signed16(v: int) -> int:
    return v - 65536 if v >= 32768 else v


def find_method_key(c: ClassFile, key: str) -> str | None:
    if key in c.methods:
        return key
    for k in c.methods:
        if k.startswith(key + "(") or ("(" in key and key.endswith(")") and k.startswith(key)):
            return k
    return None


class JarVM:
    """Tiny interpreter over the subset of 26.4.1 bytecode relevant to static block facts."""

    def __init__(self, z: zipfile.ZipFile | None = None):
        self.z = zipfile.ZipFile(JAR) if z is None else z
        self.classes: dict[str, ClassFile] = {}
        self.code: dict[str, dict[int, tuple[int, Any]]] = {}
        self.static: dict[tuple[str, str], Any] = {}
        self.inited: set[str] = set()
        self.initing: set[str] = set()
        self.statics_by_field: dict[str, str] = {}  # "ClassName.FIELD" -> owner class
        self.enum_ordinals: dict[str, dict[str, int]] = {}  # enum cls -> {NAME: ordinal}
        self.enum_by_lower: dict[str, tuple[str, int]] = {}  # lowercase name -> (enum cls, ordinal)
        self._lambda_info: dict[tuple[str, int], dict] = {}
        self.step_budget = 250_000
        self.total_steps = 0
        self.max_total_steps = 6_000_000
        self.full_ctor = False
        self.saw_unknown_branch = False
        self.resolve_cache: dict[tuple[str, str, str], tuple[str, str] | None] = {}
        self._prop_enum = self.property_enum_map()
        self._oct_groups = self._load_octahedral_groups()
        self._prop_enum_by_name: dict[str, str] = {}
        for k, v in self._prop_enum.items():
            if "." not in k:
                self._prop_enum_by_name[k] = v
            else:
                self._prop_enum_by_name.setdefault(k.split(".")[-1], v)

    # -- class loading -------------------------------------------------------

    def cf(self, cls: str) -> ClassFile | None:
        if cls not in self.classes:
            path = cls + ".class"
            if path not in self.z.namelist():
                return None
            self.classes[cls] = ClassFile(self.z.read(path))
        return self.classes[cls]

    def ins(self, cls: str, key: str) -> dict[int, tuple[int, Any]] | None:
        ck = (cls, key)
        if ck not in self.code:
            c = self.cf(cls)
            if c is None:
                return None
            mkey = find_method_key(c, key)
            if mkey is None:
                return None
            self.code[ck] = decode_full(c.methods[mkey])
        return self.code[ck]

    def bootstrap(self, cls: str) -> list[tuple[int, list[int]]]:
        c = self.cf(cls)
        return c.bootstrap_methods() if c else []

    def lambda_info(self, cls: str, indy_idx: int) -> dict:
        key = (cls, indy_idx)
        if key in self._lambda_info:
            return self._lambda_info[key]
        c = self.cf(cls)
        info: dict = {"target": "", "cls": "", "kind": "", "args": (), "sam_args": 0}
        if c:
            e = c.cp[indy_idx]
            if e and e[0] == CP_INVOKE_DYNAMIC:
                bsm_idx = e[1]
                bsm = c.bootstrap_methods()
                if bsm_idx < len(bsm):
                    args = bsm[bsm_idx][1]
                    if args:
                        mt = c.cp[args[0]]
                        if mt and mt[0] == CP_METHOD_TYPE:
                            desc = c.utf8(mt[1])
                            info["sam_args"] = param_count(desc)
                    for a in args[1:]:
                        mh = c.cp[a]
                        if mh and mh[0] == CP_METHOD_HANDLE:
                            ref = c.cp[mh[2]]
                            if ref and ref[0] in (10, 11):  # Methodref / InterfaceMethodref
                                tcls, tname, tdesc = c.member(mh[2])
                                info.update(target=tname, cls=tcls, kind="method_ref",
                                            args=(tcls, tname, tdesc), mh_kind=mh[1])
                                break
                    else:
                        # First MethodHandle arg is the implementation; capture extra args.
                        captured = []
                        for a in args[1:]:
                            mh = c.cp[a]
                            if mh and mh[0] == CP_METHOD_HANDLE:
                                tcls, tname, tdesc = c.member(mh[2])
                                captured.append(f"{tcls}.{tname}{tdesc}")
                        info.update(target=",".join(captured), cls=cls, kind="lambda")
        self._lambda_info[key] = info
        return info

    def super_of(self, cls: str) -> str | None:
        path = cls + ".class"
        if path not in self.z.namelist():
            return None
        data = self.z.read(path)
        (cp_count,) = struct.unpack_from(">H", data, 8)
        off = 10
        i = 1
        while i < cp_count:
            tag = data[off]
            off += 1
            if tag == 1:
                (n,) = struct.unpack_from(">H", data, off)
                off += 2 + n
            elif tag in (3, 4, 9, 10, 11, 12, 17, 18):
                off += 4
            elif tag in (5, 6):
                off += 8
                i += 1
            elif tag in (7, 8, 16, 19, 20):
                off += 2
            elif tag == 15:
                off += 3
            else:
                return None
            i += 1
        off += 4  # access_flags + this_class
        (sidx,) = struct.unpack_from(">H", data, off)
        if sidx == 0:
            return None
        c = self.cf(cls)
        return c.class_name(sidx) if c else None

    def interfaces_of(self, cls: str) -> list[str]:
        cache = getattr(self, "_iface_cache", None)
        if cache is None:
            cache = {}
            self._iface_cache = cache
        if cls in cache:
            return cache[cls]
        path = cls + ".class"
        out: list[str] = []
        if path not in self.z.namelist():
            cache[cls] = out
            return out
        data = self.z.read(path)
        (cp_count,) = struct.unpack_from(">H", data, 8)
        off = 10
        i = 1
        while i < cp_count:
            tag = data[off]
            off += 1
            if tag == 1:
                (n,) = struct.unpack_from(">H", data, off)
                off += 2 + n
            elif tag in (3, 4, 9, 10, 11, 12, 17, 18):
                off += 4
            elif tag in (5, 6):
                off += 8
                i += 1
            elif tag in (7, 8, 16, 19, 20):
                off += 2
            elif tag == 15:
                off += 3
            else:
                cache[cls] = out
                return out
            i += 1
        off += 6  # access_flags + this_class + super_class
        (cnt,) = struct.unpack_from(">H", data, off)
        off += 2
        c = self.cf(cls)
        if c:
            for _ in range(cnt):
                (idx,) = struct.unpack_from(">H", data, off)
                off += 2
                try:
                    out.append(c.class_name(idx))
                except Exception:
                    pass
        cache[cls] = out
        return out

    def get_static(self, cls: str, name: str):
        key = (cls, name)
        # OctahedralGroup constants carry exact permutation + axis inversions.
        if cls == "com/mojang/math/OctahedralGroup" and name.lower() in self._oct_groups:
            perm, inv = self._oct_groups[name.lower()]
            return Obj("OctahedralGroup", {"name": name.lower(), "perm": perm, "invert": inv})
        if name.upper() in self._enum_map(cls):
            return EnumVal(cls, name.upper(), self.enum_ordinals[cls][name.upper()])
        if key not in self.static:
            if cls.endswith("/BlockItemIds") or cls.endswith("BlockItemId"):
                val = Obj("BlockItemId", {"name": name.lower()})
                self.put_static(cls, name, val)
                return val
            self.run_clinit(cls)
        val = self.static.get(key, UNKNOWN)
        if val is UNKNOWN:
            parent = self.super_of(cls)
            if parent and parent != "java/lang/Object":
                val = self.get_static(parent, name)
                if val is not UNKNOWN:
                    self.static[key] = val
        if val is UNKNOWN:
            for iface in self.interfaces_of(cls):
                if iface != cls:
                    val = self.get_static(iface, name)
                    if val is not UNKNOWN:
                        self.static[key] = val
                        break
        if isinstance(val, Obj) and val.cls.endswith("Property") and "cls" not in val.fields:
            ecls = self._prop_enum.get(f"{cls}.{name}") or self._prop_enum_by_name.get(val.fields.get("name", ""))
            if ecls:
                return Obj(val.cls, {**val.fields, "cls": ecls})
        return val

    def _enum_map(self, cls: str) -> dict[str, int]:
        if cls not in self.enum_ordinals:
            self._load_enum(cls)
        return self.enum_ordinals.get(cls, {})

    def _load_octahedral_groups(self) -> dict[str, tuple[tuple[int, int, int], tuple[bool, bool, bool]]]:
        """Parse OctahedralGroup.<clinit> into axis permutations + sign flips."""
        cls = "com/mojang/math/OctahedralGroup"
        c = self.cf(cls)
        ins = self.ins(cls, "<clinit>")
        out: dict[str, tuple[tuple[int, int, int], tuple[bool, bool, bool]]] = {}
        if not c or not ins:
            return out
        perm_map = {
            "P123": (0, 1, 2), "P213": (1, 0, 2), "P132": (0, 2, 1),
            "P312": (2, 0, 1), "P231": (1, 2, 0), "P321": (2, 1, 0),
        }
        offs = sorted(ins)
        seq = [(off, *ins[off]) for off in offs]
        aliases = []
        for i, (off, op, arg) in enumerate(seq):
            if op != 0xBB or c.class_name(arg) != cls:
                continue
            window = seq[i + 1:i + 30]
            name = None
            perm = (0, 1, 2)
            flags = []
            for woff, wop, warg in window:
                if wop == 0xB7:
                    break
                if wop in (0x12, 0x13) and warg < len(c.cp) and c.cp[warg] and c.cp[warg][0] == CP_STRING and name is None:
                    name = c.utf8(c.cp[warg][1])
                elif wop == 0xB2 and warg < len(c.cp):
                    _, fn, _ = c.member(warg)
                    if fn in perm_map:
                        perm = perm_map[fn]
                elif wop in (0x03, 0x04) and len(flags) < 3:
                    flags.append(wop == 0x04)
            name_lower = name.lower() if name else ""
            if name_lower and len(flags) == 3:
                out[name_lower] = (perm, tuple(flags))
                out[name] = (perm, tuple(flags))
        # Aliases: `getstatic OctahedralGroup.SRC; putstatic OctahedralGroup.DST`
        for i, (off, op, arg) in enumerate(seq):
            if op == 0xB2 and i + 1 < len(seq) and seq[i + 1][1] == 0xB3:
                sc, sn, _ = c.member(arg)
                dc, dn, _ = c.member(seq[i + 1][2])
                if sc == cls and dc == cls and sn.lower() in out:
                    out[dn.lower()] = out[sn.lower()]
                    out[dn] = out[sn.lower()]
        return out

    def put_static(self, cls: str, name: str, val):
        self.static[(cls, name)] = val
        self.statics_by_field[f"{cls}.{name}"] = cls

    def run_clinit(self, cls: str):
        if cls in self.inited or cls in self.initing:
            return
        self.initing.add(cls)
        try:
            self.run_method(cls, "<clinit>", (), init_cls=False)
        except Exception:
            pass
        finally:
            self.initing.discard(cls)
            self.inited.add(cls)

    # -- enum helpers --------------------------------------------------------

    def enum_ordinal(self, enum_cls: str, name: str) -> int:
        if enum_cls not in self.enum_ordinals:
            self._load_enum(enum_cls)
        return self.enum_ordinals.get(enum_cls, {}).get(name.upper(), -1)

    def _load_enum(self, enum_cls: str):
        self.enum_ordinals[enum_cls] = {}
        c = self.cf(enum_cls)
        if not c:
            return
        ins = self.ins(enum_cls, "<clinit>")
        if not ins:
            return
        ordinal = 0
        offs = sorted(ins)
        seq = [(off, *ins[off]) for off in offs]
        for i, (off, op, arg) in enumerate(seq):
            if op != 0xBB or c.class_name(arg) != enum_cls:
                continue
            window = seq[i + 1:i + 40]
            name = None
            has_init = False
            for j, (woff, wop, warg) in enumerate(window):
                if wop == 0xB7 and "<init>" in c.member(warg)[1]:
                    has_init = True
                if wop == 0xB3 and has_init:
                    _, fname, _ = c.member(warg)
                    if name:
                        self.enum_ordinals[enum_cls][fname.upper()] = ordinal
                        self.enum_by_lower.setdefault(name.lower(), (enum_cls, ordinal))
                        ordinal += 1
                    break
                if wop == 0x12 and warg < len(c.cp) and c.cp[warg] and c.cp[warg][0] == CP_STRING and name is None:
                    # enum declaration name is the first String constant after `new`
                    name = c.utf8(c.cp[warg][1])
        # Fallback for enums whose constants are created via anonymous subclasses
        # (e.g. BooleanOp): declaration order == ordinal order.
        if not self.enum_ordinals.get(enum_cls):
            for off, op, arg in seq:
                if op == 0xB3:
                    fcls, fname, fdesc = c.member(arg)
                    if fcls == enum_cls and fdesc.startswith("L" + enum_cls + ";"):
                        idx = len(self.enum_ordinals[enum_cls])
                        self.enum_ordinals[enum_cls][fname.upper()] = idx
                        self.enum_by_lower.setdefault(fname.lower(), (enum_cls, idx))
        return

    def property_enum_map(self) -> dict[str, str]:
        """Map `owner.FIELD` and property names to their Enum class (for BlockState.getValue)."""
        cls = "net/minecraft/world/level/block/state/properties/BlockStateProperties"
        c = self.cf(cls)
        ins = self.ins(cls, "<clinit>")
        out: dict[str, str] = {}
        if not c or not ins:
            return out
        seq = [(off, *ins[off]) for off in sorted(ins)]
        for i, (off, op, arg) in enumerate(seq):
            if op not in (0xB8, 0xB6) or arg >= len(c.cp):
                continue
            mcls, name, _ = c.member(arg)
            if not mcls.endswith("EnumProperty") or name != "create":
                continue
            window = seq[max(0, i - 5):i + 2]
            pname = None
            ecls = None
            field = None
            for woff, wop, warg in window:
                if wop in (0x12, 0x13) and warg < len(c.cp) and c.cp[warg]:
                    if c.cp[warg][0] == CP_STRING and pname is None:
                        pname = c.utf8(c.cp[warg][1])
                    elif c.cp[warg][0] == CP_CLASS:
                        ecls = c.class_name(warg)
                if wop == 0xB3 and warg < len(c.cp):
                    fcls, fname, _ = c.member(warg)
                    field = f"{fcls}.{fname}"
            if pname and ecls:
                if field:
                    out[field] = ecls
                else:
                    out.setdefault(pname, ecls)
        return out

    # -- main interpreter ----------------------------------------------------

    def run_method(self, cls: str, key: str, args: tuple, init_cls: bool = True, receiver=None) -> Any:
        if init_cls:
            self.run_clinit(cls)
        ins = self.ins(cls, key)
        if ins is None:
            return UNKNOWN
        c = self.cf(cls)
        assert c is not None
        mkey = find_method_key(c, key)
        if mkey is None:
            return UNKNOWN
        code = c.methods[mkey]
        desc = mkey[mkey.index("("):]
        locals_: list[Any] = [None] * max(24, len(args) * 2 + 16)
        slot = 0
        if receiver is not None:
            locals_[0] = receiver
            slot = 1
        pdesc = desc.split(")")[0][1:]
        ai = 0
        for ch in desc_params("(" + pdesc + ")V"):
            if ai >= len(args):
                break
            locals_[slot] = args[ai]
            slot += 2 if ch in ("J", "D") else 1
            ai += 1
        stack: list[Any] = []
        offs = sorted(ins)
        off_to_idx = {o: i for i, o in enumerate(offs)}
        steps = 0
        pc = offs[0]

        def pop():
            return stack.pop() if stack else UNKNOWN

        def push(v):
            stack.append(v)

        def cp_const(idx):
            e = c.cp[idx]
            if not e:
                return UNKNOWN
            t = e[0]
            if t == CP_INTEGER:
                return struct.unpack(">i", e[1])[0]
            if t == CP_FLOAT:
                return struct.unpack(">f", e[1])[0]
            if t == CP_LONG:
                return struct.unpack(">q", e[1])[0]
            if t == CP_DOUBLE:
                return struct.unpack(">d", e[1])[0]
            if t == CP_STRING:
                return c.utf8(e[1])
            if t == CP_CLASS:
                return ("class", c.class_name(idx))
            return UNKNOWN

        while pc in off_to_idx and steps < self.step_budget and self.total_steps < self.max_total_steps:
            steps += 1
            self.total_steps += 1
            op, arg = ins[pc]
            if getattr(self, "trace", False):
                print(f"  pc={pc:4d} op=0x{op:02x} arg={arg} stack={[type(x).__name__ + (':' + str(x)[:40] if isinstance(x,(int,float,bool,str,EnumVal)) else '') for x in stack]}")
            nxt_pc = offs[off_to_idx[pc] + 1] if off_to_idx[pc] + 1 < len(offs) else -1
            try:
                if op == 0x00:  # nop
                    pass
                elif 0x02 <= op <= 0x08:  # iconst_m1..5
                    push(op - 0x03)
                elif 0x09 <= op <= 0x0A:  # lconst
                    push(op - 0x09)
                elif 0x0B <= op <= 0x0D:  # fconst
                    push(float(op - 0x0B))
                elif 0x0E <= op <= 0x0F:  # dconst
                    push(float(op - 0x0E))
                elif op == 0x10:
                    push(arg)
                elif op == 0x11:
                    push(arg)
                elif op in (0x12, 0x13, 0x14):
                    push(cp_const(arg))
                elif 0x15 <= op <= 0x19:  # iload/fload/aload/dload/lload
                    push(locals_[arg] if arg < len(locals_) else UNKNOWN)
                elif 0x1A <= op <= 0x2D:
                    idx = (op - 0x1A) % 4
                    push(locals_[idx] if idx < len(locals_) else UNKNOWN)
                elif op in (0x36, 0x37, 0x38, 0x39, 0x3A):  # istore/lstore/fstore/dstore/astore
                    v = pop()
                    while arg >= len(locals_):
                        locals_.append(None)
                    locals_[arg] = v
                elif 0x3B <= op <= 0x4E:  # istore_0..3 / lstore / fstore / dstore / astore
                    locals_[(op - 0x3B) % 4] = pop()
                elif op == 0x59:  # dup
                    push(stack[-1] if stack else UNKNOWN)
                elif op == 0x5A:  # dup_x1
                    a, b = pop(), pop()
                    push(a); push(b); push(a)
                elif op == 0x5B:  # dup_x2
                    a, b, d = pop(), pop(), pop()
                    push(a); push(d); push(b); push(a)
                elif op == 0x5C:  # dup2
                    a, b = pop(), pop()
                    push(b); push(a); push(b); push(a)
                elif op == 0x5D:  # dup2_x1
                    a, b, d = pop(), pop(), pop()
                    push(b); push(a); push(d); push(b); push(a)
                elif op == 0x5E:  # dup2_x2
                    a, b, d, e = pop(), pop(), pop(), pop()
                    push(b); push(a); push(e); push(d); push(b); push(a)
                elif op == 0x5F:  # swap
                    a, b = pop(), pop()
                    push(a); push(b)
                elif op == 0x57:  # pop
                    pop()
                elif op == 0x58:  # pop2
                    pop(); pop()
                elif op == 0x84:  # iinc
                    locals_[arg] = (locals_[arg] if isinstance(locals_[arg], int) else 0) + signed8(code[pc + 2])
                elif op == 0xC4:  # wide
                    wop = arg[0]
                    if wop == 0x84:
                        locals_[arg[1]] = (locals_[arg[1]] if isinstance(locals_[arg[1]], int) else 0) + arg[2]
                    elif 0x15 <= wop <= 0x19:
                        push(locals_[arg[1]] if arg[1] < len(locals_) else UNKNOWN)
                    elif 0x36 <= wop <= 0x3A:
                        while arg[1] >= len(locals_):
                            locals_.append(None)
                        locals_[arg[1]] = pop()
                elif op == 0xBB:  # new
                    push(Obj(c.class_name(arg)))
                elif op == 0xBC:  # newarray
                    n = pop()
                    push(Arr([None] * n if isinstance(n, int) and 0 <= n < 4096 else [], f"[{arg}"))
                elif op == 0xBD:  # anewarray
                    n = pop()
                    push(Arr([None] * n if isinstance(n, int) and 0 <= n < 4096 else [], c.class_name(arg)))
                elif op == 0xBE:  # arraylength
                    a = pop()
                    push(len(a.items) if isinstance(a, Arr) else UNKNOWN)
                elif 0x2E <= op <= 0x35:  # *aload
                    idx = pop()
                    a = pop()
                    push(a.items[idx] if isinstance(a, Arr) and isinstance(idx, int) and 0 <= idx < len(a.items) else UNKNOWN)
                elif 0x4F <= op <= 0x56:  # *astore
                    v = pop(); idx = pop(); a = pop()
                    if isinstance(a, Arr) and isinstance(idx, int) and 0 <= idx < len(a.items):
                        a.items[idx] = v
                elif op == 0xB2:  # getstatic
                    mcls, name, _ = c.member(arg)
                    push(self.get_static(mcls, name))
                elif op == 0xB3:  # putstatic
                    mcls, name, _ = c.member(arg)
                    self.put_static(mcls, name, pop())
                elif op == 0xB4:  # getfield
                    mcls, name, _ = c.member(arg)
                    obj = pop()
                    push(obj.fields.get(name, UNKNOWN) if isinstance(obj, Obj) else UNKNOWN)
                elif op == 0xB5:  # putfield
                    mcls, name, _ = c.member(arg)
                    v = pop(); obj = pop()
                    if isinstance(obj, Obj):
                        obj.fields[name] = v
                elif op in (0xB6, 0xB7, 0xB8, 0xB9):
                    mcls, name, desc = c.member(arg)
                    if op == 0xB9:
                        nargs = code[pc + 3] - 1  # count includes receiver
                    else:
                        nargs = param_count(desc)
                    if op == 0xB8:
                        args_ = [pop() for _ in range(nargs)][::-1]
                        res = self.call_static(mcls, name, desc, args_, cls)
                        if not desc.endswith(")V"):
                            push(res)
                    elif op == 0xB7:
                        # invokespecial: exact (non-virtual) method / constructor call
                        args_ = [pop() for _ in range(nargs)][::-1]
                        recv = pop()
                        res = call_vm(self, mcls, name, desc, recv, args_)
                        if not desc.endswith(")V"):
                            push(res)
                    else:
                        args_ = [pop() for _ in range(nargs)][::-1]
                        recv = pop()
                        res = self.call_virtual(mcls, name, desc, recv, args_, cls)
                        if not desc.endswith(")V"):
                            push(res)
                elif op == 0xBA:  # invokedynamic
                    info = self.lambda_info(cls, arg)
                    nat = c.cp[c.cp[arg][2]]
                    indy_desc = c.utf8(nat[2]) if nat and nat[0] == CP_NAME_AND_TYPE else ""
                    total = param_count(indy_desc)
                    nargs = total  # indy call-site descriptor lists captured args only
                    captured = [pop() for _ in range(nargs)][::-1]
                    push(Lambda(info["target"], info["cls"], tuple(captured), info.get("mh_kind", 0)))
                elif 0x99 <= op <= 0x9E:  # ifeq..ifle
                    v = pop()
                    if not isinstance(v, (int, float, bool)):
                        self.saw_unknown_branch = True
                    cond = isinstance(v, (int, float, bool)) and {
                        0x99: v == 0, 0x9A: v != 0, 0x9B: v < 0, 0x9C: v >= 0,
                        0x9D: v > 0, 0x9E: v <= 0,
                    }[op]
                    if cond:
                        pc = pc + arg
                        continue
                elif 0x9F <= op <= 0xA4:  # if_icmpeq..le
                    b, a = pop(), pop()
                    if not (isinstance(a, int) and isinstance(b, int)):
                        self.saw_unknown_branch = True
                    cond = (isinstance(a, int) and isinstance(b, int)) and {
                        0x9F: a == b, 0xA0: a != b, 0xA1: a < b, 0xA2: a >= b,
                        0xA3: a > b, 0xA4: a <= b,
                    }[op]
                    if cond:
                        pc = pc + arg
                        continue
                elif op in (0xA5, 0xA6):  # if_acmpeq / if_acmpne
                    b, a = pop(), pop()
                    eq = obj_eq(a, b)
                    if (op == 0xA5 and eq) or (op == 0xA6 and not eq):
                        pc = pc + arg
                        continue
                elif op in (0xA7, 0xC8):  # goto / goto_w
                    pc = pc + arg
                    continue
                elif op in (0xC6, 0xC7):  # ifnull / ifnonnull
                    v = pop()
                    is_null = v is None or v is UNKNOWN or (isinstance(v, Lambda) and v.target == "null")
                    if (op == 0xC6 and is_null) or (op == 0xC7 and not is_null):
                        pc = pc + arg
                        continue
                elif op in (0xAA, 0xAB):  # switch
                    v = pop()
                    target = arg[0]
                    if isinstance(v, int):
                        for k, t in arg[1]:
                            if k == v:
                                target = t
                                break
                    else:
                        self.saw_unknown_branch = True
                    pc = target
                    continue
                elif op in (0xAC, 0xAD, 0xAE, 0xAF, 0xB0, 0xB1):  # returns
                    return stack[-1] if stack else None
                elif op == 0xBF:  # athrow
                    return UNKNOWN
                elif op == 0xC0:  # checkcast
                    pass
                elif op == 0xC1:  # instanceof
                    v = pop()
                    tcls = c.class_name(arg)
                    res = False
                    if isinstance(v, Obj) and tcls:
                        cur = v.cls
                        seen_cls = set()
                        while cur and cur not in seen_cls:
                            if cur == tcls:
                                res = True
                                break
                            seen_cls.add(cur)
                            cur = self.super_of(cur)
                    push(res)
                elif 0x74 <= op <= 0x77:  # ineg / lneg / fneg / dneg
                    v = pop()
                    push(-v if isinstance(v, (int, float)) and not isinstance(v, bool) else UNKNOWN)
                elif 0x85 <= op <= 0x93:  # primitive conversions (unary)
                    v = pop()
                    if isinstance(v, (int, float)) and not isinstance(v, bool):
                        push(int(v) if op in (0x88, 0x8B, 0x8E, 0x91, 0x92, 0x93) else float(v))
                    else:
                        push(UNKNOWN)
                elif 0x60 <= op <= 0x83 or 0x94 <= op <= 0x98:  # binary arithmetic / shifts / bitwise
                    b, a = pop(), pop()
                    push(arith(op, a, b) if isinstance(a, (int, float)) and isinstance(b, (int, float)) else UNKNOWN)
                elif 0xBC == op:
                    pass
                else:
                    push(UNKNOWN)
            except (IndexError, ValueError, TypeError, KeyError):
                return UNKNOWN
            pc = nxt_pc
        return stack[-1] if stack else UNKNOWN


def arith(op: int, a, b):
    if 0x60 <= op <= 0x63: return a + b
    if 0x64 <= op <= 0x67: return a - b
    if 0x68 <= op <= 0x6B: return a * b
    if 0x6C <= op <= 0x6F: return a / b if b else 0.0
    if 0x70 <= op <= 0x73: return a % b if b else 0.0
    if op == 0x78: return int(a) << int(b)
    if op == 0x7A: return int(a) >> int(b)
    if op == 0x7C: return int(a) >> (int(b) & 31)
    if op == 0x7E: return int(a) & int(b)
    if op == 0x80: return int(a) | int(b)
    if op == 0x82: return int(a) ^ int(b)
    return UNKNOWN


def obj_eq(a, b) -> bool:
    if a is b:
        return True
    if isinstance(a, EnumVal) and isinstance(b, EnumVal):
        return a.cls == b.cls and a.name == b.name
    if isinstance(a, EnumVal) and isinstance(b, str):
        return a.name.lower() == b.lower()
    if isinstance(a, str) and isinstance(b, EnumVal):
        return a.lower() == b.name.lower()
    return False


def int_arg(v) -> int:
    if isinstance(v, bool):
        return int(v)
    if isinstance(v, int):
        return v
    if isinstance(v, float):
        return int(v)
    return -1


def num_arg(v) -> float | None:
    if isinstance(v, (int, float)) and not isinstance(v, bool):
        return float(v)
    return None


def shape_of(v) -> Shape | None:
    return v if isinstance(v, Shape) else None


# ---------------------------------------------------------------------------
# Builtin method handlers
# ---------------------------------------------------------------------------

def resolve_method(vm: JarVM, cls: str, name: str, desc: str | None = None):
    """Find the most-derived concrete method implementation (class chain, then interface defaults)."""
    ck = (cls, name, desc or "")
    if ck in vm.resolve_cache:
        return vm.resolve_cache[ck]
    chain: list[str] = []
    cur = cls
    seen: set[str] = set()
    res = None
    while cur and cur not in seen:
        seen.add(cur)
        chain.append(cur)
        if cur != cls:
            cf = vm.cf(cur)
            if cf:
                for k in cf.methods:
                    if desc is not None:
                        if k == name + desc:
                            res = (cur, k)
                            break
                    elif k.startswith(name + "("):
                        res = (cur, k)
                        break
        else:
            cf = vm.cf(cur)
            if cf:
                for k in cf.methods:
                    if desc is not None:
                        if k == name + desc:
                            res = (cur, k)
                            break
                    elif k.startswith(name + "("):
                        res = (cur, k)
                        break
        if res:
            break
        cur = vm.super_of(cur)
    if not res:
        # BFS interface defaults (only concrete methods with bytecode)
        todo = []
        iseen: set[str] = set()
        for c in chain:
            for iface in vm.interfaces_of(c):
                if iface not in iseen:
                    iseen.add(iface)
                    todo.append(iface)
        while todo:
            iface = todo.pop(0)
            cf = vm.cf(iface)
            if cf:
                for k in cf.methods:
                    if desc is not None:
                        match = (k == name + desc)
                    else:
                        match = k.startswith(name + "(")
                    if match and cf.methods[k]:
                        res = (iface, k)
                        break
            if res:
                break
            for sup in vm.interfaces_of(iface):
                if sup not in iseen:
                    iseen.add(sup)
                    todo.append(sup)
    vm.resolve_cache[ck] = res
    return res


def apply_lambda(vm: JarVM, lam: Lambda, args: list):
    """Invoke a captured invokedynamic lambda / method reference."""
    if not isinstance(lam, Lambda):
        return UNKNOWN
    if lam.target == "<init>" or lam.kind == 8:
        obj = Obj(lam.cls)
        call_args = tuple(lam.captured) + tuple(args)
        res = resolve_method(vm, lam.cls, "<init>")
        if res:
            vm.run_method(res[0], res[1], call_args, init_cls=False, receiver=obj)
        return obj
    captured = list(lam.captured)
    call_args = captured + list(args)
    receiver = None
    if lam.kind in (5, 7, 9) and captured:
        receiver = captured[0]
        call_args = captured[1:] + list(args)
    elif lam.kind == 6:
        receiver = None
    elif captured and isinstance(captured[0], (Obj, StateArg)):
        receiver = captured[0]
        call_args = captured[1:] + list(args)
    res = resolve_method(vm, lam.cls, lam.target)
    if not res:
        return UNKNOWN
    owner, key = res
    desc = key[key.index("("):]
    return call_vm(vm, owner, lam.target, desc, receiver, call_args)


def make_shape_from_args(args) -> Shape | None:
    nums = [num_arg(a) for a in args]
    if len(nums) == 6 and all(n is not None for n in nums):
        return Shape.make([tuple(nums)])
    return None


def rotate_direction(d: int, q: int) -> int:
    """Direction ordinal rotation around Y, clockwise: N=0,E=2,S=1,W=3."""
    order = [2, 1, 3, 0]  # north->east->south->west->north using Direction ordinals (DOWN=0,UP=1,NORTH=2,SOUTH=3,WEST=4,EAST=5)
    # Simpler: work with compass index N=0,E=1,S=2,W=3
    compass = {2: 0, 5: 1, 3: 2, 4: 3}
    rev = {0: 2, 1: 5, 2: 3, 3: 4}
    return rev.get((compass.get(d, 0) + q) % 4, d) if d in compass else d


def vm_call(vm: JarVM, cls: str, name: str, desc: str, recv, args: list):
    """Return (handled, value)."""
    if name == "getShapeForEachState" and args:
        # Vanilla caches a Function<BlockState, VoxelShape> via this helper.
        return True, args[0]
    short = cls.split("/")[-1]
    key = f"{short}.{name}"

    # ---- Block shape-construction helpers -----------------------------------
    if cls == "net/minecraft/world/level/block/Block":
        nums = [num_arg(a) for a in args]
        if name == "asItem":
            return True, Obj("Item", {"block": recv})
        if name == "box" and len(nums) == 6 and all(n is not None for n in nums):
            x1, y1, z1, x2, y2, z2 = (n / 16.0 for n in nums)
            return True, Shape.make([(x1, y1, z1, x2, y2, z2)])
        if name == "boxes" and len(args) >= 2 and isinstance(args[0], int):
            fn = args[1]
            out = []
            for i in range(args[0] + 1):
                v = apply_lambda(vm, fn, [i]) if isinstance(fn, Lambda) else UNKNOWN
                out.append(v)
            return True, Arr(out, "[Lnet/minecraft/world/phys/shapes/VoxelShape;")
        if name in ("column", "cube", "boxZ") and all(n is not None for n in nums):
            def _box6(x1, y1, z1, x2, y2, z2):
                return Shape.make([(x1 / 16.0, y1 / 16.0, z1 / 16.0, x2 / 16.0, y2 / 16.0, z2 / 16.0)])
            def _column4(d0, d1, d2, d3):
                return _box6(8.0 - d0 / 2.0, d2, 8.0 - d1 / 2.0, 8.0 + d0 / 2.0, d3, 8.0 + d1 / 2.0)
            def _boxz5(p0, p1, p2, p3, p4):
                return _box6(8.0 - p0 / 2.0, p1, p3, 8.0 + p0 / 2.0, p2, p4)
            if name == "column":
                if len(nums) == 3:
                    return True, _column4(nums[0], nums[0], nums[1], nums[2])
                if len(nums) == 4:
                    return True, _column4(nums[0], nums[1], nums[2], nums[3])
            elif name == "cube":
                if len(nums) == 1:
                    return True, _column4(nums[0], nums[0], 8.0 - nums[0] / 2.0, 8.0 + nums[0] / 2.0)
                if len(nums) == 3:
                    return True, _column4(nums[0], nums[2], 8.0 - nums[1] / 2.0, 8.0 + nums[1] / 2.0)
            elif name == "boxZ":
                if len(nums) == 3:
                    return True, _boxz5(nums[0], 8.0 - nums[0] / 2.0, 8.0 + nums[0] / 2.0, nums[1], nums[2])
                if len(nums) == 4:
                    return True, _boxz5(nums[0], 8.0 - nums[1] / 2.0, 8.0 + nums[1] / 2.0, nums[2], nums[3])
                if len(nums) == 5:
                    return True, _boxz5(*nums)

    # ---- Shapes / VoxelShape ------------------------------------------------
    if cls == "net/minecraft/world/phys/shapes/Shapes":
        if name == "empty": return True, EMPTY_SHAPE
        if name == "block": return True, FULL_SHAPE
        if name == "box": return True, make_shape_from_args(args) or UNKNOWN
        if name == "create" and args:
            if isinstance(args[0], Obj) and "shape" in args[0].fields:
                return True, args[0].fields["shape"]
            return True, make_shape_from_args(args[0:6]) or UNKNOWN
        if name in ("or", "join", "joinUnoptimized", "joinIsNotEmpty"):
            if name == "joinIsNotEmpty" and len(args) >= 3 and isinstance(args[2], EnumVal):
                sa = shape_of(args[0]) or (args[0].fields.get("shape") if isinstance(args[0], Obj) else None)
                sb = shape_of(args[1]) or (args[1].fields.get("shape") if isinstance(args[1], Obj) else None)
                if isinstance(sa, Shape) and isinstance(sb, Shape):
                    r = boolean_shapes(sa, sb, args[2].name.upper())
                    return True, (isinstance(r, Shape) and bool(r.boxes))
                return True, UNKNOWN
            shapes = []
            ok = True
            for a in args:
                s = shape_of(a)
                if s is not None:
                    shapes.append(s)
                elif isinstance(a, Arr):
                    for it in a.items:
                        si = shape_of(it)
                        if si is not None:
                            shapes.append(si)
                        else:
                            ok = False
                elif isinstance(a, Obj) and "shape" in a.fields and isinstance(a.fields["shape"], Shape):
                    shapes.append(a.fields["shape"])
                elif name == "or" or name in ("join", "joinUnoptimized"):
                    # `join` has a trailing BooleanOp enum, other args must be shapes
                    if isinstance(a, EnumVal) and len(args) == 3 and a is args[-1]:
                        continue
                    ok = False
            if name in ("join", "joinUnoptimized") and len(args) >= 3 and isinstance(args[-1], EnumVal):
                op = args[-1].name.upper()
                sa = shape_of(args[0]) or (args[0].fields.get("shape") if isinstance(args[0], Obj) else None)
                sb = shape_of(args[1]) or (args[1].fields.get("shape") if isinstance(args[1], Obj) else None)
                if isinstance(sa, Shape) and isinstance(sb, Shape):
                    return True, boolean_shapes(sa, sb, op)
                return True, UNKNOWN
            if ok:
                out = EMPTY_SHAPE
                for s in shapes:
                    out = out.union(s)
                return True, out
            return True, UNKNOWN
        if name in ("rotateHorizontal", "rotateHorizontalAxis", "rotateAll", "rotateAllAxis",
                    "rotateAttachFace", "rotate"):
            s = shape_of(args[0]) if args else None
            if s is None and args and isinstance(args[0], Obj):
                s = shape_of(args[0].fields.get("shape"))
            if s is None:
                return True, UNKNOWN
            if name == "rotate":
                group = args[1] if len(args) > 1 else IDENTITY_GROUP
                return True, apply_group(s, group)
            if name == "rotateAttachFace":
                group = args[1] if len(args) > 1 and isinstance(args[1], Obj) and args[1].cls == "OctahedralGroup" else IDENTITY_GROUP
                def en(cls_, n_):
                    return EnumVal(cls_, n_, vm.enum_ordinal(cls_, n_))
                af = "net/minecraft/world/level/block/state/properties/AttachFace"
                wall = Obj("RotationMap", {"shape": s, "method": "rotateHorizontal", "group": group})
                floor = Obj("RotationMap", {"shape": s, "method": "rotateAttachFaceFloor", "group": group})
                ceiling = Obj("RotationMap", {"shape": s, "method": "rotateAttachFaceCeiling", "group": group})
                return True, Obj("Map", {"entries": {
                    repr(en(af, "WALL")): wall,
                    repr(en(af, "FLOOR")): floor,
                    repr(en(af, "CEILING")): ceiling,
                }})
            group = args[1] if len(args) > 1 and (not isinstance(args[1], Obj) or args[1].cls == "OctahedralGroup") else IDENTITY_GROUP
            return True, Obj("RotationMap", {"shape": s, "method": name, "group": group})
        return True, UNKNOWN

    # `Block.box`, `Block.column`, `Block.cube`, `Block.boxZ` are interpreted
    # directly from their bytecode (exact 16th-block / half-block conversions).

    if short == "VoxelShape" or short == "CubeVoxelShape":
        if name == "move" and args:
            s = shape_of(recv)
            a = args[0]
            if s is not None:
                if isinstance(a, Obj) and all(k in a.fields for k in ("x", "y", "z")):
                    dx, dy, dz = (num_arg(a.fields[k]) or 0.0 for k in ("x", "y", "z"))
                    return True, s.translate(dx, dy, dz)
                if len(args) >= 3:
                    dx, dy, dz = (num_arg(x) or 0.0 for x in args[:3])
                    return True, s.translate(dx, dy, dz)
            return True, UNKNOWN
        if name == "rotate":
            s = shape_of(recv)
            if s is not None and args:
                q = int_arg(args[0])
                return True, s.rotate_y(q)
            return True, UNKNOWN
        if name in ("bounds", "boundingBox", "getBounds"):
            s = shape_of(recv)
            if s is not None and s.boxes:
                xs = [b[0] for b in s.boxes] + [b[3] for b in s.boxes]
                ys = [b[1] for b in s.boxes] + [b[4] for b in s.boxes]
                zs = [b[2] for b in s.boxes] + [b[5] for b in s.boxes]
                return True, Obj("AABB", {"shape": Shape.make([(min(xs), min(ys), min(zs), max(xs), max(ys), max(zs))])})
            return True, Obj("AABB", {"shape": EMPTY_SHAPE})
        if name == "optimize":
            s = shape_of(recv)
            return True, s if s is not None else UNKNOWN
        if name == "singleEncompassing":
            s = shape_of(recv)
            if isinstance(s, Shape):
                if not s.boxes:
                    return True, EMPTY_SHAPE
                xs = [b[0] for b in s.boxes] + [b[3] for b in s.boxes]
                ys = [b[1] for b in s.boxes] + [b[4] for b in s.boxes]
                zs = [b[2] for b in s.boxes] + [b[5] for b in s.boxes]
                return True, Shape.make([(min(xs), min(ys), min(zs), max(xs), max(ys), max(zs))])
            return True, UNKNOWN
        if name == "isEmpty":
            s = shape_of(recv)
            return True, (len(s.boxes) == 0) if s is not None else UNKNOWN
        return True, UNKNOWN

    if short == "AABB" and name == "<init>":
        nums = [num_arg(a) for a in args[:6]]
        if len(nums) == 6 and all(n is not None for n in nums):
            recv.fields["shape"] = Shape.make([tuple(nums)])
        return True, None

    if short == "Vec3" and name == "<init>":
        if len(args) >= 3:
            recv.fields["x"], recv.fields["y"], recv.fields["z"] = args[:3]
        return True, None

    if short == "ImmutableMap" and name in ("of", "builder"):
        if name == "of" and args:
            vals = {}
            if isinstance(args[0], Shape):
                for a, b in zip(args[1::2], args[2::2]):
                    vals[repr(a)] = b
                return True, Obj("Map", {"entries": vals, "default": args[0]})
            if len(args) % 2 == 0:
                pairs = [(args[i], args[i + 1]) for i in range(0, len(args), 2)]
                return True, Obj("Map", {"entries": {repr(k): v for k, v in pairs}, "pairs": pairs})
        return True, Obj("Map", {"entries": {}, "pairs": [], "default": UNKNOWN})

    if short == "Map" and name == "of" and len(args) % 2 == 0 and args:
        pairs = [(args[i], args[i + 1]) for i in range(0, len(args), 2)]
        return True, Obj("Map", {"entries": {repr(k): v for k, v in pairs}, "pairs": pairs})

    if short in ("Map", "ImmutableMap$Builder", "HashMap", "ImmutableMap", "EnumMap"):
        if name == "<init>" and isinstance(recv, Obj):
            src = args[0] if args else None
            if isinstance(src, Obj):
                for k, v in src.fields.get("pairs", []):
                    recv.fields.setdefault("pairs", []).append((k, v))
                    recv.fields.setdefault("entries", {})[repr(k)] = v
            return True, None
        if name in ("putAll", "builderWithExpectedSize") and isinstance(recv, Obj):
            if name == "builderWithExpectedSize":
                return True, Obj("ImmutableMap$Builder", {"entries": {}, "pairs": []})
            if args and isinstance(args[0], Obj):
                src = args[0]
                for k, v in src.fields.get("pairs", []):
                    recv.fields.setdefault("entries", {})[repr(k)] = v
                    recv.fields.setdefault("pairs", []).append((k, v))
                for k, v in src.fields.get("entries", {}).items():
                    recv.fields.setdefault("entries", {}).setdefault(k, v)
            return True, recv
        if name == "entrySet" and isinstance(recv, Obj):
            pairs = list(recv.fields.get("pairs", []))
            if not pairs:
                pairs = [(k, v) for k, v in recv.fields.get("entries", {}).items()]
            items = [Obj("Map$Entry", {"key": k, "value": v}) for k, v in pairs]
            return True, Obj("Set", {"items": items})
        if name == "values" and isinstance(recv, Obj):
            pairs = list(recv.fields.get("pairs", []))
            if not pairs and recv.cls == "RotationMap":
                # materialize rotation values lazily via mapValues helper below
                pairs = _rotation_map_pairs(recv)
            return True, Obj("Collection", {"items": [v for _, v in pairs]})
        if name == "keySet" and isinstance(recv, Obj):
            pairs = list(recv.fields.get("pairs", []))
            return True, Obj("Set", {"items": [k for k, _ in pairs]})
        if name == "put" and isinstance(recv, Obj):
            entries = recv.fields.setdefault("entries", {})
            if len(args) >= 2:
                entries[repr(args[0])] = args[1]
                recv.fields.setdefault("pairs", []).append((args[0], args[1]))
            return True, recv
        if name == "build" and isinstance(recv, Obj):
            return True, recv
        if name == "get" and isinstance(recv, Obj):
            entries = recv.fields.get("entries", {})
            if recv.cls == "RotationMap":
                if isinstance(args[0], EnumVal):
                    return True, rotate_shape_for_direction(
                        recv.fields["shape"], args[0],
                        recv.fields.get("method", ""), recv.fields.get("group"))
                return True, UNKNOWN
            if isinstance(recv.fields.get("default"), Shape):
                if isinstance(args[0], EnumVal):
                    return True, rotate_shape_for_direction(recv.fields["default"], args[0], recv.fields.get("method", ""))
                return True, recv.fields["default"]
            key = args[0] if args else None
            for k, v in recv.fields.get("pairs", []):
                if obj_eq(k, key) or (isinstance(k, (int, float, str)) and k == key):
                    return True, v
            return True, map_lookup(entries, key)
        if name == "getOrDefault" and isinstance(recv, Obj):
            entries = recv.fields.get("entries", {})
            key = args[0] if args else None
            default = args[1] if len(args) > 1 else UNKNOWN
            for k, v in recv.fields.get("pairs", []):
                if obj_eq(k, key) or (isinstance(k, (int, float, str)) and k == key):
                    return True, v
            return True, map_lookup(entries, key, default)
        return True, UNKNOWN

    if short == "Map$Entry":
        if name == "getKey" and isinstance(recv, Obj):
            return True, recv.fields.get("key", UNKNOWN)
        if name == "getValue" and isinstance(recv, Obj):
            return True, recv.fields.get("value", UNKNOWN)
        return True, UNKNOWN

    if short in ("Set", "Collection", "ImmutableSet"):
        if name == "iterator" and isinstance(recv, Obj):
            return True, Obj("Iterator", {"items": list(recv.fields.get("items", [])), "idx": 0})
        if name == "stream" and isinstance(recv, Obj):
            return True, Obj("Stream", {"items": list(recv.fields.get("items", []))})
        if name == "of":
            return True, Obj("Set", {"items": list(args)})
        if name == "isEmpty" and isinstance(recv, Obj):
            return True, len(recv.fields.get("items", [])) == 0
        return True, UNKNOWN

    if short == "Iterator":
        if name == "hasNext" and isinstance(recv, Obj):
            return True, recv.fields.get("idx", 0) < len(recv.fields.get("items", []))
        if name == "next" and isinstance(recv, Obj):
            idx = recv.fields.get("idx", 0)
            items = recv.fields.get("items", [])
            if isinstance(idx, int) and 0 <= idx < len(items):
                recv.fields["idx"] = idx + 1
                return True, items[idx]
            return True, UNKNOWN
        return True, UNKNOWN

    if short == "Stream":
        items = list(recv.fields.get("items", [])) if isinstance(recv, Obj) else []
        if name == "filter" and args and isinstance(args[0], Lambda):
            out = []
            for it in items:
                r = apply_lambda(vm, args[0], [it])
                if r is True or (isinstance(r, (int, float)) and not isinstance(r, bool) and r != 0):
                    out.append(it)
            return True, Obj("Stream", {"items": out})
        if name == "map" and args and isinstance(args[0], Lambda):
            return True, Obj("Stream", {"items": [apply_lambda(vm, args[0], [it]) for it in items]})
        if name == "mapToObj" and args and isinstance(args[0], Lambda):
            return True, Obj("Stream", {"items": [apply_lambda(vm, args[0], [it]) for it in items]})
        if name == "toArray" and args:
            fn = args[0]
            if isinstance(fn, Lambda):
                n = len(items)
                arr = [apply_lambda(vm, fn, [n]) for _ in range(min(n, 64))]
                return True, Arr(arr, "")
        if name == "collect" and args:
            col = args[0]
            if isinstance(col, Obj) and col.fields.get("kind") == "to_map":
                pairs = []
                for it in items:
                    if isinstance(it, Obj) and it.cls == "Map$Entry":
                        pairs.append((it.fields.get("key"), it.fields.get("value")))
                return True, Obj("Map", {"entries": {repr(k): v for k, v in pairs}, "pairs": pairs})
            if isinstance(col, Obj) and col.fields.get("kind") == "to_map_fns":
                kfn, vfn = col.fields.get("key"), col.fields.get("value")
                pairs = []
                for it in items:
                    k = apply_lambda(vm, kfn, [it]) if isinstance(kfn, Lambda) else UNKNOWN
                    v = apply_lambda(vm, vfn, [it]) if isinstance(vfn, Lambda) else UNKNOWN
                    pairs.append((k, v))
                return True, Obj("Map", {"entries": {repr(k): v for k, v in pairs}, "pairs": pairs})
        if name == "reduce" and args:
            acc = args[0]
            fn = args[-1]
            for it in items:
                if isinstance(fn, Lambda):
                    acc = apply_lambda(vm, fn, [acc, it])
                else:
                    acc = UNKNOWN
            return True, acc
        if name == "count":
            return True, len(items)
        if name == "toList":
            return True, Arr(items)
        if name == "allMatch" and args and isinstance(args[0], Lambda):
            for it in items:
                r = apply_lambda(vm, args[0], [it])
                if not (r is True or r == 1):
                    return True, False
            return True, True
        if name == "anyMatch" and args and isinstance(args[0], Lambda):
            for it in items:
                r = apply_lambda(vm, args[0], [it])
                if r is True or r == 1:
                    return True, True
            return True, False
        if name == "map" and args and isinstance(args[0], Lambda):
            return True, Obj("Stream", {"items": [apply_lambda(vm, args[0], [it]) for it in items]})
        return True, UNKNOWN

    if short == "Util":
        if name == "toMap":
            return True, Obj("Collector", {"kind": "to_map"})
        if name == "mapValues" and len(args) >= 2:
            src = args[0]
            fn = args[1]
            pairs = []
            if isinstance(src, Obj):
                pairs = list(src.fields.get("pairs", []))
                if not pairs and src.cls == "RotationMap":
                    pairs = _rotation_map_pairs(src)
                if not pairs:
                    pairs = [(k, v) for k, v in src.fields.get("entries", {}).items()]
            out = []
            for k, v in pairs:
                nv = apply_lambda(vm, fn, [v]) if isinstance(fn, Lambda) else UNKNOWN
                out.append((k, nv))
            return True, Obj("Map", {"entries": {repr(k): v for k, v in out}, "pairs": out})
        if name == "make" and args:
            fn = args[0]
            if isinstance(fn, Lambda):
                return True, apply_lambda(vm, fn, [])
            if isinstance(fn, Obj) and len(args) >= 2:
                # Util.make(T obj, Consumer<T> consumer) -> run consumer, return obj
                if isinstance(args[1], Lambda):
                    apply_lambda(vm, args[1], [fn])
                return True, fn
            return True, UNKNOWN
        return True, UNKNOWN

    if short == "Collectors":
        if name == "toMap" and len(args) >= 2:
            return True, Obj("Collector", {"kind": "to_map_fns", "key": args[0], "value": args[1]})
        return True, UNKNOWN

    # ---- Direction / enum helpers ------------------------------------------
    if cls == "net/minecraft/core/Direction":
        if name == "from2DDataValue" and args:
            return True, EnumVal(cls, ["SOUTH", "WEST", "NORTH", "EAST"][int_arg(args[0]) % 4],
                                 [3, 4, 2, 5][int_arg(args[0]) % 4])
        if name == "from3DDataValue" and args:
            return True, EnumVal(cls, ["DOWN", "UP", "NORTH", "SOUTH", "WEST", "EAST"][int_arg(args[0]) % 6], int_arg(args[0]) % 6)
        if name == "fromAxisAndDirection" and len(args) >= 2:
            return True, UNKNOWN

    if isinstance(recv, EnumVal):
        if name == "ordinal":
            return True, recv.ordinal if recv.ordinal >= 0 else vm.enum_ordinal(recv.cls, recv.name)
        if name == "getOpposite" and recv.cls.endswith("Direction"):
            opp = {"NORTH": "SOUTH", "SOUTH": "NORTH", "EAST": "WEST", "WEST": "EAST", "UP": "DOWN", "DOWN": "UP"}
            return True, EnumVal(recv.cls, opp.get(recv.name, recv.name),
                                 {"DOWN": 0, "UP": 1, "NORTH": 2, "SOUTH": 3, "WEST": 4, "EAST": 5}.get(opp.get(recv.name, recv.name), -1))
        if name in ("getClockWise", "getCounterClockWise") and recv.cls.endswith("Direction"):
            cw = {"NORTH": "EAST", "EAST": "SOUTH", "SOUTH": "WEST", "WEST": "NORTH"}
            ccw = {v: k for k, v in cw.items()}
            m = cw if name == "getClockWise" else ccw
            n = m.get(recv.name, recv.name)
            return True, EnumVal(recv.cls, n, {"NORTH": 2, "SOUTH": 3, "WEST": 4, "EAST": 5}.get(n, -1))
        if name in ("getAxis", "getAxisName"):
            if recv.cls.endswith("Direction"):
                axis = {"UP": "Y", "DOWN": "Y", "NORTH": "Z", "SOUTH": "Z", "EAST": "X", "WEST": "X"}.get(recv.name, "")
                return True, EnumVal("net/minecraft/core/Direction$Axis", axis, {"X": 0, "Y": 1, "Z": 2}.get(axis, -1))
            return True, UNKNOWN
        if name == "isHorizontal":
            if recv.cls.endswith("Direction"):
                return True, recv.name in ("NORTH", "SOUTH", "EAST", "WEST")
            if recv.cls.endswith("Axis"):
                return True, recv.name in ("X", "Z")
        if name == "test" and recv.cls.endswith("Axis") and args and isinstance(args[0], EnumVal):
            d = args[0]
            axis = {"UP": "Y", "DOWN": "Y", "NORTH": "Z", "SOUTH": "Z", "EAST": "X", "WEST": "X"}.get(d.name, "")
            return True, axis == recv.name
        if name == "isSlope" and recv.cls.endswith("RailShape"):
            return True, recv.name not in ("NORTH_SOUTH", "EAST_WEST", "NORTH_EAST", "NORTH_WEST", "SOUTH_EAST", "SOUTH_WEST")
        if name == "name":
            return True, recv.name

    # ---- BlockState / property access --------------------------------------
    if short == "BlockState" or short.endswith("BlockStateBase"):
        if name == "getValue" and args and isinstance(args[0], Obj):
            prop = args[0].fields.get("name", "")
            return True, state_value(prop, args[0])
        if name == "getValueOrElse" and args and isinstance(args[0], Obj):
            prop = args[0].fields.get("name", "")
            ctx = getattr(vm, "_state_arg", None)
            if isinstance(ctx, StateArg) and prop in ctx.props:
                return True, state_value(prop, args[0])
            return True, args[1] if len(args) > 1 else UNKNOWN
        if name == "getBlock":
            active = getattr(vm, "_active_block_obj", None)
            return True, active if isinstance(active, Obj) else Obj("Block", {"block": "unknown"})
        if name in ("getShape", "getCollisionShape"):
            active = getattr(vm, "_active_block_obj", None)
            state = getattr(vm, "_state_arg", None)
            if not isinstance(active, Obj) or state is None:
                return True, UNKNOWN
            if len(args) >= 3:
                call_args = [state, args[0], args[1], args[2]]
            else:
                call_args = [state, args[0] if args else Obj("BlockGetter"),
                             args[1] if len(args) > 1 else Obj("BlockPos"), Obj("CollisionContext")]
            res = resolve_method(vm, active.cls, name)
            if not res:
                return True, UNKNOWN
            owner, key = res
            desc2 = key[key.index("("):]
            return True, call_vm(vm, owner, name, desc2, active, call_args)
        if name == "isAir":
            ctx = getattr(vm, "_state_arg", None)
            return True, isinstance(ctx, StateArg) and ctx.block in ("air", "cave_air", "void_air")
        if name == "hasProperty":
            return True, True
        if name == "getOffset":
            return True, Obj("Vec3", {"x": 0.0, "y": 0.0, "z": 0.0})
        if name == "getFluidState":
            return True, Obj("FluidState", {})
        if name == "setValue":
            return True, recv if isinstance(recv, Obj) else UNKNOWN
        if name == "canSurvive":
            return True, True
        if name == "is":
            return True, True
        if name == "isFaceSturdy":
            return True, False

    if isinstance(recv, Lambda) and name in ("apply", "test", "accept", "get"):
        return True, apply_lambda(vm, recv, list(args))

    # ---- Java boxed primitives / Optional / Object --------------------------
    if name == "values" and desc.startswith("()[L") and not args and recv is None:
        ords = vm._enum_map(cls)
        if ords:
            return True, Arr([EnumVal(cls, n, o) for n, o in sorted(ords.items(), key=lambda x: x[1])])
    if short in ("Boolean", "Integer", "Double", "Float"):
        if name in ("booleanValue", "intValue", "doubleValue", "floatValue", "longValue"):
            return True, recv if isinstance(recv, (int, float, bool)) else UNKNOWN
        if name == "valueOf":
            return True, args[0] if args else UNKNOWN
    if short == "Integer" and name in ("parseInt", "max", "min"):
        if name == "max" and len(args) >= 2:
            return True, max(int_arg(args[0]), int_arg(args[1]))
        if name == "min" and len(args) >= 2:
            return True, min(int_arg(args[0]), int_arg(args[1]))
    if short == "Math":
        if name == "max" and len(args) >= 2:
            return True, max(args[0], args[1])
        if name == "min" and len(args) >= 2:
            return True, min(args[0], args[1])
        if name == "clamp" and len(args) >= 3:
            v, lo, hi = args[0], args[1], args[2]
            if isinstance(v, (int, float)) and isinstance(lo, (int, float)) and isinstance(hi, (int, float)):
                return True, max(lo, min(hi, v))
            return True, UNKNOWN
        if name == "floor" and args:
            import math
            return True, math.floor(args[0]) if isinstance(args[0], (int, float)) else UNKNOWN
        if name == "abs" and args:
            return True, abs(args[0]) if isinstance(args[0], (int, float)) else UNKNOWN
    if short == "IntStream":
        if name in ("rangeClosed", "range") and len(args) >= 2:
            a, b = int_arg(args[0]), int_arg(args[1])
            rng = range(a, b + 1) if name == "rangeClosed" else range(a, b)
            return True, Obj("IntStream", {"items": list(rng)})
        if name == "of":
            return True, Obj("IntStream", {"items": [int_arg(a) for a in args]})
        if name in ("mapToObj", "map") and args and isinstance(args[0], Lambda):
            items = recv.fields.get("items", []) if isinstance(recv, Obj) else []
            return True, Obj("Stream", {"items": [apply_lambda(vm, args[0], [it]) for it in items]})
        if name == "toArray":
            items = recv.fields.get("items", []) if isinstance(recv, Obj) else []
            return True, Arr(list(items), "[I")
        if name == "boxed" and isinstance(recv, Obj):
            return True, Obj("Stream", {"items": list(recv.fields.get("items", []))})
        return True, UNKNOWN
    if short == "Optional":
        if name == "of":
            return True, Obj("Optional", {"value": args[0] if args else None})
        if name == "empty":
            return True, Obj("Optional", {"value": None})
        if name == "isPresent":
            return True, isinstance(recv, Obj) and recv.fields.get("value") is not None
        if name == "get":
            return True, recv.fields.get("value", UNKNOWN) if isinstance(recv, Obj) else UNKNOWN
        if name == "map" and isinstance(recv, Obj) and args:
            val = recv.fields.get("value")
            if val is None:
                return True, Obj("Optional", {"value": None})
            fn = args[0]
            return True, Obj("Optional", {"value": apply_lambda(vm, fn, [val]) if isinstance(fn, Lambda) else UNKNOWN})
        if name == "filter" and isinstance(recv, Obj) and args:
            val = recv.fields.get("value")
            if val is None:
                return True, Obj("Optional", {"value": None})
            fn = args[0]
            keep = apply_lambda(vm, fn, [val]) if isinstance(fn, Lambda) else UNKNOWN
            return True, Obj("Optional", {"value": val if (keep is True or keep == 1) else None})
        if name == "orElse":
            return True, (recv.fields.get("value") if isinstance(recv, Obj) and recv.fields.get("value") is not None
                          else (args[0] if args else UNKNOWN))
    if short == "Objects":
        if name == "requireNonNull":
            return True, args[0] if args else UNKNOWN
        if name == "equals":
            return True, obj_eq(args[0], args[1]) if len(args) >= 2 else UNKNOWN
    if short in ("List", "ImmutableList", "ArrayList", "Collections"):
        if name == "get" and isinstance(recv, Arr) and args and isinstance(args[0], int):
            return True, recv.items[args[0]] if 0 <= args[0] < len(recv.items) else UNKNOWN
        if name == "size" and isinstance(recv, Arr):
            return True, len(recv.items)
        if name == "of" or name == "copyOf":
            return True, Arr(list(args))
        if name == "singletonList":
            return True, Arr(list(args[:1]))
    if short == "CollisionContext":
        if name == "empty":
            return True, Obj("CollisionContext")
        if name in ("alwaysCollideWithFluid", "isHoldingItem", "isDescending", "canStandOnFluid"):
            return True, False
        if name.startswith("is"):
            return True, False
        return True, UNKNOWN
    if short == "EmptyBlockGetter":
        if name == "INSTANCE":
            return True, Obj("EmptyBlockGetter")
        return True, UNKNOWN
    if short in ("BlockGetter", "Level", "LevelReader", "CollisionGetter"):
        if name == "getBlockEntity":
            return True, None
        return True, UNKNOWN
    if short == "BlockPos":
        if name == "ZERO":
            return True, Obj("BlockPos", {"x": 0, "y": 0, "z": 0})
        if name == "<init>" and len(args) >= 3:
            recv.fields.update(x=args[0], y=args[1], z=args[2])
            return True, None

    if short == "StateDefinition":
        if name in ("any", "builder"):
            return True, Obj("StateDefinition$Builder" if name == "builder" else "BlockState", {"synthetic": True})
        return True, UNKNOWN
    if short.startswith("StateDefinition$Builder") or short == "Builder":
        if name in ("add", "copy", "copyAll"):
            return True, recv
        return True, UNKNOWN
    if name == "registerDefaultState":
        if isinstance(recv, Obj):
            recv.fields["defaultBlockState"] = args[0] if args else UNKNOWN
        return True, None

    # ---- Properties builder ------------------------------------------------
    if cls.endswith("BlockBehaviour$Properties") or short == "Properties":
        if name == "<init>":
            vm.run_method(cls, "<init>()V", (), init_cls=False, receiver=recv)
            return True, None
        return True, apply_properties(vm, recv, name, args)

    # ---- Blocks.register ---------------------------------------------------
    if cls == "net/minecraft/world/level/block/Blocks" and name == "register":
        if len(args) >= 3 and isinstance(args[1], Lambda):
            props = args[2]
            if isinstance(props, Obj):
                props.fields["id"] = args[0]
            lam = Lambda(args[1].target, args[1].cls, args[1].captured, args[1].kind)
            _, res = vm_call(vm, lam.cls, "apply", "()Ljava/lang/Object;", lam, [props])
            return True, res
        return False, UNKNOWN

    # ---- EnumProperty.create -----------------------------------------------
    if name == "create" and "Property" in short:
        info = {"name": args[0] if args else "", "cls": ""}
        for a in args[1:]:
            if isinstance(a, tuple) and a[0] == "class":
                info["cls"] = a[1]
        return True, Obj("Property", info)

    # ---- BuiltInRegistries / ResourceKey / FeatureFlags --------------------
    if short in ("BuiltInRegistries", "Registries", "ResourceKey", "ResourceLocation", "Identifier"):
        if name == "create":
            return True, Obj("ResourceKey", {"id": args[1] if len(args) > 1 else UNKNOWN})
        if name == "withPrefix":
            return True, args[0] if args else UNKNOWN
        return True, Obj(short)

    if short.startswith("FeatureFlag"):
        if name == "subset":
            flags = []
            for a in args:
                if isinstance(a, Arr):
                    flags.extend(str(x) for x in a.items if isinstance(x, str))
                elif isinstance(a, EnumVal):
                    flags.append(a.name)
            return True, Obj("FeatureFlagSet", {"flags": tuple(flags)})
        return True, Obj("FeatureFlag", {"name": name})

    if short == "BlockBehaviour$PostProcess":
        if name.startswith("lambda"):
            return True, Lambda(name, cls)
        return True, UNKNOWN

    # ---- Block constructors -----------------------------------------------
    if name == "<init>":
        if isinstance(recv, Obj):
            if cls in ("net/minecraft/world/level/block/Block",
                       "net/minecraft/world/level/block/state/BlockBehaviour"):
                if args:
                    recv.fields["properties"] = args[0]
                recv.fields["stateDefinition"] = Obj("StateDefinition")
                return True, None
            if cls.startswith("net/minecraft/world/level/block/"):
                if not vm.full_ctor:
                    # Fast mode during Blocks.<clinit>: only capture Properties.
                    return True, None
                # Let the interpreter run subclass constructors so shape
                # functions assigned to fields (e.g. ButtonBlock.shapes) are set.
                return False, UNKNOWN
            if recv.cls.endswith("Block") and args:
                recv.fields["properties"] = args[0]
            return True, None
        return True, None

    if name == "getShapeForEachState" and args:
        return True, args[0]

    return False, UNKNOWN


def state_value(prop: str, prop_obj: Obj):
    """Build the concrete value for a BlockState.getValue(Property) call."""
    ctx = getattr(vm_global, "_state_arg", None)
    if isinstance(ctx, StateArg):
        v = ctx.props.get(prop)
        if v is None:
            return UNKNOWN
        if v == "true": return True
        if v == "false": return False
        if v.isdigit(): return int(v)
        ecls = prop_obj.fields.get("cls", "")
        if ecls:
            ord_ = vm_global.enum_ordinal(ecls, v.upper())
            return EnumVal(ecls, v.upper(), ord_)
        if v.lower() in vm_global.enum_by_lower:
            ecls, ord_ = vm_global.enum_by_lower[v.lower()]
            return EnumVal(ecls, v.upper(), ord_)
        return v
    return UNKNOWN


vm_global: JarVM | None = None


def map_lookup(entries: dict, key, default=UNKNOWN):
    exact = entries.get(repr(key))
    if exact is not None:
        return exact
    for k, v in entries.items():
        if isinstance(key, EnumVal):
            name = k.strip("'\"").split(".")[-1].upper()
            if name == key.name.upper() or (key.ordinal >= 0 and name == str(key.ordinal)):
                return v
        if str(key).upper() == k.strip("'\"").upper():
            return v
    return default


def rotate_shape_for_direction(base: Shape, d: EnumVal, method: str, group=None) -> Shape:
    """Exact `Shapes.rotateHorizontal(base, group)` direction-map lookup."""
    name = d.name.upper()
    q = {"NORTH": 0, "EAST": 1, "SOUTH": 2, "WEST": 3}.get(name, 0)
    g = group if isinstance(group, (Obj, tuple)) else IDENTITY_GROUP
    if isinstance(g, Obj):
        g = (g.fields.get("perm", (0, 1, 2)), g.fields.get("invert", (False, False, False)))
    if method == "rotateAttachFaceFloor":
        fg = vm_global._oct_groups.get("BLOCK_ROT_X_270") if vm_global else None
        if fg:
            g = compose_groups(g, fg)
        return apply_group(base, compose_groups(rot_y_group(q), g))
    if method == "rotateAttachFaceCeiling":
        g1 = vm_global._oct_groups.get("BLOCK_ROT_Y_180") if vm_global else None
        g2 = vm_global._oct_groups.get("BLOCK_ROT_X_90") if vm_global else None
        if g1 and g2:
            g = compose_groups(g, compose_groups(g1, g2))
        return apply_group(base, compose_groups(rot_y_group(q), g))
    if method in ("rotateHorizontalAxis", "rotateAllAxis"):
        if name == "X" or name in ("EAST", "WEST"):
            return apply_group(base, compose_groups(rot_y_group(1), g))
        if name == "Y" and method == "rotateAllAxis":
            xg = None
            if vm_global:
                xg = vm_global._oct_groups.get("BLOCK_ROT_X_90") or vm_global._oct_groups.get("block_rot_x_90")
            if xg:
                return apply_group(base, compose_groups(xg, g))
        return apply_group(base, g)
    # Shapes.rotateHorizontal / rotateAll: NORTH = identity, EAST = +90°, SOUTH = 180°, WEST = 270°
    q = {"NORTH": 0, "EAST": 1, "SOUTH": 2, "WEST": 3}.get(name)
    if q is None:
        og = None
        if vm_global:
            key = "BLOCK_ROT_X_270" if name == "UP" else ("BLOCK_ROT_X_90" if name == "DOWN" else "")
            og = vm_global._oct_groups.get(key) or vm_global._oct_groups.get(key.lower())
        if og:
            return apply_group(base, compose_groups(og, g))
        return apply_group(base, g)
    return apply_group(base, compose_groups(rot_y_group(q), g))


def _rotation_map_pairs(src) -> list:
    method = src.fields.get("method", "") if isinstance(src, Obj) else ""
    shape = src.fields.get("shape") if isinstance(src, Obj) else None
    group = src.fields.get("group") if isinstance(src, Obj) else None
    if not isinstance(shape, Shape) or not method:
        return []
    if method in ("rotateHorizontal", "rotateHorizontalAxis"):
        keys = ["NORTH", "EAST", "SOUTH", "WEST"] if method == "rotateHorizontal" else ["X", "Z"]
        cls_name = "net/minecraft/core/Direction" if method == "rotateHorizontal" else "net/minecraft/core/Direction$Axis"
    elif method in ("rotateAll", "rotateAllAxis"):
        keys = ["NORTH", "EAST", "SOUTH", "WEST", "UP", "DOWN"] if method == "rotateAll" else ["X", "Y", "Z"]
        cls_name = "net/minecraft/core/Direction" if method == "rotateAll" else "net/minecraft/core/Direction$Axis"
    elif method in ("rotateAttachFaceFloor", "rotateAttachFaceCeiling"):
        keys = ["NORTH", "EAST", "SOUTH", "WEST"]
        cls_name = "net/minecraft/core/Direction"
    else:
        return []
    return [(EnumVal(cls_name, k, -1),
             rotate_shape_for_direction(shape, EnumVal(cls_name, k, -1), method, group))
            for k in keys]


def apply_properties(vm: JarVM, recv, name: str, args: list):
    pcls = "net/minecraft/world/level/block/state/BlockBehaviour$Properties"
    if not isinstance(recv, Obj):
        if name != "of":
            return UNKNOWN
        recv = Obj(pcls)
        vm.run_method(pcls, "<init>()V", (), init_cls=False, receiver=recv)
    f = recv.fields
    if name == "of":
        return recv
    if name == "ofFullCopy" or name == "ofLegacyCopy":
        src = args[0] if args else None
        base = src.fields.get("properties") if isinstance(src, Obj) else None
        out = Obj(recv.cls, dict(base.fields) if isinstance(base, Obj) else {})
        if name == "ofFullCopy":
            for k in ("jumpFactor", "isRedstoneConductor", "isValidSpawn", "postProcess",
                      "isSuffocating", "isViewBlocking", "drops", "descriptionId"):
                if isinstance(base, Obj) and k in base.fields:
                    out.fields[k] = base.fields[k]
        return out
    if name == "strength":
        if len(args) == 1:
            v = num_arg(args[0])
            if v is not None:
                f["destroyTime"], f["explosionResistance"] = v, v
        elif len(args) >= 2:
            h, r = num_arg(args[0]), num_arg(args[1])
            if h is not None: f["destroyTime"] = h
            if r is not None: f["explosionResistance"] = r
    elif name == "instabreak":
        f["destroyTime"] = f["explosionResistance"] = 0.0
    elif name == "destroyTime":
        v = num_arg(args[0])
        if v is not None: f["destroyTime"] = v
    elif name == "explosionResistance":
        v = num_arg(args[0])
        if v is not None: f["explosionResistance"] = v
    elif name in ("friction", "speedFactor", "jumpFactor", "bounceRestitution", "fallDistanceReduction"):
        v = num_arg(args[0])
        if v is not None: f[name] = v
    elif name == "sound":
        s = args[0] if args else UNKNOWN
        f["sound"] = s.name if isinstance(s, EnumVal) else (s.split("/")[-1].lower() if isinstance(s, str) else "stone")
    elif name == "noSound":
        f["sound"] = ""
    elif name == "pushReaction":
        s = args[0] if args else UNKNOWN
        f["pushReaction"] = s.name.lower() if isinstance(s, EnumVal) else (args[0] if isinstance(args[0], str) else "push_pull")
    elif name == "requiredFeatures":
        f["requiredFeatures"] = args[0] if args else UNKNOWN
    elif name == "offsetType":
        s = args[0] if args else UNKNOWN
        f["offsetType"] = s.name.lower() if isinstance(s, EnumVal) else "none"
    elif name == "postProcess":
        f["postProcess"] = args[0] if args else UNKNOWN
    elif name in ("isValidSpawn", "isRedstoneConductor", "isSuffocating", "isViewBlocking", "emissiveRendering"):
        f[name] = args[0] if args else UNKNOWN
    elif name == "lightLevel" and args:
        f["lightLevel"] = args[0]
    elif name == "instrument" and args:
        f["instrument"] = args[0].name.lower() if isinstance(args[0], EnumVal) else UNKNOWN
    elif name == "noCollision":
        f["hasCollision"] = False
    elif name == "noOcclusion":
        f["canOcclude"] = False
    elif name == "forceSolidOn":
        f["forceSolidOn"] = True
    elif name == "forceSolidOff":
        f["forceSolidOff"] = True
    elif name == "replaceable":
        f["replaceable"] = True
    elif name == "randomTicks":
        f["isRandomlyTicking"] = True
    elif name == "noLootTable":
        f["noLootTable"] = True
    elif name == "air":
        f["isAir"] = True
    elif name == "liquid":
        f["liquid"] = True
    elif name == "ignitedByLava":
        f["ignitedByLava"] = True
    elif name == "dynamicShape":
        f["dynamicShape"] = True
    elif name == "noTerrainParticles":
        f["spawnTerrainParticles"] = False
    elif name == "requiresCorrectToolForDrops":
        f["requiresCorrectToolForDrops"] = True
    return recv


def make_vm(z: zipfile.ZipFile | None = None) -> JarVM:
    global vm_global
    vm_global = JarVM(z)
    # Pre-populate enum ordinals from constant pool class declarations found in enum classes
    return vm_global


def call_vm(vm: JarVM, cls: str, name: str, desc: str, recv, args: list):
    handled, res = vm_call(vm, cls, name, desc, recv, args)
    if handled:
        return res
    # fall back to interpreting concrete methods of our own classes
    if cls.endswith("Shapes") or cls.startswith("net/minecraft/world/level/block/"):
        resolved = resolve_method(vm, cls, name, desc)
        if resolved:
            owner, key = resolved
            return vm.run_method(owner, key, tuple(args), init_cls=False, receiver=recv)
    return UNKNOWN


def construct_block(vm: JarVM, cls: str, props=None) -> Obj:
    """Construct a block instance with `props` and dummy constructor args."""
    vm.run_clinit(cls)
    obj = Obj(cls)
    if props is None:
        props = Obj("net/minecraft/world/level/block/state/BlockBehaviour$Properties")
    mk = next((k for k in (vm.cf(cls).methods if vm.cf(cls) else {}) if k.startswith("<init>")), None)
    if mk:
        pdesc = mk[mk.index("(") + 1:mk.index(")")]
        args = []
        for ch in desc_params("(" + pdesc + ")V"):
            if ch.startswith("L") and "BlockBehaviour$Properties" in ch:
                args.append(props)
            elif ch in ("F", "D"):
                args.append(3.0)
            elif ch in ("I", "J", "S", "B", "C", "Z"):
                args.append(0)
            else:
                args.append(Obj(ch[1:-1] if ch.startswith("L") else ch))
        vm.full_ctor = True
        try:
            vm.run_method(cls, mk, tuple(args), init_cls=False, receiver=obj)
        finally:
            vm.full_ctor = False
    return obj


# Attach the dispatcher to JarVM
def _dispatch_static(self, cls, name, desc, args, caller_cls):
    return call_vm(self, cls, name, desc, None, args)


def _dispatch_virtual(self, cls, name, desc, recv, args, caller_cls):
    # Receiver-based dispatch for interfaces / subclasses
    eff_cls = cls
    if isinstance(recv, Obj):
        if recv.cls == "RotationMap" and name == "get":
            return call_vm(self, "java/util/Map", name, desc, recv, args)
        if recv.cls == "Map" and name in ("get", "getOrDefault", "put", "build", "entrySet"):
            return call_vm(self, "java/util/Map", name, desc, recv, args)
        if recv.cls == "Optional":
            return call_vm(self, "java/util/Optional", name, desc, recv, args)
        if recv.cls == "CollisionContext":
            return call_vm(self, "net/minecraft/world/phys/shapes/CollisionContext", name, desc, recv, args)
        if "/" in recv.cls and not recv.cls.startswith("net/minecraft/world/phys/shapes/AABB"):
            res = resolve_method(self, recv.cls, name, desc)
            if res:
                eff_cls = res[0]
    return call_vm(self, eff_cls, name, desc, recv, args)


JarVM.call_static = _dispatch_static
JarVM.call_virtual = _dispatch_virtual
