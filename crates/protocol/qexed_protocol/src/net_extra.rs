//! 线格式小类型的补充定义（`qexed_packet::net_types` 之外、由包字段生成器需要的类型）。
//!
//! 所有类型都直接实现 `PacketCodec`，字段语义与 `qexed_packet` 现有 codec 保持一致：
//! - 整数/浮点：大端定长；`VarInt`/`VarLong` 为 LEB128；
//! - 计数前缀数组：`VarInt` 计数；
//! - `LegacyPosition`：1.7.2–1.13.2 的 position 打包（x26/y12/z26，高位在前），
//!   与 1.14+ 的 `Position`（x26/z26/y12）区分。

use qexed_packet::error::PacketError;
use qexed_packet::net_types::{ByteArray, Position, VarInt};
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};

macro_rules! simple_struct_codec {
    ($name:ident { $($field:ident: $ty:ty),* $(,)? }) => {
        impl PacketCodec for $name {
            fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
                $(self.$field.serialize(w)?;)*
                Ok(())
            }
            fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
                $(self.$field.deserialize(r)?;)*
                Ok(())
            }
        }
    };
}

/// `vec3f`：3 × f32。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec3f {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
simple_struct_codec!(Vec3f { x: f32, y: f32, z: f32 });

/// `vec3f64`：3 × f64。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec3f64 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
simple_struct_codec!(Vec3f64 { x: f64, y: f64, z: f64 });

/// `vec2f`：2 × f32。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec2f {
    pub x: f32,
    pub y: f32,
}
simple_struct_codec!(Vec2f { x: f32, y: f32 });

/// `vec4f`：4 × f32。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec4f {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}
simple_struct_codec!(Vec4f { x: f32, y: f32, z: f32, w: f32 });

/// `vec3i`：3 × VarInt。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec3i {
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}
simple_struct_codec!(Vec3i { x: VarInt, y: VarInt, z: VarInt });

/// `vec3i32`：3 × i32。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec3i32 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
simple_struct_codec!(Vec3i32 { x: i32, y: i32, z: i32 });

/// `vec3i16`：3 × i16。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Vec3i16 {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}
simple_struct_codec!(Vec3i16 { x: i16, y: i16, z: i16 });

/// `packedChunkPos`：`z: i32`、`x: i32`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct PackedChunkPos {
    pub z: i32,
    pub x: i32,
}
simple_struct_codec!(PackedChunkPos { z: i32, x: i32 });

/// `GlobalPos`：`{ dimension_name: String, location: Position }`。
///
/// 用于 1.19+ `minecraft:login` / `minecraft:respawn` 的 `lastDeathLocation`
/// （`Option<GlobalPos>`：存在 bool + 维度名 String + 1.14+ 打包 Position i64）
/// 与 1.21.9+ `minecraft:set_default_spawn_position` 的 `globalPos`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct GlobalPos {
    pub dimension_name: String,
    pub location: Position,
}
simple_struct_codec!(GlobalPos { dimension_name: String, location: Position });

/// 1.7.2–1.13.2 的 `position`：单个 i64，位布局 `x:26 | y:12 | z:26`（均带符号，x 在最高位）。
///
/// 1.14+ 的 `x:26 | z:26 | y:12` 布局使用 `qexed_packet::net_types::Position`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct LegacyPosition {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl PacketCodec for LegacyPosition {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        let packed: i64 = (((self.x as i64) & 0x3FF_FFFF) << 38)
            | (((self.y as i64) & 0xFFF) << 26)
            | ((self.z as i64) & 0x3FF_FFFF);
        packed.serialize(w)
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut packed: i64 = 0;
        packed.deserialize(r)?;
        self.x = (packed >> 38) as i32;
        self.y = ((packed << 26) >> 52) as i32;
        self.z = ((packed << 38) >> 38) as i32;
        Ok(())
    }
}

/// `buffer { countType: i16 }`：i16 长度前缀的字节块（1.7.x 登录/插件消息使用）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct ShortByteArray(pub Vec<u8>);

impl PacketCodec for ShortByteArray {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        (self.0.len() as i16).serialize(w)?;
        for b in &self.0 {
            b.serialize(w)?;
        }
        Ok(())
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut len: i16 = 0;
        len.deserialize(r)?;
        if len < 0 {
            return Err(PacketError::NegativeLength {
                name: "short byte array",
                value: len as i32,
            });
        }
        let mut out = Vec::with_capacity(len as usize);
        for _ in 0..len {
            let mut b: u8 = 0;
            b.deserialize(r)?;
            out.push(b);
        }
        self.0 = out;
        Ok(())
    }
}

/// `GameRule { name: String, value: String }`（minecraft-data 26.1 根类型 `GameRule`）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct GameRule {
    pub name: String,
    pub value: String,
}
simple_struct_codec!(GameRule { name: String, value: String });

/// 26.4 的 `set_game_rule` 条目：`{ rule_id: VarInt, value: String }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct GameRuleById {
    pub rule_id: VarInt,
    pub value: String,
}
simple_struct_codec!(GameRuleById { rule_id: VarInt, value: String });

/// 26.4.1 的 `set_game_rule` 条目：`{ rule_key: String, value: String }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct GameRuleByKey {
    pub rule_key: String,
    pub value: String,
}
simple_struct_codec!(GameRuleByKey { rule_key: String, value: String });

/// 1.19 / 1.19.2 `minecraft:hello` 的 `signature` 容器：
/// `{ timestamp: i64, public_key: ByteArray, signature: ByteArray }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct ChatSignature {
    pub timestamp: i64,
    pub public_key: ByteArray,
    pub signature: ByteArray,
}
simple_struct_codec!(ChatSignature { timestamp: i64, public_key: ByteArray, signature: ByteArray });

/// 1.19 / 1.19.2 `minecraft:key`（serverbound）`crypto` 分支之一：`hasVerifyToken == true` → `verify_token`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct LegacyVerifyToken {
    pub verify_token: ByteArray,
}
simple_struct_codec!(LegacyVerifyToken { verify_token: ByteArray });

/// 1.19 / 1.19.2 `minecraft:key`（serverbound）`crypto` 分支之二：
/// `hasVerifyToken == false` → `salt: i64` + `message_signature: ByteArray`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct LegacySignature {
    pub salt: i64,
    pub message_signature: ByteArray,
}
simple_struct_codec!(LegacySignature { salt: i64, message_signature: ByteArray });

/// `Map<String, String>`：`VarInt` 计数 + 每项 `(key: String, value: String)`。
///
/// 用于 26.4+ `minecraft:transfer.properties`（NeoForge javadoc：`Map<String,String> properties`）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct StringMap(pub Vec<(String, String)>);

impl PacketCodec for StringMap {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        VarInt(self.0.len() as i32).serialize(w)?;
        for (k, v) in &self.0 {
            k.serialize(w)?;
            v.serialize(w)?;
        }
        Ok(())
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut n = VarInt::default();
        n.deserialize(r)?;
        if n.0 < 0 {
            return Err(PacketError::NegativeLength {
                name: "string map",
                value: n.0,
            });
        }
        let mut out = Vec::new();
        for _ in 0..n.0 {
            let mut k = String::new();
            let mut v = String::new();
            k.deserialize(r)?;
            v.deserialize(r)?;
            out.push((k, v));
        }
        self.0 = out;
        Ok(())
    }
}

/// 26.4 `LOW_PRECISION_VECTOR`（ViaVersion `LowPrecisionVectorType` / `Types.LOW_PRECISION_VECTOR`）：
/// - 首字节 `first == 0`：零向量，共 **1 字节**；
/// - 否则共 **6 字节**：`first: u8` + `second: u8` + `remaining: u32`（大端），
///   对应 ViaVersion `read` 的 `UNSIGNED_BYTE` + `UNSIGNED_BYTE` + `UNSIGNED_INT`，
///   以及 `write` 的 `writeByte(packed)` + `writeByte(packed >> 8)` + `writeInt(packed >> 16)`；
/// - `first & 0x04`（`CONTINUATION_FLAG`，第 3 位）置位时再跟一个 VarInt 扩展 scale：共 6 字节 + VarInt。
///
/// 为无损往返，本类型保留原始 wire 字节序列（`Vec<u8>` 的长度即 1 / 6 / 6+VarInt 字节）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct LowPrecisionVector(pub Vec<u8>);

impl PacketCodec for LowPrecisionVector {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        for b in &self.0 {
            b.serialize(w)?;
        }
        Ok(())
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut first: u8 = 0;
        first.deserialize(r)?;
        let mut out = vec![first];
        if first == 0 {
            self.0 = out;
            return Ok(());
        }
        // second: u8 + remaining: u32（大端，4 字节）；与 first 合计 6 字节。
        for _ in 0..5 {
            let mut b: u8 = 0;
            b.deserialize(r)?;
            out.push(b);
        }
        if first & 0x04 != 0 {
            // 扩展 scale：VarInt，按原始字节保存直到续位为 0。
            loop {
                let mut b: u8 = 0;
                b.deserialize(r)?;
                out.push(b);
                if b & 0x80 == 0 {
                    break;
                }
            }
        }
        self.0 = out;
        Ok(())
    }
}
