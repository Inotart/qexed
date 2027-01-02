//! Errors produced by the strict 779 entity packet codec and hook registry.

use qexed_packet::error::PacketError;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum HookError {
    #[error("invalid hook JSON: {0}")]
    InvalidJson(String),

    #[error("invalid entity type id {0}")]
    InvalidEntityTypeId(i32),

    #[error("invalid metadata slot {0}")]
    InvalidSlot(u8),

    #[error("invalid serializer id {0}")]
    InvalidSerializerId(i32),

    #[error("duplicate metadata slot {0}")]
    DuplicateSlot(u8),

    #[error("slot {slot} initial value serializer {found} differs from declared {expected}")]
    SerializerMismatch { slot: u8, expected: u8, found: u8 },

    #[error("invalid initial value for slot {slot}: {reason}")]
    InvalidInitialValue { slot: u8, reason: String },

    #[error("hook {0} is not registered")]
    NotRegistered(String),

    #[error("empty hook definitions")]
    EmptyDefinitions,
}

#[derive(Debug, Error)]
pub enum EntityPacketError {
    #[error(transparent)]
    Packet(#[from] PacketError),

    #[error("trailing bytes: {extra}")]
    TrailingBytes { extra: usize },

    #[error("invalid entity type id {0}")]
    InvalidEntityTypeId(i32),

    #[error("invalid serializer id {0}")]
    InvalidSerializerId(i32),

    #[error("invalid enum value {value} for serializer {serializer}")]
    InvalidEnumValue { serializer: u8, value: i32 },

    #[error("invalid metadata slot {0}")]
    InvalidSlot(u8),

    #[error("invalid interaction hand {0}")]
    InvalidHand(i32),

    #[error("invalid relative flags 0x{0:08X}")]
    InvalidRelativeFlags(u32),

    #[error("invalid LpVec3 scale {0}")]
    InvalidLpVec3Scale(i64),

    #[error("invalid LpVec3 packed component {0}")]
    InvalidLpVec3Packed(u16),

    #[error("unsupported strict decoder for serializer value id {0}")]
    UnsupportedSerializerValue(u8),

    #[error(transparent)]
    Hook(#[from] HookError),
}
