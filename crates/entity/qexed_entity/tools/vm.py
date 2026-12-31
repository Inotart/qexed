#!/usr/bin/env python3
"""Focused symbolic JVM interpreter for 26.4.1 entity/attribute extraction.

Only the bytecode subset needed by `EntityTypes.<clinit>`,
`DefaultAttributes.<clinit>`, `Attributes.<clinit>` and the entity
`create*Attributes` helper methods is interpreted. Unknown operations yield
`UNKNOWN` and are recorded in `vm.unknown` for diagnostics.
"""

from __future__ import annotations

import re
import struct
import zipfile
from dataclasses import dataclass, field
from typing import Any

from classfile import (
    CP_CLASS,
    CP_DOUBLE,
    CP_FIELDREF,
    CP_FLOAT,
    CP_INTEGER,
    CP_INTERFACE_METHODREF,
    CP_INVOKE_DYNAMIC,
    CP_LONG,
    CP_METHODREF,
    CP_METHOD_HANDLE,
    CP_METHOD_TYPE,
    CP_NAME_AND_TYPE,
    CP_STRING,
    JAR,
    ClassFile,
)

EMPTY = object()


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
    target: str
    cls: str = ""
    captured: tuple = ()
    ret: str = ""


@dataclass
class Obj:
    cls: str
    fields: dict[str, Any] = field(default_factory=dict)


@dataclass
class Arr:
    items: list
    elem: str = ""


def param_count(desc: str) -> int:
    if "(" not in desc or ")" not in desc:
        return 0
    p = desc[desc.index("(") + 1:desc.index(")")] + ";"
    return len(re.findall(r"\[*(?:[BCDFIJSZ]|L[^;]+;)", p))


OP_LENGTH_2 = {0x10, 0x12, 0x15, 0x16, 0x17, 0x18, 0x19, 0x36, 0x37, 0x38, 0x39, 0x3A, 0xA9, 0xBC}
OP_LENGTH_3 = set(range(0x99, 0xA9)) | {
    0x11, 0x13, 0x14, 0x84, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8,
    0xBB, 0xBD, 0xC0, 0xC1, 0xC6, 0xC7,
}


def decode_full(code: bytes) -> dict[int, tuple[int, Any]]:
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
            if 0x99 <= op <= 0xA8 or op in (0xC6, 0xC7):
                val = raw - 65536 if raw >= 32768 else raw
            elif op == 0x11:
                val = raw - 65536 if raw >= 32768 else raw
            else:
                val = raw
            off += 2
        elif op in (0xAA, 0xAB):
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
                for _ in range(npairs):
                    k, t = struct.unpack_from(">ii", code, off)
                    pairs.append((k, start + t))
                    off += 8
            val = (start + default, pairs)
        elif op in (0xB9, 0xBA):
            (val,) = struct.unpack_from(">H", code, off) if off + 2 <= n else (0,)
            off += 4
        elif op == 0xC4:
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
        elif op == 0xC5:
            off += 3
            val = 0
        elif op in (0xC8, 0xC9):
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


def find_method_key(c: ClassFile, key: str) -> str | None:
    if key in c.methods:
        return key
    for k in c.methods:
        if k.startswith(key + "(") or ("(" in key and k.endswith(")") and k.startswith(key)):
            return k
    return None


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


def last_path(identifier: Any) -> str:
    s = identifier.fields.get("id", "") if isinstance(identifier, Obj) else str(identifier)
    s = s.removeprefix("minecraft:")
    return s.split("/")[-1]


class EntityVM:
    def __init__(self, z: zipfile.ZipFile | None = None):
        self.z = zipfile.ZipFile(JAR) if z is None else z
        self._names = set(self.z.namelist())
        self.classes: dict[str, ClassFile] = {}
        self.code: dict[tuple[str, str], dict[int, tuple[int, Any]]] = {}
        self.static: dict[tuple[str, str], Any] = {}
        self.inited: set[str] = set()
        self.initing: set[str] = set()
        self.unknown: list[tuple[str, str, str]] = []
        self.entity_types: dict[str, Obj] = {}
        self.entity_order: list[str] = []
        self.attributes: dict[str, Obj] = {}
        self.attribute_order: list[str] = []
        self._enum_cache: dict[str, dict[str, int]] = {}
        self.step_budget = 400_000
        self.total_steps = 0
        self.max_total_steps = 30_000_000

    # -- class loading -------------------------------------------------------
    def cf(self, cls: str) -> ClassFile | None:
        if cls not in self.classes:
            path = cls + ".class"
            if path not in self._names:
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

    def put_static(self, cls: str, name: str, val):
        self.static[(cls, name)] = val

    def enum_map(self, cls: str) -> dict[str, int]:
        if cls in self._enum_cache:
            return self._enum_cache[cls]
        c = self.cf(cls)
        ords: dict[str, int] = {}
        if c:
            ins = self.ins(cls, "<clinit>")
            if ins:
                seq = sorted(ins)
                ordinal = 0
                for pc in seq:
                    op, arg = ins[pc]
                    if op == 0xB3:
                        _, fname, desc = c.member(arg)
                        if fname.isupper() and desc.startswith("L" + cls + ";"):
                            ords.setdefault(fname, ordinal)
                            ordinal += 1
        self._enum_cache[cls] = ords
        return ords

    def get_static(self, cls: str, name: str):
        key = (cls, name)
        if key in self.static:
            return self.static[key]
        if cls in ("net/minecraft/world/entity/MobCategory",
                   "net/minecraft/world/entity/ai/attributes/Attribute$Sentiment"):
            ords = self.enum_map(cls)
            return EnumVal(cls, name, ords.get(name, -1))
        if cls == "net/minecraft/world/entity/EntityTypeIds":
            val = Obj("ResourceKey", {"id": name.lower()})
            self.put_static(cls, name, val)
            return val
        if cls.startswith("net/minecraft/tags/"):
            val = Obj("TagKey", {"id": "minecraft:" + name.lower()})
            self.put_static(cls, name, val)
            return val
        if cls == "net/minecraft/core/registries/BuiltInRegistries":
            val = Obj("Registry", {"registry": name})
            self.put_static(cls, name, val)
            return val
        if cls in ("net/minecraft/world/phys/Vec3", "net/minecraft/world/item/Items",
                   "net/minecraft/world/entity/Avatar"):
            val = Obj(cls, {"field": name})
            self.put_static(cls, name, val)
            return val
        if cls == "net/minecraft/world/entity/EntityAttachment":
            val = EnumVal(cls, name, self.enum_map(cls).get(name, -1))
            self.put_static(cls, name, val)
            return val
        if cls == "net/minecraft/world/flag/FeatureFlagSet":
            return Obj("FeatureFlagSet", {"flags": ()})
        self.run_clinit(cls)
        val = self.static.get(key, UNKNOWN)
        if val is UNKNOWN:
            parent = self.super_of(cls)
            if parent and parent != "java/lang/Object":
                val = self.get_static(parent, name)
                if val is not UNKNOWN:
                    self.static[key] = val
        return val

    def super_of(self, cls: str) -> str | None:
        c = self.cf(cls)
        return c.super_name if c else None

    def run_clinit(self, cls: str):
        if cls in self.inited or cls in self.initing:
            return
        self.initing.add(cls)
        try:
            self.run_method(cls, "<clinit>", (), init_cls=False)
        finally:
            self.initing.discard(cls)
            self.inited.add(cls)

    def lambda_info(self, cls: str, indy_idx: int) -> Lambda:
        c = self.cf(cls)
        if not c:
            return Lambda("")
        e = c.cp[indy_idx]
        if not e or e[0] != CP_INVOKE_DYNAMIC:
            return Lambda("")
        bsm = c.bootstrap_methods()
        if e[1] >= len(bsm):
            return Lambda("")
        args = bsm[e[1]][1]
        for a in args[1:]:
            mh = c.cp[a]
            if mh and mh[0] == CP_METHOD_HANDLE:
                ref = c.cp[mh[2]]
                if ref and ref[0] in (CP_METHODREF, CP_INTERFACE_METHODREF):
                    tcls, tname, tdesc = c.member(mh[2])
                    ret_cls = ""
                    if ")" in tdesc:
                        ret = tdesc.split(")", 1)[1]
                        if ret.startswith("L") and ret.endswith(";"):
                            ret_cls = ret[1:-1]
                    if tname == "<init>":
                        return Lambda("<init>", tcls, ret=tcls)
                    return Lambda(tname, tcls, ret=ret_cls)
        return Lambda("")

    # -- interpreter ---------------------------------------------------------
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
        for ch in re.findall(r"\[*(?:[BCDFIJSZ]|L[^;]+;)", pdesc):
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
        self._active = (cls, mkey)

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
            nxt_pc = offs[off_to_idx[pc] + 1] if off_to_idx[pc] + 1 < len(offs) else -1
            try:
                if op == 0x00:
                    pass
                elif 0x02 <= op <= 0x08:
                    push(op - 0x03)
                elif 0x09 <= op <= 0x0A:
                    push(op - 0x09)
                elif 0x0B <= op <= 0x0D:
                    push(float(op - 0x0B))
                elif 0x0E <= op <= 0x0F:
                    push(float(op - 0x0E))
                elif op == 0x10:
                    push(arg)
                elif op == 0x11:
                    push(arg)
                elif op in (0x12, 0x13, 0x14):
                    push(cp_const(arg))
                elif 0x15 <= op <= 0x19:
                    push(locals_[arg] if arg < len(locals_) else UNKNOWN)
                elif 0x1A <= op <= 0x2D:
                    idx = (op - 0x1A) % 4
                    push(locals_[idx] if idx < len(locals_) else UNKNOWN)
                elif op in (0x36, 0x37, 0x38, 0x39, 0x3A):
                    v = pop()
                    while arg >= len(locals_):
                        locals_.append(None)
                    locals_[arg] = v
                elif 0x3B <= op <= 0x4E:
                    locals_[(op - 0x3B) % 4] = pop()
                elif op == 0x59:
                    push(stack[-1] if stack else UNKNOWN)
                elif op == 0x5A:
                    a, b = pop(), pop()
                    push(a); push(b); push(a)
                elif op == 0x5B:
                    a, b, d = pop(), pop(), pop()
                    push(a); push(d); push(b); push(a)
                elif op == 0x5C:
                    a, b = pop(), pop()
                    push(b); push(a); push(b); push(a)
                elif op == 0x5D:
                    a, b, d = pop(), pop(), pop()
                    push(b); push(a); push(d); push(b); push(a)
                elif op == 0x5E:
                    a, b, d, e = pop(), pop(), pop(), pop()
                    push(b); push(a); push(e); push(d); push(b); push(a)
                elif op == 0x5F:
                    a, b = pop(), pop()
                    push(a); push(b)
                elif op == 0x57:
                    pop()
                elif op == 0x58:
                    pop(); pop()
                elif op == 0x84:
                    locals_[arg] = (locals_[arg] if isinstance(locals_[arg], int) else 0) + signed8(code[pc + 2])
                elif op == 0xC4:
                    wop = arg[0]
                    if wop == 0x84:
                        locals_[arg[1]] = (locals_[arg[1]] if isinstance(locals_[arg[1]], int) else 0) + arg[2]
                    elif 0x15 <= wop <= 0x19:
                        push(locals_[arg[1]] if arg[1] < len(locals_) else UNKNOWN)
                    elif 0x36 <= wop <= 0x3A:
                        while arg[1] >= len(locals_):
                            locals_.append(None)
                        locals_[arg[1]] = pop()
                elif op == 0xBB:
                    push(Obj(c.class_name(arg)))
                elif op == 0xBC:
                    n = pop()
                    push(Arr([None] * n if isinstance(n, int) and 0 <= n < 4096 else [], f"[{arg}"))
                elif op == 0xBD:
                    n = pop()
                    push(Arr([None] * n if isinstance(n, int) and 0 <= n < 4096 else [], c.class_name(arg)))
                elif op == 0xBE:
                    a = pop()
                    push(len(a.items) if isinstance(a, Arr) else UNKNOWN)
                elif 0x2E <= op <= 0x35:
                    idx = pop()
                    a = pop()
                    push(a.items[idx] if isinstance(a, Arr) and isinstance(idx, int) and 0 <= idx < len(a.items) else UNKNOWN)
                elif 0x4F <= op <= 0x56:
                    v = pop(); idx = pop(); a = pop()
                    if isinstance(a, Arr) and isinstance(idx, int) and 0 <= idx < len(a.items):
                        a.items[idx] = v
                elif op == 0xB2:
                    mcls, name, _ = c.member(arg)
                    push(self.get_static(mcls, name))
                elif op == 0xB3:
                    mcls, name, _ = c.member(arg)
                    self.put_static(mcls, name, pop())
                elif op == 0xB4:
                    _, name, _ = c.member(arg)
                    obj = pop()
                    push(obj.fields.get(name, UNKNOWN) if isinstance(obj, Obj) else UNKNOWN)
                elif op == 0xB5:
                    _, name, _ = c.member(arg)
                    v = pop(); obj = pop()
                    if isinstance(obj, Obj):
                        obj.fields[name] = v
                elif op in (0xB6, 0xB7, 0xB8, 0xB9):
                    mcls, name, mdesc = c.member(arg)
                    nargs = param_count(mdesc)
                    args_ = [pop() for _ in range(nargs)][::-1]
                    if op == 0xB8:
                        res = self.call_static(mcls, name, mdesc, args_, cls)
                    else:
                        recv = pop()
                        res = self.call_virtual(mcls, name, mdesc, recv, args_, cls)
                    if not mdesc.endswith(")V"):
                        push(res)
                elif op == 0xBA:
                    info = self.lambda_info(cls, arg)
                    nat = c.cp[c.cp[arg][2]]
                    indy_desc = c.utf8(nat[2]) if nat and nat[0] == CP_NAME_AND_TYPE else ""
                    nargs = param_count(indy_desc)
                    captured = [pop() for _ in range(nargs)][::-1]
                    push(Lambda(info.target, info.cls, tuple(captured), info.ret))
                elif 0x99 <= op <= 0x9E:
                    v = pop()
                    cond = isinstance(v, (int, float, bool)) and {
                        0x99: v == 0, 0x9A: v != 0, 0x9B: v < 0, 0x9C: v >= 0,
                        0x9D: v > 0, 0x9E: v <= 0,
                    }[op]
                    if cond:
                        pc = pc + arg
                        continue
                elif 0x9F <= op <= 0xA4:
                    b, a = pop(), pop()
                    cond = (isinstance(a, int) and isinstance(b, int)) and {
                        0x9F: a == b, 0xA0: a != b, 0xA1: a < b, 0xA2: a >= b,
                        0xA3: a > b, 0xA4: a <= b,
                    }[op]
                    if cond:
                        pc = pc + arg
                        continue
                elif op in (0xA5, 0xA6):
                    b, a = pop(), pop()
                    eq = obj_eq(a, b)
                    if (op == 0xA5 and eq) or (op == 0xA6 and not eq):
                        pc = pc + arg
                        continue
                elif op in (0xA7, 0xC8):
                    pc = pc + arg
                    continue
                elif op in (0xC6, 0xC7):
                    v = pop()
                    is_null = v is None or v is UNKNOWN or (isinstance(v, Lambda) and v.target in ("null", ""))
                    if (op == 0xC6 and is_null) or (op == 0xC7 and not is_null):
                        pc = pc + arg
                        continue
                elif op in (0xAA, 0xAB):
                    v = pop()
                    target = arg[0]
                    if isinstance(v, int):
                        for k, t in arg[1]:
                            if k == v:
                                target = t
                                break
                    pc = target
                    continue
                elif op in (0xAC, 0xAD, 0xAE, 0xAF, 0xB0, 0xB1):
                    return stack[-1] if stack else None
                elif op == 0xBF:
                    return UNKNOWN
                elif op in (0xC0, 0xC1):
                    if op == 0xC0 and stack:
                        # checkcast keeps value
                        pass
                elif 0x74 <= op <= 0x77:
                    v = pop()
                    push(-v if isinstance(v, (int, float)) and not isinstance(v, bool) else UNKNOWN)
                elif 0x85 <= op <= 0x93:
                    v = pop()
                    if isinstance(v, (int, float)) and not isinstance(v, bool):
                        push(int(v) if op in (0x88, 0x8B, 0x8E, 0x91, 0x92, 0x93) else float(v))
                    else:
                        push(UNKNOWN)
                elif 0x60 <= op <= 0x83 or 0x94 <= op <= 0x98:
                    b, a = pop(), pop()
                    push(arith(op, a, b) if isinstance(a, (int, float)) and isinstance(b, (int, float)) else UNKNOWN)
                else:
                    push(UNKNOWN)
            except (IndexError, ValueError, TypeError, KeyError):
                return UNKNOWN
            pc = nxt_pc
        return stack[-1] if stack else UNKNOWN

    # -- builtin handlers ----------------------------------------------------
    def call_static(self, cls, name, desc, args, caller_cls):
        short = cls.split("/")[-1]
        if cls == "net/minecraft/world/entity/EntityTypes" and name == "register":
            key = args[0] if args else UNKNOWN
            builder = args[1] if len(args) > 1 else UNKNOWN
            if isinstance(builder, Obj) and isinstance(key, Obj):
                name_ = key.fields["id"]
                et = Obj("EntityType", dict(builder.fields, id=name_))
                if name_ not in self.entity_types:
                    self.entity_order.append(name_)
                self.entity_types[name_] = et
                return et
            return UNKNOWN
        if cls == "net/minecraft/world/entity/EntityTypes" and name in ("boatFactory", "chestBoatFactory", "raftFactory", "chestRaftFactory"):
            base = "net/minecraft/world/entity/vehicle/boat/"
            clsname = {
                "boatFactory": "Boat",
                "chestBoatFactory": "ChestBoat",
                "raftFactory": "Raft",
                "chestRaftFactory": "ChestRaft",
            }[name]
            return Lambda(clsname, base + clsname, ret=base + clsname)
        if cls == "net/minecraft/world/entity/EntityType$Builder" and name in ("of", "createNothing"):
            return self.builder_of(args)
        if short == "ResourceKey" and name == "create":
            val = args[-1] if args else ""
            ident = val.fields.get("id") if isinstance(val, Obj) else val
            if isinstance(ident, str):
                if ident.startswith("minecraft:"):
                    ident = ident[len("minecraft:"):]
                return Obj("ResourceKey", {"id": ident})
            return Obj("ResourceKey", {"id": str(ident)})
        if short == "Identifier":
            if name in ("fromNamespaceAndPath", "withDefaultNamespace"):
                path = args[-1] if args else ""
                return Obj("Identifier", {"id": str(path)})
            if name == "parse":
                s = str(args[0]) if args else ""
                return Obj("Identifier", {"id": s.removeprefix("minecraft:")})
            if name == "of":
                return Obj("Identifier", {"id": str(args[0]) if args else ""})
        if short == "TagKey" and name == "create":
            ident = args[-1] if args else ""
            if isinstance(ident, Obj):
                ident = ident.fields.get("id", "")
            id_ = str(ident).removeprefix("minecraft:")
            return Obj("TagKey", {"id": "minecraft:" + id_})
        if short == "Optional":
            if name == "of":
                return Obj("Optional", {"value": args[0] if args else None})
            if name == "empty":
                return Obj("Optional", {"value": None})
        if short == "ImmutableMap" and name == "builder":
            return Obj("MapBuilder", {"entries": {}})
        if short == "Preconditions" and name == "checkArgument":
            return None
        if short == "FeatureFlags":
            return Obj("FeatureFlagSet", {"flags": ()})
        if short == "DevUtil":
            return None
        if short in ("BuiltInRegistries", "Registries"):
            return Obj(short, {"registry": name})
        if cls == "net/minecraft/world/entity/ai/attributes/Attributes" and name == "register":
            reg_name = args[0] if args else ""
            attr = args[1] if len(args) > 1 else UNKNOWN
            if not isinstance(reg_name, str):
                reg_name = str(reg_name)
            holder = Obj("AttributeHolder", {"id": reg_name, "attr": attr})
            if reg_name not in self.attributes:
                self.attribute_order.append(reg_name)
            self.attributes[reg_name] = attr if isinstance(attr, Obj) else Obj("Attribute", {})
            return holder
        if cls == "net/minecraft/world/entity/ai/attributes/AttributeSupplier" and name == "builder":
            return Obj("AttributeSupplier$Builder", {"entries": {}})
        if cls == "net/minecraft/world/entity/ai/attributes/AttributeSupplier$Builder" and name == "builder":
            return Obj("AttributeSupplier$Builder", {"entries": {}})
        if cls == "net/minecraft/world/entity/EntityDimensions" and name in ("scalable", "fixed"):
            w = num_arg(args[0]) if args else None
            h = num_arg(args[1]) if len(args) > 1 else None
            if w is not None and h is not None:
                return Obj("EntityDimensions", {"width": w, "height": h, "eye_height": 0.85 * h,
                                                "fixed": name == "fixed", "attachments": None})
        if short in ("EntityType",) and name == "createNothing":
            return self.builder_of(args)
        if short == "EntityAttachments" and name == "builder":
            return Obj("EntityAttachments$Builder", {})
        if short == "Math" and name in ("max", "min") and len(args) >= 2:
            return max(args[0], args[1]) if name == "max" else min(args[0], args[1])
        if short == "Math" and name == "floor" and args:
            import math
            return float(math.floor(args[0]))
        if short == "Math" and name == "sqrt" and args:
            import math
            return math.sqrt(args[0])
        if short == "Integer" and name == "max" and len(args) >= 2:
            return max(int_arg(args[0]), int_arg(args[1]))
        if short == "Integer" and name == "min" and len(args) >= 2:
            return min(int_arg(args[0]), int_arg(args[1]))
        if short == "Double" and name == "valueOf":
            return args[0] if args else UNKNOWN
        if short in ("Preconditions", "Validate"):
            return args[0] if args else None
        if short == "Set" and name == "of":
            return Arr(list(args))
        if short == "LogUtils" and name == "getLogger":
            return Obj("Logger", {})
        if short == "Objects" and name == "requireNonNull":
            return args[0] if args else UNKNOWN
        if short == "Math" and name in ("asin", "acos", "cos", "sin"):
            import math
            fn = {"asin": math.asin, "acos": math.acos, "cos": math.cos, "sin": math.sin}[name]
            return fn(args[0]) if args and isinstance(args[0], (int, float)) else UNKNOWN
        # Interpret arbitrary static helper method (follow superclasses for inherited statics).
        resolved = self.resolve_method(cls, f"{name}{desc}")
        if resolved is not None:
            owner, mkey = resolved
            return self.run_method(owner, mkey, tuple(args), init_cls=False)
        self.unknown.append((cls, name, desc))
        return UNKNOWN

    def resolve_method(self, cls: str, key: str) -> tuple[str, str] | None:
        cur = cls
        seen = set()
        while cur and cur not in seen:
            seen.add(cur)
            c = self.cf(cur)
            if c is not None:
                mk = find_method_key(c, key)
                if mk is not None:
                    return cur, mk
            cur = self.super_of(cur)
        return None

    def call_virtual(self, cls, name, desc, recv, args, caller_cls):
        short = cls.split("/")[-1]
        if isinstance(recv, Obj) and recv.cls.endswith("RangedAttribute") and name == "<init>":
            nums = [num_arg(a) for a in args[1:4]]
            if len(args) >= 4 and all(n is not None for n in nums):
                recv.fields.update(description_id=args[0], default=nums[0], min=nums[1], max=nums[2],
                                   syncable=True, sentiment=EnumVal("Attribute$Sentiment", "NEUTRAL", 2))
            return None
        if isinstance(recv, Obj) and recv.cls.endswith("Attribute") and name == "<init>":
            return None
        if isinstance(recv, Obj) and recv.cls.split("/")[-1] == "Logger":
            return False if desc.endswith(")Z") else None
        if isinstance(recv, Obj) and name == "<init>":
            return None
        if isinstance(recv, Obj):
            rc = recv.cls.split("/")[-1]
            if rc == "EntityType$Builder":
                if name == "noLootTable":
                    recv.fields["loot_table"] = None
                elif name == "fireImmune":
                    recv.fields["fire_immune"] = True
                elif name == "noSave":
                    recv.fields["serialize"] = False
                elif name == "noSummon":
                    recv.fields["summon"] = False
                elif name == "notInPeaceful":
                    recv.fields["allowed_in_peaceful"] = False
                elif name == "dontTrackDeltas":
                    recv.fields["track_deltas"] = False
                elif name == "canSpawnFarFromPlayer":
                    recv.fields["can_spawn_far_from_player"] = True
                elif name == "sized":
                    w, h = num_arg(args[0]) if args else None, num_arg(args[1]) if len(args) > 1 else None
                    if w is not None and h is not None:
                        recv.fields["dimensions"] = Obj("EntityDimensions", {
                            "width": w, "height": h, "eye_height": 0.85 * h,
                            "fixed": False, "attachments": None})
                elif name == "eyeHeight":
                    dims = recv.fields.get("dimensions")
                    eye = num_arg(args[0]) if args else None
                    if isinstance(dims, Obj) and eye is not None:
                        recv.fields["dimensions"] = Obj("EntityDimensions", dict(dims.fields, eye_height=eye))
                elif name == "clientTrackingRange":
                    recv.fields["client_tracking_range"] = int_arg(args[0]) if args else 0
                elif name == "updateInterval":
                    recv.fields["update_interval"] = int_arg(args[0]) if args else 0
                elif name == "noUpdateInterval":
                    recv.fields["update_interval"] = 0x7FFFFFFF
                elif name == "spawnDimensionsScale":
                    recv.fields["spawn_dimensions_scale"] = num_arg(args[0]) if args else None
                elif name == "immuneTo":
                    recv.fields["immune_to"] = args[0] if args else None
                elif name in ("attach", "nameTagOffset", "ridingOffset", "passengerAttachments", "vehicleAttachment"):
                    pass
                elif name == "build":
                    key = args[0] if args else UNKNOWN
                    id_ = key.fields.get("id", "") if isinstance(key, Obj) else ""
                    return Obj("EntityType", dict(recv.fields, id=id_))
                elif name == "createNothing":
                    pass
                return recv
            if rc == "EntityDimensions":
                out = dict(recv.fields)
                if name == "withEyeHeight":
                    out["eye_height"] = num_arg(args[0]) if args else 0.0
                elif name == "scale":
                    s = num_arg(args[0]) if args else 1.0
                    s2 = num_arg(args[1]) if len(args) > 1 else s
                    out["width"] = recv.fields["width"] * s
                    out["height"] = recv.fields["height"] * s2
                    out["eye_height"] = recv.fields["eye_height"] * s2
                elif name == "withAttachments":
                    out["attachments"] = args[0] if args else None
                elif name in ("width", "height", "eyeHeight"):
                    return recv.fields.get({"width": "width", "height": "height", "eyeHeight": "eye_height"}[name], UNKNOWN)
                return Obj("EntityDimensions", out)
            if rc == "EntityType":
                if name == "fireImmune": return recv.fields.get("fire_immune", False)
                if name == "canSummon": return recv.fields.get("summon", True)
                if name == "canSerialize": return recv.fields.get("serialize", True)
                if name == "canSpawnFarFromPlayer": return recv.fields.get("can_spawn_far_from_player", False)
                if name == "getCategory": return recv.fields.get("category")
                if name == "getWidth": return recv.fields["dimensions"].fields.get("width")
                if name == "getHeight": return recv.fields["dimensions"].fields.get("height")
                if name == "clientTrackingRange": return recv.fields.get("client_tracking_range")
                if name == "updateInterval": return recv.fields.get("update_interval")
                if name == "hasUpdateInterval": return recv.fields.get("update_interval") != 0x7FFFFFFF
                if name == "isAllowedInPeaceful": return recv.fields.get("allowed_in_peaceful", True)
                if name == "trackDeltas": return recv.fields.get("track_deltas", True)
                if name == "getDefaultLootTable":
                    lt = recv.fields.get("loot_table")
                    return lt if isinstance(lt, Obj) else Obj("Optional", {"value": None})
                if name == "getDescriptionId": return recv.fields.get("description_id", "")
            if rc in ("AttributeHolder",):
                if name == "value":
                    attr = recv.fields.get("attr")
                    return attr.fields.get("default") if isinstance(attr, Obj) else UNKNOWN
                if name == "get":
                    return recv
            if rc == "Attribute":
                if name == "setSyncable":
                    recv.fields["syncable"] = bool(int_arg(args[0])) if args else False
                    return recv
                if name == "setSentiment":
                    recv.fields["sentiment"] = args[0] if args else UNKNOWN
                    return recv
                if name == "getDefaultValue": return recv.fields.get("default", UNKNOWN)
                if name == "sanitizeValue": return args[0] if args else UNKNOWN
            if rc == "RangedAttribute":
                if name == "setSyncable":
                    recv.fields["syncable"] = bool(int_arg(args[0])) if args else False
                    return recv
                if name == "setSentiment":
                    recv.fields["sentiment"] = args[0] if args else UNKNOWN
                    return recv
            if rc == "AttributeSupplier$Builder":
                entries = recv.fields.setdefault("entries", {})
                if name == "add":
                    holder = args[0] if args else UNKNOWN
                    attr_id = holder.fields.get("id", "") if isinstance(holder, Obj) else ""
                    if isinstance(holder, Obj) and holder.cls == "AttributeHolder":
                        attr = holder.fields.get("attr")
                        if len(args) >= 2 and isinstance(args[1], (int, float)):
                            val = float(args[1])
                            if desc.endswith(")D"):
                                val = float(args[1])
                            entries[attr_id] = val
                        elif isinstance(attr, Obj):
                            entries[attr_id] = float(attr.fields.get("default", 0.0))
                    return recv
                if name == "build":
                    return Obj("AttributeSupplier", {"entries": dict(entries)})
                if name == "create":
                    return Obj("AttributeSupplier$Builder", {"entries": {}})
            if rc == "MapBuilder" or rc == "Map":
                entries = recv.fields.setdefault("entries", {})
                if name == "put":
                    if isinstance(args[0], Obj) and args[0].cls == "EntityType":
                        k = args[0].fields.get("id", "")
                    else:
                        k = repr(args[0]) if args else ""
                    if len(args) >= 2:
                        entries[k] = args[1]
                    return recv
                if name == "build":
                    return recv
                if name == "get":
                    return entries.get(repr(args[0]) if args else "", UNKNOWN)
            if rc == "Optional":
                if name == "isPresent":
                    return recv.fields.get("value") is not None
                if name == "orElse":
                    return recv.fields.get("value") if recv.fields.get("value") is not None else (args[0] if args else UNKNOWN)
                if name == "get":
                    return recv.fields.get("value", UNKNOWN)
            if rc == "ResourceKey":
                if name == "identifier":
                    return recv.fields.get("id", "")
                if name == "toString":
                    return "ResourceKey[minecraft:" + str(recv.fields.get("id", "")) + "]"
            if rc == "Identifier":
                if name == "toString":
                    return recv.fields.get("id", "")
                if name == "getPath":
                    return recv.fields.get("id", "")
            if rc == "Lambda" or isinstance(recv, Lambda):
                pass
        if isinstance(recv, Lambda):
            if name == "get":
                if recv.target == "<init>":
                    return Obj(recv.cls)
                return UNKNOWN
        if rc_is_enum := isinstance(recv, EnumVal):
            if name == "name":
                return recv.name
            if name == "ordinal":
                return recv.ordinal
        if short in ("StringBuilder", "StringBuffer"):
            return recv
        if isinstance(recv, str) and name == "toString":
            return recv
        if isinstance(recv, (int, float)) and name in ("doubleValue", "floatValue", "intValue"):
            return recv
        # Interpret concrete method on declared class (handles inherited statics/helpers).
        resolved = self.resolve_method(cls, f"{name}{desc}")
        if resolved is not None and isinstance(recv, Obj):
            owner, mkey = resolved
            return self.run_method(owner, mkey, tuple(args), init_cls=False, receiver=recv)
        self.unknown.append((cls, name, desc))
        return UNKNOWN

    def builder_of(self, args) -> Obj:
        factory = args[0] if args else UNKNOWN
        category = args[1] if len(args) > 1 else UNKNOWN
        cat_name = category.name if isinstance(category, EnumVal) else "MISC"
        cls_name = ""
        if isinstance(factory, Lambda):
            cls_name = factory.cls or factory.ret
        return Obj("EntityType$Builder", {
            "factory_class": cls_name,
            "category": cat_name,
            "immune_to": Obj("TagKey", {"id": "minecraft:default_immune_to"}),
            "serialize": True,
            "summon": True,
            "fire_immune": False,
            "loot_table": Obj("Optional", {"value": "default"}),
            "description_id": "entity.minecraft.",
            "allowed_in_peaceful": True,
            "track_deltas": True,
            "dimensions": Obj("EntityDimensions", {"width": 0.6, "height": 1.8, "eye_height": 0.85 * 1.8, "fixed": False, "attachments": None}),
            "spawn_dimensions_scale": 1.0,
            "client_tracking_range": 8,
            "update_interval": 1,
            "can_spawn_far_from_player": cat_name in ("CREATURE", "MISC"),
        })
