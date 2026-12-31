#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""md_codegen.py — 从 minecraft-data `protocol.json` 类型表达式生成 Rust 静态类型与编解码器。

由 `tools/gen_packets.py` 调用，输出 `src/net_md_generated.rs`。
支持 md 的 container / switch / array / option / buffer / mapper / bitfield /
bitflags / count / registryEntryHolder / registryEntryHolderSet /
entityMetadataLoop / entityMetadataItem / particleData / topBitSetTerminatedArray
等全部算子；每个结构对应具名 Rust struct/enum，条件分支由 `MdCodecCtx` /
`MdCond` / `MdCondEnv`（`src/net_extra.rs`）按前序字段值派发。
"""

import hashlib
import json
import re
from collections import Counter

import gen_packets as gp

_NON_TYPE_DICT_KEYS = {
    "name", "compareTo", "countFor", "flags", "mappings", "count", "countType",
    "endVal", "baseName", "size", "signed",
}

_ATOM_RUST = {
    "position": "Position",
    "GameRule": "GameRule",
    "optvarint": "VarInt",
    "anonNbt": "AnyNbt",
    "anonymousNbt": "AnyNbt",
    "anonOptionalNbt": "OptionalNbt",
    "optionalNbt": "OptionalNbt",
    "compressedNbt": "CompressedNbt",
    "restBuffer": "RestBuffer",
    "lpVec3": "LowPrecisionVector",
    "ContainerID": "VarInt",
    "UUID": "uuid::Uuid",
    "string": "String",
    "varint": "VarInt",
    "varlong": "VarLong",
    "u8": "u8", "u16": "u16", "u32": "u32", "u64": "u64",
    "i8": "i8", "i16": "i16", "i32": "i32", "i64": "i64",
    "f32": "f32", "f64": "f64", "bool": "bool",
    "nbt": "AnyNbt",
    "native": None,
    "void": None,
}

_INT_COUNT_PREFIX = {
    "i8": "I8PrefixedVec",
    "u8": "U8PrefixedVec",
    "i16": "I16PrefixedVec",
    "i32": "I32PrefixedVec",
}

_COND_BINDABLE = {
    "String", "bool", "VarInt", "VarLong", "i8", "u8", "i16", "u16",
    "i32", "u32", "i64", "u64",
}


def _canon(obj):
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def _rust_str(s):
    return json.dumps(str(s), ensure_ascii=False)


def _rust_ident(s):
    s = re.sub(r"[^0-9A-Za-z_]+", "_", str(s))
    s = re.sub(r"_+", "_", s).strip("_").lower()
    if not s or s[0].isdigit():
        s = "f_" + s
    if s in gp.RUST_KEYWORDS:
        s += "_"
    return s


class TypeSpec:
    def __init__(self, rust_ty, outer_keys=()):
        self.rust_ty = rust_ty
        self.outer_keys = frozenset(outer_keys)

    @property
    def needs_ctx(self):
        return bool(self.outer_keys)


class MdCodegen:
    def __init__(self, fallback_types=None):
        self.named_defs = {}     # hash8 -> (name, expanded_def)
        self._name_atom = {}     # name -> atom（递归命名类型的回指）
        self.fallback_types = fallback_types or {}
        self.defs = {}           # rust_name -> code
        self.cache = {}          # (canon_expr, scope, self_atom) -> TypeSpec
        self.outer_keys = {}     # rust_name -> frozenset
        self._named_type = {}    # atom -> rust_name
        self._active_named = set()
        self._recursive_names = set()
        self.switch_void_keys = {}  # switch rust name -> (cond_key, void_key)
        self.dynamic_schemas = {}  # marker -> code（深层递归命名的有界 schema）
        self.dynamic_defs = {}     # 全局 defs：命名类型展开一次，供所有 schema 共享
        self._dynamic_by_atom = {}
        self._seq = 0

    # ── 表达式规范化 ────────────────────────────────────────────

    def _atom(self, name, expanded_def):
        prev_atom = self._name_atom.get(name)
        is_placeholder_def = isinstance(expanded_def, str) and expanded_def == name
        if prev_atom:
            ph = prev_atom.split("#", 1)[1]
            cur = self.named_defs.get(ph)
            if cur is not None and isinstance(cur[1], str) and cur[1] == name and not is_placeholder_def:
                # 占位原子（递归回指先注册）：以真实展开定义回填，保证所有回指共享同一定义。
                self.named_defs[ph] = (name, expanded_def)
                return prev_atom
            if is_placeholder_def:
                return prev_atom
        h = hashlib.sha1(_canon(expanded_def).encode("utf-8")).hexdigest()[:8]
        atom = "@%s#%s" % (name, h)
        self.named_defs[h] = (name, expanded_def)
        if not name.startswith("@"):
            self._name_atom[name] = atom
        return atom

    def expand(self, expr, types, stack=()):
        if isinstance(expr, str):
            if expr in _ATOM_RUST:
                return expr
            d = types.get(expr)
            if d is None:
                # md 不同版本的大小写命名不一致（slot / Slot）；按忽略大小写回退查找。
                low = expr.lower()
                alt = next((k for k in types if k.lower() == low), None)
                if alt is None:
                    low_atom = next((v for k, v in self._name_atom.items() if k.lower() == low), None)
                    if low_atom is not None:
                        return low_atom
                    fb = next((k for k in self.fallback_types if k.lower() == low), None)
                    if fb is not None:
                        return self.expand(fb, self.fallback_types, stack)
                    return "native"
                d = types[alt]
                expr = alt
            if isinstance(d, str):
                if d in _ATOM_RUST:
                    return d
                if expr in stack:
                    self._recursive_names.add(expr.lower())
                    return self._atom(expr, expr)
                return self.expand(d, types, stack + (expr,))
            if expr in stack:
                self._recursive_names.add(expr.lower())
                return self._name_atom.get(expr, self._atom(expr, expr))
            return self._atom(expr, self.expand(d, types, stack + (expr,)))
        if isinstance(expr, list) and expr and isinstance(expr[0], str):
            op = expr[0]
            arg = expr[1] if len(expr) > 1 else None
            # particleData / entityMetadataItem 是以 `$compareTo` 为占位参数的 switch 模板
            if op == "entityMetadata" and isinstance(arg, (str, list, dict)):
                # 部分 md 版本用 `["entityMetadata", <type>]` 做语义包装，内层即实际 wire 类型。
                return self.expand(arg, types, stack)
            if op in ("particleData", "entityMetadataItem"):
                cond = arg.get("compareTo", "type") if isinstance(arg, dict) else "type"
                tmpl = types.get(op)
                if isinstance(tmpl, list) and tmpl and tmpl[0] == "switch":
                    sw = dict(tmpl[1])
                    sw["compareTo"] = cond
                    return self.expand(["switch", sw], types, stack)
            if op == "mapper":
                a = arg if isinstance(arg, dict) else {}
                return ["mapper", {"type": self.expand(a.get("type"), types, stack)}]
            if isinstance(arg, dict):
                na = {k: (self.expand(v, types, stack)
                          if k not in _NON_TYPE_DICT_KEYS and isinstance(v, (str, list, dict)) else v)
                      for k, v in arg.items()}
            elif isinstance(arg, list):
                na = [self.expand(v, types, stack) if isinstance(v, (str, list, dict)) else v for v in arg]
            elif isinstance(arg, str):
                na = self.expand(arg, types, stack)
            else:
                na = arg
            out = [op, na]
            if len(expr) > 2:
                out.append(self.expand(expr[2], types, stack))
            return out
        if isinstance(expr, dict):
            return {k: (self.expand(v, types, stack)
                        if k not in _NON_TYPE_DICT_KEYS and isinstance(v, (str, list, dict)) else v)
                    for k, v in expr.items()}
        return expr

    def expand_packet_fields(self, fields, types):
        return [(n, self.expand(t, types), bool(a)) for (n, t, a) in fields]

    # ── 命名类型与名称分配 ──────────────────────────────────────

    def _new_name(self, tag):
        self._seq += 1
        return "Md%s%04d" % (tag, self._seq)

    def _named_rust(self, atom):
        name = self.named_defs[atom.split("#", 1)[1]][0]
        if name.lower() in self._recursive_names:
            return self.dynamic_type(atom).rust_ty
        if atom not in self._named_type:
            name, defn = self.named_defs[atom.split("#", 1)[1]]
            rust = self._new_name("N") + "_" + _rust_ident(name)
            self._named_type[atom] = rust
            self._active_named.add(atom)
            try:
                spec = self.compile_expr(defn, scope="", self_atom=atom, prefer_name=rust)
                if spec.rust_ty != rust and rust not in self.defs and self._is_known_rust(spec.rust_ty):
                    # 非生成类型的命名别名（如 mapper / 基础类型别名），直接复用目标 Rust 类型。
                    self._named_type[atom] = spec.rust_ty
            finally:
                self._active_named.discard(atom)
        return self._named_type[atom]

    def dynamic_type(self, atom):
        """把递归命名类型收束为 `MdDynamic<MdSchemaNNNN>`，避免生成深度嵌套 Rust 类型图。"""
        return self.dynamic_expr(atom)

    def dynamic_expr(self, expr, cache_key=None):
        ck = cache_key if cache_key is not None else _canon(expr)
        if ck in self._dynamic_by_atom:
            return TypeSpec(self._dynamic_by_atom[ck], ())

        def transform(e):
            if isinstance(e, str):
                if e.startswith("@"):
                    h = e.split("#", 1)[1]
                    nm, dfn = self.named_defs[h]
                    key = nm + "#" + h
                    if key not in self.dynamic_defs:
                        # 先占位再展开，避免互递归无限展开；全局 defs 只展开一次。
                        self.dynamic_defs[key] = None
                        self.dynamic_defs[key] = transform(dfn)
                    return {"$ref": key}
                return e
            if isinstance(e, list):
                return [transform(v) for v in e]
            if isinstance(e, dict):
                return {k: (v if k in _NON_TYPE_DICT_KEYS else transform(v))
                        for k, v in e.items()}
            return e

        root = transform(expr)
        root_json = json.dumps(root, ensure_ascii=False, separators=(",", ":"))
        marker = "MdSchema%04d" % (len(self.dynamic_schemas) + 1)
        code = ('#[derive(Debug, Default, Clone, PartialEq)]\npub struct %s;\nimpl MdSchema for %s {\n'
                '    const SCHEMA: &\'static str = r####"%s"####;\n'
                '}\n' % (marker, marker, root_json.replace('"####', '" #####')))
        self.dynamic_schemas[marker] = code
        self._dynamic_by_atom[ck] = "MdDynamic<%s>" % marker
        return TypeSpec(self._dynamic_by_atom[ck], ())

    def normalize_dynamic_defs(self):
        """按规范化内容指纹去重命名动态 schema 子定义，消除 `#hash` 版本后缀导致的重复。"""
        if not self.dynamic_defs:
            return

        def strip_hash(e):
            """去掉 `$ref` 中的版本 hash 后缀，仅保留语义名，用于跨版本结构等价判定。"""
            if isinstance(e, dict):
                return {k: (v.split("#", 1)[0].split("@", 1)[0] if k == "$ref" and isinstance(v, str)
                            else strip_hash(v))
                        for k, v in e.items()}
            if isinstance(e, list):
                return [strip_hash(v) for v in e]
            return e

        def rewrite_refs(e, rename):
            if isinstance(e, dict):
                return {k: (rename.get(v, v) if k == "$ref" and isinstance(v, str)
                            else rewrite_refs(v, rename))
                        for k, v in e.items()}
            if isinstance(e, list):
                return [rewrite_refs(v, rename) for v in e]
            return e

        # 按「基名 + 去 hash 后结构指纹」分配规范键；相同结构只保留一份。
        variants = {}
        for key, defn in self.dynamic_defs.items():
            base = key.split("#", 1)[0].split("@", 1)[0]
            fp = hashlib.sha1(_canon(strip_hash(defn)).encode("utf-8")).hexdigest()[:8]
            variants.setdefault(base, {})[fp] = True
        single_variant = {b: next(iter(fps)) for b, fps in variants.items() if len(fps) == 1}
        rename = {}
        for key, defn in self.dynamic_defs.items():
            base = key.split("#", 1)[0].split("@", 1)[0]
            fp = hashlib.sha1(_canon(strip_hash(defn)).encode("utf-8")).hexdigest()[:8]
            rename[key] = base if base in single_variant else "%s@%s" % (base, fp)

        new_defs = {}
        for key, defn in self.dynamic_defs.items():
            nk = rename[key]
            if nk not in new_defs:
                new_defs[nk] = rewrite_refs(defn, rename)
        self.dynamic_defs = new_defs
        for marker, code in self.dynamic_schemas.items():
            for old, new in rename.items():
                if old != new:
                    code = code.replace('"$ref":"%s"' % old, '"$ref":"%s"' % new)
            self.dynamic_schemas[marker] = code

    def render_dynamic_defs(self):
        self.normalize_dynamic_defs()
        defs_json = json.dumps(self.dynamic_defs, ensure_ascii=False, separators=(",", ":")).replace('"####', '" #####')
        return 'pub const MD_DYNAMIC_DEFS: &str = r####""defs": %s,"####;\n\n' % defs_json

    @staticmethod
    def _is_known_rust(ty):
        if ty in _ATOM_RUST.values() or ty in gp.PRIM.values() or ty in gp.NET_TYPE_IMPORTS or ty in gp.EXTRA_TYPE_IMPORTS:
            return True
        return ty.startswith(("Vec<", "Option<", "Box<", "I8PrefixedVec<", "U8PrefixedVec<",
                              "I16PrefixedVec<", "I32PrefixedVec<", "Md"))

    def compile_expr(self, expr, scope="", self_atom=None, prefer_name=None):
        key = (_canon(expr), scope, self_atom, prefer_name)
        if key in self.cache:
            return self.cache[key]
        spec = self._compile_expr_inner(expr, scope, self_atom, prefer_name)
        self.cache[key] = spec
        return spec

    def _compile_expr_inner(self, expr, scope, self_atom, prefer_name):
        if expr is None or expr == "native":
            return TypeSpec("()", ())
        if isinstance(expr, str):
            if expr == self_atom:
                nm = self._named_type.get(expr, prefer_name)
                return TypeSpec("Box<%s>" % nm, ())
            if expr.startswith("@"):
                name = self.named_defs[expr.split("#", 1)[1]][0]
                if name.lower() in self._recursive_names:
                    return self.dynamic_type(expr)
                # 命名类型一律经 Box 间接，避免互递归导致的无限大小。
                return TypeSpec("Box<%s>" % self._named_rust(expr), ())
            low = expr.lower()
            atom = next((v for k, v in self._name_atom.items() if k.lower() == low), None)
            if atom is not None:
                return TypeSpec(self._named_rust(atom), ())
            if expr in _ATOM_RUST:
                ty = _ATOM_RUST[expr]
                return TypeSpec("()" if ty is None else ty, ())
            return TypeSpec("RestBuffer", ())
        if not (isinstance(expr, list) and expr and isinstance(expr[0], str)):
            raise ValueError("无法编译 md 类型表达式：%r" % (expr,))

        op, arg = expr[0], (expr[1] if len(expr) > 1 else None)
        if op == "mapper":
            a = arg.get("type") if isinstance(arg, dict) else "varint"
            return self.compile_expr(a, scope, self_atom, prefer_name)
        if op == "entityMetadata":
            return self.compile_expr(arg, scope, self_atom, prefer_name)
        if op == "native":
            # md 用 `["native", <原始规格>]` 标记需原生 codec 的复杂类型；此处按规格还原。
            if isinstance(arg, dict):
                if "countType" in arg or "count" in arg:
                    if "type" in arg:
                        return self._compile_expr_inner(["array", arg], scope, self_atom, prefer_name)
                    return self._compile_expr_inner(["buffer", arg], scope, self_atom, prefer_name)
                if "base" in arg or "otherwise" in arg:
                    return self._compile_expr_inner(["registryEntryHolderSet", arg], scope, self_atom, prefer_name)
                if "type" in arg:
                    return self.compile_expr(arg["type"], scope, self_atom, prefer_name)
            if isinstance(arg, list) and arg and isinstance(arg[0], dict):
                return self._compile_container(arg, scope, self_atom, prefer_name)
            return TypeSpec("()", ())
        if op == "bitflags":
            bt = arg.get("type") if isinstance(arg, dict) else "u8"
            return self.compile_expr(bt, scope, self_atom)
        if op == "bitfield":
            bits = arg if isinstance(arg, list) else []
            total = sum(int(f.get("size", 0)) for f in bits)
            sig = [(f.get("name"), f.get("size"), bool(f.get("signed"))) for f in bits]
            if sig == [("x", 26, True), ("z", 26, True), ("y", 12, True)]:
                return TypeSpec("Position", ())
            if sig == [("x", 26, True), ("y", 12, True), ("z", 26, True)]:
                return TypeSpec("LegacyPosition", ())
            if total in (8, 16, 32, 64):
                return TypeSpec({8: "u8", 16: "u16", 32: "u32", 64: "u64"}[total], ())
            raise ValueError("无法编译 bitfield：%r" % (expr,))
        if op == "buffer":
            a = arg if isinstance(arg, dict) else {}
            if isinstance(a.get("count"), int):
                return TypeSpec("Vec<u8>", ())
            if isinstance(a.get("count"), str):
                return TypeSpec("Vec<u8>", (self._resolve_cond(a["count"], scope),))
            ct = a.get("countType")
            if ct == "varint":
                return TypeSpec("ByteArray", ())
            if ct == "i16" and "count" not in a:
                return TypeSpec("ShortByteArray", ())
            if ct in ("i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"):
                return TypeSpec("Vec<u8>", ())
            raise ValueError("无法编译 buffer：%r" % (expr,))
        if op == "count":
            a = arg if isinstance(arg, dict) else {}
            return self.compile_expr(a.get("type", "varint"), scope, self_atom)
        if op == "array":
            a = arg if isinstance(arg, dict) else {}
            inner = self.compile_expr(a.get("type"), scope, self_atom)
            ct = a.get("countType")
            outer = set(inner.outer_keys)
            if isinstance(a.get("count"), str):
                outer.add(self._resolve_cond(a["count"], scope))
            if ct == "varint":
                return TypeSpec("Vec<%s>" % inner.rust_ty, outer)
            pref = _INT_COUNT_PREFIX.get(ct)
            if pref and isinstance(a.get("type"), str) and False:
                return TypeSpec("%s<%s>" % (pref, inner.rust_ty), outer)
            if ct in ("i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64") or isinstance(a.get("count"), (int, str)):
                return TypeSpec("Vec<%s>" % inner.rust_ty, outer)
            raise ValueError("无法编译 array：%r" % (expr,))
        if op == "option":
            inner = self.compile_expr(arg, scope, self_atom)
            return TypeSpec("Option<%s>" % inner.rust_ty, inner.outer_keys)
        if op == "container":
            return self._compile_container(arg if isinstance(arg, list) else [], scope, self_atom, prefer_name)
        if op == "switch":
            return self._compile_switch(arg if isinstance(arg, dict) else {}, scope, self_atom, prefer_name)
        if op == "registryEntryHolder":
            return self._compile_holder(arg if isinstance(arg, dict) else {}, scope, self_atom, prefer_name)
        if op == "registryEntryHolderSet":
            return self._compile_holder_set(arg if isinstance(arg, dict) else {}, scope, self_atom, prefer_name)
        if op == "entityMetadataLoop":
            # 元数据循环的终止键需在读取首字段后立即判定；交由有界 schema 解释器避免多读。
            return self.dynamic_expr(expr, cache_key="META:" + _canon(expr))
        if op == "topBitSetTerminatedArray":
            return self._compile_top_bit(arg if isinstance(arg, dict) else {}, scope, self_atom, prefer_name)
        raise ValueError("无法编译 md 算子 %s：%r" % (op, expr))

    # ── 条件路径 ───────────────────────────────────────────────

    @staticmethod
    def _join(scope, name):
        return name if not scope else scope + "/" + name

    @staticmethod
    def _resolve_cond(compare_to, scope):
        # `compareTo` 保留 md 原始相对路径；MdCondEnv 用帧栈解析 `../` 逐级向上引用。
        return str(compare_to)

    @staticmethod
    def _field_names(fields, respect_anon=True):
        out = []
        used = Counter()
        for i, f in enumerate(fields):
            if isinstance(f, dict):
                md_name = f.get("name")
                anon = bool(f.get("anon"))
            else:
                md_name = f[0] if len(f) > 0 else None
                anon = bool(f[2]) if len(f) > 2 else False
            base = gp.to_snake(md_name) if isinstance(md_name, str) else ""
            if (respect_anon and anon) or md_name in (None, "", "$", "None") or base == "none" or not base:
                base = "anon_%d" % i
            if base[0].isdigit():
                base = "_" + base
            if base in gp.RUST_KEYWORDS:
                base += "_"
            n = used[base]
            used[base] += 1
            if n:
                base = "%s_%d" % (base, n + 1)
            out.append(base)
        return out


    @staticmethod
    def _default_literal(ty, key):
        if key is None:
            return None
        if ty == "VarInt":
            try:
                return "VarInt(%d)" % int(key)
            except ValueError:
                return None
        if ty == "VarLong":
            try:
                return "VarLong(%d)" % int(key)
            except ValueError:
                return None
        if ty in ("i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"):
            try:
                return "%d%s" % (int(key), ty)
            except ValueError:
                return None
        if ty == "bool":
            return "true" if key == "true" else "false"
        if ty == "String":
            return '"%s".to_string()' % key.replace('"', "")
        return None

    def _emit_impls(self, lines, rust, ser, de, emit_packet, tail_expr=False):
        if emit_packet:
            ser = [l.replace(", __ctx)", ", &__ctx)") if "_ctx(" in l else l for l in ser]
            de = [l.replace(", __ctx)", ", &__ctx)") if "_ctx(" in l else l for l in de]
        if emit_packet:
            lines.append("impl PacketCodec for %s {" % rust)
            lines.append("    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {")
            lines.append("        let __ctx = MdCondEnv::default();")
            lines.extend(ser)
            if not tail_expr:
                lines.append("        Ok(())")
            lines.append("    }")
            lines.append("    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {")
            lines.append("        let __ctx = MdCondEnv::default();")
            lines.extend(de)
            if not tail_expr:
                lines.append("        Ok(())")
            lines.append("    }")
            lines.append("}")
        else:
            lines.append("impl MdCodecCtx for %s {" % rust)
            lines.append("    fn serialize_ctx(&self, w: &mut PacketWriter, __ctx: &MdCondEnv) -> Result<(), PacketError> {")
            lines.extend(ser)
            if not tail_expr:
                lines.append("        Ok(())")
            lines.append("    }")
            lines.append("    fn deserialize_ctx(&mut self, r: &mut PacketReader, __ctx: &MdCondEnv) -> Result<(), PacketError> {")
            lines.extend(de)
            if not tail_expr:
                lines.append("        Ok(())")
            lines.append("    }")
            lines.append("}")

    # ── container ──────────────────────────────────────────────

    def _compile_container(self, fields, scope, self_atom, prefer_name=None, respect_anon=True):
        rust = prefer_name or self._new_name("S")
        names = self._field_names(fields, respect_anon=respect_anon)
        infos = []
        for f, fname in zip(fields, names):
            fexpr = f.get("type") if isinstance(f, dict) else "void"
            # 帧栈模式下所有生成类型共用同一套相对键，无需按 scope 复制定义。
            spec = self.compile_expr(fexpr, "", self_atom)
            md_name = f.get("name") if isinstance(f, dict) else None
            bind_key = md_name if isinstance(md_name, str) else fname
            infos.append((fname, fexpr, spec, fname, bind_key))

        # `AnyNbt::default()` = Tag::End 写出 0 字节但解码读 1 字节 tag id，
        # 因此生成容器的 Default 统一用 Tag::Int(0) 保证编解码对称。
        overrides = {}
        for fname, _fe, spec, _p, _b in infos:
            if spec.rust_ty == "AnyNbt":
                overrides[fname] = "AnyNbt::Int(0)"
            elif spec.rust_ty == "Option<AnyNbt>":
                overrides[fname] = "Some(AnyNbt::Int(0))"
            if isinstance(_fe, list) and _fe and _fe[0] == "buffer" and isinstance(_fe[1], dict) and isinstance(_fe[1].get("count"), int):
                # 定长无前缀字节缓冲：Default 必须给出完整长度，保证编解码对称。
                overrides[fname] = "vec![0u8; %d]" % int(_fe[1]["count"])
        for fname, fexpr, spec, path, bind_key in infos:
            sw = self.switch_void_keys.get(spec.rust_ty)
            if sw is None:
                continue
            cond_key, void_key = sw
            if void_key is None:
                continue
            # 找到实际承载该判别值的字段（可能是本容器字段或 bitflags 子键）。
            for ofname, _of, ospec, opath, obind in infos:
                if ospec.rust_ty not in _COND_BINDABLE:
                    continue
                cands = {opath, obind}
                if isinstance(_of, list) and _of and _of[0] == "bitflags" and isinstance(_of[1], dict):
                    for flag in _of[1].get("flags") or []:
                        cands.add(opath + "/" + str(flag))
                        cands.add(obind + "/" + str(flag))
                if cond_key in cands or cond_key.replace("../", "") in cands:
                    lit = self._default_literal(ospec.rust_ty, void_key)
                    if lit is not None:
                        overrides[ofname] = lit
                    break

        derive = "#[derive(Debug, PartialEq, Clone)]" if overrides else "#[derive(Debug, Default, PartialEq, Clone)]"
        lines = [derive, "pub struct %s {" % rust]
        for fname, _fe, spec, _p, _mp in infos:
            lines.append("    pub %s: %s," % (fname, spec.rust_ty))
        lines.append("}")
        lines.append("")
        if overrides:
            lines.append("impl Default for %s {" % rust)
            lines.append("    fn default() -> Self {")
            lines.append("        Self {")
            for fname, _fe, spec, _p, _mp in infos:
                lit = overrides.get(fname, "Default::default()")
                lines.append("            %s: %s," % (fname, lit))
            lines.append("        }")
            lines.append("    }")
            lines.append("}")
            lines.append("")

        binds = set()
        used_self = set()

        def gen(mode):
            body = ["        let mut __ctx = __ctx.push();"]
            for fname, fexpr, spec, path, bind_key in infos:
                acc = "self.%s" % fname
                body.extend(self._emit_expr(fexpr, acc, spec.rust_ty, "__ctx", mode, 8, "", self_atom))
                if spec.rust_ty in _COND_BINDABLE:
                    for bp in sorted({path, bind_key}):
                        binds.add(bp)
                        body.append("        __ctx = __ctx.with(%s, MdCond::from(&%s));" % (_rust_str(bp), acc))
                    if isinstance(fexpr, list) and fexpr and fexpr[0] == "bitflags" and isinstance(fexpr[1], dict):
                        for bit, flag in enumerate(fexpr[1].get("flags") or []):
                            for bp in sorted({path + "/" + str(flag), bind_key + "/" + str(flag)}):
                                binds.add(bp)
                                body.append("        __ctx = __ctx.with(%s, MdCond::Bool((%s & %d) != 0));" % (_rust_str(bp), acc, 1 << bit))
            return body

        ser = gen("serialize")
        de = gen("deserialize")
        ser = [l.replace(", __ctx)", ", &__ctx)") if "_ctx(" in l else l for l in ser]
        de = [l.replace(", __ctx)", ", &__ctx)") if "_ctx(" in l else l for l in de]
        for line in ser + de:
            for m in re.finditer(r'__ctx\.get\("([^"]+)"\)', line):
                used_self.add(m.group(1))
        child_used = set()
        for _fname, _fexpr, spec, _p, _mp in infos:
            for k in spec.outer_keys:
                # 子类型比本容器深一层帧：去掉一个 `../`，剩余键需由本容器或更外层提供。
                child_used.add(k[3:] if k.startswith("../") else k)
        outer = frozenset(k for k in (used_self | child_used) - binds if k.startswith(".."))

        code_has_outer = '__ctx.get("..' in ("\n".join(ser + de))
        emit_packet = self._force_packet.get(rust, False) or (not outer and not code_has_outer)
        self._emit_impls(lines, rust, ser, de, emit_packet)
        self.defs[rust] = "\n".join(lines) + "\n"
        self.outer_keys[rust] = outer if not emit_packet else frozenset()
        return TypeSpec(rust, self.outer_keys[rust])

    _force_packet = {}

    # ── switch ─────────────────────────────────────────────────

    def _compile_switch(self, arg, scope, self_atom, prefer_name=None):
        rust = prefer_name or self._new_name("C")
        cond_key = str(arg.get("compareTo", ""))
        branches = arg.get("fields") or {}
        default_expr = arg.get("default", "void")
        variants = []
        key_map = {}
        for k in sorted(branches.keys(), key=lambda x: str(x)):
            bexpr = branches[k]
            if bexpr in ("void", "native"):
                key_map[str(k)] = None
                continue
            bspec = self.compile_expr(bexpr, scope, self_atom)
            if bspec.rust_ty == "()":
                key_map[str(k)] = None
                continue
            found = next((i for i, (_vn, bs, _be) in enumerate(variants) if bs.rust_ty == bspec.rust_ty), None)
            if found is None:
                vn = "V%d" % len(variants)
                variants.append((vn, bspec, bexpr))
                key_map[str(k)] = vn
            else:
                key_map[str(k)] = variants[found][0]
        dvar = None
        if default_expr not in ("void", "native"):
            dspec = self.compile_expr(default_expr, scope, self_atom)
            if dspec.rust_ty != "()":
                found = next((i for i, (_vn, bs, _be) in enumerate(variants) if bs.rust_ty == dspec.rust_ty), None)
                if found is None:
                    dvar = "V%d" % len(variants)
                    variants.append((dvar, dspec, default_expr))
                else:
                    dvar = variants[found][0]

        lines = ["#[derive(Debug, Default, PartialEq, Clone)]", "pub enum %s {" % rust, "    #[default] None,"]
        for vn, bspec, _be in variants:
            lines.append("    %s(%s)," % (vn, bspec.rust_ty))
        lines.append("}")
        lines.append("")

        def gen(mode):
            body = ["        let __key = __ctx.get(%s).as_key();" % _rust_str(cond_key),
                    "        match __key.as_str() {"]
            by_var = {}
            for k, vn in key_map.items():
                by_var.setdefault(vn, []).append(k)
            err = _rust_str("md switch " + cond_key)
            for vn, keys in sorted(by_var.items(), key=lambda x: str(x[0])):
                pat = " | ".join(_rust_str(k) for k in sorted(keys))
                if vn is None:
                    if mode == "serialize":
                        body.append("            %s => match self { Self::None => Ok(()), _ => Err(PacketError::MissingRequired { what: %s }) }," % (pat, err))
                    else:
                        body.append("            %s => { *self = Self::None; Ok(()) }" % pat)
                else:
                    ty = next(bs.rust_ty for v, bs, _ in variants if v == vn)
                    if mode == "serialize":
                        none_arm = "Self::None => <%s as Default>::default().serialize_ctx(w, __ctx)" % ty
                        body.append("            %s => match self { Self::%s(__v) => __v.serialize_ctx(w, __ctx), %s, _ => Err(PacketError::MissingRequired { what: %s }) }," % (pat, vn, none_arm, err))
                    else:
                        body.append("            %s => { let mut __v = <%s as Default>::default(); __v.deserialize_ctx(r, __ctx)?; *self = Self::%s(__v); Ok(()) }" % (pat, ty, vn))
            if dvar is not None:
                ty = next(bs.rust_ty for v, bs, _ in variants if v == dvar)
                if mode == "serialize":
                    none_arm = "Self::None => <%s as Default>::default().serialize_ctx(w, __ctx)" % ty
                    body.append("            _ => match self { Self::%s(__v) => __v.serialize_ctx(w, __ctx), %s, _ => Err(PacketError::MissingRequired { what: %s }) }," % (dvar, none_arm, err))
                else:
                    body.append("            _ => { let mut __v = <%s as Default>::default(); __v.deserialize_ctx(r, __ctx)?; *self = Self::%s(__v); Ok(()) }" % (ty, dvar))
            else:
                if mode == "serialize":
                    body.append("            _ => match self { Self::None => Ok(()), _ => Err(PacketError::MissingRequired { what: %s }) }," % err)
                else:
                    body.append("            _ => { *self = Self::None; Ok(()) }")
            body.append("        }")
            return body

        outer = frozenset({cond_key}) if cond_key.startswith("..") else frozenset()
        void_key = next((k for k, v in sorted(key_map.items()) if v is None), None)
        if void_key is None and dvar is None and variants:
            void_key = None  # 全部分支非空；Default 取 None，需由容器 Default 设置条件值
        self.switch_void_keys[rust] = (cond_key, void_key)
        self._emit_impls(lines, rust, gen("serialize"), gen("deserialize"), False, tail_expr=True)
        self.defs[rust] = "\n".join(lines) + "\n"
        self.outer_keys[rust] = outer
        return TypeSpec(rust, outer)

    # ── registryEntryHolder / holderSet ────────────────────────

    def _compile_holder(self, arg, scope, self_atom, prefer_name=None):
        """Wiki 26.3 `ID or X`：VarInt（0 = 内联 X，>0 = 注册表 ID + 1）。"""
        rust = prefer_name or self._new_name("H")
        o = arg.get("otherwise") or {"name": "data", "type": "void"}
        fname = _rust_ident(o.get("name", "data"))
        ospec = self.compile_expr(o.get("type", "void"), self._join(scope, fname), self_atom)
        lines = ["#[derive(Debug, PartialEq, Clone)]", "pub struct %s {" % rust,
                 "    /// 0 = 内联定义；>0 = 注册表 ID + 1。", "    pub id: VarInt,",
                 "    pub %s: Option<%s>," % (fname, ospec.rust_ty), "}", ""]
        lines.append("impl Default for %s {" % rust)
        lines.append("    fn default() -> Self { Self { id: VarInt(1), %s: None } }" % fname)
        lines.append("}")
        lines.append("")
        self._emit_impls(lines, rust, [
            "        if let Some(__v) = &self.%s {" % fname,
            "            VarInt(0).serialize(w)?;",
            "            __v.serialize_ctx(w, &__ctx)?;",
            "        } else {",
            "            self.id.serialize(w)?;",
            "        }",
        ], [
            "        self.id.deserialize(r)?;",
            "        if self.id.0 == 0 {",
            "            let mut __v = <%s as Default>::default();" % ospec.rust_ty,
            "            __v.deserialize_ctx(r, &__ctx)?;",
            "            self.%s = Some(__v);" % fname,
            "        } else { self.%s = None; }" % fname,
        ], not ospec.needs_ctx)
        self.defs[rust] = "\n".join(lines) + "\n"
        self.outer_keys[rust] = ospec.outer_keys
        return TypeSpec(rust, ospec.outer_keys)

    def _compile_holder_set(self, arg, scope, self_atom, prefer_name=None):
        """Wiki 26.3 ID Set / 26.4.1 `ByteBufCodecs.holderSet`：VarInt 0 = tag name；>0 = n-1 个 VarInt ID。"""
        rust = prefer_name or self._new_name("E")
        base = arg.get("base") or {"name": "name", "type": "string"}
        fname = _rust_ident(base.get("name", "name"))
        bspec = self.compile_expr(base.get("type", "string"), self._join(scope, fname), self_atom)
        lines = ["#[derive(Debug, Default, PartialEq, Clone)]", "pub struct %s {" % rust,
                 "    /// 0 = 已命名 tag；>0 = 内联 ID 数量 + 1。", "    pub kind: VarInt,",
                 "    pub %s: Option<%s>," % (fname, bspec.rust_ty),
                 "    pub ids: Vec<VarInt>,", "}", ""]
        outer = bspec.outer_keys
        self._emit_impls(lines, rust, [
            "        if let Some(__v) = &self.%s {" % fname,
            "            VarInt(0).serialize(w)?;",
            "            __v.serialize_ctx(w, &__ctx)?;",
            "        } else {",
            "            VarInt(self.ids.len() as i32 + 1).serialize(w)?;",
            "            for __id in &self.ids { __id.serialize(w)?; }",
            "        }",
        ], [
            "        self.kind.deserialize(r)?;",
            "        if self.kind.0 == 0 {",
            "            let mut __v = <%s as Default>::default();" % bspec.rust_ty,
            "            __v.deserialize_ctx(r, &__ctx)?;",
            "            self.%s = Some(__v);" % fname,
            "            self.ids.clear();",
            "        } else {",
            "            self.%s = None;" % fname,
            "            self.ids.clear();",
            "            let __n = self.kind.0 - 1;",
            "            for _ in 0..__n { let mut __id = VarInt::default(); __id.deserialize(r)?; self.ids.push(__id); }",
            "        }",
        ], not outer)
        self.defs[rust] = "\n".join(lines) + "\n"
        self.outer_keys[rust] = outer
        return TypeSpec(rust, outer)

    # ── entityMetadataLoop / topBitSetTerminatedArray ───────────

    def _first_field_path(self, expr, depth=0):
        """递归解析 entry 类型的第一个标量字段路径（如 `key` 或 `anon_0.key`）。"""
        if depth > 8:
            return "anon_0"
        e = expr
        while isinstance(e, str) and e.startswith("@"):
            _n, e = self.named_defs[e.split("#", 1)[1]]
        if isinstance(e, list) and e and e[0] == "container":
            fname = self._field_names(e[1])[0]
            ft = e[1][0].get("type") if isinstance(e[1][0], dict) else "u8"
            sub = self._first_field_path(ft, depth + 1)
            return fname if sub == "anon_0" else fname + "." + sub
        return "anon_0"

    def _compile_meta_loop(self, arg, scope, self_atom, prefer_name=None):
        rust = prefer_name or self._new_name("M")
        end_val = int(arg.get("endVal", 255))
        espec = self.compile_expr(arg.get("type", "void"), scope, self_atom)
        first = self._first_field_path(arg.get("type", "void"))
        lines = ["#[derive(Debug, Default, PartialEq, Clone)]", "pub struct %s(pub Vec<%s>);" % (rust, espec.rust_ty), ""]
        ser = ["        for __e in &self.0 { __e.serialize_ctx(w, &__ctx)?; }",
               "        %d_u8.serialize(w)?;" % end_val]
        de = ["        self.0.clear();", "        loop {",
              "            let mut __e = <%s as Default>::default();" % espec.rust_ty,
              "            __e.deserialize_ctx(r, &__ctx)?;",
              "            if __e.%s == %d_u8 { break; }" % (first, end_val),
              "            self.0.push(__e);", "        }"]
        self._emit_impls(lines, rust, ser, de, not espec.needs_ctx)
        self.defs[rust] = "\n".join(lines) + "\n"
        self.outer_keys[rust] = espec.outer_keys
        return TypeSpec(rust, espec.outer_keys)

    def _compile_top_bit(self, arg, scope, self_atom, prefer_name=None):
        rust = prefer_name or self._new_name("B")
        espec = self.compile_expr(arg.get("type", "void"), scope, self_atom)
        first = self._first_field_path(arg.get("type", "void"))
        lines = ["#[derive(Debug, PartialEq, Clone)]", "pub struct %s(pub Vec<%s>);" % (rust, espec.rust_ty), ""]
        lines.append("impl Default for %s {" % rust)
        lines.append("    fn default() -> Self { Self(vec![<%s as Default>::default()]) }" % espec.rust_ty)
        lines.append("}")
        lines.append("")
        self._emit_impls(lines, rust, [
            "        for (__i, __e) in self.0.iter().enumerate() {",
            "            let mut __e2 = __e.clone();",
            "            __e2.%s = (((__e2.%s as u8) & 0x7F) | (if __i + 1 < self.0.len() { 0x80 } else { 0 })) as i8;" % (first, first),
            "            __e2.serialize_ctx(w, &__ctx)?;",
            "        }",
        ], [
            "        self.0.clear();",
            "        loop {",
            "            let mut __e = <%s as Default>::default();" % espec.rust_ty,
            "            __e.deserialize_ctx(r, &__ctx)?;",
            "            let __last = ((__e.%s as u8) & 0x80) == 0;" % first,
            "            self.0.push(__e);",
            "            if __last { break; }",
            "        }",
        ], not espec.needs_ctx)
        self.defs[rust] = "\n".join(lines) + "\n"
        self.outer_keys[rust] = espec.outer_keys
        return TypeSpec(rust, espec.outer_keys)

    @staticmethod
    def _packet_codec_delegate(rust):
        return ["", "impl PacketCodec for %s {" % rust,
                "    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {",
                "        self.serialize_ctx(w, &MdCondEnv::default())",
                "    }",
                "    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {",
                "        self.deserialize_ctx(r, &MdCondEnv::default())",
                "    }",
                "}"]

    # ── 内联字段编解码 ─────────────────────────────────────────

    def _emit_expr(self, expr, acc, ty, ctx, mode, indent, scope, self_atom):
        pad = " " * indent
        lv = indent // 4
        mth = "serialize" if mode == "serialize" else "deserialize"
        rdr = "w" if mode == "serialize" else "r"
        vb, vc, vv, vp, vi = "__b_%d" % lv, "__count_%d" % lv, "__v_%d" % lv, "__p_%d" % lv, "__it_%d" % lv
        out = []
        if expr is None or (isinstance(expr, str) and expr in ("native", "void")) or ty == "()":
            return out
        if isinstance(expr, str):
            return ["%s%s.%s_ctx(%s, %s)?;" % (pad, acc, mth, rdr, ctx)]
        if not (isinstance(expr, list) and expr and isinstance(expr[0], str)):
            raise ValueError("bad expr %r" % (expr,))
        op, arg = expr[0], (expr[1] if len(expr) > 1 else None)
        if op in ("mapper", "entityMetadata", "native", "bitflags", "bitfield", "count",
                  "registryEntryHolder", "registryEntryHolderSet", "entityMetadataLoop",
                  "topBitSetTerminatedArray", "container", "switch"):
            return ["%s%s.%s_ctx(%s, %s)?;" % (pad, acc, mth, rdr, ctx)]
        if op == "buffer":
            a = arg if isinstance(arg, dict) else {}
            if isinstance(a.get("count"), str):
                key = self._resolve_cond(a["count"], scope)
                if mode == "serialize":
                    return ["%sfor %s in %s.iter() { %s.serialize(w)?; }" % (pad, vb, acc, vb)]
                return ["%s%s.clear();" % (pad, acc),
                        "%sfor _ in 0..%s.get(%s).as_usize() { let mut %s = 0u8; %s.deserialize(r)?; %s.push(%s); }"
                        % (pad, ctx, _rust_str(key), vb, vb, acc, vb)]
            ct = a.get("countType")
            if isinstance(a.get("count"), int):
                n = int(a["count"])
                if mode == "serialize":
                    return ["%sfor %s in %s.iter() { %s.serialize(w)?; }" % (pad, vb, acc, vb)]
                return ["%s%s.clear();" % (pad, acc),
                        "%sfor _ in 0..%d { let mut %s = 0u8; %s.deserialize(r)?; %s.push(%s); }"
                        % (pad, n, vb, vb, acc, vb)]
            if ct in ("i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"):
                if mode == "serialize":
                    return ["%s(%s.len() as %s).serialize(w)?;" % (pad, acc, ct),
                            "%sfor %s in %s.iter() { %s.serialize(w)?; }" % (pad, vb, acc, vb)]
                lines = ["%slet mut %s = <%s as Default>::default(); %s.deserialize(r)?;" % (pad, vc, ct, vc),
                         "%sif %s < 0 { return Err(PacketError::NegativeLength { name: \"md buffer\", value: %s as i32 }); }" % (pad, vc, vc) if ct.startswith("i") else None,
                         "%s%s.clear();" % (pad, acc),
                         "%sfor _ in 0..%s as usize { let mut %s = 0u8; %s.deserialize(r)?; %s.push(%s); }"
                         % (pad, vc, vb, vb, acc, vb)]
                return [l for l in lines if l]
            return ["%s%s.%s_ctx(%s, %s)?;" % (pad, acc, mth, rdr, ctx)]
        if op == "option":
            ispec = self.compile_expr(arg, scope, self_atom)
            inner_ty = ispec.rust_ty
            if mode == "serialize":
                out.append("%sif let Some(%s) = &%s { true.serialize(w)?;" % (pad, vv, acc))
                out.extend(self._emit_expr(arg, vv, inner_ty, ctx, "serialize", indent + 4, scope, self_atom))
                out.append("%s} else { false.serialize(w)?; }" % pad)
            else:
                out.append("%s{ let mut %s = false; %s.deserialize(r)?;" % (pad, vp, vp))
                out.append("%s    if %s {" % (pad, vp))
                out.append("%s        let mut %s = <%s as Default>::default();" % (pad, vv, inner_ty))
                out.extend(self._emit_expr(arg, vv, inner_ty, ctx, "deserialize", indent + 8, scope, self_atom))
                out.append("%s        %s = Some(%s);" % (pad, acc, vv))
                out.append("%s    } else { %s = None; }" % (pad, acc))
                out.append("%s}" % pad)
            return out
        if op == "array":
            a = arg if isinstance(arg, dict) else {}
            iexpr = a.get("type", "void")
            ispec = self.compile_expr(iexpr, scope, self_atom)
            inner_ty = ispec.rust_ty
            count_expr = a.get("count")
            ct = a.get("countType")
            if isinstance(count_expr, str):
                key = self._resolve_cond(count_expr, scope)
                ser_count = None
                de_count = "%s.get(%s).as_usize()" % (ctx, _rust_str(key))
                count_ty = None
            elif isinstance(count_expr, int):
                ser_count = None
                de_count = str(count_expr)
                count_ty = None
            elif ct == "varint":
                ser_count = "VarInt(%s.len() as i32).serialize(w)?;" % acc
                de_count = "%s.0 as usize" % vc
                count_ty = "VarInt"
            elif ct in ("i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"):
                ser_count = "(%s.len() as %s).serialize(w)?;" % (acc, ct)
                de_count = "%s as usize" % vc
                count_ty = ct
            else:
                raise ValueError("无法编译 array count：%r" % (expr,))
            if mode == "serialize":
                if ser_count:
                    out.append("%s%s" % (pad, ser_count))
                out.append("%sfor %s in %s.iter() {" % (pad, vi, acc))
                out.extend(self._emit_expr(iexpr, vi, inner_ty, ctx, "serialize", indent + 4, scope, self_atom))
                out.append("%s}" % pad)
            else:
                if count_ty:
                    out.append("%slet mut %s = <%s as Default>::default(); %s.deserialize(r)?;" % (pad, vc, count_ty, vc))
                    if ct != "varint":
                        out.append("%sif %s < 0 { return Err(PacketError::NegativeLength { name: \"md array\", value: %s as i32 }); }" % (pad, vc, vc))
                if inner_ty == "()":
                    out.append("%sfor _ in 0..%s {}" % (pad, de_count))
                    return out
                out.append("%s%s.clear();" % (pad, acc))
                out.append("%sfor _ in 0..%s {" % (pad, de_count))
                out.append("%s    let mut %s = <%s as Default>::default();" % (pad, vi, inner_ty))
                out.extend(self._emit_expr(iexpr, vi, inner_ty, ctx, "deserialize", indent + 8, scope, self_atom))
                out.append("%s    %s.push(%s);" % (pad, acc, vi))
                out.append("%s}" % pad)
            return out
        raise ValueError("无法内联编译 %r" % (expr,))

    # ── 顶层入口 ───────────────────────────────────────────────

    def compile_top_fields(self, fields, types):
        """返回 [(rust_name, rust_ty, doc)]；若顶层字段依赖其它字段上下文则抛 ValueError。"""
        exp = self.expand_packet_fields(fields, types)
        names = self._field_names(fields, respect_anon=False)
        out = []
        for i, ((md_name, fexpr, _a), base) in enumerate(zip(exp, names)):
            spec = self.compile_expr(fexpr, scope=base, self_atom=None)
            if spec.needs_ctx:
                raise ValueError("顶层字段 `%s` 需要前序字段上下文：%s" % (base, sorted(spec.outer_keys)))
            if spec.rust_ty == "()":
                continue
            if spec.rust_ty in self.switch_void_keys:
                raise ValueError("顶层字段 `%s` 是条件 switch，需编译为整包体" % base)
            doc = "minecraft-data: `%s`" % md_name if isinstance(md_name, str) and md_name != base and md_name not in ("None", "$") else None
            out.append((base, spec.rust_ty, doc))
        return out

    @staticmethod
    def _augment_bitflags(exp):
        """md 的 bitflags.flags 有时被截断；用同包 switch.compareTo 引用的标志名补齐位定义。"""
        refs = {}
        def collect(e):
            if isinstance(e, list):
                if len(e) >= 2 and e[0] == "switch" and isinstance(e[1], dict):
                    c = str(e[1].get("compareTo", ""))
                    parts = c.split("/")
                    if len(parts) >= 2:
                        refs.setdefault(parts[-2], [])
                        if parts[-1] not in refs[parts[-2]]:
                            refs[parts[-2]].append(parts[-1])
                for v in e:
                    collect(v)
            elif isinstance(e, dict):
                for v in e.values():
                    collect(v)
        for _n, e, _a in exp:
            collect(e)
        out = []
        for n, e, a in exp:
            if isinstance(e, list) and e and e[0] == "bitflags" and isinstance(e[1], dict) and isinstance(n, str):
                arg = dict(e[1])
                flags = list(arg.get("flags") or [])
                for f in refs.get(n, []):
                    if f not in flags and len(flags) < 8:
                        flags.append(f)
                arg["flags"] = flags
                e = ["bitflags", arg]
            out.append((n, e, a))
        return out

    def compile_body(self, fields, types):
        """把包体整体编译为一个具名 struct（支持顶层 switch / count 条件字段）。"""
        exp = self._augment_bitflags(self.expand_packet_fields(fields, types))
        key = "BODY:" + _canon(exp)
        if key in self.cache:
            return self.cache[key].rust_ty
        rust = self._new_name("P")
        self._force_packet[rust] = True
        cfields = [{"name": (n if isinstance(n, str) else None), "anon": a, "type": e} for (n, e, a) in exp]
        spec = self._compile_container(cfields, scope="", self_atom=None, prefer_name=rust, respect_anon=False)
        if spec.needs_ctx:
            raise ValueError("body 依赖外部上下文：%s" % sorted(spec.outer_keys))
        self.cache[key] = spec
        return rust

    def render(self):
        header = [
            "#![allow(dead_code, unused_imports, unused_variables, unreachable_code, unreachable_patterns, clippy::derivable_impls, clippy::let_unit_value)]",
            "//! 由 `tools/md_codegen.py`（gen_packets.py 调用）从 minecraft-data `protocol.json` 自动生成，请勿手工编辑。",
            "//! 每个具名类型对应 md 的一个 `container` / `switch` / 特殊算子布局，字段保留 md 原字段名（snake_case）。",
            "//! 条件分支由 `MdCodecCtx` / `MdCond` / `MdCondEnv` 按前序字段值派发；详见 `src/net_extra.rs`。",
            "",
            "use qexed_packet::error::PacketError;",
            "use qexed_packet::net_types::{AnyNbt, ByteArray, OptionalNbt, Position, RestBuffer, VarInt, VarLong};",
            "use qexed_packet::{PacketCodec, PacketReader, PacketWriter};",
            "use crate::net_extra::{",
            "    CompressedNbt, GameRule, GlobalPos, I8PrefixedVec, I16PrefixedVec, I32PrefixedVec,",
            "    LegacyPosition, LowPrecisionVector, MdCodecCtx, MdCond, MdCondEnv, MdCtxOption,",
            "    MdCtxVec, MdDynamic, MdSchema, MdValue, U8PrefixedVec, Vec2f, Vec3f, Vec3f64, Vec3i,",
            "    Vec3i16, Vec3i32, Vec4f,",
            "};",
            "",
        ]
        parts = ["\n".join(header)]
        if self.dynamic_schemas:
            parts.append(self.render_dynamic_defs())
        for marker in sorted(self.dynamic_schemas):
            parts.append(self.dynamic_schemas[marker])
        for rust in sorted(self.defs):
            parts.append("unsafe impl Send for %s {}\nunsafe impl Sync for %s {}\nimpl Drop for %s { fn drop(&mut self) {} }\n" % (rust, rust, rust))
            parts.append(self.defs[rust])
        return "\n".join(parts)
