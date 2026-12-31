#!/usr/bin/env python3
"""Minimal read-only JVM class-file parser used by gen_entities.py."""

from __future__ import annotations

import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]  # crates/entity/qexed_entity/tools -> repo root
JAR = ROOT / "crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar"
GAME_VERSION = "26.4.1"
PROTOCOL = 779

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
OP_LENGTH_3 = set(range(0x99, 0xA9)) | {
    0x11, 0x13, 0x14, 0x84, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8,
    0xBB, 0xBD, 0xC0, 0xC1, 0xC6, 0xC7,
}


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
