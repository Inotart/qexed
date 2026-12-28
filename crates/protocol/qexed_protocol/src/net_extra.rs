//! 线格式小类型的补充定义（`qexed_packet::net_types` 之外、由包字段生成器需要的类型）。
//!
//! 所有类型都直接实现 `PacketCodec`，字段语义与 `qexed_packet` 现有 codec 保持一致：
//! - 整数/浮点：大端定长；`VarInt`/`VarLong` 为 LEB128；
//! - 计数前缀数组：`VarInt` 计数；
//! - `LegacyPosition`：1.7.2–1.13.2 的 position 打包（x26/y12/z26，高位在前），
//!   与 1.14+ 的 `Position`（x26/z26/y12）区分。

use qexed_packet::error::PacketError;
use qexed_packet::net_types::{AnyNbt, ByteArray, Position, VarInt, VarLong};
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

/// 1.7.2 的 `position_ibi`：`x: i32`, `y: u8`, `z: i32`（如 Bed / BlockUpdate / PlayerAction / UseItemOn 的 location）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct PositionIbi {
    pub x: i32,
    pub y: u8,
    pub z: i32,
}
simple_struct_codec!(PositionIbi { x: i32, y: u8, z: i32 });

/// 1.7.2–1.7.10 的 `position_isi`：`x: i32`, `y: i16`, `z: i32`（如 BlockEvent / BlockEntityData / SignUpdate 的 location）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct PositionIsi {
    pub x: i32,
    pub y: i16,
    pub z: i32,
}
simple_struct_codec!(PositionIsi { x: i32, y: i16, z: i32 });

/// 1.7 的 `compressedNbt`：`i16` 字节长度前缀 + gzip 压缩 NBT 原始字节（1.7 BlockEntityData 使用）。
///
/// 保持原始字节无损往返；需要语义时可解压后交给 `qexed_nbt`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct CompressedNbt(pub Vec<u8>);

impl PacketCodec for CompressedNbt {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        let len = i16::try_from(self.0.len()).map_err(|_| PacketError::LengthExceedsVarIntMax {
            name: "compressed nbt",
            len: self.0.len(),
        })?;
        len.serialize(w)?;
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
                name: "compressed nbt",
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

/// `minecraft:select_known_packs` 条目：`{ namespace, id, version }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct KnownPack {
    pub namespace: String,
    pub id: String,
    pub version: String,
}
simple_struct_codec!(KnownPack { namespace: String, id: String, version: String });

/// `minecraft:custom_report_details` 条目：`{ key, value }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct ReportDetail {
    pub key: String,
    pub value: String,
}
simple_struct_codec!(ReportDetail { key: String, value: String });

/// `minecraft:registry_data`（1.20.5+ 逐条目路径）条目：`{ key, value: Option<AnyNbt> }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct RegistryDataEntry {
    pub key: String,
    pub value: Option<AnyNbt>,
}
simple_struct_codec!(RegistryDataEntry { key: String, value: Option<AnyNbt> });

/// `minecraft:update_tags` 标签条目：`{ tag_name, entries: Vec<VarInt> }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct TagEntry {
    pub tag_name: String,
    pub entries: Vec<VarInt>,
}
simple_struct_codec!(TagEntry { tag_name: String, entries: Vec<VarInt> });

/// `minecraft:update_tags`（1.21.5+ 分组布局）标签组：`{ tag_type, tags: Vec<TagEntry> }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct TagGroup {
    pub tag_type: String,
    pub tags: Vec<TagEntry>,
}
simple_struct_codec!(TagGroup { tag_type: String, tags: Vec<TagEntry> });

/// `minecraft:command_suggestions`（1.13..1.20.2）补全项：`{ match_text, tooltip: Option<String> }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct SuggestionMatch {
    pub match_text: String,
    pub tooltip: Option<String>,
}
simple_struct_codec!(SuggestionMatch { match_text: String, tooltip: Option<String> });

/// `minecraft:command_suggestions`（1.20.3+）补全项：`{ match_text, tooltip: Option<AnyNbt> }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct SuggestionMatchNbt {
    pub match_text: String,
    pub tooltip: Option<AnyNbt>,
}
simple_struct_codec!(SuggestionMatchNbt { match_text: String, tooltip: Option<AnyNbt> });

/// `minecraft:set_time`（26.1+）时钟更新：`{ id, total_ticks, partial_tick, rate }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct WorldClockUpdate {
    pub id: VarInt,
    pub total_ticks: VarLong,
    pub partial_tick: f32,
    pub rate: f32,
}
simple_struct_codec!(WorldClockUpdate { id: VarInt, total_ticks: VarLong, partial_tick: f32, rate: f32 });

/// `minecraft:move_minecart_along_track` 步进：`{ position, velocity, yaw, pitch, weight }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct MinecartMoveStep {
    pub position: Vec3f,
    pub velocity: Vec3f,
    pub yaw: f32,
    pub pitch: f32,
    pub weight: f32,
}
simple_struct_codec!(MinecartMoveStep { position: Vec3f, velocity: Vec3f, yaw: f32, pitch: f32, weight: f32 });

/// `minecraft:chunks_biomes` 条目：`{ position: PackedChunkPos, data: ByteArray }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct ChunkBiomeEntry {
    pub position: PackedChunkPos,
    pub data: ByteArray,
}
simple_struct_codec!(ChunkBiomeEntry { position: PackedChunkPos, data: ByteArray });

/// `minecraft:recipe_book_settings`（1.21.6+）配方书开关：`{ open, filtering }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct RecipeBookSetting {
    pub open: bool,
    pub filtering: bool,
}
simple_struct_codec!(RecipeBookSetting { open: bool, filtering: bool });

/// `minecraft:test_instance_block_action` 数据：`{ test, size, rotation, ignore_entities, status, error_message }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct TestInstanceBlockData {
    pub test: Option<String>,
    pub size: Vec3i,
    pub rotation: VarInt,
    pub ignore_entities: bool,
    pub status: VarInt,
    pub error_message: Option<AnyNbt>,
}
simple_struct_codec!(TestInstanceBlockData {
    test: Option<String>,
    size: Vec3i,
    rotation: VarInt,
    ignore_entities: bool,
    status: VarInt,
    error_message: Option<AnyNbt>
});

/// `minecraft:award_stats`（1.13 前）条目：`{ name, value }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct LegacyStatEntry {
    pub name: String,
    pub value: VarInt,
}
simple_struct_codec!(LegacyStatEntry { name: String, value: VarInt });

/// `minecraft:award_stats`（1.13+）条目：`{ category_id, statistic_id, value }`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct StatEntry {
    pub category_id: VarInt,
    pub statistic_id: VarInt,
    pub value: VarInt,
}
simple_struct_codec!(StatEntry { category_id: VarInt, statistic_id: VarInt, value: VarInt });

/// `minecraft:server_links` 条目：`hasKnownType ? knownType(VarInt) : unknownType(AnyNbt)` + `link: String`。
///
/// `known_type` 与 `unknown_type` 互斥；`Default` 使用 `known_type = Some(VarInt(0))` 以保持合法线格式。
#[derive(Debug, PartialEq, Clone)]
pub struct ServerLink {
    pub known_type: Option<VarInt>,
    pub unknown_type: Option<AnyNbt>,
    pub link: String,
}

impl Default for ServerLink {
    fn default() -> Self {
        Self {
            known_type: Some(VarInt(0)),
            unknown_type: None,
            link: String::new(),
        }
    }
}

impl PacketCodec for ServerLink {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        if let Some(known) = &self.known_type {
            true.serialize(w)?;
            known.serialize(w)?;
        } else {
            false.serialize(w)?;
            let unknown = self.unknown_type.clone().unwrap_or_default();
            unknown.serialize(w)?;
        }
        self.link.serialize(w)
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut has_known = false;
        has_known.deserialize(r)?;
        if has_known {
            let mut known = VarInt::default();
            known.deserialize(r)?;
            self.known_type = Some(known);
            self.unknown_type = None;
        } else {
            let mut unknown = AnyNbt::default();
            unknown.deserialize(r)?;
            self.known_type = None;
            self.unknown_type = Some(unknown);
        }
        let mut link = String::new();
        link.deserialize(r)?;
        self.link = link;
        Ok(())
    }
}

/// 1.7.2–1.7.10 的 `compressedNbt` 之外，另有 `AddEntity` 1.7/1.8 `objectData`
/// （`i32` 数据 + 数据非 0 时跟 `vec3i16` 速度）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct AddEntityObjectData {
    pub data: i32,
    pub velocity: Option<Vec3i16>,
}

impl PacketCodec for AddEntityObjectData {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        self.data.serialize(w)?;
        if self.data != 0 {
            self.velocity.clone().unwrap_or_default().serialize(w)?;
        }
        Ok(())
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut data = 0i32;
        data.deserialize(r)?;
        self.data = data;
        if data != 0 {
            let mut velocity = Vec3i16::default();
            velocity.deserialize(r)?;
            self.velocity = Some(velocity);
        } else {
            self.velocity = None;
        }
        Ok(())
    }
}

macro_rules! prefixed_vec {
    ($name:ident, $prefix:ty, $label:literal) => {
        /// 固定宽度计数前缀（非 VarInt）的列表，元素按顺序编解码。
        #[derive(Debug, Default, PartialEq, Clone)]
        pub struct $name<T>(pub Vec<T>);

        impl<T: PacketCodec> PacketCodec for $name<T> {
            fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
                let len = <$prefix>::try_from(self.0.len()).map_err(|_| {
                    PacketError::LengthExceedsVarIntMax {
                        name: $label,
                        len: self.0.len(),
                    }
                })?;
                len.serialize(w)?;
                for item in &self.0 {
                    item.serialize(w)?;
                }
                Ok(())
            }

            fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
                let mut len: $prefix = Default::default();
                len.deserialize(r)?;
                if (len as i64) < 0 {
                    return Err(PacketError::NegativeLength {
                        name: $label,
                        value: len as i32,
                    });
                }
                self.0.clear();
                for _ in 0..len as i64 {
                    let mut item = T::default();
                    item.deserialize(r)?;
                    self.0.push(item);
                }
                Ok(())
            }
        }
    };
}

prefixed_vec!(I8PrefixedVec, i8, "i8 prefixed vec");
prefixed_vec!(U8PrefixedVec, u8, "u8 prefixed vec");
prefixed_vec!(I16PrefixedVec, i16, "i16 prefixed vec");
prefixed_vec!(I32PrefixedVec, i32, "i32 prefixed vec");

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
