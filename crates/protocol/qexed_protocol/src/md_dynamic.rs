//! `qexed_protocol::net_extra` 追加：深层递归 md 类型的有界模式引擎。
//!
//! `MdDynamic<S>` 按静态 schema（`S::SCHEMA`，JSON 编码的 md 类型表达式）在运行时解释 wire，
//! 把 Slot / SlotComponent / SlotDisplay / RecipeDisplay 等深度互递归结构收束为单个 Rust 类型，
//! 避免生成上万层嵌套 Rust struct 导致 rustc 默认 profile 栈溢出；同时保留按字段名的语义访问。

use qexed_packet::error::PacketError;
use qexed_packet::net_types::{AnyNbt, OptionalNbt, Position, VarInt, VarLong};
use crate::net_extra::{CompressedNbt, MdCond};
use crate::net_md_generated::MD_DYNAMIC_DEFS;
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use uuid::Uuid;

/// schema 解释器产生的动态值树；`Map` / `Variant` 保留 md 字段名与分支键。
#[derive(Debug, Default, Clone, PartialEq)]
pub enum MdValue {
    #[default]
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Bytes(Vec<u8>),
    Nbt(AnyNbt),
    Uuid(Uuid),
    Pos(Position),
    List(Vec<MdValue>),
    Map(Vec<(String, MdValue)>),
    Variant(String, Box<MdValue>),
}

impl MdValue {
    pub fn get(&self, key: &str) -> Option<&MdValue> {
        match self {
            Self::Map(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_cond(&self) -> MdCond {
        match self {
            Self::Unit => MdCond::None,
            Self::Bool(b) => MdCond::Bool(*b),
            Self::Int(i) => MdCond::Int(*i),
            Self::Str(s) => MdCond::Str(s.clone()),
            _ => MdCond::None,
        }
    }

    fn as_u8(&self) -> u8 {
        match self {
            Self::Int(i) => *i as u8,
            _ => 0,
        }
    }

    fn as_usize(&self) -> usize {
        match self {
            Self::Int(i) if *i >= 0 => *i as usize,
            _ => 0,
        }
    }
}

/// 由 `tools/md_codegen.py` 为每个深层表达式生成的零大小 schema 标记。
pub trait MdSchema: std::fmt::Debug + Default + Clone + Send + Sync {
    const SCHEMA: &'static str;
}

#[derive(Debug, Clone, PartialEq)]
pub struct MdDynamic<S: MdSchema> {
    pub value: MdValue,
    _marker: PhantomData<S>,
}

#[inline(never)]
fn md_schema_json(schema: &'static str) -> serde_json::Value {
    use std::sync::OnceLock;
    static DEFS: OnceLock<serde_json::Value> = OnceLock::new();
    let defs = DEFS.get_or_init(|| {
        let wrapped = format!("{{{MD_DYNAMIC_DEFS}\"root\":null}}");
        serde_json::from_str(&wrapped).unwrap_or_else(|e| panic!("invalid md defs: {e}"))
    });
    let mut root = defs.clone();
    let root_val: serde_json::Value = serde_json::from_str(schema).unwrap_or_else(|e| panic!("invalid md schema: {e}"));
    root.as_object_mut().unwrap().insert("root".to_string(), root_val);
    root
}

fn md_env_get(env: &[BTreeMap<String, MdCond>], path: &str) -> MdCond {
    let mut up = 0;
    let mut rest = path;
    while let Some(tail) = rest.strip_prefix("../") {
        up += 1;
        rest = tail;
    }
    let idx = env.len().saturating_sub(1 + up);
    if let Some(c) = env.get(idx).and_then(|m| m.get(rest)) {
        return c.clone();
    }
    if up == 0 {
        for frame in env.iter().rev() {
            if let Some(c) = frame.get(rest) {
                return c.clone();
            }
        }
    }
    MdCond::None
}

fn md_bind(env: &mut Vec<BTreeMap<String, MdCond>>, key: &str, val: &MdValue) {
    if env.is_empty() {
        env.push(BTreeMap::new());
    }
    let cond = val.as_cond();
    if !matches!(cond, MdCond::None) {
        env.last_mut().unwrap().insert(key.to_string(), cond.clone());
        let snake = gp_snake(key);
        if snake != key {
            env.last_mut().unwrap().insert(snake, cond);
        }
    }
}

fn gp_snake(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            for lc in c.to_lowercase() {
                out.push(lc);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn md_int_from_cond(c: &MdCond) -> Result<i64, PacketError> {
    match c {
        MdCond::Int(v) => Ok(*v),
        MdCond::Bool(b) => Ok(i64::from(*b)),
        _ => Err(PacketError::UnsupportedValue { what: "md count cond", value: -1 }),
    }
}

fn md_write_int(w: &mut PacketWriter, ty: &str, v: i64) -> Result<(), PacketError> {
    match ty {
        "varint" | "optvarint" => VarInt(v as i32).serialize(w),
        "varlong" => VarLong(v).serialize(w),
        "i8" => (v as i8).serialize(w),
        "u8" => (v as u8).serialize(w),
        "i16" => (v as i16).serialize(w),
        "u16" => (v as u16).serialize(w),
        "i32" => (v as i32).serialize(w),
        "u32" => (v as u32).serialize(w),
        "i64" => v.serialize(w),
        "u64" => (v as u64).serialize(w),
        _ => Err(PacketError::UnsupportedValue { what: "md integer type", value: -1 }),
    }
}

fn md_read_prim(r: &mut PacketReader, ty: &str) -> Result<MdValue, PacketError> {
    Ok(match ty {
        "bool" => MdValue::Bool(r.deserialize::<bool>()?),
        "f32" => MdValue::Float(f64::from(r.deserialize::<f32>()?)),
        "f64" => MdValue::Float(r.deserialize::<f64>()?),
        "string" => MdValue::Str(r.deserialize::<String>()?),
        "UUID" => MdValue::Uuid(r.deserialize::<Uuid>()?),
        "position" => MdValue::Pos(r.deserialize::<Position>()?),
        "anonymousNbt" | "anonNbt" | "nbt" => MdValue::Nbt(r.deserialize::<AnyNbt>()?),
        "optionalNbt" | "anonOptionalNbt" => MdValue::Nbt(r.deserialize::<OptionalNbt>()?.0.unwrap_or(AnyNbt::End)),
        "compressedNbt" => MdValue::Bytes(r.deserialize::<CompressedNbt>()?.0),
        "varint" | "optvarint" => MdValue::Int(i64::from(r.deserialize::<VarInt>()?.0)),
        "varlong" => MdValue::Int(r.deserialize::<VarLong>()?.0),
        "i8" => MdValue::Int(i64::from(r.deserialize::<i8>()?)),
        "u8" => MdValue::Int(i64::from(r.deserialize::<u8>()?)),
        "i16" => MdValue::Int(i64::from(r.deserialize::<i16>()?)),
        "u16" => MdValue::Int(i64::from(r.deserialize::<u16>()?)),
        "i32" => MdValue::Int(i64::from(r.deserialize::<i32>()?)),
        "u32" => MdValue::Int(i64::from(r.deserialize::<u32>()?)),
        "i64" => MdValue::Int(r.deserialize::<i64>()?),
        "u64" => MdValue::Int(r.deserialize::<u64>()? as i64),
        "native" | "void" => MdValue::Unit,
        other => return Err(PacketError::UnsupportedValue { what: "md primitive", value: other.len() as i32 }),
    })
}

fn md_write_prim(w: &mut PacketWriter, ty: &str, v: &MdValue) -> Result<(), PacketError> {
    match ty {
        "bool" => match v {
            MdValue::Bool(b) => b.serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md bool" }),
        },
        "f32" => match v {
            MdValue::Float(f) => (*f as f32).serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md f32" }),
        },
        "f64" => match v {
            MdValue::Float(f) => f.serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md f64" }),
        },
        "string" => match v {
            MdValue::Str(s) => s.serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md string" }),
        },
        "UUID" => match v {
            MdValue::Uuid(u) => u.serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md uuid" }),
        },
        "position" => match v {
            MdValue::Pos(p) => p.serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md position" }),
        },
        "anonymousNbt" | "anonNbt" | "nbt" => match v {
            MdValue::Nbt(t) => t.serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md nbt" }),
        },
        "optionalNbt" | "anonOptionalNbt" => match v {
            MdValue::Nbt(t) => OptionalNbt(Some(t.clone())).serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md optional nbt" }),
        },
        "compressedNbt" => match v {
            MdValue::Bytes(b) => CompressedNbt(b.clone()).serialize(w),
            _ => Err(PacketError::MissingRequired { what: "md compressed nbt" }),
        },
        "native" | "void" => Ok(()),
        _ => match v {
            MdValue::Int(i) => md_write_int(w, ty, *i),
            _ => Err(PacketError::MissingRequired { what: "md integer" }),
        },
    }
}

fn md_resolve<'a>(schema: &'a serde_json::Value, root: &'a serde_json::Value) -> &'a serde_json::Value {
    if let Some(name) = schema.get("$ref").and_then(|v| v.as_str()) {
        root.get("defs").and_then(|d| d.get(name)).unwrap_or(schema)
    } else {
        schema
    }
}

fn md_read_with_first(r: &mut PacketReader, schema: &serde_json::Value, root: &serde_json::Value,
                      env: &mut Vec<BTreeMap<String, MdCond>>, first_key: u8, depth: usize)
    -> Result<MdValue, PacketError> {
    let s = md_resolve(schema, root);
    if s.as_array().and_then(|list| list.first()).and_then(|v| v.as_str()) == Some("container") {
        return md_read_container_with_first(r, s[1].as_array().and_then(|a| a.get(1)).unwrap_or(&serde_json::Value::Null),
                                            root, env, first_key, depth);
    }
    let _ = first_key;
    md_read(r, schema, root, env, None, depth)
}

fn md_read_container_with_first(r: &mut PacketReader, arg: &serde_json::Value, root: &serde_json::Value,
                                env: &mut Vec<BTreeMap<String, MdCond>>, first_key: u8, depth: usize)
    -> Result<MdValue, PacketError> {
    env.push(BTreeMap::new());
    let mut fields = Vec::new();
    if let Some(list) = arg.as_array() {
        for (i, f) in list.iter().enumerate() {
            let fname = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let fty = f.get("type").cloned().unwrap_or(serde_json::Value::Null);
            let val = if i == 0 {
                let is_nested = fty.as_array().and_then(|a| a.first().and_then(|v| v.as_str())) == Some("container")
                    || fty.get("$ref").is_some();
                if is_nested {
                    md_read_with_first(r, &fty, root, env, first_key, depth + 1)?
                } else {
                    let v = MdValue::Int(i64::from(first_key));
                    md_bind(env, fname, &v);
                    v
                }
            } else {
                md_read(r, &fty, root, env, Some(fname), depth + 1)?
            };
            fields.push((fname.to_string(), val));
        }
    }
    env.pop();
    Ok(MdValue::Map(fields))
}

#[inline(never)]
fn md_read(r: &mut PacketReader, schema: &serde_json::Value, root: &serde_json::Value,
           env: &mut Vec<BTreeMap<String, MdCond>>, field_name: Option<&str>, depth: usize)
    -> Result<MdValue, PacketError> {
    if depth > 64 {
        return Err(PacketError::UnsupportedValue { what: "md dynamic depth", value: 64 });
    }
    let s = md_resolve(schema, root);
    if let Some(t) = s.as_str() {
        let v = md_read_prim(r, t)?;
        if let Some(fn_) = field_name {
            md_bind(env, fn_, &v);
        }
        return Ok(v);
    }
    let arr = s.as_array().ok_or(PacketError::MissingRequired { what: "md schema expr" })?;
    let op = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let arg = arr.get(1).cloned().unwrap_or(serde_json::Value::Null);
    let result = match op {
        "mapper" => {
            let inner = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            md_read(r, &inner, root, env, field_name, depth + 1)?
        }
        "bitflags" => {
            let inner = arg.get("type").and_then(|v| v.as_str()).unwrap_or("u8");
            let v = md_read_prim(r, inner)?;
            if let (Some(fn_), Some(flags)) = (field_name, arg.get("flags").and_then(|v| v.as_array())) {
                let raw = v.as_cond().as_key().parse::<i64>().unwrap_or(0);
                for (bit, flag) in flags.iter().enumerate() {
                    if let Some(name) = flag.as_str() {
                        md_bind(env, &(format!("{fn_}/{name}")), &MdValue::Bool((raw & (1i64 << bit)) != 0));
                    }
                }
            }
            if let Some(fn_) = field_name { md_bind(env, fn_, &v); }
            v
        }
        "bitfield" => {
            let total: usize = arg.as_array().map(|fs| fs.iter()
                .filter_map(|f| f.get("size").and_then(|v| v.as_u64())).sum::<u64>() as usize).unwrap_or(0);
            let ty = match total { 8 => "u8", 16 => "u16", 32 => "u32", 64 => "u64", _ => "u8" };
            md_read_prim(r, ty)?
        }
        "count" => {
            let inner = arg.get("type").and_then(|v| v.as_str()).unwrap_or("varint");
            md_read_prim(r, inner)?
        }
        "option" => {
            let present = r.deserialize::<bool>()?;
            if present { md_read(r, &arg, root, env, None, depth + 1)? } else { MdValue::Unit }
        }
        "array" => {
            let ct = arg.get("countType").and_then(|v| v.as_str()).unwrap_or("");
            let count_expr = arg.get("count");
            let n: usize = if let Some(key) = count_expr.and_then(|v| v.as_str()) {
                md_env_get(env, key).as_usize()
            } else if let Some(n) = count_expr.and_then(|v| v.as_u64()) {
                n as usize
            } else if ct == "varint" {
                let mut c = VarInt::default();
                c.deserialize(r)?;
                if c.0 < 0 { return Err(PacketError::NegativeLength { name: "md dynamic array", value: c.0 }); }
                c.0 as usize
            } else {
                let c = md_read_prim(r, ct)?;
                let ci = match c { MdValue::Int(i) => i, _ => 0 };
                if ci < 0 { return Err(PacketError::NegativeLength { name: "md dynamic array", value: ci as i32 }); }
                ci as usize
            };
            if n > 1_048_576 { return Err(PacketError::LengthExceedsMax { name: "md dynamic array", count: n, max: 1_048_576 }); }
            let inner = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            let mut items = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                items.push(md_read(r, &inner, root, env, None, depth + 1)?);
            }
            MdValue::List(items)
        }
        "buffer" => {
            let ct = arg.get("countType").and_then(|v| v.as_str()).unwrap_or("");
            let n: usize = if let Some(key) = arg.get("count").and_then(|v| v.as_str()) {
                md_env_get(env, key).as_usize()
            } else if let Some(n) = arg.get("count").and_then(|v| v.as_u64()) {
                n as usize
            } else if ct == "varint" {
                let mut c = VarInt::default();
                c.deserialize(r)?;
                if c.0 < 0 { return Err(PacketError::NegativeLength { name: "md dynamic buffer", value: c.0 }); }
                c.0 as usize
            } else {
                match md_read_prim(r, ct)? { MdValue::Int(i) if i >= 0 => i as usize, _ => 0 }
            };
            if n > 16_777_216 { return Err(PacketError::LengthExceedsMax { name: "md dynamic buffer", count: n, max: 16_777_216 }); }
            let mut bytes = vec![0u8; n];
            r.ensure_remaining(n)?;
            for b in &mut bytes { b.deserialize(r)?; }
            MdValue::Bytes(bytes)
        }
        "container" => {
            env.push(BTreeMap::new());
            let mut fields = Vec::new();
            if let Some(list) = arg.as_array() {
                for f in list {
                    let fname = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let fty = f.get("type").cloned().unwrap_or(serde_json::Value::Null);
                    let val = md_read(r, &fty, root, env, Some(fname), depth + 1)?;
                    fields.push((fname.to_string(), val));
                }
            }
            env.pop();
            MdValue::Map(fields)
        }
        "switch" => {
            let cond_path = arg.get("compareTo").and_then(|v| v.as_str()).unwrap_or("");
            let key = md_env_get(env, cond_path).as_key();
            let branches = arg.get("fields").and_then(|v| v.as_object());
            let chosen = branches.and_then(|m| m.get(&key))
                .or_else(|| arg.get("default"))
                .cloned()
                .unwrap_or(serde_json::Value::String("void".into()));
            let val = md_read(r, &chosen, root, env, None, depth + 1)?;
            MdValue::Variant(key, Box::new(val))
        }
        "registryEntryHolder" => {
            let mut id = VarInt::default();
            id.deserialize(r)?;
            let data = if id.0 == 0 {
                let o = arg.get("otherwise").cloned().unwrap_or(serde_json::Value::Null);
                let fname = o.get("name").and_then(|v| v.as_str()).unwrap_or("data");
                let fty = o.get("type").cloned().unwrap_or(serde_json::Value::String("void".into()));
                Some((fname.to_string(), md_read(r, &fty, root, env, Some(fname), depth + 1)?))
            } else { None };
            MdValue::Map(vec![("id".into(), MdValue::Int(i64::from(id.0))), ("data".into(), data.map(|(_, v)| v).unwrap_or(MdValue::Unit))])
        }
        "registryEntryHolderSet" => {
            let mut kind = VarInt::default();
            kind.deserialize(r)?;
            if kind.0 == 0 {
                MdValue::Map(vec![("name".into(), md_read_prim(r, "string")?)])
            } else {
                let mut ids = Vec::new();
                for _ in 0..(kind.0 - 1) {
                    let mut id = VarInt::default();
                    id.deserialize(r)?;
                    ids.push(MdValue::Int(i64::from(id.0)));
                }
                MdValue::List(ids)
            }
        }
        "entityMetadataLoop" => {
            let end_val = arg.get("endVal").and_then(|v| v.as_u64()).unwrap_or(255) as u8;
            let ety = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            let mut items = Vec::new();
            loop {
                // 终止项只有 1 字节（键 = endVal），必须先读首键再决定是否解析整个条目。
                let mut key = 0u8;
                key.deserialize(r)?;
                if key == end_val { break; }
                let e = md_read_with_first(r, &ety, root, env, key, depth + 1)?;
                items.push(e);
            }
            MdValue::List(items)
        }
        "topBitSetTerminatedArray" => {
            let ety = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            let mut items = Vec::new();
            loop {
                let e = md_read(r, &ety, root, env, None, depth + 1)?;
                let more = match &e {
                    MdValue::Map(fs) => matches!(fs.first().map(|(_, v)| v), Some(MdValue::Int(i)) if ((*i as u8) & 0x80) != 0),
                    _ => false,
                };
                items.push(e);
                if !more { break; }
            }
            MdValue::List(items)
        }
        "native" => {
            // md 对复杂类型以 `["native", <原始规格>]` 占位；解析内层规格。
            if let Some(t) = arg.as_str() {
                md_read(r, &serde_json::Value::String(t.to_string()), root, env, field_name, depth + 1)?
            } else if arg.is_array() || arg.is_object() {
                md_read(r, &arg, root, env, field_name, depth + 1)?
            } else {
                MdValue::Unit
            }
        }
        "entityMetadataItem" | "particleData" => {
            let cond = arg.get("compareTo").and_then(|v| v.as_str()).unwrap_or("type");
            let sw = serde_json::json!(["switch", {"compareTo": cond, "fields": {}, "default": "void"}]);
            md_read(r, &sw, root, env, None, depth + 1)?
        }
        other => return Err(PacketError::UnsupportedValue { what: "md dynamic op", value: other.len() as i32 }),
    };
    if let Some(fn_) = field_name {
        md_bind(env, fn_, &result);
    }
    Ok(result)
}

#[inline(never)]
fn md_write(w: &mut PacketWriter, schema: &serde_json::Value, root: &serde_json::Value,
            env: &mut Vec<BTreeMap<String, MdCond>>, field_name: Option<&str>, depth: usize,
            value: &MdValue) -> Result<(), PacketError> {
    if depth > 64 {
        return Err(PacketError::UnsupportedValue { what: "md dynamic depth", value: 64 });
    }
    let s = md_resolve(schema, root);
    if let Some(t) = s.as_str() {
        md_write_prim(w, t, value)?;
        if let Some(fn_) = field_name { md_bind(env, fn_, value); }
        return Ok(());
    }
    let arr = s.as_array().ok_or(PacketError::MissingRequired { what: "md schema expr" })?;
    let op = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let arg = arr.get(1).cloned().unwrap_or(serde_json::Value::Null);
    match op {
        "mapper" => {
            let inner = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            md_write(w, &inner, root, env, field_name, depth + 1, value)?;
        }
        "bitflags" => {
            let inner = arg.get("type").and_then(|v| v.as_str()).unwrap_or("u8");
            md_write_prim(w, inner, value)?;
            if let (Some(fn_), Some(flags)) = (field_name, arg.get("flags").and_then(|v| v.as_array())) {
                let raw = value.as_cond().as_key().parse::<i64>().unwrap_or(0);
                for (bit, flag) in flags.iter().enumerate() {
                    if let Some(name) = flag.as_str() {
                        md_bind(env, &(format!("{fn_}/{name}")), &MdValue::Bool((raw & (1i64 << bit)) != 0));
                    }
                }
            }
            if let Some(fn_) = field_name { md_bind(env, fn_, value); }
        }
        "bitfield" => {
            let total: usize = arg.as_array().map(|fs| fs.iter()
                .filter_map(|f| f.get("size").and_then(|v| v.as_u64())).sum::<u64>() as usize).unwrap_or(0);
            let ty = match total { 8 => "u8", 16 => "u16", 32 => "u32", 64 => "u64", _ => "u8" };
            md_write_prim(w, ty, value)?;
        }
        "count" => {
            let inner = arg.get("type").and_then(|v| v.as_str()).unwrap_or("varint");
            md_write_prim(w, inner, value)?;
        }
        "option" => {
            match value {
                MdValue::Unit => false.serialize(w)?,
                v => { true.serialize(w)?; md_write(w, &arg, root, env, None, depth + 1, v)?; }
            }
        }
        "array" => {
            let items = match value { MdValue::List(l) => l.as_slice(), _ => &[] };
            let ct = arg.get("countType").and_then(|v| v.as_str()).unwrap_or("");
            let count_expr = arg.get("count");
            if count_expr.is_none() {
                if ct == "varint" {
                    VarInt(items.len() as i32).serialize(w)?;
                } else {
                    md_write_int(w, ct, items.len() as i64)?;
                }
            }
            let inner = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            for it in items {
                md_write(w, &inner, root, env, None, depth + 1, it)?;
            }
        }
        "buffer" => {
            let bytes = match value { MdValue::Bytes(b) => b.as_slice(), _ => &[] };
            let ct = arg.get("countType").and_then(|v| v.as_str()).unwrap_or("");
            if arg.get("count").is_none() {
                if ct == "varint" {
                    VarInt(bytes.len() as i32).serialize(w)?;
                } else if !ct.is_empty() {
                    md_write_int(w, ct, bytes.len() as i64)?;
                }
            }
            r_check_write_bytes(w, bytes)?;
        }
        "container" => {
            env.push(BTreeMap::new());
            let map = match value { MdValue::Map(m) => m.as_slice(), _ => &[] };
            if let Some(list) = arg.as_array() {
                for f in list {
                    let fname = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let fty = f.get("type").cloned().unwrap_or(serde_json::Value::Null);
                    let fv = map.iter().find(|(k, _)| k == fname).map(|(_, v)| v)
                        .cloned().unwrap_or(MdValue::Unit);
                    md_write(w, &fty, root, env, Some(fname), depth + 1, &fv)?;
                }
            }
            env.pop();
        }
        "switch" => {
            let cond_path = arg.get("compareTo").and_then(|v| v.as_str()).unwrap_or("");
            let key = md_env_get(env, cond_path).as_key();
            let branches = arg.get("fields").and_then(|v| v.as_object());
            let chosen = branches.and_then(|m| m.get(&key))
                .or_else(|| arg.get("default"))
                .cloned()
                .unwrap_or(serde_json::Value::String("void".into()));
            let val = match value {
                MdValue::Variant(k, v) if k == &key => Some(v.as_ref().clone()),
                MdValue::Variant(_, v) => Some(v.as_ref().clone()),
                MdValue::Unit => None,
                other => Some(other.clone()),
            }.unwrap_or(MdValue::Unit);
            md_write(w, &chosen, root, env, None, depth + 1, &val)?;
        }
        "registryEntryHolder" => {
            let id = value.get("id").and_then(|v| match v { MdValue::Int(i) => Some(*i), _ => None }).unwrap_or(0);
            if let Some(MdValue::Map(_)) = value.get("data") {
                VarInt(0).serialize(w)?;
                let o = arg.get("otherwise").cloned().unwrap_or(serde_json::Value::Null);
                let fname = o.get("name").and_then(|v| v.as_str()).unwrap_or("data");
                let fty = o.get("type").cloned().unwrap_or(serde_json::Value::Null);
                let fv = value.get("data").and_then(|d| d.get(fname)).cloned().unwrap_or(MdValue::Unit);
                md_write(w, &fty, root, env, Some(fname), depth + 1, &fv)?;
            } else {
                VarInt(id as i32).serialize(w)?;
            }
        }
        "registryEntryHolderSet" => {
            match value.get("name") {
                Some(MdValue::Str(s)) => { VarInt(0).serialize(w)?; s.serialize(w)?; }
                _ => {
                    let ids = match value { MdValue::List(l) => l.as_slice(), _ => &[] };
                    VarInt(ids.len() as i32 + 1).serialize(w)?;
                    for it in ids { md_write_prim(w, "varint", it)?; }
                }
            }
        }
        "entityMetadataLoop" => {
            let items = match value { MdValue::List(l) => l.as_slice(), _ => &[] };
            let ety = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            let end_val = arg.get("endVal").and_then(|v| v.as_u64()).unwrap_or(255) as i64;
            for it in items {
                env.push(BTreeMap::new());
                md_write(w, &ety, root, env, None, depth + 1, it)?;
                env.pop();
            }
            md_write_int(w, "u8", end_val)?;
        }
        "topBitSetTerminatedArray" => {
            let items = match value { MdValue::List(l) => l.as_slice(), _ => &[] };
            let ety = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            for (i, it) in items.iter().enumerate() {
                let mut v = it.clone();
                if let MdValue::Map(ref mut fs) = v
                    && let Some((_, first_val)) = fs.first_mut()
                {
                    let b = (first_val.as_u8() & 0x7F) | (if i + 1 < items.len() { 0x80 } else { 0 });
                    *first_val = MdValue::Int(i64::from(b));
                }
                md_write(w, &ety, root, env, None, depth + 1, &v)?;
            }
        }
        "native" => {
            if let Some(t) = arg.as_str() {
                md_write(w, &serde_json::Value::String(t.to_string()), root, env, field_name, depth + 1, value)?;
            } else if arg.is_array() || arg.is_object() {
                md_write(w, &arg, root, env, field_name, depth + 1, value)?;
            }
        }
        "entityMetadataItem" | "particleData" => {}
        other => return Err(PacketError::UnsupportedValue { what: "md dynamic op write", value: other.len() as i32 }),
    }
    if let Some(fn_) = field_name { md_bind(env, fn_, value); }
    Ok(())
}

fn r_check_write_bytes(w: &mut PacketWriter, bytes: &[u8]) -> Result<(), PacketError> {
    for b in bytes { b.serialize(w)?; }
    Ok(())
}

fn md_default_prim(ty: &str) -> MdValue {
    match ty {
        "bool" => MdValue::Bool(false),
        "f32" | "f64" => MdValue::Float(0.0),
        "string" => MdValue::Str(String::new()),
        "UUID" => MdValue::Uuid(Uuid::nil()),
        "position" => MdValue::Pos(Position { x: 0, y: 0, z: 0 }),
        "anonymousNbt" | "anonNbt" | "nbt" | "optionalNbt" | "anonOptionalNbt" => MdValue::Nbt(AnyNbt::Int(0)),
        "compressedNbt" => MdValue::Bytes(Vec::new()),
        "native" | "void" => MdValue::Unit,
        _ => MdValue::Int(0),
    }
}

#[inline(never)]
fn md_default_value(schema: &serde_json::Value, root: &serde_json::Value,
                    env: &mut Vec<BTreeMap<String, MdCond>>, depth: usize) -> MdValue {
    if depth > 64 {
        return MdValue::Unit;
    }
    let s = md_resolve(schema, root);
    if let Some(t) = s.as_str() {
        return md_default_prim(t);
    }
    let arr = match s.as_array() { Some(a) => a, None => return MdValue::Unit };
    let op = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let arg = arr.get(1).cloned().unwrap_or(serde_json::Value::Null);
    match op {
        "mapper" | "bitfield" | "count" => md_default_prim(arg.get("type").and_then(|v| v.as_str()).unwrap_or("varint")),
        "bitflags" => {
            let ty = arg.get("type").and_then(|v| v.as_str()).unwrap_or("u8");
            md_default_prim(ty)
        }
        "option" => MdValue::Unit,
        "array" => MdValue::List(Vec::new()),
        "buffer" => MdValue::Bytes(Vec::new()),
        "container" => {
            env.push(BTreeMap::new());
            let mut fields = Vec::new();
            if let Some(list) = arg.as_array() {
                for f in list {
                    let fname = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let fty = f.get("type").cloned().unwrap_or(serde_json::Value::Null);
                    let val = md_default_value(&fty, root, env, depth + 1);
                    md_bind(env, fname, &val);
                    fields.push((fname.to_string(), val));
                }
            }
            env.pop();
            MdValue::Map(fields)
        }
        "switch" => {
            let cond_path = arg.get("compareTo").and_then(|v| v.as_str()).unwrap_or("");
            let key = md_env_get(env, cond_path).as_key();
            let chosen = arg.get("fields").and_then(|m| m.as_object()).and_then(|m| m.get(&key))
                .or_else(|| arg.get("default"))
                .cloned()
                .unwrap_or(serde_json::Value::String("void".into()));
            let val = md_default_value(&chosen, root, env, depth + 1);
            MdValue::Variant(key, Box::new(val))
        }
        "registryEntryHolder" => MdValue::Map(vec![("id".into(), MdValue::Int(1)), ("data".into(), MdValue::Unit)]),
        "registryEntryHolderSet" => MdValue::Map(vec![("name".into(), MdValue::Str(String::new()))]),
        "entityMetadataLoop" => MdValue::List(Vec::new()),
        "topBitSetTerminatedArray" => {
            let ety = arg.get("type").cloned().unwrap_or(serde_json::Value::Null);
            let mut e = md_default_value(&ety, root, env, depth + 1);
            if let MdValue::Map(ref mut fs) = e
                && let Some((_, first_val)) = fs.first_mut()
            {
                *first_val = MdValue::Int(i64::from(first_val.as_u8() & 0x7F));
            }
            MdValue::List(vec![e])
        },
        "native" => {
            if let Some(t) = arg.as_str() {
                md_default_value(&serde_json::Value::String(t.to_string()), root, env, depth + 1)
            } else {
                md_default_value(&arg, root, env, depth + 1)
            }
        }
        _ => MdValue::Unit,
    }
}

impl<S: MdSchema> Default for MdDynamic<S> {
    fn default() -> Self {
        let root = md_schema_json(S::SCHEMA);
        let mut env = Vec::new();
        let value = md_default_value(root.get("root").unwrap_or(&root), &root, &mut env, 0);
        Self { value, _marker: PhantomData }
    }
}

impl<S: MdSchema> PacketCodec for MdDynamic<S> {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        let root = md_schema_json(S::SCHEMA);
        let mut env = Vec::new();
        md_write(w, root.get("root").unwrap_or(&root), &root, &mut env, None, 0, &self.value)
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let root = md_schema_json(S::SCHEMA);
        let mut env = Vec::new();
        self.value = md_read(r, root.get("root").unwrap_or(&root), &root, &mut env, None, 0)?;
        Ok(())
    }
}
