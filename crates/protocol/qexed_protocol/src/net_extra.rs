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

/// `minecraft:move_minecart_along_track` 步进（Wiki 26.3 / 26.4.1 官方布局）：
/// `position: Vec3 (3×f64)` + `velocity: Vec3 (3×f64)` + `yaw: Angle (i8)` +
/// `pitch: Angle (i8)` + `weight: f32`。
///
/// 26.3 Wiki 与 26.4.1 官方 `NewMinecartBehavior$MinecartStep.STREAM_CODEC` 一致；
/// minecraft-data 的 `vec3f` + `f32` 角度为旧推导，已修正。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct MinecartMoveStep {
    pub position: Vec3f64,
    pub velocity: Vec3f64,
    pub yaw: i8,
    pub pitch: i8,
    pub weight: f32,
}

impl PacketCodec for MinecartMoveStep {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        self.position.serialize(w)?;
        self.velocity.serialize(w)?;
        self.yaw.serialize(w)?;
        self.pitch.serialize(w)?;
        self.weight.serialize(w)?;
        Ok(())
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        self.position.deserialize(r)?;
        self.velocity.deserialize(r)?;
        self.yaw.deserialize(r)?;
        self.pitch.deserialize(r)?;
        self.weight.deserialize(r)?;
        Ok(())
    }
}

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

// ───────────────────────────── 26.3 / 26.4 条件布局补充类型 ─────────────────────────────
// 依据：本地 Wiki `Java Edition protocol/Packets`（26.3 / 协议 777）与官方 26.4.1
// `joined-26.4.1.jar` 字节码（`VecDelta`、`PositionPath`、`PositionStep`）。

/// `VecDelta` 的单个步进：`tick_offset: VarInt` + `delta: Vec3i16`（3×Short，12 位小数定点）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct VecDeltaStep {
    pub tick_offset: VarInt,
    pub delta: Vec3i16,
}

/// 26.3（777..778）`ClientboundMoveEntityPacket` 的位置增量段：
/// `properties: VarInt`（bit0 = On Ground，bits1+ = step count）+ 条件负载：
/// - `step_count == 0`：`delta: Vec3i16`（3×Short）；
/// - `step_count > 0`：`step_count` 个 `VecDeltaStep`（VarInt tick offset + 3×Short）。
///
/// 依据：Wiki 26.3/777 `move_entity_pos`、`move_entity_pos_rot`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct MoveEntityDelta {
    pub on_ground: bool,
    pub linear: Vec3i16,
    pub steps: Vec<VecDeltaStep>,
}

impl MoveEntityDelta {
    pub fn step_count(&self) -> i32 {
        self.steps.len() as i32
    }
    fn properties(&self) -> i32 {
        (self.step_count() << 1) | i32::from(self.on_ground)
    }
}

fn read_move_delta_body(
    r: &mut PacketReader,
    step_count: i32,
) -> Result<(Vec3i16, Vec<VecDeltaStep>), PacketError> {
    if step_count <= 0 {
        let mut linear = Vec3i16::default();
        linear.deserialize(r)?;
        return Ok((linear, Vec::new()));
    }
    let mut steps = Vec::with_capacity(step_count as usize);
    for _ in 0..step_count {
        let mut step = VecDeltaStep::default();
        step.tick_offset.deserialize(r)?;
        step.delta.deserialize(r)?;
        steps.push(step);
    }
    Ok((Vec3i16::default(), steps))
}

impl PacketCodec for MoveEntityDelta {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        VarInt(self.properties()).serialize(w)?;
        if self.steps.is_empty() {
            self.linear.serialize(w)?;
        } else {
            for step in &self.steps {
                step.tick_offset.serialize(w)?;
                step.delta.serialize(w)?;
            }
        }
        Ok(())
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut properties = VarInt::default();
        properties.deserialize(r)?;
        if properties.0 < 0 {
            return Err(PacketError::NegativeLength {
                name: "move entity delta properties",
                value: properties.0,
            });
        }
        let step_count = properties.0 >> 1;
        let (linear, steps) = read_move_delta_body(r, step_count)?;
        self.on_ground = properties.0 & 1 != 0;
        self.linear = linear;
        self.steps = steps;
        Ok(())
    }
}

/// 26.4.1（779）`VecDelta.read` 在 `step_count > 0` 时先读 `start_immediately: Boolean`：
/// `properties: VarInt` + `start_immediately: Boolean`（仅 stepped）+ `step_count` 个 `VecDeltaStep`。
/// 依据：官方 26.4.1 `net.minecraft.network.protocol.game.VecDelta.read/write`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct MoveEntityDelta779 {
    pub on_ground: bool,
    pub start_immediately: bool,
    pub linear: Vec3i16,
    pub steps: Vec<VecDeltaStep>,
}

impl PacketCodec for MoveEntityDelta779 {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        let properties = (self.steps.len() as i32) << 1 | i32::from(self.on_ground);
        VarInt(properties).serialize(w)?;
        if self.steps.is_empty() {
            self.linear.serialize(w)?;
        } else {
            self.start_immediately.serialize(w)?;
            for step in &self.steps {
                step.tick_offset.serialize(w)?;
                step.delta.serialize(w)?;
            }
        }
        Ok(())
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut properties = VarInt::default();
        properties.deserialize(r)?;
        if properties.0 < 0 {
            return Err(PacketError::NegativeLength {
                name: "move entity delta properties",
                value: properties.0,
            });
        }
        let step_count = properties.0 >> 1;
        self.on_ground = properties.0 & 1 != 0;
        if step_count > 0 {
            self.start_immediately.deserialize(r)?;
        }
        let (linear, steps) = read_move_delta_body(r, step_count)?;
        self.linear = linear;
        self.steps = steps;
        Ok(())
    }
}

/// 26.3（777..778）`PositionPath`：
/// `path_type: VarInt`（0 = Linear，1 = Stepped）+ 条件负载：
/// - Linear：`end_position: Vec3f64`（3×Double）；
/// - Stepped：`steps: Vec<PositionStep>`（`VarInt` 计数 + 每项 `position: Vec3f64` + `tick_offset: VarInt`）。
///
/// 依据：Wiki 26.3/777 `entity_position_sync` 与「Position Step」类型定义。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct PositionPath {
    pub path_type: VarInt,
    pub linear: Vec3f64,
    pub steps: Vec<PositionStep>,
}

#[derive(Debug, Default, PartialEq, Clone)]
pub struct PositionStep {
    pub position: Vec3f64,
    pub tick_offset: VarInt,
}

impl PacketCodec for PositionStep {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        self.position.serialize(w)?;
        self.tick_offset.serialize(w)?;
        Ok(())
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        self.position.deserialize(r)?;
        self.tick_offset.deserialize(r)?;
        Ok(())
    }
}

fn read_position_path(
    r: &mut PacketReader,
    start_immediately: bool,
) -> Result<(VarInt, Vec3f64, Vec<PositionStep>, bool), PacketError> {
    let mut path_type = VarInt::default();
    path_type.deserialize(r)?;
    match path_type.0 {
        0 => {
            let mut linear = Vec3f64::default();
            linear.deserialize(r)?;
            Ok((path_type, linear, Vec::new(), false))
        }
        1 => {
            let mut count = VarInt::default();
            count.deserialize(r)?;
            if count.0 < 0 {
                return Err(PacketError::NegativeLength {
                    name: "position path steps",
                    value: count.0,
                });
            }
            let mut steps = Vec::with_capacity(count.0 as usize);
            for _ in 0..count.0 {
                let mut step = PositionStep::default();
                step.deserialize(r)?;
                steps.push(step);
            }
            let mut flag = false;
            if start_immediately {
                flag.deserialize(r)?;
            }
            Ok((path_type, Vec3f64::default(), steps, flag))
        }
        other => Err(PacketError::UnsupportedValue {
            what: "position path type",
            value: other,
        }),
    }
}

impl PacketCodec for PositionPath {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        self.path_type.serialize(w)?;
        match self.path_type.0 {
            0 => self.linear.serialize(w),
            1 => {
                VarInt(self.steps.len() as i32).serialize(w)?;
                for step in &self.steps {
                    step.serialize(w)?;
                }
                Ok(())
            }
            other => Err(PacketError::UnsupportedValue {
                what: "position path type",
                value: other,
            }),
        }
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let (path_type, linear, steps, _) = read_position_path(r, false)?;
        self.path_type = path_type;
        self.linear = linear;
        self.steps = steps;
        Ok(())
    }
}

/// 26.4.1（779）`PositionPath$Stepped` 尾部额外追加 `start_immediately: Boolean`。
/// 依据：官方 26.4.1 `PositionPath$Stepped.STREAM_CODEC`。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct PositionPath779 {
    pub path_type: VarInt,
    pub linear: Vec3f64,
    pub steps: Vec<PositionStep>,
    pub start_immediately: bool,
}

impl PacketCodec for PositionPath779 {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        self.path_type.serialize(w)?;
        match self.path_type.0 {
            0 => self.linear.serialize(w),
            1 => {
                VarInt(self.steps.len() as i32).serialize(w)?;
                for step in &self.steps {
                    step.serialize(w)?;
                }
                self.start_immediately.serialize(w)?;
                Ok(())
            }
            other => Err(PacketError::UnsupportedValue {
                what: "position path type",
                value: other,
            }),
        }
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let (path_type, linear, steps, start_immediately) = read_position_path(r, true)?;
        self.path_type = path_type;
        self.linear = linear;
        self.steps = steps;
        self.start_immediately = start_immediately;
        Ok(())
    }
}

/// 26.3（777..778）`test_instance_block_status` 的可选尺寸：
/// `has_size: Boolean` + 若为真 3×Double（Wiki 26.3：`Optional Double` ×3，条件由 Has Size 决定）。
#[derive(Debug, Default, PartialEq, Clone)]
pub struct OptionalVec3f64(pub Option<Vec3f64>);

impl PacketCodec for OptionalVec3f64 {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        match &self.0 {
            Some(v) => {
                true.serialize(w)?;
                v.serialize(w)
            }
            None => false.serialize(w),
        }
    }
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let mut has_size = false;
        has_size.deserialize(r)?;
        if has_size {
            let mut v = Vec3f64::default();
            v.deserialize(r)?;
            self.0 = Some(v);
        } else {
            self.0 = None;
        }
        Ok(())
    }
}

// ───────────────────────────── md 模式条件字段的上下文编解码 ─────────────────────────────
//
// `src/net_md_generated.rs` 由 `tools/md_codegen.py`（gen_packets.py 调用）从 minecraft-data
// 的 `protocol.json` 类型表达式自动生成。md 的 `switch`（按前序字段条件选择分支）、
// `count`（由前序字段给出数组长度）、`registryEntryHolder`、`entityMetadataLoop` 等结构
// 需要携带前序字段的值作为上下文；以下类型提供统一的上下文载体。

use std::collections::BTreeMap;
pub use crate::md_dynamic::{MdDynamic, MdSchema, MdValue};

/// 条件字段的运行时判别值：整数、布尔或字符串（mapper 映射名）。
#[derive(Debug, Default, Clone, PartialEq)]
pub enum MdCond {
    #[default]
    None,
    Int(i64),
    Bool(bool),
    Str(String),
}

impl MdCond {
    /// 归一化为 md `switch.fields` 的键字符串。
    pub fn as_key(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Int(v) => v.to_string(),
            Self::Bool(v) => v.to_string(),
            Self::Str(v) => v.clone(),
        }
    }

    /// 归一化为数组/字节缓冲的长度。
    pub fn as_usize(&self) -> usize {
        match self {
            Self::Int(v) if *v >= 0 => *v as usize,
            _ => 0,
        }
    }
}

macro_rules! md_cond_from_ref {
    ($($ty:ty => $variant:ident),* $(,)?) => {
        $(impl From<&$ty> for MdCond {
            fn from(v: &$ty) -> Self {
                Self::$variant(i64::from(*v))
            }
        })*
    };
}
md_cond_from_ref! {
    i8 => Int, u8 => Int, i16 => Int, u16 => Int, i32 => Int, u32 => Int, i64 => Int,
}
impl From<&u64> for MdCond {
    fn from(v: &u64) -> Self {
        Self::Int(*v as i64)
    }
}
impl From<&VarInt> for MdCond {
    fn from(v: &VarInt) -> Self {
        Self::Int(i64::from(v.0))
    }
}
impl From<&VarLong> for MdCond {
    fn from(v: &VarLong) -> Self {
        Self::Int(v.0)
    }
}
impl From<&bool> for MdCond {
    fn from(v: &bool) -> Self {
        Self::Bool(*v)
    }
}
impl From<&String> for MdCond {
    fn from(v: &String) -> Self {
        Self::Str(v.clone())
    }
}

/// 按帧栈索引的条件环境：每层对应一个 md `container` 的字段集合，
/// `compareTo` 支持同层字段名（`mode`）及 `../field` 逐级向上引用。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MdCondEnv(pub Vec<BTreeMap<String, MdCond>>);

impl MdCondEnv {
    pub fn push(&self) -> Self {
        let mut frames = self.0.clone();
        frames.push(BTreeMap::new());
        Self(frames)
    }

    pub fn with(&self, key: &str, cond: MdCond) -> Self {
        let mut frames = self.0.clone();
        if frames.is_empty() {
            frames.push(BTreeMap::new());
        }
        frames.last_mut().unwrap().insert(key.to_string(), cond);
        Self(frames)
    }

    pub fn get(&self, path: &str) -> MdCond {
        let mut up = 0;
        let mut rest = path;
        while let Some(tail) = rest.strip_prefix("../") {
            up += 1;
            rest = tail;
        }
        let idx = self.0.len().saturating_sub(1 + up);
        if let Some(c) = self.0.get(idx).and_then(|frame| frame.get(rest)) {
            return c.clone();
        }
        // 同层未找到且无 `..` 时向外层逐级查找。
        if up == 0 {
            for frame in self.0.iter().rev() {
                if let Some(c) = frame.get(rest) {
                    return c.clone();
                }
            }
        }
        MdCond::None
    }
}

/// 带条件上下文的 md 生成类型编解码接口。
pub trait MdCodecCtx: Sized + Default {
    fn serialize_ctx(&self, w: &mut PacketWriter, ctx: &MdCondEnv) -> Result<(), PacketError>;
    fn deserialize_ctx(&mut self, r: &mut PacketReader, ctx: &MdCondEnv) -> Result<(), PacketError>;
}

impl<T: PacketCodec> MdCodecCtx for T {
    fn serialize_ctx(&self, w: &mut PacketWriter, _ctx: &MdCondEnv) -> Result<(), PacketError> {
        self.serialize(w)
    }
    fn deserialize_ctx(&mut self, r: &mut PacketReader, _ctx: &MdCondEnv) -> Result<(), PacketError> {
        self.deserialize(r)
    }
}

/// 元素需要条件上下文的数组（`switch` 分支内的嵌套数组使用）。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MdCtxVec<T>(pub Vec<T>);

impl<T: MdCodecCtx> MdCodecCtx for MdCtxVec<T> {
    fn serialize_ctx(&self, w: &mut PacketWriter, ctx: &MdCondEnv) -> Result<(), PacketError> {
        VarInt(self.0.len() as i32).serialize(w)?;
        for item in &self.0 {
            item.serialize_ctx(w, ctx)?;
        }
        Ok(())
    }
    fn deserialize_ctx(&mut self, r: &mut PacketReader, ctx: &MdCondEnv) -> Result<(), PacketError> {
        let mut count = VarInt::default();
        count.deserialize(r)?;
        if count.0 < 0 {
            return Err(PacketError::NegativeLength {
                name: "md ctx vec",
                value: count.0,
            });
        }
        self.0.clear();
        for _ in 0..count.0 {
            let mut item = T::default();
            item.deserialize_ctx(r, ctx)?;
            self.0.push(item);
        }
        Ok(())
    }
}

/// 内部值需要条件上下文的 `Option`（`switch` 分支内的嵌套 Option 使用）。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MdCtxOption<T>(pub Option<T>);

impl<T: MdCodecCtx> MdCodecCtx for MdCtxOption<T> {
    fn serialize_ctx(&self, w: &mut PacketWriter, ctx: &MdCondEnv) -> Result<(), PacketError> {
        match &self.0 {
            Some(v) => {
                true.serialize(w)?;
                v.serialize_ctx(w, ctx)
            }
            None => false.serialize(w),
        }
    }
    fn deserialize_ctx(&mut self, r: &mut PacketReader, ctx: &MdCondEnv) -> Result<(), PacketError> {
        let mut present = false;
        present.deserialize(r)?;
        if present {
            let mut v = T::default();
            v.deserialize_ctx(r, ctx)?;
            self.0 = Some(v);
        } else {
            self.0 = None;
        }
        Ok(())
    }
}
