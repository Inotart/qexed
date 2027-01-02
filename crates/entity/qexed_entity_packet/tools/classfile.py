#!/usr/bin/env python3
"""Minimal read-only Java class file parser used by ``gen_entity_packets.py``.

Only the constant pool, field/method descriptors, ``Code`` attributes and
``BootstrapMethods`` are decoded; no JVM or external tools are required.
"""

from __future__ import annotations

import struct
from dataclasses import dataclass
from typing import Any


class ClassFormatError(ValueError):
    pass


@dataclass(frozen=True)
class Instr:
    pc: int
    op: int
    arg: Any = None


@dataclass(frozen=True)
class Code:
    max_stack: int
    max_locals: int
    bytes: bytes
    instrs: tuple[Instr, ...]


@dataclass(frozen=True)
class FieldInfo:
    name: str
    descriptor: str
    access_flags: int


@dataclass(frozen=True)
class MethodInfo:
    name: str
    descriptor: str
    access_flags: int
    code: Code | None


@dataclass(frozen=True)
class BootstrapMethod:
    method_ref: int
    args: tuple[int, ...]


# Operand byte counts for opcodes with fixed operands (0 == no operand).
_FIXED_OPERANDS: dict[int, int] = {}
for _op in range(0x00, 0x10):
    _FIXED_OPERANDS[_op] = 0
_FIXED_OPERANDS.update(
    {
        0x10: 1, 0x11: 2, 0x12: 1, 0x13: 2, 0x14: 2,
        0x15: 1, 0x16: 1, 0x17: 1, 0x18: 1, 0x19: 1,
        0x36: 1, 0x37: 1, 0x38: 1, 0x39: 1, 0x3A: 1,
        0x84: 2,
        0xB2: 2, 0xB3: 2, 0xB4: 2, 0xB5: 2,
        0xB6: 2, 0xB7: 2, 0xB8: 2, 0xB9: 4, 0xBA: 4,
        0xBB: 2, 0xBC: 1, 0xBD: 2, 0xC0: 2, 0xC1: 2,
        0xC4: 0, 0xC5: 3, 0xC6: 2, 0xC7: 2, 0xC8: 4, 0xC9: 4,
    }
)
for _base in (0x1A, 0x1E, 0x22, 0x26, 0x2A, 0x3B, 0x3F, 0x43, 0x47, 0x4B):
    for _i in range(4):
        _FIXED_OPERANDS[_base + _i] = 0
for _op in range(0x2E, 0x36):
    _FIXED_OPERANDS[_op] = 0
for _op in range(0x4F, 0x84):
    _FIXED_OPERANDS[_op] = 0
for _op in range(0x85, 0x99):
    _FIXED_OPERANDS[_op] = 0
for _op in range(0x99, 0xA9):
    _FIXED_OPERANDS[_op] = 2
_FIXED_OPERANDS[0xA9] = 1
for _op in range(0xAC, 0xB2):
    _FIXED_OPERANDS[_op] = 0
_FIXED_OPERANDS[0xC2] = 0
_FIXED_OPERANDS[0xC3] = 0


def decode_instructions(code: bytes) -> tuple[Instr, ...]:
    """Decode bytecode into a linear instruction stream (switch tables skipped)."""
    out: list[Instr] = []
    pc = 0
    n = len(code)
    while pc < n:
        op = code[pc]
        start = pc
        pc += 1
        if op == 0xAA:  # tableswitch
            pad = (4 - (pc % 4)) % 4
            pc += pad
            default, low, high = struct.unpack_from(">iii", code, pc)
            pc += 12 + 4 * (high - low + 1)
            out.append(Instr(start, op, (default, low, high)))
            continue
        if op == 0xAB:  # lookupswitch
            pad = (4 - (pc % 4)) % 4
            pc += pad
            default, npairs = struct.unpack_from(">ii", code, pc)
            pc += 8 + 8 * npairs
            out.append(Instr(start, op, (default, npairs)))
            continue
        size = _FIXED_OPERANDS.get(op)
        if size is None:
            raise ClassFormatError(f"unknown opcode 0x{op:02X} at {start}")
        if op == 0xC4:  # wide
            if pc >= n:
                raise ClassFormatError("truncated wide instruction")
            next_op = code[pc]
            pc += 1
            size = 4 if next_op == 0x84 else 2
            out.append(Instr(start, op, (next_op, code[pc : pc + size])))
            pc += size
            continue
        raw = code[pc : pc + size]
        pc += size
        if size == 0:
            arg = None
        elif size == 1:
            arg = struct.unpack(">B", raw)[0]
            if op == 0x10:  # bipush (signed)
                arg = struct.unpack(">b", raw)[0]
        elif size == 2:
            arg = struct.unpack(">H", raw)[0]
            if op == 0x11:  # sipush (signed)
                arg = struct.unpack(">h", raw)[0]
        elif size == 4:
            arg = struct.unpack(">HH", raw)
        else:
            arg = raw
        out.append(Instr(start, op, arg))
    return tuple(out)


class ClassFile:
    """Parsed subset of a ``.class`` file."""

    def __init__(self, data: bytes) -> None:
        self._d = data
        pos = 0
        magic, _minor, _major, cp_count = struct.unpack_from(">IHHH", data, pos)
        pos += 10
        if magic != 0xCAFEBABE:
            raise ClassFormatError("bad class magic")
        self.cp: list[tuple[int, Any] | None] = [None] * cp_count
        i = 1
        while i < cp_count:
            tag = data[pos]
            pos += 1
            if tag == 1:  # Utf8
                length = struct.unpack_from(">H", data, pos)[0]
                pos += 2
                text = data[pos : pos + length].decode("utf-8", errors="replace")
                pos += length
                self.cp[i] = (tag, text)
            elif tag in (3, 4):  # Integer / Float
                self.cp[i] = (tag, struct.unpack_from(">i", data, pos)[0])
                pos += 4
            elif tag in (5, 6):  # Long / Double
                self.cp[i] = (tag, struct.unpack_from(">q", data, pos)[0])
                pos += 8
                i += 1  # two-slot constant
            elif tag in (7, 8, 16, 19, 20):  # Class / String / MethodType / Module / Package
                idx = struct.unpack_from(">H", data, pos)[0]
                pos += 2
                self.cp[i] = (tag, idx)
            elif tag in (9, 10, 11, 12, 17, 18):  # refs / NameAndType / Dynamic
                a, b = struct.unpack_from(">HH", data, pos)
                pos += 4
                self.cp[i] = (tag, (a, b))
            elif tag == 15:  # MethodHandle
                a, b = struct.unpack_from(">BH", data, pos)
                pos += 3
                self.cp[i] = (tag, (a, b))
            else:
                raise ClassFormatError(f"unknown constant pool tag {tag} at index {i}")
            i += 1

        _access, this_class, _super = struct.unpack_from(">HHH", data, pos)
        pos += 6
        self.this_class = self.class_name(this_class)
        iface_count = struct.unpack_from(">H", data, pos)[0]
        iface_start = pos + 2
        self.interfaces = tuple(
            self.class_name(struct.unpack_from(">H", data, iface_start + 2 * j)[0])
            for j in range(iface_count)
        )
        pos = iface_start + 2 * iface_count

        field_count = struct.unpack_from(">H", data, pos)[0]
        pos += 2
        self.fields: list[FieldInfo] = []
        for _ in range(field_count):
            flags, name_idx, desc_idx, attr_count = struct.unpack_from(">HHHH", data, pos)
            pos += 8
            pos = self._skip_attributes(pos, attr_count)
            self.fields.append(FieldInfo(self.utf8(name_idx), self.utf8(desc_idx), flags))

        method_count = struct.unpack_from(">H", data, pos)[0]
        pos += 2
        self.methods: list[MethodInfo] = []
        for _ in range(method_count):
            flags, name_idx, desc_idx, attr_count = struct.unpack_from(">HHHH", data, pos)
            pos += 8
            code = None
            for name, raw in self._read_attributes(pos, attr_count):
                if name == "Code":
                    code = self._parse_code(raw)
            pos = self._skip_attributes(pos, attr_count)
            self.methods.append(MethodInfo(self.utf8(name_idx), self.utf8(desc_idx), flags, code))

        self.bootstrap_methods: tuple[BootstrapMethod, ...] = ()
        class_attr_count = struct.unpack_from(">H", data, pos)[0]
        pos += 2
        for name, raw in self._read_attributes(pos, class_attr_count):
            if name == "BootstrapMethods":
                count = struct.unpack_from(">H", raw, 0)[0]
                p = 2
                entries = []
                for _ in range(count):
                    method_ref, argc = struct.unpack_from(">HH", raw, p)
                    p += 4
                    args = struct.unpack_from(f">{argc}H", raw, p)
                    p += 2 * argc
                    entries.append(BootstrapMethod(method_ref, args))
                self.bootstrap_methods = tuple(entries)

    def _entry(self, idx: int) -> tuple[int, Any]:
        entry = self.cp[idx]
        if entry is None:
            raise ClassFormatError(f"invalid constant pool index {idx}")
        return entry

    def utf8(self, idx: int) -> str:
        tag, value = self._entry(idx)
        if tag != 1:
            raise ClassFormatError(f"cp[{idx}] is not Utf8")
        return value

    def string(self, idx: int) -> str:
        tag, value = self._entry(idx)
        if tag != 8:
            raise ClassFormatError(f"cp[{idx}] is not String")
        return self.utf8(value)

    def class_name(self, idx: int) -> str:
        tag, value = self._entry(idx)
        if tag != 7:
            raise ClassFormatError(f"cp[{idx}] is not Class")
        return self.utf8(value)

    def memberref(self, idx: int) -> tuple[str, str, str]:
        tag, (class_idx, nat_idx) = self._entry(idx)
        if tag not in (9, 10, 11, 17, 18):
            raise ClassFormatError(f"cp[{idx}] is not a memberref")
        nt_tag, (name_idx, desc_idx) = self._entry(nat_idx)
        if nt_tag != 12:
            raise ClassFormatError(f"cp[{nat_idx}] is not NameAndType")
        return self.class_name(class_idx), self.utf8(name_idx), self.utf8(desc_idx)

    def _read_attributes(self, pos: int, count: int) -> list[tuple[str, bytes]]:
        out = []
        for _ in range(count):
            name_idx, length = struct.unpack_from(">HI", self._d, pos)
            pos += 6
            out.append((self.utf8(name_idx), self._d[pos : pos + length]))
            pos += length
        return out

    def _skip_attributes(self, pos: int, count: int) -> int:
        for _ in range(count):
            _name_idx, length = struct.unpack_from(">HI", self._d, pos)
            pos += 6 + length
        return pos

    @staticmethod
    def _parse_code(raw: bytes) -> Code:
        max_stack, max_locals, length = struct.unpack_from(">HHI", raw, 0)
        code = raw[8 : 8 + length]
        return Code(max_stack, max_locals, code, decode_instructions(code))

    def method(self, name: str, descriptor: str) -> MethodInfo | None:
        for m in self.methods:
            if m.name == name and m.descriptor == descriptor:
                return m
        return None

    def method_by_name(self, name: str) -> MethodInfo | None:
        for m in self.methods:
            if m.name == name:
                return m
        return None

    def field(self, name: str) -> FieldInfo | None:
        for f in self.fields:
            if f.name == name:
                return f
        return None
