//! Pure-function 779 (26.4.1) entity packet codecs.
//!
//! Layouts are generated from `joined-26.4.1.jar` bytecode into
//! [`crate::generated::packets`]; serializer IDs and value encodings come from
//! [`crate::generated::serializers`]. All primitives delegate to
//! `qexed_packet::{PacketReader, PacketWriter, net_types::{VarInt, VarLong}}`
//! (big-endian fixed-width values, LEB128 VarInt/VarLong, protocol UTF-8 strings).
//!
//! Decoders are strict: truncated payloads, trailing bytes, illegal UTF-8,
//! out-of-range entity/serializer/hand/relative IDs and invalid quantization
//! parameters are rejected instead of silently coerced.

use bytes::Buf as _;
use qexed_packet::{
    PacketCodec as _, PacketReader, PacketWriter,
    error::PacketError,
    net_types::{VarInt, VarLong},
};

use crate::{
    error::EntityPacketError,
    generated::{
        ENTITY_TYPE_COUNT, SERIALIZERS,
        packets::{
            ADD_ENTITY_PACKET_FIELD_COUNT, INTERACT_PACKET_FIELD_COUNT,
            REMOVE_ENTITIES_PACKET_FIELD_COUNT, SET_ENTITY_DATA_PACKET_FIELD_COUNT,
            SET_ENTITY_MOTION_PACKET_FIELD_COUNT, TELEPORT_ENTITY_PACKET_FIELD_COUNT,
        },
    },
    hook::EntityPacketHookRegistry,
};

pub const METADATA_EOF: u8 = 0xFF;
pub const MAX_METADATA_SLOT: u8 = 254;
pub const MAX_RELATIVE_FLAGS: u32 = 0x1FF;

// LpVec3 constants from `net.minecraft.network.LpVec3` (26.4.1).
const LP_DATA_MASK: u64 = 0x7FFF;
const LP_MAX_QUANTIZED_VALUE: f64 = 32766.0;
const LP_ABS_MAX_VALUE: f64 = 17_179_869_183.0; // 1.7179869183E10
const LP_ABS_MIN_VALUE: f64 = 3.051944088384301E-5;
const LP_CONTINUATION_FLAG: u8 = 0x04;

fn read_varint(r: &mut PacketReader<'_>) -> Result<i32, EntityPacketError> {
    Ok(r.deserialize::<VarInt>()?.0)
}

fn write_varint(w: &mut PacketWriter<'_>, value: i32) -> Result<(), EntityPacketError> {
    VarInt(value).serialize(w)?;
    Ok(())
}

fn read_varlong(r: &mut PacketReader<'_>) -> Result<i64, EntityPacketError> {
    Ok(r.deserialize::<VarLong>()?.0)
}

fn write_varlong(w: &mut PacketWriter<'_>, value: i64) -> Result<(), EntityPacketError> {
    VarLong(value).serialize(w)?;
    Ok(())
}

fn read_u8(r: &mut PacketReader<'_>) -> Result<u8, EntityPacketError> {
    Ok(r.deserialize::<u8>()?)
}

fn write_u8(w: &mut PacketWriter<'_>, value: u8) -> Result<(), EntityPacketError> {
    value.serialize(w)?;
    Ok(())
}

fn ensure_eof(r: &PacketReader<'_>) -> Result<(), EntityPacketError> {
    if r.buf.has_remaining() {
        Err(EntityPacketError::TrailingBytes {
            extra: r.buf.remaining(),
        })
    } else {
        Ok(())
    }
}

/// Canonical zero `LpVec3`: encoded as a single `0x00` byte.
pub fn zero_lp_vec3() -> LpVec3 {
    LpVec3::default()
}

/// Quantized `Vec3.LP_STREAM_CODEC` / `net.minecraft.network.LpVec3` value.
///
/// Storing the exact wire quantization (`scale` + three 15-bit packed values)
/// makes encode → decode → encode byte-identical, unlike a raw `f64` triple.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LpVec3 {
    /// `ceilLong(absMax(x, y, z))`; `0` denotes the canonical zero vector.
    pub scale: i64,
    /// Packed 15-bit components in `[0, 32766]`, order `(x, y, z)`.
    pub packed: [u16; 3],
}

impl LpVec3 {
    /// Quantize doubles using the exact `LpVec3.write` arithmetic.
    pub fn from_doubles(x: f64, y: f64, z: f64) -> Self {
        let sanitize = |v: f64| -> f64 {
            if v.is_nan() {
                0.0
            } else {
                v.clamp(-LP_ABS_MAX_VALUE, LP_ABS_MAX_VALUE)
            }
        };
        let (x, y, z) = (sanitize(x), sanitize(y), sanitize(z));
        let max = x.abs().max(y.abs()).max(z.abs());
        if max < LP_ABS_MIN_VALUE {
            return Self::default();
        }
        let scale = max.ceil() as i64;
        let pack = |v: f64| -> u16 {
            let q = ((v / scale as f64 * 0.5 + 0.5) * LP_MAX_QUANTIZED_VALUE).round() as i64;
            q.clamp(0, LP_MAX_QUANTIZED_VALUE as i64) as u16
        };
        Self {
            scale,
            packed: [pack(x), pack(y), pack(z)],
        }
    }

    /// Reconstruct doubles using `LpVec3.unpack` arithmetic.
    pub fn to_doubles(self) -> (f64, f64, f64) {
        if self.scale == 0 {
            return (0.0, 0.0, 0.0);
        }
        let unpack = |p: u16| -> f64 {
            (p.min(LP_MAX_QUANTIZED_VALUE as u16) as f64 * 2.0 / LP_MAX_QUANTIZED_VALUE) - 1.0
        };
        let scale = self.scale as f64;
        (
            unpack(self.packed[0]) * scale,
            unpack(self.packed[1]) * scale,
            unpack(self.packed[2]) * scale,
        )
    }

    pub fn validate(self) -> Result<(), EntityPacketError> {
        if self.scale < 0 || self.scale > LP_ABS_MAX_VALUE as i64 {
            return Err(EntityPacketError::InvalidLpVec3Scale(self.scale));
        }
        if self.scale == 0 && self.packed != [0; 3] {
            return Err(EntityPacketError::InvalidLpVec3Scale(0));
        }
        for &p in &self.packed {
            if p as f64 > LP_MAX_QUANTIZED_VALUE {
                return Err(EntityPacketError::InvalidLpVec3Packed(p));
            }
        }
        Ok(())
    }
}

fn encode_lp_vec3(w: &mut PacketWriter<'_>, v: LpVec3) -> Result<(), EntityPacketError> {
    v.validate()?;
    if v.scale == 0 {
        return write_u8(w, 0);
    }
    let has_continuation = (v.scale & 3) != v.scale;
    let header = ((v.scale & 3) as u8)
        | if has_continuation { LP_CONTINUATION_FLAG } else { 0 };
    let bits = u64::from(header)
        | (u64::from(v.packed[0]) << 3)
        | (u64::from(v.packed[1]) << 18)
        | (u64::from(v.packed[2]) << 33);
    write_u8(w, bits as u8)?;
    write_u8(w, (bits >> 8) as u8)?;
    // Java `writeInt((int)(bits >> 16))` is big-endian on FriendlyByteBuf.
    w.buf.put_u32((bits >> 16) as u32);
    if has_continuation {
        write_varint(w, (v.scale >> 2) as i32)?;
    }
    Ok(())
}

fn decode_lp_vec3(r: &mut PacketReader<'_>) -> Result<LpVec3, EntityPacketError> {
    let first = read_u8(r)?;
    if first == 0 {
        return Ok(LpVec3::default());
    }
    r.ensure_remaining(5)?;
    let second = read_u8(r)?;
    let tail = r.deserialize::<u32>()?;
    let bits = (u64::from(tail) << 16) | (u64::from(second) << 8) | u64::from(first);

    let mut scale = i64::from(first & 3);
    if first & LP_CONTINUATION_FLAG != 0 {
        let ext = read_varint(r)?;
        if ext < 0 {
            return Err(EntityPacketError::InvalidLpVec3Scale(ext as i64));
        }
        scale |= (i64::from(ext as u32) & 0xFFFF_FFFF) << 2;
    }
    if scale <= 0 || scale > LP_ABS_MAX_VALUE as i64 {
        return Err(EntityPacketError::InvalidLpVec3Scale(scale));
    }
    let packed = [
        ((bits >> 3) & LP_DATA_MASK) as u16,
        ((bits >> 18) & LP_DATA_MASK) as u16,
        ((bits >> 33) & LP_DATA_MASK) as u16,
    ];
    let value = LpVec3 { scale, packed };
    value.validate()?;
    Ok(value)
}

/// 3 × f64 big-endian position/delta used by `PositionMoveRotation` and `Vec3.STREAM_CODEC`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Vec3f64 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3f64 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

fn encode_vec3_f64(w: &mut PacketWriter<'_>, v: Vec3f64) -> Result<(), EntityPacketError> {
    v.x.serialize(w)?;
    v.y.serialize(w)?;
    v.z.serialize(w)?;
    Ok(())
}

fn decode_vec3_f64(r: &mut PacketReader<'_>) -> Result<Vec3f64, EntityPacketError> {
    Ok(Vec3f64 {
        x: r.deserialize::<f64>()?,
        y: r.deserialize::<f64>()?,
        z: r.deserialize::<f64>()?,
    })
}

/// `minecraft:add_entity` — `ClientboundAddEntityPacket` (11 fields).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct AddEntityPacket {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub entity_type_id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub movement: LpVec3,
    pub x_rot: u8,
    pub y_rot: u8,
    pub y_head_rot: u8,
    pub data: i32,
}

/// `minecraft:set_entity_data` — `ClientboundSetEntityDataPacket` (2 fields).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SetEntityDataPacket {
    pub entity_id: i32,
    pub packed_items: Vec<MetadataEntry>,
}

/// `minecraft:remove_entities` — `ClientboundRemoveEntitiesPacket` (1 field).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct RemoveEntitiesPacket {
    pub entity_ids: Vec<i32>,
}

/// `minecraft:teleport_entity` — `ClientboundTeleportEntityPacket` (7 fields).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TeleportEntityPacket {
    pub entity_id: i32,
    pub position: Vec3f64,
    pub delta_movement: Vec3f64,
    pub y_rot: f32,
    pub x_rot: f32,
    pub relatives: u32,
    pub on_ground: bool,
}

/// `minecraft:set_entity_motion` — `ClientboundSetEntityMotionPacket` (2 fields).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SetEntityMotionPacket {
    pub entity_id: i32,
    pub movement: LpVec3,
}

/// `minecraft:interact` — `ServerboundInteractPacket` (4 fields).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct InteractPacket {
    pub entity_id: i32,
    /// `InteractionHand` ordinal: 0 = MAIN_HAND, 1 = OFF_HAND.
    pub hand: u8,
    pub location: LpVec3,
    pub using_secondary_action: bool,
}

/// Validate an entity type ID against the 163 built-in registry IDs, or against
/// built-ins + hook registrations when `hooks` is provided.
pub fn validate_entity_type_id(
    entity_type_id: i32,
    hooks: Option<&EntityPacketHookRegistry>,
) -> Result<(), EntityPacketError> {
    if entity_type_id < 0 {
        return Err(EntityPacketError::InvalidEntityTypeId(entity_type_id));
    }
    let builtin = entity_type_id < ENTITY_TYPE_COUNT as i32;
    if builtin || hooks.is_some_and(|h| h.is_registered(entity_type_id)) {
        Ok(())
    } else {
        Err(EntityPacketError::InvalidEntityTypeId(entity_type_id))
    }
}

/// Typed value of an entity metadata entry. Serializer ID lives on
/// [`MetadataEntry::serializer`] so shared encodings (`EnumVarint`,
/// `RegistryHolder`, `Raw`) can represent every one of the 44 vanilla IDs.
#[derive(Clone, PartialEq, Debug)]
pub enum MetadataValue {
    Byte(i8),                                   // 0 BYTE
    Int(i32),                                   // 1 INT
    Long(i64),                                  // 2 LONG
    Float(f32),                                 // 3 FLOAT
    String(String),                             // 4 STRING
    Component(String),                          // 5 COMPONENT
    OptionalComponent(Option<String>),          // 6 OPTIONAL_COMPONENT
    Boolean(bool),                              // 8 BOOLEAN
    Rotations(f32, f32, f32),                   // 9 ROTATIONS
    BlockPos(i64),                              // 10 BLOCK_POS
    OptionalBlockPos(Option<i64>),              // 11 OPTIONAL_BLOCK_POS
    OptionalLivingEntityReference(Option<i32>), // 13 OPTIONAL_LIVING_ENTITY_REFERENCE
    BlockState(i32),                            // 14 BLOCK_STATE
    OptionalBlockState(Option<i32>),            // 15 OPTIONAL_BLOCK_STATE
    VillagerData { villager_type: i32, profession: i32, level: i32 }, // 18
    OptionalUnsignedInt(Option<u32>),           // 19 OPTIONAL_UNSIGNED_INT
    RegistryHolder(i32),                        // 21..=32, 34
    OptionalGlobalPos(Option<(String, i64)>),   // 33 OPTIONAL_GLOBAL_POS
    EnumVarint(u8),                             // 12, 20, 35..=38, 42, 43
    Vector3(f32, f32, f32),                     // 39 VECTOR3
    Quaternion(f32, f32, f32, f32),             // 40 QUATERNION
    /// Exact value bytes for registry-dependent codecs (`ITEM_STACK`, `PARTICLE`,
    /// `PARTICLES`, `RESOLVABLE_PROFILE`) supplied by a registry-aware caller.
    Raw { bytes: Vec<u8> },
}

impl MetadataValue {
    /// Canonical serializer ID for unambiguous variants; `None` when the
    /// serializer ID must be taken from [`MetadataEntry::serializer`].
    pub const fn unique_serializer_id(&self) -> Option<u8> {
        match self {
            Self::Byte(_) => Some(0),
            Self::Int(_) => Some(1),
            Self::Long(_) => Some(2),
            Self::Float(_) => Some(3),
            Self::String(_) => Some(4),
            Self::Component(_) => Some(5),
            Self::OptionalComponent(_) => Some(6),
            Self::Boolean(_) => Some(8),
            Self::Rotations(_, _, _) => Some(9),
            Self::BlockPos(_) => Some(10),
            Self::OptionalBlockPos(_) => Some(11),
            Self::OptionalLivingEntityReference(_) => Some(13),
            Self::BlockState(_) => Some(14),
            Self::OptionalBlockState(_) => Some(15),
            Self::VillagerData { .. } => Some(18),
            Self::OptionalUnsignedInt(_) => Some(19),
            Self::OptionalGlobalPos(_) => Some(33),
            Self::Vector3(_, _, _) => Some(39),
            Self::Quaternion(_, _, _, _) => Some(40),
            Self::RegistryHolder(_) | Self::EnumVarint(_) | Self::Raw { .. } => None,
        }
    }

    /// Check that this value's encoding agrees with the generated serializer table.
    pub fn matches_encoding(&self, encoding: &str) -> bool {
        match self {
            Self::Byte(_) => encoding == "i8",
            Self::Int(_) => encoding == "varint",
            Self::Long(_) => encoding == "varlong",
            Self::Float(_) => encoding == "f32_be",
            Self::String(_) => encoding == "string_utf8",
            Self::Component(_) => encoding == "component_json",
            Self::OptionalComponent(_) => encoding == "optional_component_json",
            Self::Boolean(_) => encoding == "bool",
            Self::Rotations(_, _, _) => encoding == "rotations",
            Self::BlockPos(_) => encoding == "packed_block_pos_i64_be",
            Self::OptionalBlockPos(_) => encoding == "optional_block_pos",
            Self::OptionalLivingEntityReference(_) => encoding == "optional_entity_reference_varint",
            Self::BlockState(_) => encoding == "registry_varint",
            Self::OptionalBlockState(_) => encoding == "optional_block_state_varint",
            Self::VillagerData { .. } => encoding == "villager_data",
            Self::OptionalUnsignedInt(_) => encoding == "optional_unsigned_int_varint",
            Self::OptionalGlobalPos(_) => encoding == "optional_global_pos",
            Self::Vector3(_, _, _) => encoding == "vec3_f32_be",
            Self::Quaternion(_, _, _, _) => encoding == "quat_f32_be",
            Self::RegistryHolder(_) => encoding == "holder_registry_varint",
            Self::EnumVarint(_) => encoding == "enum_varint",
            Self::Raw { .. } => matches!(
                encoding,
                "item_stack" | "particle" | "particles" | "resolvable_profile"
            ),
        }
    }
}

/// One `(slot, serializer, value)` triple inside `ClientboundSetEntityDataPacket`.
#[derive(Clone, PartialEq, Debug)]
pub struct MetadataEntry {
    pub slot: u8,
    pub serializer: u8,
    pub value: MetadataValue,
}

impl MetadataEntry {
    pub fn new(slot: u8, serializer: u8, value: MetadataValue) -> Self {
        Self { slot, serializer, value }
    }

    pub fn validate(&self) -> Result<(), EntityPacketError> {
        if self.slot > MAX_METADATA_SLOT {
            return Err(EntityPacketError::InvalidSlot(self.slot));
        }
        let Some(def) = SERIALIZERS.get(usize::from(self.serializer)) else {
            return Err(EntityPacketError::InvalidSerializerId(i32::from(self.serializer)));
        };
        if let Some(unique) = self.value.unique_serializer_id()
            && unique != self.serializer
        {
            return Err(EntityPacketError::InvalidSerializerId(i32::from(self.serializer)));
        }
        if !self.value.matches_encoding(def.value_encoding) {
            return Err(EntityPacketError::InvalidSerializerId(i32::from(self.serializer)));
        }
        Ok(())
    }
}

fn encode_metadata_value(
    w: &mut PacketWriter<'_>,
    serializer: u8,
    value: &MetadataValue,
) -> Result<(), EntityPacketError> {
    match value {
        MetadataValue::Byte(v) => v.serialize(w)?,
        MetadataValue::Int(v) => write_varint(w, *v)?,
        MetadataValue::Long(v) => write_varlong(w, *v)?,
        MetadataValue::Float(v) => v.serialize(w)?,
        MetadataValue::String(v) | MetadataValue::Component(v) => v.serialize(w)?,
        MetadataValue::OptionalComponent(v) => v.serialize(w)?,
        MetadataValue::Boolean(v) => v.serialize(w)?,
        MetadataValue::Rotations(x, y, z) | MetadataValue::Vector3(x, y, z) => {
            x.serialize(w)?;
            y.serialize(w)?;
            z.serialize(w)?;
        }
        MetadataValue::BlockPos(v) => v.serialize(w)?,
        MetadataValue::OptionalBlockPos(v) => v.serialize(w)?,
        MetadataValue::OptionalLivingEntityReference(v) => match v {
            Some(id) => {
                true.serialize(w)?;
                write_varint(w, *id)?;
            }
            None => false.serialize(w)?,
        },
        MetadataValue::BlockState(v) => write_varint(w, *v)?,
        MetadataValue::OptionalBlockState(v) => match v {
            Some(state) => {
                if *state <= 0 {
                    return Err(EntityPacketError::InvalidEnumValue {
                        serializer,
                        value: *state,
                    });
                }
                write_varint(w, *state)?;
            }
            None => write_varint(w, 0)?,
        },
        MetadataValue::VillagerData { villager_type, profession, level } => {
            write_varint(w, *villager_type)?;
            write_varint(w, *profession)?;
            write_varint(w, *level)?;
        }
        MetadataValue::OptionalUnsignedInt(v) => match v {
            Some(value) => {
                let encoded = i64::from(*value) + 1;
                if encoded > i64::from(i32::MAX) {
                    return Err(EntityPacketError::InvalidEnumValue {
                        serializer,
                        value: encoded as i32,
                    });
                }
                write_varint(w, encoded as i32)?;
            }
            None => write_varint(w, 0)?,
        },
        MetadataValue::RegistryHolder(v) => write_varint(w, *v)?,
        MetadataValue::OptionalGlobalPos(v) => match v {
            Some((dimension, pos)) => {
                true.serialize(w)?;
                dimension.serialize(w)?;
                pos.serialize(w)?;
            }
            None => false.serialize(w)?,
        },
        MetadataValue::EnumVarint(v) => write_varint(w, i32::from(*v))?,
        MetadataValue::Quaternion(x, y, z, wv) => {
            x.serialize(w)?;
            y.serialize(w)?;
            z.serialize(w)?;
            wv.serialize(w)?;
        }
        MetadataValue::Raw { bytes } => w.buf.put_slice(bytes),
    }
    Ok(())
}

/// Encode one metadata entry (without the `0xFF` terminator).
pub fn encode_metadata_entry(
    w: &mut PacketWriter<'_>,
    entry: &MetadataEntry,
) -> Result<(), EntityPacketError> {
    entry.validate()?;
    write_u8(w, entry.slot)?;
    write_varint(w, i32::from(entry.serializer))?;
    encode_metadata_value(w, entry.serializer, &entry.value)
}

/// Decode one metadata entry. Raw registry-dependent codecs are rejected
/// strictly with [`EntityPacketError::UnsupportedSerializerValue`].
pub fn decode_metadata_entry(r: &mut PacketReader<'_>) -> Result<MetadataEntry, EntityPacketError> {
    let slot = read_u8(r)?;
    if slot == METADATA_EOF {
        return Err(EntityPacketError::InvalidSlot(slot));
    }
    let serializer_i32 = read_varint(r)?;
    let Some(def) = SERIALIZERS.get(usize::try_from(serializer_i32).unwrap_or(usize::MAX)) else {
        return Err(EntityPacketError::InvalidSerializerId(serializer_i32));
    };
    let value = decode_metadata_value(r, def.id, def.value_encoding)?;
    Ok(MetadataEntry::new(slot, def.id, value))
}

/// Encode metadata entries plus the terminating `0xFF` marker.
pub fn encode_metadata_entries(entries: &[MetadataEntry]) -> Result<Vec<u8>, EntityPacketError> {
    let mut out = Vec::new();
    {
        let mut w = PacketWriter::new(&mut out);
        for entry in entries {
            encode_metadata_entry(&mut w, entry)?;
        }
        write_u8(&mut w, METADATA_EOF)?;
    }
    Ok(out)
}

/// Decode metadata entries up to `0xFF`; rejects truncation and illegal values.
pub fn decode_metadata_entries(bytes: &[u8]) -> Result<Vec<MetadataEntry>, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let mut entries = Vec::new();
    loop {
        let slot = read_u8(&mut r)?;
        if slot == METADATA_EOF {
            break;
        }
        let serializer = read_varint(&mut r)?;
        let Some(def) = SERIALIZERS.get(usize::try_from(serializer).unwrap_or(usize::MAX)) else {
            return Err(EntityPacketError::InvalidSerializerId(serializer));
        };
        let value = decode_metadata_value(&mut r, def.id, def.value_encoding)?;
        entries.push(MetadataEntry::new(slot, def.id, value));
    }
    ensure_eof(&r)?;
    Ok(entries)
}

fn decode_metadata_value(
    r: &mut PacketReader<'_>,
    serializer: u8,
    encoding: &str,
) -> Result<MetadataValue, EntityPacketError> {
    let value = match encoding {
        "i8" => MetadataValue::Byte(r.deserialize::<i8>()?),
        "varint" => MetadataValue::Int(read_varint(r)?),
        "varlong" => MetadataValue::Long(read_varlong(r)?),
        "f32_be" => MetadataValue::Float(r.deserialize::<f32>()?),
        "string_utf8" => MetadataValue::String(r.deserialize::<String>()?),
        "component_json" => MetadataValue::Component(r.deserialize::<String>()?),
        "optional_component_json" => {
            MetadataValue::OptionalComponent(r.deserialize::<Option<String>>()?)
        }
        "bool" => MetadataValue::Boolean(r.deserialize::<bool>()?),
        "rotations" => MetadataValue::Rotations(
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
        ),
        "packed_block_pos_i64_be" => MetadataValue::BlockPos(r.deserialize::<i64>()?),
        "optional_block_pos" => MetadataValue::OptionalBlockPos(r.deserialize::<Option<i64>>()?),
        "optional_entity_reference_varint" => {
            let present = r.deserialize::<bool>()?;
            MetadataValue::OptionalLivingEntityReference(
                present.then(|| read_varint(r)).transpose()?,
            )
        }
        "registry_varint" => MetadataValue::BlockState(read_varint(r)?),
        "optional_block_state_varint" => {
            let id = read_varint(r)?;
            if id < 0 {
                return Err(EntityPacketError::InvalidEnumValue { serializer, value: id });
            }
            MetadataValue::OptionalBlockState((id != 0).then_some(id))
        }
        "villager_data" => MetadataValue::VillagerData {
            villager_type: read_varint(r)?,
            profession: read_varint(r)?,
            level: read_varint(r)?,
        },
        "optional_unsigned_int_varint" => {
            let encoded = read_varint(r)?;
            if encoded < 0 {
                return Err(EntityPacketError::InvalidEnumValue { serializer, value: encoded });
            }
            MetadataValue::OptionalUnsignedInt((encoded != 0).then(|| (encoded - 1) as u32))
        }
        "holder_registry_varint" => MetadataValue::RegistryHolder(read_varint(r)?),
        "optional_global_pos" => {
            let present = r.deserialize::<bool>()?;
            let value = if present {
                let dimension = r.deserialize::<String>()?;
                let pos = r.deserialize::<i64>()?;
                Some((dimension, pos))
            } else {
                None
            };
            MetadataValue::OptionalGlobalPos(value)
        }
        "enum_varint" => {
            let value = read_varint(r)?;
            if !(0..=15).contains(&value) {
                return Err(EntityPacketError::InvalidEnumValue { serializer, value });
            }
            MetadataValue::EnumVarint(value as u8)
        }
        "vec3_f32_be" => MetadataValue::Vector3(
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
        ),
        "quat_f32_be" => MetadataValue::Quaternion(
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
            r.deserialize::<f32>()?,
        ),
        "item_stack" | "particle" | "particles" | "resolvable_profile" => {
            return Err(EntityPacketError::UnsupportedSerializerValue(serializer));
        }
        _ => return Err(EntityPacketError::InvalidSerializerId(i32::from(serializer))),
    };
    Ok(value)
}

/// Encode `minecraft:add_entity`.
pub fn encode_add_entity(packet: &AddEntityPacket) -> Result<Vec<u8>, EntityPacketError> {
    if packet.entity_type_id < 0 {
        return Err(EntityPacketError::InvalidEntityTypeId(packet.entity_type_id));
    }
    let mut out = Vec::with_capacity(48);
    {
        let mut w = PacketWriter::new(&mut out);
        write_varint(&mut w, packet.entity_id)?;
        w.buf.put_slice(&packet.uuid);
        write_varint(&mut w, packet.entity_type_id)?;
        packet.x.serialize(&mut w)?;
        packet.y.serialize(&mut w)?;
        packet.z.serialize(&mut w)?;
        encode_lp_vec3(&mut w, packet.movement)?;
        write_u8(&mut w, packet.x_rot)?;
        write_u8(&mut w, packet.y_rot)?;
        write_u8(&mut w, packet.y_head_rot)?;
        write_varint(&mut w, packet.data)?;
    }
    debug_assert_eq!(ADD_ENTITY_PACKET_FIELD_COUNT, 11);
    Ok(out)
}

/// Strictly decode `minecraft:add_entity` against the 163 built-in entity types.
pub fn decode_add_entity(bytes: &[u8]) -> Result<AddEntityPacket, EntityPacketError> {
    decode_add_entity_inner(bytes, None)
}

/// Strictly decode `minecraft:add_entity`, additionally allowing hook-registered IDs.
pub fn decode_add_entity_with_hooks(
    bytes: &[u8],
    hooks: &EntityPacketHookRegistry,
) -> Result<AddEntityPacket, EntityPacketError> {
    decode_add_entity_inner(bytes, Some(hooks))
}

fn decode_add_entity_inner(
    bytes: &[u8],
    hooks: Option<&EntityPacketHookRegistry>,
) -> Result<AddEntityPacket, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let entity_id = read_varint(&mut r)?;
    r.ensure_remaining(16)?;
    let mut uuid = [0u8; 16];
    r.buf.copy_to_slice(&mut uuid);
    let entity_type_id = read_varint(&mut r)?;
    validate_entity_type_id(entity_type_id, hooks)?;
    let x = r.deserialize::<f64>()?;
    let y = r.deserialize::<f64>()?;
    let z = r.deserialize::<f64>()?;
    let movement = decode_lp_vec3(&mut r)?;
    let x_rot = read_u8(&mut r)?;
    let y_rot = read_u8(&mut r)?;
    let y_head_rot = read_u8(&mut r)?;
    let data = read_varint(&mut r)?;
    ensure_eof(&r)?;
    Ok(AddEntityPacket {
        entity_id,
        uuid,
        entity_type_id,
        x,
        y,
        z,
        movement,
        x_rot,
        y_rot,
        y_head_rot,
        data,
    })
}

/// Encode `minecraft:set_entity_data`.
pub fn encode_set_entity_data(
    packet: &SetEntityDataPacket,
) -> Result<Vec<u8>, EntityPacketError> {
    let mut out = Vec::new();
    {
        let mut w = PacketWriter::new(&mut out);
        write_varint(&mut w, packet.entity_id)?;
        for entry in &packet.packed_items {
            encode_metadata_entry(&mut w, entry)?;
        }
        write_u8(&mut w, METADATA_EOF)?;
    }
    debug_assert_eq!(SET_ENTITY_DATA_PACKET_FIELD_COUNT, 2);
    Ok(out)
}

/// Strictly decode `minecraft:set_entity_data`.
pub fn decode_set_entity_data(bytes: &[u8]) -> Result<SetEntityDataPacket, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let entity_id = read_varint(&mut r)?;
    let packed_items = decode_metadata_entries_inner(&mut r)?;
    ensure_eof(&r)?;
    Ok(SetEntityDataPacket { entity_id, packed_items })
}

fn decode_metadata_entries_inner(
    r: &mut PacketReader<'_>,
) -> Result<Vec<MetadataEntry>, EntityPacketError> {
    let mut entries = Vec::new();
    loop {
        let slot = read_u8(r)?;
        if slot == METADATA_EOF {
            break;
        }
        let serializer = read_varint(r)?;
        let Some(def) = SERIALIZERS.get(usize::try_from(serializer).unwrap_or(usize::MAX)) else {
            return Err(EntityPacketError::InvalidSerializerId(serializer));
        };
        let value = decode_metadata_value(r, def.id, def.value_encoding)?;
        entries.push(MetadataEntry::new(slot, def.id, value));
    }
    Ok(entries)
}

/// Encode `minecraft:remove_entities`.
pub fn encode_remove_entities(
    packet: &RemoveEntitiesPacket,
) -> Result<Vec<u8>, EntityPacketError> {
    let mut out = Vec::new();
    {
        let mut w = PacketWriter::new(&mut out);
        write_varint(&mut w, packet.entity_ids.len() as i32)?;
        for id in &packet.entity_ids {
            write_varint(&mut w, *id)?;
        }
    }
    debug_assert_eq!(REMOVE_ENTITIES_PACKET_FIELD_COUNT, 1);
    Ok(out)
}

/// Strictly decode `minecraft:remove_entities`.
pub fn decode_remove_entities(bytes: &[u8]) -> Result<RemoveEntitiesPacket, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let count = read_varint(&mut r)?;
    if count < 0 {
        return Err(PacketError::NegativeLength {
            name: "entity_ids",
            value: count,
        }
        .into());
    }
    let mut entity_ids = Vec::with_capacity((count as usize).min(r.buf.remaining() / 5 + 1));
    for _ in 0..count {
        entity_ids.push(read_varint(&mut r)?);
    }
    ensure_eof(&r)?;
    Ok(RemoveEntitiesPacket { entity_ids })
}

/// Encode `minecraft:teleport_entity`.
pub fn encode_teleport_entity(
    packet: &TeleportEntityPacket,
) -> Result<Vec<u8>, EntityPacketError> {
    if packet.relatives > MAX_RELATIVE_FLAGS {
        return Err(EntityPacketError::InvalidRelativeFlags(packet.relatives));
    }
    let mut out = Vec::with_capacity(64);
    {
        let mut w = PacketWriter::new(&mut out);
        write_varint(&mut w, packet.entity_id)?;
        encode_vec3_f64(&mut w, packet.position)?;
        encode_vec3_f64(&mut w, packet.delta_movement)?;
        packet.y_rot.serialize(&mut w)?;
        packet.x_rot.serialize(&mut w)?;
        packet.relatives.serialize(&mut w)?;
        packet.on_ground.serialize(&mut w)?;
    }
    debug_assert_eq!(TELEPORT_ENTITY_PACKET_FIELD_COUNT, 7);
    Ok(out)
}

/// Strictly decode `minecraft:teleport_entity`.
pub fn decode_teleport_entity(bytes: &[u8]) -> Result<TeleportEntityPacket, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let entity_id = read_varint(&mut r)?;
    let position = decode_vec3_f64(&mut r)?;
    let delta_movement = decode_vec3_f64(&mut r)?;
    let y_rot = r.deserialize::<f32>()?;
    let x_rot = r.deserialize::<f32>()?;
    let relatives = r.deserialize::<u32>()?;
    if relatives > MAX_RELATIVE_FLAGS {
        return Err(EntityPacketError::InvalidRelativeFlags(relatives));
    }
    let on_ground = r.deserialize::<bool>()?;
    ensure_eof(&r)?;
    Ok(TeleportEntityPacket {
        entity_id,
        position,
        delta_movement,
        y_rot,
        x_rot,
        relatives,
        on_ground,
    })
}

/// Encode `minecraft:set_entity_motion`.
pub fn encode_set_entity_motion(
    packet: &SetEntityMotionPacket,
) -> Result<Vec<u8>, EntityPacketError> {
    let mut out = Vec::new();
    {
        let mut w = PacketWriter::new(&mut out);
        write_varint(&mut w, packet.entity_id)?;
        encode_lp_vec3(&mut w, packet.movement)?;
    }
    debug_assert_eq!(SET_ENTITY_MOTION_PACKET_FIELD_COUNT, 2);
    Ok(out)
}

/// Strictly decode `minecraft:set_entity_motion`.
pub fn decode_set_entity_motion(bytes: &[u8]) -> Result<SetEntityMotionPacket, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let entity_id = read_varint(&mut r)?;
    let movement = decode_lp_vec3(&mut r)?;
    ensure_eof(&r)?;
    Ok(SetEntityMotionPacket { entity_id, movement })
}

/// Encode `minecraft:interact`.
pub fn encode_interact(packet: &InteractPacket) -> Result<Vec<u8>, EntityPacketError> {
    if packet.hand > 1 {
        return Err(EntityPacketError::InvalidHand(i32::from(packet.hand)));
    }
    let mut out = Vec::new();
    {
        let mut w = PacketWriter::new(&mut out);
        write_varint(&mut w, packet.entity_id)?;
        write_varint(&mut w, i32::from(packet.hand))?;
        encode_lp_vec3(&mut w, packet.location)?;
        packet.using_secondary_action.serialize(&mut w)?;
    }
    debug_assert_eq!(INTERACT_PACKET_FIELD_COUNT, 4);
    Ok(out)
}

/// Strictly decode `minecraft:interact`.
pub fn decode_interact(bytes: &[u8]) -> Result<InteractPacket, EntityPacketError> {
    let mut rest = bytes;
    let mut r = PacketReader::new(&mut rest);
    let entity_id = read_varint(&mut r)?;
    let hand = read_varint(&mut r)?;
    if !(0..=1).contains(&hand) {
        return Err(EntityPacketError::InvalidHand(hand));
    }
    let location = decode_lp_vec3(&mut r)?;
    let using_secondary_action = r.deserialize::<bool>()?;
    ensure_eof(&r)?;
    Ok(InteractPacket {
        entity_id,
        hand: hand as u8,
        location,
        using_secondary_action,
    })
}
