//! 由 `tools/gen_codec_tests.py --apply` 生成，请勿手工编辑。
//! 全量数据包编解码字节一致性测试（round-trip）：
//!   serialize → bytes1 → 同布局 Default deserialize → serialize → bytes2 → assert bytes1 == bytes2，
//!   并断言 deserialize 恰好消费完全部字节（remaining == 0）。
//! 每个字段填特征值（非零 / 多字节 / 非 ASCII / 多元素 / Some / 负数），opaque 填非零字节，empty 断言零长度。
//! 覆盖 305 个 (name, stage, direction) 组合的全部 distinct 布局（以版本别名触发）。
#![allow(non_camel_case_types, unused_imports)]

use bytes::{Buf as _, Bytes, BytesMut};
use qexed_nbt::Tag;
use qexed_packet::net_types::{
    AnyNbt, ByteArray, Bitset, Either, GameProfile, LengthPrefixed, OptionalNbt, OptionalVarInt,
    Position, ProfileProperty, RestBuffer, VarInt, VarLong,
};
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};
use qexed_protocol::net_md_generated::*;
use qexed_protocol::net_extra::{
    ChatSignature, ChunkBiomeEntry, CompressedNbt, GameRule, GameRuleById, GameRuleByKey,
    GlobalPos, I8PrefixedVec, KnownPack, LegacyPosition, LegacySignature, LegacyStatEntry,
    LegacyVerifyToken, LowPrecisionVector, MinecartMoveStep, MoveEntityDelta, MoveEntityDelta779,
    OptionalVec3f64, PackedChunkPos, PositionIbi, PositionIsi, PositionPath, PositionPath779,
    PositionStep, RecipeBookSetting, RegistryDataEntry, ReportDetail, ServerLink,
    ShortByteArray, StatEntry, StringMap, SuggestionMatch, SuggestionMatchNbt, TagEntry,
    TagGroup, TestInstanceBlockData, Vec2f, Vec3f, Vec3f64, Vec3i, Vec3i16, Vec3i32, Vec4f,
    VecDeltaStep, WorldClockUpdate, AddEntityObjectData,
};
use uuid::Uuid;

fn encode<T: PacketCodec>(v: &T) -> Vec<u8> {
    let mut buf = BytesMut::new();
    {
        let mut w = PacketWriter::new(&mut buf);
        w.serialize(v).unwrap();
    }
    buf.to_vec()
}

fn decode<T: PacketCodec>(bytes: &[u8]) -> T {
    let mut cur = Bytes::copy_from_slice(bytes);
    let value = {
        let mut r = PacketReader::new(&mut cur);
        r.deserialize::<T>().unwrap()
    };
    assert_eq!(cur.remaining(), 0, "decoder must consume all bytes (left {})", cur.remaining());
    value
}

/// 核心断言：serialize → deserialize → serialize 字节完全一致。
fn assert_roundtrip<T: PacketCodec>(label: &str, v: &T) {
    let b1 = encode(v);
    let decoded: T = decode(&b1);
    let b2 = encode(&decoded);
    assert_eq!(
        b1, b2,
        "{}: decode→encode byte mismatch (wire {} bytes: {:02X?})",
        label,
        b1.len(),
        &b1[..b1.len().min(48)],
    );
}


#[test]
fn coverage_accept_code_of_conduct_configuration_serverbound() {
    // minecraft:accept_code_of_conduct / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::accept_code_of_conduct::accept_code_of_conduct_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", accept_code_of_conduct_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", accept_code_of_conduct_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:accept_code_of_conduct/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_accept_code_of_conduct_configuration_serverbound() {
    // minecraft:accept_code_of_conduct / configuration / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::accept_code_of_conduct::AcceptCodeOfConduct1_21_9ConfigurationServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:accept_code_of_conduct/configuration/serverbound @1.21.9: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:accept_code_of_conduct/configuration/serverbound @1.21.9", &v);
    }
}

#[test]
fn coverage_accept_teleportation_play_serverbound() {
    // minecraft:accept_teleportation / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::accept_teleportation::accept_teleportation_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", accept_teleportation_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", accept_teleportation_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:accept_teleportation/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_accept_teleportation_play_serverbound() {
    // minecraft:accept_teleportation / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::accept_teleportation::AcceptTeleportation1_9_0PlayServerbound;
        let v = P {
            teleport_id: VarInt(300),
        };
        assert_roundtrip("minecraft:accept_teleportation/play/serverbound @1.9.0", &v);
    }
    { // layout #2 @ 26.3.0
        type P = qexed_protocol::packets::accept_teleportation::AcceptTeleportation26_3_0PlayServerbound;
        let v = P {
            teleport_id: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:accept_teleportation/play/serverbound @26.3.0", &v);
    }
}

#[test]
fn coverage_add_entity_play_clientbound() {
    // minecraft:add_entity / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::add_entity::add_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", add_entity_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.9.0",
        "1.14.0",
        "1.19.0",
        "1.21.9",
    ].iter().map(|v| format!("{:?}", add_entity_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:add_entity/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_add_entity_play_clientbound() {
    // minecraft:add_entity / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::add_entity::AddEntity1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_type_i8: -5i8,
            x_i32: -123456i32,
            y_i32: -123456i32,
            z_i32: -123456i32,
            pitch_legacy: -5i8,
            yaw_legacy: -5i8,
            object_data_early: AddEntityObjectData { data: 42, velocity: Some(Vec3i16 { x: -1, y: 2, z: -3 }) },
        };
        assert_roundtrip("minecraft:add_entity/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.9.0
        type P = qexed_protocol::packets::add_entity::AddEntity1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            object_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            entity_type_i8: -5i8,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            pitch_legacy: -5i8,
            yaw_legacy: -5i8,
            object_data_i32: -123456i32,
            velocity_legacy: Vec3i16 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:add_entity/play/clientbound @1.9.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::add_entity::AddEntity1_14_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            object_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            entity_type: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            pitch_legacy: -5i8,
            yaw_legacy: -5i8,
            object_data_i32: -123456i32,
            velocity_legacy: Vec3i16 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:add_entity/play/clientbound @1.14.0", &v);
    }
    { // layout #4 @ 1.19.0
        type P = qexed_protocol::packets::add_entity::AddEntity1_19_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            object_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            entity_type: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            pitch_legacy: -5i8,
            yaw_legacy: -5i8,
            head_pitch_legacy: -5i8,
            object_data_legacy: VarInt(300),
            velocity_legacy: Vec3i16 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:add_entity/play/clientbound @1.19.0", &v);
    }
    { // layout #5 @ 1.21.9
        type P = qexed_protocol::packets::add_entity::AddEntity1_21_9PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            object_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            entity_type: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            velocity: LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]),
            pitch: -5i8,
            yaw: -5i8,
            head_pitch: -5i8,
            object_data: VarInt(300),
        };
        assert_roundtrip("minecraft:add_entity/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_add_entity_motion_play_clientbound() {
    // minecraft:add_entity_motion / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::add_entity_motion::add_entity_motion_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", add_entity_motion_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.4.0",
    ].iter().map(|v| format!("{:?}", add_entity_motion_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:add_entity_motion/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_add_entity_motion_play_clientbound() {
    // minecraft:add_entity_motion / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.4.0
        type P = qexed_protocol::packets::add_entity_motion::AddEntityMotion26_4_0PlayClientbound;
        let v = P {
            id: VarInt(300),
            impulse: LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]),
        };
        assert_roundtrip("minecraft:add_entity_motion/play/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_add_transient_block_play_clientbound() {
    // minecraft:add_transient_block / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::add_transient_block::add_transient_block_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", add_transient_block_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.3.0",
    ].iter().map(|v| format!("{:?}", add_transient_block_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:add_transient_block/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_add_transient_block_play_clientbound() {
    // minecraft:add_transient_block / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.3.0
        type P = qexed_protocol::packets::add_transient_block::AddTransientBlock26_3_0PlayClientbound;
        let v = P {
            pos: Position { x: 100, y: 200, z: 300 },
            block_state: VarInt(300),
        };
        assert_roundtrip("minecraft:add_transient_block/play/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_animate_play_clientbound() {
    // minecraft:animate / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::animate::animate_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", animate_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", animate_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:animate/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_animate_play_clientbound() {
    // minecraft:animate / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::animate::Animate1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            animation: 200u8,
        };
        assert_roundtrip("minecraft:animate/play/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_apply_options_login_clientbound() {
    // minecraft:apply_options / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::apply_options::apply_options_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", apply_options_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.4.0",
    ].iter().map(|v| format!("{:?}", apply_options_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:apply_options/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_apply_options_login_clientbound() {
    // minecraft:apply_options / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.4.0
        type P = qexed_protocol::packets::apply_options::ApplyOptions26_4_0LoginClientbound;
        let v = P {
            options: 200u8,
        };
        assert_roundtrip("minecraft:apply_options/login/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_attack_play_serverbound() {
    // minecraft:attack / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::attack::attack_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", attack_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.1.0",
    ].iter().map(|v| format!("{:?}", attack_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:attack/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_attack_play_serverbound() {
    // minecraft:attack / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.1.0
        type P = qexed_protocol::packets::attack::Attack26_1_0PlayServerbound;
        let v = P {
            entity_id: VarInt(300),
        };
        assert_roundtrip("minecraft:attack/play/serverbound @26.1.0", &v);
    }
}

#[test]
fn coverage_award_stats_play_clientbound() {
    // minecraft:award_stats / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::award_stats::award_stats_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", award_stats_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.13.0",
    ].iter().map(|v| format!("{:?}", award_stats_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:award_stats/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_award_stats_play_clientbound() {
    // minecraft:award_stats / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::award_stats::AwardStats1_7_2PlayClientbound;
        let v = P {
            entries: vec![LegacyStatEntry { name: "minecraft:jump".to_string(), value: VarInt(300) }],
        };
        assert_roundtrip("minecraft:award_stats/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::award_stats::AwardStats1_13_0PlayClientbound;
        let v = P {
            entries: vec![StatEntry { category_id: VarInt(1), statistic_id: VarInt(300), value: VarInt(-7) }],
        };
        assert_roundtrip("minecraft:award_stats/play/clientbound @1.13.0", &v);
    }
}

#[test]
fn coverage_bed_play_clientbound() {
    // minecraft:bed / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::bed::bed_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
    ].iter().map(|v| format!("{:?}", bed_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", bed_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:bed/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_bed_play_clientbound() {
    // minecraft:bed / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::bed::Bed1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            location: PositionIbi { x: 100, y: 64, z: -300 },
        };
        assert_roundtrip("minecraft:bed/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::bed::Bed1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:bed/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_block_changed_ack_play_clientbound() {
    // minecraft:block_changed_ack / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::block_changed_ack::block_changed_ack_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", block_changed_ack_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.4",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", block_changed_ack_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:block_changed_ack/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_block_changed_ack_play_clientbound() {
    // minecraft:block_changed_ack / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.14.4
        type P = qexed_protocol::packets::block_changed_ack::BlockChangedAck1_14_4PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            block: VarInt(300),
            status: VarInt(300),
            successful: true,
        };
        assert_roundtrip("minecraft:block_changed_ack/play/clientbound @1.14.4", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::block_changed_ack::BlockChangedAck1_19_0PlayClientbound;
        let v = P {
            sequence_id: VarInt(300),
        };
        assert_roundtrip("minecraft:block_changed_ack/play/clientbound @1.19.0", &v);
    }
}

#[test]
fn coverage_block_destruction_play_clientbound() {
    // minecraft:block_destruction / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::block_destruction::block_destruction_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", block_destruction_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", block_destruction_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:block_destruction/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_block_destruction_play_clientbound() {
    // minecraft:block_destruction / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::block_destruction::BlockDestruction1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            location: Vec3i32 { x: -1, y: 2, z: -3 },
            destroy_stage: -5i8,
        };
        assert_roundtrip("minecraft:block_destruction/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::block_destruction::BlockDestruction1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            destroy_stage: -5i8,
        };
        assert_roundtrip("minecraft:block_destruction/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::block_destruction::BlockDestruction1_14_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            destroy_stage: -5i8,
        };
        assert_roundtrip("minecraft:block_destruction/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_block_entity_data_play_clientbound() {
    // minecraft:block_entity_data / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::block_entity_data::block_entity_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", block_entity_data_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
        "1.18.0",
    ].iter().map(|v| format!("{:?}", block_entity_data_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:block_entity_data/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_block_entity_data_play_clientbound() {
    // minecraft:block_entity_data / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::block_entity_data::BlockEntityData1_7_2PlayClientbound;
        let v = P {
            location: PositionIsi { x: 100, y: 64, z: -300 },
            action: 200u8,
            nbt_data: CompressedNbt(vec![0x1F, 0x8B, 0x08, 0x00, 0xAA]),
        };
        assert_roundtrip("minecraft:block_entity_data/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::block_entity_data::BlockEntityData1_8_0PlayClientbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            action: 200u8,
            nbt_data: OptionalNbt(Some(Tag::Int(-42))),
        };
        assert_roundtrip("minecraft:block_entity_data/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::block_entity_data::BlockEntityData1_14_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            action: 200u8,
            nbt_data: OptionalNbt(Some(Tag::Int(-42))),
        };
        assert_roundtrip("minecraft:block_entity_data/play/clientbound @1.14.0", &v);
    }
    { // layout #4 @ 1.18.0
        type P = qexed_protocol::packets::block_entity_data::BlockEntityData1_18_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            action: VarInt(300),
            nbt_data: OptionalNbt(Some(Tag::Int(-42))),
        };
        assert_roundtrip("minecraft:block_entity_data/play/clientbound @1.18.0", &v);
    }
}

#[test]
fn coverage_block_entity_tag_query_play_serverbound() {
    // minecraft:block_entity_tag_query / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::block_entity_tag_query::block_entity_tag_query_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", block_entity_tag_query_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", block_entity_tag_query_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:block_entity_tag_query/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_block_entity_tag_query_play_serverbound() {
    // minecraft:block_entity_tag_query / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::block_entity_tag_query::BlockEntityTagQuery1_13_0PlayServerbound;
        let v = P {
            transaction_id: VarInt(300),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:block_entity_tag_query/play/serverbound @1.13.0", &v);
    }
    { // layout #2 @ 1.14.0
        type P = qexed_protocol::packets::block_entity_tag_query::BlockEntityTagQuery1_14_0PlayServerbound;
        let v = P {
            transaction_id: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:block_entity_tag_query/play/serverbound @1.14.0", &v);
    }
}

#[test]
fn coverage_block_event_play_clientbound() {
    // minecraft:block_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::block_event::block_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", block_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", block_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:block_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_block_event_play_clientbound() {
    // minecraft:block_event / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::block_event::BlockEvent1_7_2PlayClientbound;
        let v = P {
            location: PositionIsi { x: 100, y: 64, z: -300 },
            byte1: 200u8,
            byte2: 200u8,
            block_id: VarInt(300),
        };
        assert_roundtrip("minecraft:block_event/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::block_event::BlockEvent1_8_0PlayClientbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            byte1: 200u8,
            byte2: 200u8,
            block_id: VarInt(300),
        };
        assert_roundtrip("minecraft:block_event/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::block_event::BlockEvent1_14_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            byte1: 200u8,
            byte2: 200u8,
            block_id: VarInt(300),
        };
        assert_roundtrip("minecraft:block_event/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_block_update_play_clientbound() {
    // minecraft:block_update / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::block_update::block_update_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", block_update_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", block_update_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:block_update/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_block_update_play_clientbound() {
    // minecraft:block_update / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::block_update::BlockUpdate1_7_2PlayClientbound;
        let v = P {
            location: PositionIbi { x: 100, y: 64, z: -300 },
            type_: VarInt(300),
            metadata: 200u8,
        };
        assert_roundtrip("minecraft:block_update/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::block_update::BlockUpdate1_8_0PlayClientbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            type_: VarInt(300),
        };
        assert_roundtrip("minecraft:block_update/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::block_update::BlockUpdate1_14_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            type_: VarInt(300),
        };
        assert_roundtrip("minecraft:block_update/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_boss_event_play_clientbound() {
    // minecraft:boss_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::boss_event::boss_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", boss_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", boss_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:boss_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_boss_event_play_clientbound() {
    // minecraft:boss_event / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::boss_event::BossEvent1_9_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:boss_event/play/clientbound @1.9.0", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::boss_event::BossEvent1_20_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:boss_event/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_bundle_delimiter_play_clientbound() {
    // minecraft:bundle_delimiter / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::bundle_delimiter::bundle_delimiter_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", bundle_delimiter_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.4",
    ].iter().map(|v| format!("{:?}", bundle_delimiter_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:bundle_delimiter/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_bundle_delimiter_play_clientbound() {
    // minecraft:bundle_delimiter / play / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.19.4
        type P = qexed_protocol::packets::bundle_delimiter::BundleDelimiter1_19_4PlayClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:bundle_delimiter/play/clientbound @1.19.4: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:bundle_delimiter/play/clientbound @1.19.4", &v);
    }
}

#[test]
fn coverage_bundle_item_selected_play_serverbound() {
    // minecraft:bundle_item_selected / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::bundle_item_selected::bundle_item_selected_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", bundle_item_selected_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
    ].iter().map(|v| format!("{:?}", bundle_item_selected_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:bundle_item_selected/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_bundle_item_selected_play_serverbound() {
    // minecraft:bundle_item_selected / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::bundle_item_selected::BundleItemSelected1_21_2PlayServerbound;
        let v = P {
            slot_id: VarInt(300),
            selected_item_index: VarInt(300),
        };
        assert_roundtrip("minecraft:bundle_item_selected/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_change_difficulty_play_clientbound() {
    // minecraft:change_difficulty / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::change_difficulty::change_difficulty_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", change_difficulty_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.14.0",
        "1.21.6",
    ].iter().map(|v| format!("{:?}", change_difficulty_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:change_difficulty/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_change_difficulty_play_clientbound() {
    // minecraft:change_difficulty / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::change_difficulty::ChangeDifficultyPlayClientbound1_8_0PlayClientbound;
        let v = P {
            difficulty: 200u8,
        };
        assert_roundtrip("minecraft:change_difficulty/play/clientbound @1.8.0", &v);
    }
    { // layout #2 @ 1.14.0
        type P = qexed_protocol::packets::change_difficulty::ChangeDifficultyPlayClientbound1_14_0PlayClientbound;
        let v = P {
            difficulty: 200u8,
            difficulty_locked: true,
        };
        assert_roundtrip("minecraft:change_difficulty/play/clientbound @1.14.0", &v);
    }
    { // layout #3 @ 1.21.6
        type P = qexed_protocol::packets::change_difficulty::ChangeDifficultyPlayClientbound1_21_6PlayClientbound;
        let v = P {
            difficulty: VarInt(300),
            difficulty_locked_v2: true,
        };
        assert_roundtrip("minecraft:change_difficulty/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_change_difficulty_play_serverbound() {
    // minecraft:change_difficulty / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::change_difficulty::change_difficulty_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", change_difficulty_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.21.6",
    ].iter().map(|v| format!("{:?}", change_difficulty_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:change_difficulty/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_change_difficulty_play_serverbound() {
    // minecraft:change_difficulty / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::change_difficulty::ChangeDifficultyPlayServerbound1_14_0PlayServerbound;
        let v = P {
            new_difficulty: 200u8,
        };
        assert_roundtrip("minecraft:change_difficulty/play/serverbound @1.14.0", &v);
    }
    { // layout #2 @ 1.21.6
        type P = qexed_protocol::packets::change_difficulty::ChangeDifficultyPlayServerbound1_21_6PlayServerbound;
        let v = P {
            new_difficulty: VarInt(300),
        };
        assert_roundtrip("minecraft:change_difficulty/play/serverbound @1.21.6", &v);
    }
}

#[test]
fn coverage_change_game_mode_play_serverbound() {
    // minecraft:change_game_mode / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::change_game_mode::change_game_mode_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", change_game_mode_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
    ].iter().map(|v| format!("{:?}", change_game_mode_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:change_game_mode/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_change_game_mode_play_serverbound() {
    // minecraft:change_game_mode / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::change_game_mode::ChangeGameMode1_21_6PlayServerbound;
        let v = P {
            mode: VarInt(300),
        };
        assert_roundtrip("minecraft:change_game_mode/play/serverbound @1.21.6", &v);
    }
}

#[test]
fn coverage_chat_play_clientbound() {
    // minecraft:chat / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat::chat_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
    ].iter().map(|v| format!("{:?}", chat_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.16.0",
    ].iter().map(|v| format!("{:?}", chat_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_play_clientbound() {
    // minecraft:chat / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::chat::ChatPlayClientbound1_7_2PlayClientbound;
        let v = P {
            message: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:chat/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::chat::ChatPlayClientbound1_8_0PlayClientbound;
        let v = P {
            message: "中文abc".to_string(),
            position: -5i8,
        };
        assert_roundtrip("minecraft:chat/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.16.0
        type P = qexed_protocol::packets::chat::ChatPlayClientbound1_16_0PlayClientbound;
        let v = P {
            message: "中文abc".to_string(),
            position: -5i8,
            sender: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
        };
        assert_roundtrip("minecraft:chat/play/clientbound @1.16.0", &v);
    }
}

#[test]
fn coverage_chat_play_serverbound() {
    // minecraft:chat / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat::chat_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chat_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.19.0",
        "1.19.1",
        "1.19.3",
        "1.21.5",
    ].iter().map(|v| format!("{:?}", chat_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_play_serverbound() {
    // minecraft:chat / play / serverbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::chat::ChatPlayServerbound1_7_2PlayServerbound;
        let v = P {
            message: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:chat/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::chat::ChatPlayServerbound1_19_0PlayServerbound;
        let v = P {
            message: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            signature_v2: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            signed_preview: true,
        };
        assert_roundtrip("minecraft:chat/play/serverbound @1.19.0", &v);
    }
    { // layout #3 @ 1.19.1
        type P = qexed_protocol::packets::chat::ChatPlayServerbound1_19_1PlayServerbound;
        let v = P {
            message: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            signature_v2: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            signed_preview: true,
            previous_messages: Box::default(),
            last_rejected_message: Some(Default::default()),
        };
        assert_roundtrip("minecraft:chat/play/serverbound @1.19.1", &v);
    }
    { // layout #4 @ 1.19.3
        type P = qexed_protocol::packets::chat::ChatPlayServerbound1_19_3PlayServerbound;
        let v = P {
            message: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            signature: Some(vec![0xDEu8, 0xAD, 0xBE, 0xEF]),
            offset: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
        };
        assert_roundtrip("minecraft:chat/play/serverbound @1.19.3", &v);
    }
    { // layout #5 @ 1.21.5
        type P = qexed_protocol::packets::chat::ChatPlayServerbound1_21_5PlayServerbound;
        let v = P {
            message: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            signature: Some(vec![0xDEu8, 0xAD, 0xBE, 0xEF]),
            offset: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
            checksum: 200u8,
        };
        assert_roundtrip("minecraft:chat/play/serverbound @1.21.5", &v);
    }
}

#[test]
fn coverage_chat_ack_play_serverbound() {
    // minecraft:chat_ack / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat_ack::chat_ack_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chat_ack_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.1",
        "1.19.3",
    ].iter().map(|v| format!("{:?}", chat_ack_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat_ack/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_ack_play_serverbound() {
    // minecraft:chat_ack / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.19.1
        type P = qexed_protocol::packets::chat_ack::ChatAck1_19_1PlayServerbound;
        let v = P {
            previous_messages: Box::default(),
            last_rejected_message: Some(Default::default()),
        };
        assert_roundtrip("minecraft:chat_ack/play/serverbound @1.19.1", &v);
    }
    { // layout #2 @ 1.19.3
        type P = qexed_protocol::packets::chat_ack::ChatAck1_19_3PlayServerbound;
        let v = P {
            count: VarInt(300),
        };
        assert_roundtrip("minecraft:chat_ack/play/serverbound @1.19.3", &v);
    }
}

#[test]
fn coverage_chat_command_play_serverbound() {
    // minecraft:chat_command / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat_command::chat_command_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chat_command_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.3",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", chat_command_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat_command/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_command_play_serverbound() {
    // minecraft:chat_command / play / serverbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::chat_command::ChatCommand1_19_0PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures_v2: vec![Default::default()],
            signed_preview: true,
        };
        assert_roundtrip("minecraft:chat_command/play/serverbound @1.19.0", &v);
    }
    { // layout #2 @ 1.19.1
        type P = qexed_protocol::packets::chat_command::ChatCommand1_19_1PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures_v2: vec![Default::default()],
            signed_preview: true,
            previous_messages: Box::default(),
            last_rejected_message: Some(Default::default()),
        };
        assert_roundtrip("minecraft:chat_command/play/serverbound @1.19.1", &v);
    }
    { // layout #3 @ 1.19.3
        type P = qexed_protocol::packets::chat_command::ChatCommand1_19_3PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures: vec![Default::default()],
            message_count: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
        };
        assert_roundtrip("minecraft:chat_command/play/serverbound @1.19.3", &v);
    }
    { // layout #4 @ 1.20.5
        type P = qexed_protocol::packets::chat_command::ChatCommand1_20_5PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:chat_command/play/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_chat_command_signed_play_serverbound() {
    // minecraft:chat_command_signed / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat_command_signed::chat_command_signed_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chat_command_signed_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.21.5",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", chat_command_signed_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat_command_signed/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_command_signed_play_serverbound() {
    // minecraft:chat_command_signed / play / serverbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::chat_command_signed::ChatCommandSigned1_20_5PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures: vec![Default::default()],
            message_count: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
        };
        assert_roundtrip("minecraft:chat_command_signed/play/serverbound @1.20.5", &v);
    }
    { // layout #2 @ 1.21.5
        type P = qexed_protocol::packets::chat_command_signed::ChatCommandSigned1_21_5PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures: vec![Default::default()],
            message_count: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
            checksum_v2: 200u8,
        };
        assert_roundtrip("minecraft:chat_command_signed/play/serverbound @1.21.5", &v);
    }
    { // layout #3 @ 1.21.11
        type P = qexed_protocol::packets::chat_command_signed::ChatCommandSigned1_21_11PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures: vec![Default::default()],
            message_count: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
            checksum_v3: -5i8,
        };
        assert_roundtrip("minecraft:chat_command_signed/play/serverbound @1.21.11", &v);
    }
    { // layout #4 @ 26.1.0
        type P = qexed_protocol::packets::chat_command_signed::ChatCommandSigned26_1_0PlayServerbound;
        let v = P {
            command: "中文abc".to_string(),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            argument_signatures: vec![Default::default()],
            message_count: VarInt(300),
            acknowledged: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
            checksum: 200u8,
        };
        assert_roundtrip("minecraft:chat_command_signed/play/serverbound @26.1.0", &v);
    }
}

#[test]
fn coverage_chat_preview_play_clientbound() {
    // minecraft:chat_preview / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat_preview::chat_preview_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
    ].iter().map(|v| format!("{:?}", chat_preview_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
    ].iter().map(|v| format!("{:?}", chat_preview_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat_preview/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_preview_play_clientbound() {
    // minecraft:chat_preview / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::chat_preview::ChatPreviewPlayClientbound1_19_0PlayClientbound;
        let v = P {
            query_id: -123456i32,
            message: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:chat_preview/play/clientbound @1.19.0", &v);
    }
}

#[test]
fn coverage_chat_preview_play_serverbound() {
    // minecraft:chat_preview / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat_preview::chat_preview_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
    ].iter().map(|v| format!("{:?}", chat_preview_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
    ].iter().map(|v| format!("{:?}", chat_preview_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat_preview/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_preview_play_serverbound() {
    // minecraft:chat_preview / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::chat_preview::ChatPreviewPlayServerbound1_19_0PlayServerbound;
        let v = P {
            query: -123456i32,
            message: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:chat_preview/play/serverbound @1.19.0", &v);
    }
}

#[test]
fn coverage_chat_session_update_play_serverbound() {
    // minecraft:chat_session_update / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chat_session_update::chat_session_update_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chat_session_update_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.3",
    ].iter().map(|v| format!("{:?}", chat_session_update_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chat_session_update/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chat_session_update_play_serverbound() {
    // minecraft:chat_session_update / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.3
        type P = qexed_protocol::packets::chat_session_update::ChatSessionUpdate1_19_3PlayServerbound;
        let v = P {
            session_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            expire_time: -1234567890123i64,
            public_key: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            signature: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:chat_session_update/play/serverbound @1.19.3", &v);
    }
}

#[test]
fn coverage_chunk_batch_finished_play_clientbound() {
    // minecraft:chunk_batch_finished / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chunk_batch_finished::chunk_batch_finished_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chunk_batch_finished_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", chunk_batch_finished_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chunk_batch_finished/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chunk_batch_finished_play_clientbound() {
    // minecraft:chunk_batch_finished / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::chunk_batch_finished::ChunkBatchFinished1_20_2PlayClientbound;
        let v = P {
            batch_size: VarInt(300),
        };
        assert_roundtrip("minecraft:chunk_batch_finished/play/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_chunk_batch_received_play_serverbound() {
    // minecraft:chunk_batch_received / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chunk_batch_received::chunk_batch_received_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chunk_batch_received_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", chunk_batch_received_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chunk_batch_received/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chunk_batch_received_play_serverbound() {
    // minecraft:chunk_batch_received / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::chunk_batch_received::ChunkBatchReceived1_20_2PlayServerbound;
        let v = P {
            chunks_per_tick: 1.5f32,
        };
        assert_roundtrip("minecraft:chunk_batch_received/play/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_chunk_batch_start_play_clientbound() {
    // minecraft:chunk_batch_start / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chunk_batch_start::chunk_batch_start_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chunk_batch_start_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", chunk_batch_start_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chunk_batch_start/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chunk_batch_start_play_clientbound() {
    // minecraft:chunk_batch_start / play / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::chunk_batch_start::ChunkBatchStart1_20_2PlayClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:chunk_batch_start/play/clientbound @1.20.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:chunk_batch_start/play/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_chunks_biomes_play_clientbound() {
    // minecraft:chunks_biomes / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::chunks_biomes::chunks_biomes_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", chunks_biomes_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.4",
    ].iter().map(|v| format!("{:?}", chunks_biomes_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:chunks_biomes/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_chunks_biomes_play_clientbound() {
    // minecraft:chunks_biomes / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.4
        type P = qexed_protocol::packets::chunks_biomes::ChunksBiomes1_19_4PlayClientbound;
        let v = P {
            biomes: vec![ChunkBiomeEntry { position: PackedChunkPos { z: -7, x: 9 }, data: ByteArray(vec![0x01, 0x02, 0x03]) }],
        };
        assert_roundtrip("minecraft:chunks_biomes/play/clientbound @1.19.4", &v);
    }
}

#[test]
fn coverage_clear_dialog_configuration_clientbound() {
    // minecraft:clear_dialog / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::clear_dialog::clear_dialog_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", clear_dialog_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
    ].iter().map(|v| format!("{:?}", clear_dialog_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:clear_dialog/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_clear_dialog_configuration_clientbound() {
    // minecraft:clear_dialog / configuration / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::clear_dialog::ClearDialogConfigurationClientbound1_21_6ConfigurationClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:clear_dialog/configuration/clientbound @1.21.6: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:clear_dialog/configuration/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_clear_dialog_play_clientbound() {
    // minecraft:clear_dialog / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::clear_dialog::clear_dialog_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", clear_dialog_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
    ].iter().map(|v| format!("{:?}", clear_dialog_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:clear_dialog/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_clear_dialog_play_clientbound() {
    // minecraft:clear_dialog / play / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::clear_dialog::ClearDialogPlayClientbound1_21_6PlayClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:clear_dialog/play/clientbound @1.21.6: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:clear_dialog/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_clear_titles_play_clientbound() {
    // minecraft:clear_titles / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::clear_titles::clear_titles_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", clear_titles_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", clear_titles_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:clear_titles/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_clear_titles_play_clientbound() {
    // minecraft:clear_titles / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::clear_titles::ClearTitles1_17_0PlayClientbound;
        let v = P {
            reset: true,
        };
        assert_roundtrip("minecraft:clear_titles/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_client_command_play_serverbound() {
    // minecraft:client_command / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::client_command::client_command_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", client_command_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
    ].iter().map(|v| format!("{:?}", client_command_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:client_command/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_client_command_play_serverbound() {
    // minecraft:client_command / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::client_command::ClientCommand1_7_2PlayServerbound;
        let v = P {
            payload_v2: -5i8,
        };
        assert_roundtrip("minecraft:client_command/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::client_command::ClientCommand1_8_0PlayServerbound;
        let v = P {
            payload: VarInt(300),
        };
        assert_roundtrip("minecraft:client_command/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::client_command::ClientCommand1_9_0PlayServerbound;
        let v = P {
            action_id: VarInt(300),
        };
        assert_roundtrip("minecraft:client_command/play/serverbound @1.9.0", &v);
    }
}

#[test]
fn coverage_client_information_configuration_serverbound() {
    // minecraft:client_information / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::client_information::client_information_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", client_information_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", client_information_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:client_information/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_client_information_configuration_serverbound() {
    // minecraft:client_information / configuration / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::client_information::ClientInformationConfigurationServerbound1_20_2ConfigurationServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: VarInt(300),
            chat_colors: true,
            skin_parts: 200u8,
            main_hand: VarInt(300),
            enable_text_filtering: true,
            enable_server_listing: true,
        };
        assert_roundtrip("minecraft:client_information/configuration/serverbound @1.20.2", &v);
    }
    { // layout #2 @ 1.21.2
        type P = qexed_protocol::packets::client_information::ClientInformationConfigurationServerbound1_21_2ConfigurationServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: VarInt(300),
            chat_colors: true,
            skin_parts: 200u8,
            main_hand: VarInt(300),
            enable_text_filtering: true,
            enable_server_listing: true,
            particle_status: VarInt(300),
        };
        assert_roundtrip("minecraft:client_information/configuration/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_client_information_play_serverbound() {
    // minecraft:client_information / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::client_information::client_information_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", client_information_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.17.0",
        "1.18.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", client_information_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:client_information/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_client_information_play_serverbound() {
    // minecraft:client_information / play / serverbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::client_information::ClientInformationPlayServerbound1_7_2PlayServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: -5i8,
            chat_colors: true,
            difficulty: 200u8,
            show_cape: true,
        };
        assert_roundtrip("minecraft:client_information/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::client_information::ClientInformationPlayServerbound1_8_0PlayServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: -5i8,
            chat_colors: true,
            skin_parts_v2: 200u8,
        };
        assert_roundtrip("minecraft:client_information/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::client_information::ClientInformationPlayServerbound1_9_0PlayServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: VarInt(300),
            chat_colors: true,
            skin_parts: 200u8,
            main_hand: VarInt(300),
        };
        assert_roundtrip("minecraft:client_information/play/serverbound @1.9.0", &v);
    }
    { // layout #4 @ 1.17.0
        type P = qexed_protocol::packets::client_information::ClientInformationPlayServerbound1_17_0PlayServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: VarInt(300),
            chat_colors: true,
            skin_parts: 200u8,
            main_hand: VarInt(300),
            disable_text_filtering: true,
        };
        assert_roundtrip("minecraft:client_information/play/serverbound @1.17.0", &v);
    }
    { // layout #5 @ 1.18.0
        type P = qexed_protocol::packets::client_information::ClientInformationPlayServerbound1_18_0PlayServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: VarInt(300),
            chat_colors: true,
            skin_parts: 200u8,
            main_hand: VarInt(300),
            enable_text_filtering: true,
            enable_server_listing: true,
        };
        assert_roundtrip("minecraft:client_information/play/serverbound @1.18.0", &v);
    }
    { // layout #6 @ 1.21.2
        type P = qexed_protocol::packets::client_information::ClientInformationPlayServerbound1_21_2PlayServerbound;
        let v = P {
            locale: "中文abc".to_string(),
            view_distance: -5i8,
            chat_flags: VarInt(300),
            chat_colors: true,
            skin_parts: 200u8,
            main_hand: VarInt(300),
            enable_text_filtering: true,
            enable_server_listing: true,
            particle_status: VarInt(300),
        };
        assert_roundtrip("minecraft:client_information/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_client_tick_end_play_serverbound() {
    // minecraft:client_tick_end / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::client_tick_end::client_tick_end_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", client_tick_end_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
    ].iter().map(|v| format!("{:?}", client_tick_end_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:client_tick_end/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_client_tick_end_play_serverbound() {
    // minecraft:client_tick_end / play / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::client_tick_end::ClientTickEnd1_21_2PlayServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:client_tick_end/play/serverbound @1.21.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:client_tick_end/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_code_of_conduct_configuration_clientbound() {
    // minecraft:code_of_conduct / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::code_of_conduct::code_of_conduct_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", code_of_conduct_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", code_of_conduct_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:code_of_conduct/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_code_of_conduct_configuration_clientbound() {
    // minecraft:code_of_conduct / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::code_of_conduct::CodeOfConduct1_21_9ConfigurationClientbound;
        let v = P {
            contents: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:code_of_conduct/configuration/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_combat_event_play_clientbound() {
    // minecraft:combat_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::combat_event::combat_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
    ].iter().map(|v| format!("{:?}", combat_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", combat_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:combat_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_combat_event_play_clientbound() {
    // minecraft:combat_event / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::combat_event::CombatEvent1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:combat_event/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_command_suggestion_play_serverbound() {
    // minecraft:command_suggestion / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::command_suggestion::command_suggestion_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", command_suggestion_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.13.0",
    ].iter().map(|v| format!("{:?}", command_suggestion_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:command_suggestion/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_command_suggestion_play_serverbound() {
    // minecraft:command_suggestion / play / serverbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::command_suggestion::CommandSuggestion1_7_2PlayServerbound;
        let v = P {
            text: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:command_suggestion/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::command_suggestion::CommandSuggestion1_8_0PlayServerbound;
        let v = P {
            text: "中文abc".to_string(),
            block: Some(LegacyPosition { x: 1, y: 2, z: 3 }),
        };
        assert_roundtrip("minecraft:command_suggestion/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::command_suggestion::CommandSuggestion1_9_0PlayServerbound;
        let v = P {
            text: "中文abc".to_string(),
            assume_command: true,
            looked_at_block: Some(LegacyPosition { x: 1, y: 2, z: 3 }),
        };
        assert_roundtrip("minecraft:command_suggestion/play/serverbound @1.9.0", &v);
    }
    { // layout #4 @ 1.13.0
        type P = qexed_protocol::packets::command_suggestion::CommandSuggestion1_13_0PlayServerbound;
        let v = P {
            transaction_id: VarInt(300),
            text: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:command_suggestion/play/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_command_suggestions_play_clientbound() {
    // minecraft:command_suggestions / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::command_suggestions::command_suggestions_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", command_suggestions_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.13.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", command_suggestions_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:command_suggestions/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_command_suggestions_play_clientbound() {
    // minecraft:command_suggestions / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::command_suggestions::CommandSuggestions1_7_2PlayClientbound;
        let v = P {
            matches: vec!["a".to_string(), "中文".to_string()],
        };
        assert_roundtrip("minecraft:command_suggestions/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::command_suggestions::CommandSuggestions1_13_0PlayClientbound;
        let v = P {
            transaction_id: VarInt(300),
            start: VarInt(300),
            length: VarInt(300),
            matches: vec![SuggestionMatch { match_text: "say".to_string(), tooltip: Some("提示".to_string()) }],
        };
        assert_roundtrip("minecraft:command_suggestions/play/clientbound @1.13.0", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::command_suggestions::CommandSuggestions1_20_3PlayClientbound;
        let v = P {
            transaction_id: VarInt(300),
            start: VarInt(300),
            length: VarInt(300),
            matches: vec![SuggestionMatchNbt { match_text: "say".to_string(), tooltip: Some(Tag::Int(-3)) }],
        };
        assert_roundtrip("minecraft:command_suggestions/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_commands_configuration_clientbound() {
    // minecraft:commands / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::commands::commands_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", commands_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.4.0",
    ].iter().map(|v| format!("{:?}", commands_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:commands/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_commands_configuration_clientbound() {
    // minecraft:commands / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.4.0
        type P = qexed_protocol::packets::commands::CommandsConfigurationClientbound26_4_0ConfigurationClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:commands/configuration/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_commands_play_clientbound() {
    // minecraft:commands / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::commands::commands_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", commands_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.19.0",
        "1.19.3",
        "1.19.4",
        "1.21.5",
        "1.21.6",
    ].iter().map(|v| format!("{:?}", commands_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:commands/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_commands_play_clientbound() {
    // minecraft:commands / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::commands::CommandsPlayClientbound1_13_0PlayClientbound;
        let v = P {
            nodes: vec![Default::default()],
            root_index: VarInt(300),
        };
        assert_roundtrip("minecraft:commands/play/clientbound @1.13.0", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::commands::CommandsPlayClientbound1_19_0PlayClientbound;
        let v = P {
            nodes: vec![Default::default()],
            root_index: VarInt(300),
        };
        assert_roundtrip("minecraft:commands/play/clientbound @1.19.0", &v);
    }
    { // layout #3 @ 1.19.3
        type P = qexed_protocol::packets::commands::CommandsPlayClientbound1_19_3PlayClientbound;
        let v = P {
            nodes: vec![Default::default()],
            root_index: VarInt(300),
        };
        assert_roundtrip("minecraft:commands/play/clientbound @1.19.3", &v);
    }
    { // layout #4 @ 1.19.4
        type P = qexed_protocol::packets::commands::CommandsPlayClientbound1_19_4PlayClientbound;
        let v = P {
            nodes: vec![Default::default()],
            root_index: VarInt(300),
        };
        assert_roundtrip("minecraft:commands/play/clientbound @1.19.4", &v);
    }
    { // layout #5 @ 1.21.5
        type P = qexed_protocol::packets::commands::CommandsPlayClientbound1_21_5PlayClientbound;
        let v = P {
            nodes: vec![Default::default()],
            root_index: VarInt(300),
        };
        assert_roundtrip("minecraft:commands/play/clientbound @1.21.5", &v);
    }
    { // layout #6 @ 1.21.6
        type P = qexed_protocol::packets::commands::CommandsPlayClientbound1_21_6PlayClientbound;
        let v = P {
            nodes: vec![Default::default()],
            root_index: VarInt(300),
        };
        assert_roundtrip("minecraft:commands/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_configuration_acknowledged_play_serverbound() {
    // minecraft:configuration_acknowledged / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::configuration_acknowledged::configuration_acknowledged_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", configuration_acknowledged_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", configuration_acknowledged_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:configuration_acknowledged/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_configuration_acknowledged_play_serverbound() {
    // minecraft:configuration_acknowledged / play / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::configuration_acknowledged::ConfigurationAcknowledged1_20_2PlayServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:configuration_acknowledged/play/serverbound @1.20.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:configuration_acknowledged/play/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_container_button_click_play_serverbound() {
    // minecraft:container_button_click / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_button_click::container_button_click_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_button_click_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.21.0",
        "1.21.11",
    ].iter().map(|v| format!("{:?}", container_button_click_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_button_click/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_button_click_play_serverbound() {
    // minecraft:container_button_click / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_button_click::ContainerButtonClick1_7_2PlayServerbound;
        let v = P {
            window_id: -5i8,
            enchantment: -5i8,
        };
        assert_roundtrip("minecraft:container_button_click/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.21.0
        type P = qexed_protocol::packets::container_button_click::ContainerButtonClick1_21_0PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            enchantment: VarInt(300),
        };
        assert_roundtrip("minecraft:container_button_click/play/serverbound @1.21.0", &v);
    }
    { // layout #3 @ 1.21.11
        type P = qexed_protocol::packets::container_button_click::ContainerButtonClick1_21_11PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            enchantment: -5i8,
        };
        assert_roundtrip("minecraft:container_button_click/play/serverbound @1.21.11", &v);
    }
}

#[test]
fn coverage_container_click_play_serverbound() {
    // minecraft:container_click / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_click::container_click_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_click_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.13.0",
        "1.13.2",
        "1.17.0",
        "1.17.1",
        "1.20.2",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
    ].iter().map(|v| format!("{:?}", container_click_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_click/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_click_play_serverbound() {
    // minecraft:container_click / play / serverbound, tier=typed, distinct layouts=12
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_click::ContainerClick1_7_2PlayServerbound;
        let v = P {
            window_id: -5i8,
            slot: -1234i16,
            mouse_button: -5i8,
            action_v2: -1234i16,
            mode: -5i8,
            item_v2: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::container_click::ContainerClick1_8_0PlayServerbound;
        let v = P {
            window_id: 200u8,
            slot: -1234i16,
            mouse_button: -5i8,
            action: -1234i16,
            mode: -5i8,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.13.0
        type P = qexed_protocol::packets::container_click::ContainerClick1_13_0PlayServerbound;
        let v = P {
            window_id: 200u8,
            slot: -1234i16,
            mouse_button: -5i8,
            action: -1234i16,
            mode: -5i8,
            item_v3: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.13.0", &v);
    }
    { // layout #4 @ 1.13.2
        type P = qexed_protocol::packets::container_click::ContainerClick1_13_2PlayServerbound;
        let v = P {
            window_id: 200u8,
            slot: -1234i16,
            mouse_button: -5i8,
            action: -1234i16,
            mode: -5i8,
            item_v4: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.13.2", &v);
    }
    { // layout #5 @ 1.17.0
        type P = qexed_protocol::packets::container_click::ContainerClick1_17_0PlayServerbound;
        let v = P {
            window_id: 200u8,
            slot: -1234i16,
            mouse_button: -5i8,
            mode: -5i8,
            changed_slots_v2: vec![Default::default()],
            cursor_item_v2: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.17.0", &v);
    }
    { // layout #6 @ 1.17.1
        type P = qexed_protocol::packets::container_click::ContainerClick1_17_1PlayServerbound;
        let v = P {
            window_id: 200u8,
            state_id_v2: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots_v3: vec![Default::default()],
            cursor_item_v3: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.17.1", &v);
    }
    { // layout #7 @ 1.20.2
        type P = qexed_protocol::packets::container_click::ContainerClick1_20_2PlayServerbound;
        let v = P {
            window_id: 200u8,
            state_id_v2: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots_v4: vec![Default::default()],
            cursor_item_v4: Box::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.20.2", &v);
    }
    { // layout #8 @ 1.20.5
        type P = qexed_protocol::packets::container_click::ContainerClick1_20_5PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots_v5: vec![Default::default()],
            cursor_item_v5: Default::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.20.5", &v);
    }
    { // layout #9 @ 1.21.0
        type P = qexed_protocol::packets::container_click::ContainerClick1_21_0PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots_v6: vec![Default::default()],
            cursor_item_v6: Default::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.21.0", &v);
    }
    { // layout #10 @ 1.21.2
        type P = qexed_protocol::packets::container_click::ContainerClick1_21_2PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots_v7: vec![Default::default()],
            cursor_item_v7: Default::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.21.2", &v);
    }
    { // layout #11 @ 1.21.4
        type P = qexed_protocol::packets::container_click::ContainerClick1_21_4PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots_v8: vec![Default::default()],
            cursor_item_v8: Default::default(),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.21.4", &v);
    }
    { // layout #12 @ 1.21.5
        type P = qexed_protocol::packets::container_click::ContainerClick1_21_5PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            mouse_button: -5i8,
            mode: VarInt(300),
            changed_slots: vec![Default::default()],
            cursor_item: Some(Default::default()),
        };
        assert_roundtrip("minecraft:container_click/play/serverbound @1.21.5", &v);
    }
}

#[test]
fn coverage_container_close_play_clientbound() {
    // minecraft:container_close / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_close::container_close_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_close_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", container_close_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_close/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_close_play_clientbound() {
    // minecraft:container_close / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_close::ContainerClosePlayClientbound1_7_2PlayClientbound;
        let v = P {
            window_id: 200u8,
        };
        assert_roundtrip("minecraft:container_close/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.20.5
        type P = qexed_protocol::packets::container_close::ContainerClosePlayClientbound1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
        };
        assert_roundtrip("minecraft:container_close/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_container_close_play_serverbound() {
    // minecraft:container_close / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_close::container_close_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_close_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", container_close_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_close/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_close_play_serverbound() {
    // minecraft:container_close / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_close::ContainerClosePlayServerbound1_7_2PlayServerbound;
        let v = P {
            window_id: 200u8,
        };
        assert_roundtrip("minecraft:container_close/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.20.5
        type P = qexed_protocol::packets::container_close::ContainerClosePlayServerbound1_20_5PlayServerbound;
        let v = P {
            window_id: VarInt(300),
        };
        assert_roundtrip("minecraft:container_close/play/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_container_set_content_play_clientbound() {
    // minecraft:container_set_content / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_set_content::container_set_content_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_set_content_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.13.0",
        "1.13.2",
        "1.17.1",
        "1.20.2",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", container_set_content_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_set_content/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_set_content_play_clientbound() {
    // minecraft:container_set_content / play / clientbound, tier=typed, distinct layouts=16
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_7_2PlayClientbound;
        let v = P {
            window_id: 200u8,
            items: vec![Default::default()],
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_8_0PlayClientbound;
        let v = P {
            window_id: 200u8,
            items: vec![Default::default()],
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.13.0
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_13_0PlayClientbound;
        let v = P {
            window_id: 200u8,
            items: vec![Default::default()],
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.13.0", &v);
    }
    { // layout #4 @ 1.13.2
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_13_2PlayClientbound;
        let v = P {
            window_id: 200u8,
            items: vec![Default::default()],
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.13.2", &v);
    }
    { // layout #5 @ 1.17.1
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_17_1PlayClientbound;
        let v = P {
            window_id: 200u8,
            state_id_v2: VarInt(300),
            items: vec![Default::default()],
            carried_item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.17.1", &v);
    }
    { // layout #6 @ 1.20.2
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_20_2PlayClientbound;
        let v = P {
            window_id: 200u8,
            state_id_v2: VarInt(300),
            items: vec![Default::default()],
            carried_item_v2: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.20.2", &v);
    }
    { // layout #7 @ 1.20.5
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v3: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.20.5", &v);
    }
    { // layout #8 @ 1.21.0
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v4: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.0", &v);
    }
    { // layout #9 @ 1.21.2
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_2PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v5: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.2", &v);
    }
    { // layout #10 @ 1.21.4
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_4PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v6: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.4", &v);
    }
    { // layout #11 @ 1.21.5
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v7: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.5", &v);
    }
    { // layout #12 @ 1.21.6
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_6PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v8: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.6", &v);
    }
    { // layout #13 @ 1.21.7
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_7PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v9: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.7", &v);
    }
    { // layout #14 @ 1.21.9
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_9PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v10: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.9", &v);
    }
    { // layout #15 @ 1.21.11
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent1_21_11PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v11: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @1.21.11", &v);
    }
    { // layout #16 @ 26.1.0
        type P = qexed_protocol::packets::container_set_content::ContainerSetContent26_1_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            items: vec![Default::default()],
            carried_item_v12: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_content/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_container_set_data_play_clientbound() {
    // minecraft:container_set_data / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_set_data::container_set_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_set_data_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", container_set_data_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_set_data/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_set_data_play_clientbound() {
    // minecraft:container_set_data / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_set_data::ContainerSetData1_7_2PlayClientbound;
        let v = P {
            window_id: 200u8,
            property: -1234i16,
            value: -1234i16,
        };
        assert_roundtrip("minecraft:container_set_data/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.20.5
        type P = qexed_protocol::packets::container_set_data::ContainerSetData1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            property: -1234i16,
            value: -1234i16,
        };
        assert_roundtrip("minecraft:container_set_data/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_container_set_slot_play_clientbound() {
    // minecraft:container_set_slot / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_set_slot::container_set_slot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_set_slot_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.13.0",
        "1.13.2",
        "1.17.1",
        "1.20.2",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", container_set_slot_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_set_slot/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_set_slot_play_clientbound() {
    // minecraft:container_set_slot / play / clientbound, tier=typed, distinct layouts=16
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_7_2PlayClientbound;
        let v = P {
            window_id: -5i8,
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_8_0PlayClientbound;
        let v = P {
            window_id: -5i8,
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.13.0
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_13_0PlayClientbound;
        let v = P {
            window_id: -5i8,
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.13.0", &v);
    }
    { // layout #4 @ 1.13.2
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_13_2PlayClientbound;
        let v = P {
            window_id: -5i8,
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.13.2", &v);
    }
    { // layout #5 @ 1.17.1
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_17_1PlayClientbound;
        let v = P {
            window_id: -5i8,
            state_id_v2: VarInt(300),
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.17.1", &v);
    }
    { // layout #6 @ 1.20.2
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_20_2PlayClientbound;
        let v = P {
            window_id: -5i8,
            state_id_v2: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.20.2", &v);
    }
    { // layout #7 @ 1.20.5
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.20.5", &v);
    }
    { // layout #8 @ 1.21.0
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.0", &v);
    }
    { // layout #9 @ 1.21.2
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_2PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.2", &v);
    }
    { // layout #10 @ 1.21.4
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_4PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.4", &v);
    }
    { // layout #11 @ 1.21.5
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.5", &v);
    }
    { // layout #12 @ 1.21.6
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_6PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.6", &v);
    }
    { // layout #13 @ 1.21.7
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_7PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.7", &v);
    }
    { // layout #14 @ 1.21.9
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_9PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.9", &v);
    }
    { // layout #15 @ 1.21.11
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot1_21_11PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @1.21.11", &v);
    }
    { // layout #16 @ 26.1.0
        type P = qexed_protocol::packets::container_set_slot::ContainerSetSlot26_1_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            state_id: VarInt(300),
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:container_set_slot/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_container_slot_state_changed_play_serverbound() {
    // minecraft:container_slot_state_changed / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::container_slot_state_changed::container_slot_state_changed_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", container_slot_state_changed_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", container_slot_state_changed_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:container_slot_state_changed/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_container_slot_state_changed_play_serverbound() {
    // minecraft:container_slot_state_changed / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::container_slot_state_changed::ContainerSlotStateChanged1_20_3PlayServerbound;
        let v = P {
            slot_id: VarInt(300),
            window_id: VarInt(300),
            state: true,
        };
        assert_roundtrip("minecraft:container_slot_state_changed/play/serverbound @1.20.3", &v);
    }
}

#[test]
fn coverage_cookie_request_configuration_clientbound() {
    // minecraft:cookie_request / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cookie_request::cookie_request_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cookie_request_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", cookie_request_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cookie_request/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cookie_request_configuration_clientbound() {
    // minecraft:cookie_request / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::cookie_request::CookieRequestConfigurationClientbound1_20_5ConfigurationClientbound;
        let v = P {
            cookie: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:cookie_request/configuration/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_cookie_request_login_clientbound() {
    // minecraft:cookie_request / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cookie_request::cookie_request_login_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cookie_request_login_clientbound_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", cookie_request_login_clientbound_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cookie_request/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cookie_request_login_clientbound() {
    // minecraft:cookie_request / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::cookie_request::CookieRequestLoginClientbound1_20_5LoginClientbound;
        let v = P {
            cookie: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:cookie_request/login/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_cookie_request_play_clientbound() {
    // minecraft:cookie_request / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cookie_request::cookie_request_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cookie_request_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", cookie_request_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cookie_request/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cookie_request_play_clientbound() {
    // minecraft:cookie_request / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::cookie_request::CookieRequestPlayClientbound1_20_5PlayClientbound;
        let v = P {
            cookie: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:cookie_request/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_cookie_response_configuration_serverbound() {
    // minecraft:cookie_response / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cookie_response::cookie_response_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cookie_response_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", cookie_response_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cookie_response/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cookie_response_configuration_serverbound() {
    // minecraft:cookie_response / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::cookie_response::CookieResponseConfigurationServerbound1_20_5ConfigurationServerbound;
        let v = P {
            key: "中文abc".to_string(),
            value: Some(ByteArray(vec![0x01, 0x02, 0x03])),
        };
        assert_roundtrip("minecraft:cookie_response/configuration/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_cookie_response_login_serverbound() {
    // minecraft:cookie_response / login / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cookie_response::cookie_response_login_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cookie_response_login_serverbound_layout(v, "login", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", cookie_response_login_serverbound_layout(v, "login", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cookie_response/login/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cookie_response_login_serverbound() {
    // minecraft:cookie_response / login / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::cookie_response::CookieResponseLoginServerbound1_20_5LoginServerbound;
        let v = P {
            key: "中文abc".to_string(),
            value: Some(ByteArray(vec![0x01, 0x02, 0x03])),
        };
        assert_roundtrip("minecraft:cookie_response/login/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_cookie_response_play_serverbound() {
    // minecraft:cookie_response / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cookie_response::cookie_response_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cookie_response_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", cookie_response_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cookie_response/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cookie_response_play_serverbound() {
    // minecraft:cookie_response / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::cookie_response::CookieResponsePlayServerbound1_20_5PlayServerbound;
        let v = P {
            key: "中文abc".to_string(),
            value: Some(ByteArray(vec![0x01, 0x02, 0x03])),
        };
        assert_roundtrip("minecraft:cookie_response/play/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_cooldown_play_clientbound() {
    // minecraft:cooldown / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::cooldown::cooldown_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", cooldown_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", cooldown_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:cooldown/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_cooldown_play_clientbound() {
    // minecraft:cooldown / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::cooldown::Cooldown1_9_0PlayClientbound;
        let v = P {
            item_id: VarInt(300),
            cooldown_ticks: VarInt(300),
        };
        assert_roundtrip("minecraft:cooldown/play/clientbound @1.9.0", &v);
    }
    { // layout #2 @ 1.21.2
        type P = qexed_protocol::packets::cooldown::Cooldown1_21_2PlayClientbound;
        let v = P {
            cooldown_group: "中文abc".to_string(),
            cooldown_ticks: VarInt(300),
        };
        assert_roundtrip("minecraft:cooldown/play/clientbound @1.21.2", &v);
    }
}

#[test]
fn coverage_crafting_book_data_play_serverbound() {
    // minecraft:crafting_book_data / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::crafting_book_data::crafting_book_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
    ].iter().map(|v| format!("{:?}", crafting_book_data_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.13.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", crafting_book_data_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:crafting_book_data/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_crafting_book_data_play_serverbound() {
    // minecraft:crafting_book_data / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.12.0
        type P = qexed_protocol::packets::crafting_book_data::CraftingBookData1_12_0PlayServerbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:crafting_book_data/play/serverbound @1.12.0", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::crafting_book_data::CraftingBookData1_13_0PlayServerbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:crafting_book_data/play/serverbound @1.13.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::crafting_book_data::CraftingBookData1_14_0PlayServerbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:crafting_book_data/play/serverbound @1.14.0", &v);
    }
}

#[test]
fn coverage_custom_chat_completions_play_clientbound() {
    // minecraft:custom_chat_completions / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_chat_completions::custom_chat_completions_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_chat_completions_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.1",
    ].iter().map(|v| format!("{:?}", custom_chat_completions_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_chat_completions/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_chat_completions_play_clientbound() {
    // minecraft:custom_chat_completions / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.1
        type P = qexed_protocol::packets::custom_chat_completions::CustomChatCompletions1_19_1PlayClientbound;
        let v = P {
            action: VarInt(300),
            entries: vec!["a".to_string(), "中文".to_string()],
        };
        assert_roundtrip("minecraft:custom_chat_completions/play/clientbound @1.19.1", &v);
    }
}

#[test]
fn coverage_custom_click_action_configuration_serverbound() {
    // minecraft:custom_click_action / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_click_action::custom_click_action_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_click_action_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", custom_click_action_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_click_action/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_click_action_configuration_serverbound() {
    // minecraft:custom_click_action / configuration / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::custom_click_action::CustomClickActionConfigurationServerbound1_21_6ConfigurationServerbound;
        let v = P {
            id: "中文abc".to_string(),
            nbt: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:custom_click_action/configuration/serverbound @1.21.6", &v);
    }
    { // layout #2 @ 26.3.0
        type P = qexed_protocol::packets::custom_click_action::CustomClickActionConfigurationServerbound26_3_0ConfigurationServerbound;
        let v = P {
            id: "中文abc".to_string(),
            payload: LengthPrefixed { value: OptionalNbt(Some(Tag::Int(-42))) },
        };
        assert_roundtrip("minecraft:custom_click_action/configuration/serverbound @26.3.0", &v);
    }
}

#[test]
fn coverage_custom_click_action_play_serverbound() {
    // minecraft:custom_click_action / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_click_action::custom_click_action_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_click_action_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", custom_click_action_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_click_action/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_click_action_play_serverbound() {
    // minecraft:custom_click_action / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::custom_click_action::CustomClickActionPlayServerbound1_21_6PlayServerbound;
        let v = P {
            id: "中文abc".to_string(),
            nbt: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:custom_click_action/play/serverbound @1.21.6", &v);
    }
    { // layout #2 @ 26.3.0
        type P = qexed_protocol::packets::custom_click_action::CustomClickActionPlayServerbound26_3_0PlayServerbound;
        let v = P {
            id: "中文abc".to_string(),
            payload: LengthPrefixed { value: OptionalNbt(Some(Tag::Int(-42))) },
        };
        assert_roundtrip("minecraft:custom_click_action/play/serverbound @26.3.0", &v);
    }
}

#[test]
fn coverage_custom_payload_configuration_clientbound() {
    // minecraft:custom_payload / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_payload::custom_payload_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_payload_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", custom_payload_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_payload/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_payload_configuration_clientbound() {
    // minecraft:custom_payload / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::custom_payload::CustomPayloadConfigurationClientbound1_20_2ConfigurationClientbound;
        let v = P {
            channel: "中文abc".to_string(),
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:custom_payload/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_custom_payload_configuration_serverbound() {
    // minecraft:custom_payload / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_payload::custom_payload_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_payload_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", custom_payload_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_payload/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_payload_configuration_serverbound() {
    // minecraft:custom_payload / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::custom_payload::CustomPayloadConfigurationServerbound1_20_2ConfigurationServerbound;
        let v = P {
            channel: "中文abc".to_string(),
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:custom_payload/configuration/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_custom_payload_play_clientbound() {
    // minecraft:custom_payload / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_payload::custom_payload_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_payload_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", custom_payload_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_payload/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_payload_play_clientbound() {
    // minecraft:custom_payload / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::custom_payload::CustomPayloadPlayClientbound1_7_2PlayClientbound;
        let v = P {
            channel: "中文abc".to_string(),
            data: ShortByteArray(vec![0x01, 0x02, 0x03]),
        };
        assert_roundtrip("minecraft:custom_payload/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::custom_payload::CustomPayloadPlayClientbound1_8_0PlayClientbound;
        let v = P {
            channel: "中文abc".to_string(),
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:custom_payload/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_custom_payload_play_serverbound() {
    // minecraft:custom_payload / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_payload::custom_payload_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_payload_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", custom_payload_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_payload/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_payload_play_serverbound() {
    // minecraft:custom_payload / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::custom_payload::CustomPayloadPlayServerbound1_7_2PlayServerbound;
        let v = P {
            channel: "中文abc".to_string(),
            data: ShortByteArray(vec![0x01, 0x02, 0x03]),
        };
        assert_roundtrip("minecraft:custom_payload/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::custom_payload::CustomPayloadPlayServerbound1_8_0PlayServerbound;
        let v = P {
            channel: "中文abc".to_string(),
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:custom_payload/play/serverbound @1.8.0", &v);
    }
}

#[test]
fn coverage_custom_query_login_clientbound() {
    // minecraft:custom_query / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_query::custom_query_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_query_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", custom_query_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_query/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_query_login_clientbound() {
    // minecraft:custom_query / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::custom_query::CustomQuery1_13_0LoginClientbound;
        let v = P {
            message_id: VarInt(300),
            channel: "中文abc".to_string(),
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:custom_query/login/clientbound @1.13.0", &v);
    }
}

#[test]
fn coverage_custom_query_answer_login_serverbound() {
    // minecraft:custom_query_answer / login / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_query_answer::custom_query_answer_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_query_answer_layout(v, "login", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", custom_query_answer_layout(v, "login", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_query_answer/login/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_query_answer_login_serverbound() {
    // minecraft:custom_query_answer / login / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::custom_query_answer::CustomQueryAnswer1_13_0LoginServerbound;
        let v = P {
            message_id: VarInt(300),
            data: Some(RestBuffer(vec![0xDE, 0xAD])),
        };
        assert_roundtrip("minecraft:custom_query_answer/login/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_custom_report_details_configuration_clientbound() {
    // minecraft:custom_report_details / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_report_details::custom_report_details_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_report_details_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.0",
    ].iter().map(|v| format!("{:?}", custom_report_details_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_report_details/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_report_details_configuration_clientbound() {
    // minecraft:custom_report_details / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.0
        type P = qexed_protocol::packets::custom_report_details::CustomReportDetailsConfigurationClientbound1_21_0ConfigurationClientbound;
        let v = P {
            details: vec![ReportDetail { key: "reason".to_string(), value: "中文详情".to_string() }],
        };
        assert_roundtrip("minecraft:custom_report_details/configuration/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_custom_report_details_configuration_serverbound() {
    // minecraft:custom_report_details / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_report_details::custom_report_details_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
    ].iter().map(|v| format!("{:?}", custom_report_details_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.0",
    ].iter().map(|v| format!("{:?}", custom_report_details_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_report_details/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_report_details_configuration_serverbound() {
    // minecraft:custom_report_details / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.0
        type P = qexed_protocol::packets::custom_report_details::CustomReportDetailsConfigurationServerbound1_21_0ConfigurationServerbound;
        let v = P {
            details: vec![ReportDetail { key: "reason".to_string(), value: "中文详情".to_string() }],
        };
        assert_roundtrip("minecraft:custom_report_details/configuration/serverbound @1.21.0", &v);
    }
}

#[test]
fn coverage_custom_report_details_play_clientbound() {
    // minecraft:custom_report_details / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::custom_report_details::custom_report_details_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", custom_report_details_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.0",
    ].iter().map(|v| format!("{:?}", custom_report_details_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:custom_report_details/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_custom_report_details_play_clientbound() {
    // minecraft:custom_report_details / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.0
        type P = qexed_protocol::packets::custom_report_details::CustomReportDetailsPlayClientbound1_21_0PlayClientbound;
        let v = P {
            details: vec![ReportDetail { key: "reason".to_string(), value: "中文详情".to_string() }],
        };
        assert_roundtrip("minecraft:custom_report_details/play/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_damage_event_play_clientbound() {
    // minecraft:damage_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::damage_event::damage_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", damage_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.4",
    ].iter().map(|v| format!("{:?}", damage_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:damage_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_damage_event_play_clientbound() {
    // minecraft:damage_event / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.4
        type P = qexed_protocol::packets::damage_event::DamageEvent1_19_4PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            source_type_id: VarInt(300),
            source_cause_id: VarInt(300),
            source_direct_id: VarInt(300),
            source_position: Some(Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }),
        };
        assert_roundtrip("minecraft:damage_event/play/clientbound @1.19.4", &v);
    }
}

#[test]
fn coverage_debug_block_value_play_clientbound() {
    // minecraft:debug/block_value / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_block_value::debug_block_value_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", debug_block_value_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", debug_block_value_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug/block_value/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_block_value_play_clientbound() {
    // minecraft:debug/block_value / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::debug_block_value::DebugBlockValue1_21_9PlayClientbound;
        let v = P {
            block_pos: Position { x: 100, y: 200, z: 300 },
            update: Box::default(),
        };
        assert_roundtrip("minecraft:debug/block_value/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_debug_chunk_value_play_clientbound() {
    // minecraft:debug/chunk_value / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_chunk_value::debug_chunk_value_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", debug_chunk_value_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", debug_chunk_value_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug/chunk_value/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_chunk_value_play_clientbound() {
    // minecraft:debug/chunk_value / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::debug_chunk_value::DebugChunkValue1_21_9PlayClientbound;
        let v = P {
            chunk_pos: Box::default(),
            update: Box::default(),
        };
        assert_roundtrip("minecraft:debug/chunk_value/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_debug_entity_value_play_clientbound() {
    // minecraft:debug/entity_value / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_entity_value::debug_entity_value_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", debug_entity_value_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", debug_entity_value_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug/entity_value/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_entity_value_play_clientbound() {
    // minecraft:debug/entity_value / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::debug_entity_value::DebugEntityValue1_21_9PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            update: Box::default(),
        };
        assert_roundtrip("minecraft:debug/entity_value/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_debug_event_play_clientbound() {
    // minecraft:debug/event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_event::debug_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", debug_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", debug_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug/event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_event_play_clientbound() {
    // minecraft:debug/event / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::debug_event::DebugEvent1_21_9PlayClientbound;
        let v = P {
            event: Box::default(),
        };
        assert_roundtrip("minecraft:debug/event/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_debug_sample_play_clientbound() {
    // minecraft:debug_sample / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_sample::debug_sample_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", debug_sample_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", debug_sample_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug_sample/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_sample_play_clientbound() {
    // minecraft:debug_sample / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::debug_sample::DebugSample1_20_5PlayClientbound;
        let v = P {
            sample: vec![-1i64, 123456789],
            type_: VarInt(300),
        };
        assert_roundtrip("minecraft:debug_sample/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_debug_sample_subscription_play_serverbound() {
    // minecraft:debug_sample_subscription / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_sample_subscription::debug_sample_subscription_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
    ].iter().map(|v| format!("{:?}", debug_sample_subscription_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", debug_sample_subscription_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug_sample_subscription/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_sample_subscription_play_serverbound() {
    // minecraft:debug_sample_subscription / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::debug_sample_subscription::DebugSampleSubscription1_20_5PlayServerbound;
        let v = P {
            type_: VarInt(300),
        };
        assert_roundtrip("minecraft:debug_sample_subscription/play/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_debug_subscription_request_play_serverbound() {
    // minecraft:debug_subscription_request / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::debug_subscription_request::debug_subscription_request_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", debug_subscription_request_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", debug_subscription_request_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:debug_subscription_request/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_debug_subscription_request_play_serverbound() {
    // minecraft:debug_subscription_request / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::debug_subscription_request::DebugSubscriptionRequest1_21_9PlayServerbound;
        let v = P {
            subscriptions: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:debug_subscription_request/play/serverbound @1.21.9", &v);
    }
}

#[test]
fn coverage_delete_chat_play_clientbound() {
    // minecraft:delete_chat / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::delete_chat::delete_chat_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", delete_chat_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.1",
        "1.19.3",
    ].iter().map(|v| format!("{:?}", delete_chat_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:delete_chat/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_delete_chat_play_clientbound() {
    // minecraft:delete_chat / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.19.1
        type P = qexed_protocol::packets::delete_chat::DeleteChat1_19_1PlayClientbound;
        let v = P {
            signature: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:delete_chat/play/clientbound @1.19.1", &v);
    }
    { // layout #2 @ 1.19.3
        type P = qexed_protocol::packets::delete_chat::DeleteChat1_19_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:delete_chat/play/clientbound @1.19.3", &v);
    }
}

#[test]
fn coverage_destroy_entity_play_clientbound() {
    // minecraft:destroy_entity / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::destroy_entity::destroy_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", destroy_entity_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", destroy_entity_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:destroy_entity/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_destroy_entity_play_clientbound() {
    // minecraft:destroy_entity / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::destroy_entity::DestroyEntity1_17_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
        };
        assert_roundtrip("minecraft:destroy_entity/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_disconnect_configuration_clientbound() {
    // minecraft:disconnect / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::disconnect::disconnect_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", disconnect_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", disconnect_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:disconnect/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_disconnect_configuration_clientbound() {
    // minecraft:disconnect / configuration / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::disconnect::Disconnect1_20_2ConfigurationClientbound;
        let v = P {
            reason: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:disconnect/configuration/clientbound @1.20.2", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::disconnect::Disconnect1_20_3ConfigurationClientbound;
        let v = P {
            reason: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:disconnect/configuration/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_disconnect_play_clientbound() {
    // minecraft:disconnect / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::disconnect::disconnect_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", disconnect_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", disconnect_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:disconnect/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_disconnect_play_clientbound() {
    // minecraft:disconnect / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::disconnect::Disconnect1_7_2PlayClientbound;
        let v = P {
            reason: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:disconnect/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::disconnect::Disconnect1_20_3PlayClientbound;
        let v = P {
            reason: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:disconnect/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_disguised_chat_play_clientbound() {
    // minecraft:disguised_chat / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::disguised_chat::disguised_chat_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", disguised_chat_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.3",
        "1.20.3",
        "1.21.0",
    ].iter().map(|v| format!("{:?}", disguised_chat_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:disguised_chat/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_disguised_chat_play_clientbound() {
    // minecraft:disguised_chat / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.19.3
        type P = qexed_protocol::packets::disguised_chat::DisguisedChat1_19_3PlayClientbound;
        let v = P {
            message: "中文abc".to_string(),
            type_: VarInt(300),
            name: "中文abc".to_string(),
            target: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:disguised_chat/play/clientbound @1.19.3", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::disguised_chat::DisguisedChat1_20_3PlayClientbound;
        let v = P {
            message: Tag::Int(-42),
            type_: VarInt(300),
            name: Tag::Int(-42),
            target: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:disguised_chat/play/clientbound @1.20.3", &v);
    }
    { // layout #3 @ 1.21.0
        type P = qexed_protocol::packets::disguised_chat::DisguisedChat1_21_0PlayClientbound;
        let v = P {
            message: Tag::Int(-42),
            type_: Box::default(),
            name: Tag::Int(-42),
            target: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:disguised_chat/play/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_edit_book_play_serverbound() {
    // minecraft:edit_book / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::edit_book::edit_book_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", edit_book_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.17.1",
    ].iter().map(|v| format!("{:?}", edit_book_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:edit_book/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_edit_book_play_serverbound() {
    // minecraft:edit_book / play / serverbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::edit_book::EditBook1_13_0PlayServerbound;
        let v = P {
            new_book_v2: Default::default(),
            signing_v2: true,
        };
        assert_roundtrip("minecraft:edit_book/play/serverbound @1.13.0", &v);
    }
    { // layout #2 @ 1.13.1
        type P = qexed_protocol::packets::edit_book::EditBook1_13_1PlayServerbound;
        let v = P {
            new_book_v2: Default::default(),
            signing_v2: true,
            hand_v2: VarInt(300),
        };
        assert_roundtrip("minecraft:edit_book/play/serverbound @1.13.1", &v);
    }
    { // layout #3 @ 1.13.2
        type P = qexed_protocol::packets::edit_book::EditBook1_13_2PlayServerbound;
        let v = P {
            new_book: Default::default(),
            signing: true,
            hand: VarInt(300),
        };
        assert_roundtrip("minecraft:edit_book/play/serverbound @1.13.2", &v);
    }
    { // layout #4 @ 1.17.1
        type P = qexed_protocol::packets::edit_book::EditBook1_17_1PlayServerbound;
        let v = P {
            hand: VarInt(300),
            pages: vec!["a".to_string(), "中文".to_string()],
            title: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:edit_book/play/serverbound @1.17.1", &v);
    }
}

#[test]
fn coverage_entity_play_clientbound() {
    // minecraft:entity / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::entity::entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
    ].iter().map(|v| format!("{:?}", entity_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", entity_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:entity/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_entity_play_clientbound() {
    // minecraft:entity / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::entity::Entity1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
        };
        assert_roundtrip("minecraft:entity/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::entity::Entity1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
        };
        assert_roundtrip("minecraft:entity/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_entity_event_play_clientbound() {
    // minecraft:entity_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::entity_event::entity_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", entity_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", entity_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:entity_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_entity_event_play_clientbound() {
    // minecraft:entity_event / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::entity_event::EntityEvent1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            entity_status: -5i8,
        };
        assert_roundtrip("minecraft:entity_event/play/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_entity_position_sync_play_clientbound() {
    // minecraft:entity_position_sync / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::entity_position_sync::entity_position_sync_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", entity_position_sync_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
        "26.3.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", entity_position_sync_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:entity_position_sync/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_entity_position_sync_play_clientbound() {
    // minecraft:entity_position_sync / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::entity_position_sync::EntityPositionSync1_21_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            dx: -3.25f64,
            dy: -3.25f64,
            dz: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:entity_position_sync/play/clientbound @1.21.2", &v);
    }
    { // layout #2 @ 26.3.0
        type P = qexed_protocol::packets::entity_position_sync::EntityPositionSync26_3_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            position: PositionPath { path_type: VarInt(1), linear: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, steps: vec![PositionStep { position: Vec3f64 { x: 4.5, y: -5.5, z: 6.5 }, tick_offset: VarInt(300) }] },
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:entity_position_sync/play/clientbound @26.3.0", &v);
    }
    { // layout #3 @ 26.4.1
        type P = qexed_protocol::packets::entity_position_sync::EntityPositionSync26_4_1PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            position_v2: PositionPath779 { path_type: VarInt(1), linear: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, steps: vec![PositionStep { position: Vec3f64 { x: 4.5, y: -5.5, z: 6.5 }, tick_offset: VarInt(300) }], start_immediately: true },
            yaw: 1.5f32,
            pitch: 1.5f32,
            head_yaw: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:entity_position_sync/play/clientbound @26.4.1", &v);
    }
}

#[test]
fn coverage_entity_tag_query_play_serverbound() {
    // minecraft:entity_tag_query / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::entity_tag_query::entity_tag_query_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", entity_tag_query_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", entity_tag_query_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:entity_tag_query/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_entity_tag_query_play_serverbound() {
    // minecraft:entity_tag_query / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::entity_tag_query::EntityTagQuery1_13_0PlayServerbound;
        let v = P {
            transaction_id: VarInt(300),
            entity_id: VarInt(300),
        };
        assert_roundtrip("minecraft:entity_tag_query/play/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_explode_play_clientbound() {
    // minecraft:explode / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::explode::explode_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", explode_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.19.3",
        "1.20.3",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", explode_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:explode/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_explode_play_clientbound() {
    // minecraft:explode / play / clientbound, tier=typed, distinct layouts=14
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::explode::Explode1_7_2PlayClientbound;
        let v = P {
            x: 1.5f32,
            y: 1.5f32,
            z: 1.5f32,
            radius: 1.5f32,
            affected_block_offsets: vec![Default::default()],
            player_motion_x: 1.5f32,
            player_motion_y: 1.5f32,
            player_motion_z: 1.5f32,
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.19.3
        type P = qexed_protocol::packets::explode::Explode1_19_3PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            radius_v2: 1.5f32,
            affected_block_offsets_v2: vec![Default::default()],
            player_motion_x_v2: 1.5f32,
            player_motion_y_v2: 1.5f32,
            player_motion_z_v2: 1.5f32,
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.19.3", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::explode::Explode1_20_3PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            radius_v2: 1.5f32,
            affected_block_offsets_v2: vec![Default::default()],
            player_motion_x_v2: 1.5f32,
            player_motion_y_v2: 1.5f32,
            player_motion_z_v2: 1.5f32,
            block_interaction_type: VarInt(300),
            small_explosion_particle: Box::default(),
            large_explosion_particle: Box::default(),
            sound_v2: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.20.3", &v);
    }
    { // layout #4 @ 1.20.5
        type P = qexed_protocol::packets::explode::Explode1_20_5PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            radius_v2: 1.5f32,
            affected_block_offsets_v2: vec![Default::default()],
            player_motion_x_v2: 1.5f32,
            player_motion_y_v2: 1.5f32,
            player_motion_z_v2: 1.5f32,
            block_interaction_type: VarInt(300),
            small_explosion_particle_v2: Box::default(),
            large_explosion_particle_v2: Box::default(),
            sound_v3: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.20.5", &v);
    }
    { // layout #5 @ 1.21.0
        type P = qexed_protocol::packets::explode::Explode1_21_0PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            radius_v2: 1.5f32,
            affected_block_offsets_v2: vec![Default::default()],
            player_motion_x_v2: 1.5f32,
            player_motion_y_v2: 1.5f32,
            player_motion_z_v2: 1.5f32,
            block_interaction_type: VarInt(300),
            small_explosion_particle_v3: Box::default(),
            large_explosion_particle_v3: Box::default(),
            sound_v4: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.0", &v);
    }
    { // layout #6 @ 1.21.2
        type P = qexed_protocol::packets::explode::Explode1_21_2PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            player_knockback_v2: Some(Default::default()),
            explosion_particle_v2: Box::default(),
            sound_v5: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.2", &v);
    }
    { // layout #7 @ 1.21.4
        type P = qexed_protocol::packets::explode::Explode1_21_4PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            player_knockback_v3: Some(Default::default()),
            explosion_particle_v3: Box::default(),
            sound_v6: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.4", &v);
    }
    { // layout #8 @ 1.21.5
        type P = qexed_protocol::packets::explode::Explode1_21_5PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            player_knockback_v3: Some(Default::default()),
            explosion_particle_v4: Box::default(),
            sound_v7: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.5", &v);
    }
    { // layout #9 @ 1.21.6
        type P = qexed_protocol::packets::explode::Explode1_21_6PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            player_knockback_v3: Some(Default::default()),
            explosion_particle_v5: Box::default(),
            sound_v8: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.6", &v);
    }
    { // layout #10 @ 1.21.7
        type P = qexed_protocol::packets::explode::Explode1_21_7PlayClientbound;
        let v = P {
            x_v2: -3.25f64,
            y_v2: -3.25f64,
            z_v2: -3.25f64,
            player_knockback_v3: Some(Default::default()),
            explosion_particle_v6: Box::default(),
            sound_v9: Box::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.7", &v);
    }
    { // layout #11 @ 1.21.9
        type P = qexed_protocol::packets::explode::Explode1_21_9PlayClientbound;
        let v = P {
            center: Box::default(),
            radius_v3: 1.5f32,
            block_count: -123456i32,
            player_knockback: Some(Default::default()),
            explosion_particle_v7: Box::default(),
            sound_v10: Box::default(),
            block_particles_v2: vec![Default::default()],
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.9", &v);
    }
    { // layout #12 @ 1.21.11
        type P = qexed_protocol::packets::explode::Explode1_21_11PlayClientbound;
        let v = P {
            center: Box::default(),
            radius_v3: 1.5f32,
            block_count: -123456i32,
            player_knockback: Some(Default::default()),
            explosion_particle_v8: Box::default(),
            sound_v11: Box::default(),
            block_particles_v3: vec![Default::default()],
        };
        assert_roundtrip("minecraft:explode/play/clientbound @1.21.11", &v);
    }
    { // layout #13 @ 26.1.0
        type P = qexed_protocol::packets::explode::Explode26_1_0PlayClientbound;
        let v = P {
            center: Box::default(),
            radius_v3: 1.5f32,
            block_count: -123456i32,
            player_knockback: Some(Default::default()),
            explosion_particle: Box::default(),
            sound: Box::default(),
            block_particles: vec![Default::default()],
        };
        assert_roundtrip("minecraft:explode/play/clientbound @26.1.0", &v);
    }
    { // layout #14 @ 26.4.0
        type P = qexed_protocol::packets::explode::Explode26_4_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:explode/play/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_finish_configuration_configuration_clientbound() {
    // minecraft:finish_configuration / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::finish_configuration::finish_configuration_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", finish_configuration_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", finish_configuration_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:finish_configuration/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_finish_configuration_configuration_clientbound() {
    // minecraft:finish_configuration / configuration / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::finish_configuration::FinishConfigurationConfigurationClientbound1_20_2ConfigurationClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:finish_configuration/configuration/clientbound @1.20.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:finish_configuration/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_finish_configuration_configuration_serverbound() {
    // minecraft:finish_configuration / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::finish_configuration::finish_configuration_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", finish_configuration_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", finish_configuration_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:finish_configuration/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_finish_configuration_configuration_serverbound() {
    // minecraft:finish_configuration / configuration / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::finish_configuration::FinishConfigurationConfigurationServerbound1_20_2ConfigurationServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:finish_configuration/configuration/serverbound @1.20.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:finish_configuration/configuration/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_forget_level_chunk_play_clientbound() {
    // minecraft:forget_level_chunk / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::forget_level_chunk::forget_level_chunk_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", forget_level_chunk_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.20.2",
    ].iter().map(|v| format!("{:?}", forget_level_chunk_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:forget_level_chunk/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_forget_level_chunk_play_clientbound() {
    // minecraft:forget_level_chunk / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::forget_level_chunk::ForgetLevelChunk1_9_0PlayClientbound;
        let v = P {
            chunk_x: -123456i32,
            chunk_z: -123456i32,
        };
        assert_roundtrip("minecraft:forget_level_chunk/play/clientbound @1.9.0", &v);
    }
    { // layout #2 @ 1.20.2
        type P = qexed_protocol::packets::forget_level_chunk::ForgetLevelChunk1_20_2PlayClientbound;
        let v = P {
            chunk_z: -123456i32,
            chunk_x: -123456i32,
        };
        assert_roundtrip("minecraft:forget_level_chunk/play/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_game_event_play_clientbound() {
    // minecraft:game_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::game_event::game_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", game_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", game_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:game_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_game_event_play_clientbound() {
    // minecraft:game_event / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::game_event::GameEvent1_7_2PlayClientbound;
        let v = P {
            reason: 200u8,
            game_mode: 1.5f32,
        };
        assert_roundtrip("minecraft:game_event/play/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_game_rule_values_play_clientbound() {
    // minecraft:game_rule_values / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::game_rule_values::game_rule_values_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", game_rule_values_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.1.0",
    ].iter().map(|v| format!("{:?}", game_rule_values_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:game_rule_values/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_game_rule_values_play_clientbound() {
    // minecraft:game_rule_values / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.1.0
        type P = qexed_protocol::packets::game_rule_values::GameRuleValues26_1_0PlayClientbound;
        let v = P {
            values: vec![GameRule { name: "rule".to_string(), value: "true".to_string() }],
        };
        assert_roundtrip("minecraft:game_rule_values/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_game_test_highlight_pos_play_clientbound() {
    // minecraft:game_test_highlight_pos / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::game_test_highlight_pos::game_test_highlight_pos_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", game_test_highlight_pos_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.9",
    ].iter().map(|v| format!("{:?}", game_test_highlight_pos_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:game_test_highlight_pos/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_game_test_highlight_pos_play_clientbound() {
    // minecraft:game_test_highlight_pos / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.9
        type P = qexed_protocol::packets::game_test_highlight_pos::GameTestHighlightPos1_21_9PlayClientbound;
        let v = P {
            absolute_pos: Position { x: 100, y: 200, z: 300 },
            relative_pos: Position { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:game_test_highlight_pos/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_hello_login_clientbound() {
    // minecraft:hello / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::hello::hello_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", hello_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", hello_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:hello/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_hello_login_clientbound() {
    // minecraft:hello / login / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::hello::Hello1_7_2LoginClientbound;
        let v = P {
            server_id: "中文abc".to_string(),
            public_key_short: ShortByteArray(vec![0x01, 0x02, 0x03]),
            verify_token_short: ShortByteArray(vec![0x01, 0x02, 0x03]),
        };
        assert_roundtrip("minecraft:hello/login/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::hello::Hello1_8_0LoginClientbound;
        let v = P {
            server_id: "中文abc".to_string(),
            public_key: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            verify_token: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:hello/login/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.20.5
        type P = qexed_protocol::packets::hello::Hello1_20_5LoginClientbound;
        let v = P {
            server_id: "中文abc".to_string(),
            public_key: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            verify_token: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            should_authenticate: true,
        };
        assert_roundtrip("minecraft:hello/login/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_hello_login_serverbound() {
    // minecraft:hello / login / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::hello::hello_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", hello_layout(v, "login", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.19.0",
        "1.19.1",
        "1.19.3",
        "1.20.2",
    ].iter().map(|v| format!("{:?}", hello_layout(v, "login", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:hello/login/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_hello_login_serverbound() {
    // minecraft:hello / login / serverbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::hello::Hello1_7_2LoginServerbound;
        let v = P {
            username: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:hello/login/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::hello::Hello1_19_0LoginServerbound;
        let v = P {
            username: "中文abc".to_string(),
            signature: Some(ChatSignature { timestamp: -1234, public_key: ByteArray(vec![0x01]), signature: ByteArray(vec![0x02]) }),
        };
        assert_roundtrip("minecraft:hello/login/serverbound @1.19.0", &v);
    }
    { // layout #3 @ 1.19.1
        type P = qexed_protocol::packets::hello::Hello1_19_1LoginServerbound;
        let v = P {
            username: "中文abc".to_string(),
            signature: Some(ChatSignature { timestamp: -1234, public_key: ByteArray(vec![0x01]), signature: ByteArray(vec![0x02]) }),
            player_uuid_opt: Some(Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10)),
        };
        assert_roundtrip("minecraft:hello/login/serverbound @1.19.1", &v);
    }
    { // layout #4 @ 1.19.3
        type P = qexed_protocol::packets::hello::Hello1_19_3LoginServerbound;
        let v = P {
            username: "中文abc".to_string(),
            player_uuid_opt: Some(Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10)),
        };
        assert_roundtrip("minecraft:hello/login/serverbound @1.19.3", &v);
    }
    { // layout #5 @ 1.20.2
        type P = qexed_protocol::packets::hello::Hello1_20_2LoginServerbound;
        let v = P {
            username: "中文abc".to_string(),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
        };
        assert_roundtrip("minecraft:hello/login/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_hurt_animation_play_clientbound() {
    // minecraft:hurt_animation / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::hurt_animation::hurt_animation_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", hurt_animation_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.4",
    ].iter().map(|v| format!("{:?}", hurt_animation_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:hurt_animation/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_hurt_animation_play_clientbound() {
    // minecraft:hurt_animation / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.4
        type P = qexed_protocol::packets::hurt_animation::HurtAnimation1_19_4PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            yaw: 1.5f32,
        };
        assert_roundtrip("minecraft:hurt_animation/play/clientbound @1.19.4", &v);
    }
}

#[test]
fn coverage_initialize_border_play_clientbound() {
    // minecraft:initialize_border / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::initialize_border::initialize_border_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", initialize_border_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", initialize_border_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:initialize_border/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_initialize_border_play_clientbound() {
    // minecraft:initialize_border / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::initialize_border::InitializeBorder1_17_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            z: -3.25f64,
            old_diameter: -3.25f64,
            new_diameter: -3.25f64,
            speed: VarLong(-1234567890123),
            portal_teleport_boundary: VarInt(300),
            warning_blocks: VarInt(300),
            warning_time: VarInt(300),
        };
        assert_roundtrip("minecraft:initialize_border/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::initialize_border::InitializeBorder1_19_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            z: -3.25f64,
            old_diameter: -3.25f64,
            new_diameter: -3.25f64,
            speed: VarInt(300),
            portal_teleport_boundary: VarInt(300),
            warning_blocks: VarInt(300),
            warning_time: VarInt(300),
        };
        assert_roundtrip("minecraft:initialize_border/play/clientbound @1.19.0", &v);
    }
}

#[test]
fn coverage_intention_handshake_serverbound() {
    // minecraft:intention / handshake / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::intention::intention_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", intention_layout(v, "handshake", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", intention_layout(v, "handshake", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:intention/handshake/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_intention_handshake_serverbound() {
    // minecraft:intention / handshake / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::intention::Intention1_7_2HandshakeServerbound;
        let v = P {
            protocol_version: VarInt(300),
            server_address: "中文abc".to_string(),
            server_port: 60000u16,
            next_state: VarInt(300),
        };
        assert_roundtrip("minecraft:intention/handshake/serverbound @1.7.2", &v);
    }
}

#[test]
fn coverage_interact_play_serverbound() {
    // minecraft:interact / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::interact::interact_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", interact_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.16.0",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", interact_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:interact/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_interact_play_serverbound() {
    // minecraft:interact / play / serverbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::interact::Interact1_7_2PlayServerbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:interact/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::interact::Interact1_8_0PlayServerbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:interact/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::interact::Interact1_9_0PlayServerbound;
        let v = P {
            body_v4: Default::default(),
        };
        assert_roundtrip("minecraft:interact/play/serverbound @1.9.0", &v);
    }
    { // layout #4 @ 1.16.0
        type P = qexed_protocol::packets::interact::Interact1_16_0PlayServerbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:interact/play/serverbound @1.16.0", &v);
    }
    { // layout #5 @ 26.1.0
        type P = qexed_protocol::packets::interact::Interact26_1_0PlayServerbound;
        let v = P {
            target: VarInt(300),
            hand: VarInt(300),
            location: LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]),
            sneaking: true,
        };
        assert_roundtrip("minecraft:interact/play/serverbound @26.1.0", &v);
    }
}

#[test]
fn coverage_jigsaw_generate_play_serverbound() {
    // minecraft:jigsaw_generate / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::jigsaw_generate::jigsaw_generate_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", jigsaw_generate_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.16.0",
    ].iter().map(|v| format!("{:?}", jigsaw_generate_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:jigsaw_generate/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_jigsaw_generate_play_serverbound() {
    // minecraft:jigsaw_generate / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.16.0
        type P = qexed_protocol::packets::jigsaw_generate::JigsawGenerate1_16_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            levels: VarInt(300),
            keep_jigsaws: true,
        };
        assert_roundtrip("minecraft:jigsaw_generate/play/serverbound @1.16.0", &v);
    }
}

#[test]
fn coverage_keep_alive_configuration_clientbound() {
    // minecraft:keep_alive / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::keep_alive::keep_alive_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:keep_alive/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_keep_alive_configuration_clientbound() {
    // minecraft:keep_alive / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_20_2ConfigurationClientbound;
        let v = P {
            id: -1234567890123i64,
        };
        assert_roundtrip("minecraft:keep_alive/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_keep_alive_configuration_serverbound() {
    // minecraft:keep_alive / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::keep_alive::keep_alive_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:keep_alive/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_keep_alive_configuration_serverbound() {
    // minecraft:keep_alive / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_20_2ConfigurationServerbound;
        let v = P {
            id: -1234567890123i64,
        };
        assert_roundtrip("minecraft:keep_alive/configuration/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_keep_alive_play_clientbound() {
    // minecraft:keep_alive / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::keep_alive::keep_alive_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.12.2",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:keep_alive/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_keep_alive_play_clientbound() {
    // minecraft:keep_alive / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_7_2PlayClientbound;
        let v = P {
            id: -123456i32,
        };
        assert_roundtrip("minecraft:keep_alive/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_8_0PlayClientbound;
        let v = P {
            id: VarInt(300),
        };
        assert_roundtrip("minecraft:keep_alive/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.12.2
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_12_2PlayClientbound;
        let v = P {
            id: -1234567890123i64,
        };
        assert_roundtrip("minecraft:keep_alive/play/clientbound @1.12.2", &v);
    }
}

#[test]
fn coverage_keep_alive_play_serverbound() {
    // minecraft:keep_alive / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::keep_alive::keep_alive_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.12.2",
    ].iter().map(|v| format!("{:?}", keep_alive_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:keep_alive/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_keep_alive_play_serverbound() {
    // minecraft:keep_alive / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_7_2PlayServerbound;
        let v = P {
            id: -123456i32,
        };
        assert_roundtrip("minecraft:keep_alive/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_8_0PlayServerbound;
        let v = P {
            id: VarInt(300),
        };
        assert_roundtrip("minecraft:keep_alive/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.12.2
        type P = qexed_protocol::packets::keep_alive::KeepAlive1_12_2PlayServerbound;
        let v = P {
            id: -1234567890123i64,
        };
        assert_roundtrip("minecraft:keep_alive/play/serverbound @1.12.2", &v);
    }
}

#[test]
fn coverage_key_login_clientbound() {
    // minecraft:key / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::key::key_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", key_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.4.0",
    ].iter().map(|v| format!("{:?}", key_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:key/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_key_login_clientbound() {
    // minecraft:key / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.4.0
        type P = qexed_protocol::packets::key::Key26_4_0LoginClientbound;
        let v = P {
            salt: -1234567890123i64,
            server_name: "中文abc".to_string(),
            public_key: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            should_authenticate: true,
        };
        assert_roundtrip("minecraft:key/login/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_key_login_serverbound() {
    // minecraft:key / login / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::key::key_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", key_layout(v, "login", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.19.0",
        "1.19.3",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", key_layout(v, "login", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:key/login/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_key_login_serverbound() {
    // minecraft:key / login / serverbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::key::Key1_7_2LoginServerbound;
        let v = P {
            shared_secret_short: ShortByteArray(vec![0x01, 0x02, 0x03]),
            verify_token_short: ShortByteArray(vec![0x01, 0x02, 0x03]),
        };
        assert_roundtrip("minecraft:key/login/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::key::Key1_8_0LoginServerbound;
        let v = P {
            shared_secret: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            verify_token_legacy: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:key/login/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.19.0
        type P = qexed_protocol::packets::key::Key1_19_0LoginServerbound;
        let v = P {
            shared_secret: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            crypto: Either::Left(LegacyVerifyToken { verify_token: ByteArray(vec![0x01, 0x02, 0x03]) }),
        };
        assert_roundtrip("minecraft:key/login/serverbound @1.19.0", &v);
    }
    { // layout #4 @ 1.19.3
        type P = qexed_protocol::packets::key::Key1_19_3LoginServerbound;
        let v = P {
            shared_secret: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            verify_token: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:key/login/serverbound @1.19.3", &v);
    }
    { // layout #5 @ 26.4.0
        type P = qexed_protocol::packets::key::Key26_4_0LoginServerbound;
        let v = P {
            client_key: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            signature: [0xABu8; 32],
        };
        assert_roundtrip("minecraft:key/login/serverbound @26.4.0", &v);
    }
}

#[test]
fn coverage_legacy_server_list_ping_handshake_serverbound() {
    // minecraft:legacy_server_list_ping / handshake / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::legacy_server_list_ping::legacy_server_list_ping_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
    ].iter().map(|v| format!("{:?}", legacy_server_list_ping_layout(v, "handshake", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", legacy_server_list_ping_layout(v, "handshake", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:legacy_server_list_ping/handshake/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_legacy_server_list_ping_handshake_serverbound() {
    // minecraft:legacy_server_list_ping / handshake / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::legacy_server_list_ping::LegacyServerListPing1_7_2HandshakeServerbound;
        let v = P {
            payload: 200u8,
        };
        assert_roundtrip("minecraft:legacy_server_list_ping/handshake/serverbound @1.7.2", &v);
    }
}

#[test]
fn coverage_level_chunk_with_light_play_clientbound() {
    // minecraft:level_chunk_with_light / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::level_chunk_with_light::level_chunk_with_light_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", level_chunk_with_light_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.9.3",
        "1.14.0",
        "1.15.0",
        "1.16.0",
        "1.16.2",
        "1.17.0",
        "1.18.0",
        "1.20.0",
        "1.20.2",
        "1.21.5",
        "1.21.6",
    ].iter().map(|v| format!("{:?}", level_chunk_with_light_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:level_chunk_with_light/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_level_chunk_with_light_play_clientbound() {
    // minecraft:level_chunk_with_light / play / clientbound, tier=typed, distinct layouts=14
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_7_2PlayClientbound;
        let v = P {
            x: -123456i32,
            z: -123456i32,
            ground_up: true,
            bit_map_v2: 60000u16,
            add_bit_map: 60000u16,
            compressed_chunk_data: vec![0xDEu8, 0xAD, 0xBE, 0xEF],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_8_0PlayClientbound;
        let v = P {
            x: -123456i32,
            z: -123456i32,
            ground_up: true,
            bit_map_v2: 60000u16,
            chunk_data_v2: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_9_0PlayClientbound;
        let v = P {
            x: -123456i32,
            z: -123456i32,
            ground_up: true,
            bit_map: VarInt(300),
            chunk_data_v3: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.9.3
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_9_3PlayClientbound;
        let v = P {
            x: -123456i32,
            z: -123456i32,
            ground_up: true,
            bit_map: VarInt(300),
            chunk_data_v3: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            block_entities: vec![Tag::Int(-42)],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.9.3", &v);
    }
    { // layout #5 @ 1.14.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_14_0PlayClientbound;
        let v = P {
            x: -123456i32,
            z: -123456i32,
            ground_up: true,
            bit_map: VarInt(300),
            heightmaps_v2: Tag::Int(-42),
            chunk_data_v4: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            block_entities_v2: vec![Tag::Int(-42)],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.14.0", &v);
    }
    { // layout #6 @ 1.15.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_15_0PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.15.0", &v);
    }
    { // layout #7 @ 1.16.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_16_0PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.16.0", &v);
    }
    { // layout #8 @ 1.16.2
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_16_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.16.2", &v);
    }
    { // layout #9 @ 1.17.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_17_0PlayClientbound;
        let v = P {
            x_v2: -123456i32,
            z_v2: -123456i32,
            bit_map_v3: vec![-1i64, 123456789],
            heightmaps: Tag::Int(-42),
            biomes: vec![VarInt(300), VarInt(-1), VarInt(0)],
            chunk_data: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            block_entities_v3: vec![Tag::Int(-42)],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.17.0", &v);
    }
    { // layout #10 @ 1.18.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_18_0PlayClientbound;
        let v = P {
            x_v2: -123456i32,
            z_v2: -123456i32,
            heightmaps: Tag::Int(-42),
            chunk_data: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            block_entities_v4: vec![Default::default()],
            trust_edges: true,
            sky_light_mask_v2: vec![-1i64, 123456789],
            block_light_mask_v2: vec![-1i64, 123456789],
            empty_sky_light_mask_v2: vec![-1i64, 123456789],
            empty_block_light_mask_v2: vec![-1i64, 123456789],
            sky_light_v2: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light_v2: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.18.0", &v);
    }
    { // layout #11 @ 1.20.0
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_20_0PlayClientbound;
        let v = P {
            x_v2: -123456i32,
            z_v2: -123456i32,
            heightmaps: Tag::Int(-42),
            chunk_data: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            block_entities_v4: vec![Default::default()],
            sky_light_mask_v2: vec![-1i64, 123456789],
            block_light_mask_v2: vec![-1i64, 123456789],
            empty_sky_light_mask_v2: vec![-1i64, 123456789],
            empty_block_light_mask_v2: vec![-1i64, 123456789],
            sky_light_v2: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light_v2: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.20.0", &v);
    }
    { // layout #12 @ 1.20.2
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_20_2PlayClientbound;
        let v = P {
            x_v2: -123456i32,
            z_v2: -123456i32,
            heightmaps: Tag::Int(-42),
            chunk_data: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            block_entities_v5: vec![Default::default()],
            sky_light_mask_v3: vec![-1i64, 123456789],
            block_light_mask_v3: vec![-1i64, 123456789],
            empty_sky_light_mask_v3: vec![-1i64, 123456789],
            empty_block_light_mask_v3: vec![-1i64, 123456789],
            sky_light_v3: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light_v3: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.20.2", &v);
    }
    { // layout #13 @ 1.21.5
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_21_5PlayClientbound;
        let v = P {
            x_v2: -123456i32,
            z_v2: -123456i32,
            heightmaps_v3: vec![Default::default()],
            chunk_data_v5: Box::default(),
            block_entities_v6: vec![Default::default()],
            sky_light_mask_v4: vec![-1i64, 123456789],
            block_light_mask_v4: vec![-1i64, 123456789],
            empty_sky_light_mask_v4: vec![-1i64, 123456789],
            empty_block_light_mask_v4: vec![-1i64, 123456789],
            sky_light_v4: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light_v4: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.21.5", &v);
    }
    { // layout #14 @ 1.21.6
        type P = qexed_protocol::packets::level_chunk_with_light::LevelChunkWithLight1_21_6PlayClientbound;
        let v = P {
            x_v2: -123456i32,
            z_v2: -123456i32,
            heightmaps_v4: vec![Default::default()],
            chunk_data_v6: Box::default(),
            block_entities_v7: vec![Default::default()],
            sky_light_mask: vec![-1i64, 123456789],
            block_light_mask: vec![-1i64, 123456789],
            empty_sky_light_mask: vec![-1i64, 123456789],
            empty_block_light_mask: vec![-1i64, 123456789],
            sky_light: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:level_chunk_with_light/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_level_event_play_clientbound() {
    // minecraft:level_event / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::level_event::level_event_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", level_event_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", level_event_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:level_event/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_level_event_play_clientbound() {
    // minecraft:level_event / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::level_event::LevelEvent1_7_2PlayClientbound;
        let v = P {
            effect_id: -123456i32,
            location: PositionIbi { x: 100, y: 64, z: -300 },
            data: -123456i32,
            global: true,
        };
        assert_roundtrip("minecraft:level_event/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::level_event::LevelEvent1_8_0PlayClientbound;
        let v = P {
            effect_id: -123456i32,
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            data: -123456i32,
            global: true,
        };
        assert_roundtrip("minecraft:level_event/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::level_event::LevelEvent1_14_0PlayClientbound;
        let v = P {
            effect_id: -123456i32,
            location: Position { x: 100, y: 200, z: 300 },
            data: -123456i32,
            global: true,
        };
        assert_roundtrip("minecraft:level_event/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_level_particles_play_clientbound() {
    // minecraft:level_particles / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::level_particles::level_particles_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", level_particles_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.13.0",
        "1.13.2",
        "1.14.0",
        "1.15.0",
        "1.16.0",
        "1.17.0",
        "1.18.0",
        "1.19.0",
        "1.19.4",
        "1.20.0",
        "1.20.2",
        "1.20.3",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", level_particles_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:level_particles/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_level_particles_play_clientbound() {
    // minecraft:level_particles / play / clientbound, tier=typed, distinct layouts=24
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::level_particles::LevelParticles1_7_2PlayClientbound;
        let v = P {
            particle_name: "中文abc".to_string(),
            x_v2: 1.5f32,
            y_v2: 1.5f32,
            z_v2: 1.5f32,
            offset_x_v2: 1.5f32,
            offset_y_v2: 1.5f32,
            offset_z_v2: 1.5f32,
            particle_data: 1.5f32,
            particles: -123456i32,
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.13.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_13_0PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.13.0", &v);
    }
    { // layout #4 @ 1.13.2
        type P = qexed_protocol::packets::level_particles::LevelParticles1_13_2PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.13.2", &v);
    }
    { // layout #5 @ 1.14.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_14_0PlayClientbound;
        let v = P {
            body_v4: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.14.0", &v);
    }
    { // layout #6 @ 1.15.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_15_0PlayClientbound;
        let v = P {
            body_v5: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.15.0", &v);
    }
    { // layout #7 @ 1.16.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_16_0PlayClientbound;
        let v = P {
            body_v6: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.16.0", &v);
    }
    { // layout #8 @ 1.17.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_17_0PlayClientbound;
        let v = P {
            body_v7: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.17.0", &v);
    }
    { // layout #9 @ 1.18.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_18_0PlayClientbound;
        let v = P {
            body_v8: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.18.0", &v);
    }
    { // layout #10 @ 1.19.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_19_0PlayClientbound;
        let v = P {
            body_v9: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.19.0", &v);
    }
    { // layout #11 @ 1.19.4
        type P = qexed_protocol::packets::level_particles::LevelParticles1_19_4PlayClientbound;
        let v = P {
            body_v10: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.19.4", &v);
    }
    { // layout #12 @ 1.20.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_20_0PlayClientbound;
        let v = P {
            body_v11: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.20.0", &v);
    }
    { // layout #13 @ 1.20.2
        type P = qexed_protocol::packets::level_particles::LevelParticles1_20_2PlayClientbound;
        let v = P {
            body_v12: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.20.2", &v);
    }
    { // layout #14 @ 1.20.3
        type P = qexed_protocol::packets::level_particles::LevelParticles1_20_3PlayClientbound;
        let v = P {
            body_v13: Default::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.20.3", &v);
    }
    { // layout #15 @ 1.20.5
        type P = qexed_protocol::packets::level_particles::LevelParticles1_20_5PlayClientbound;
        let v = P {
            long_distance: true,
            x_v3: -3.25f64,
            y_v3: -3.25f64,
            z_v3: -3.25f64,
            offset_x_v3: 1.5f32,
            offset_y_v3: 1.5f32,
            offset_z_v3: 1.5f32,
            velocity_offset_v2: 1.5f32,
            amount_v2: -123456i32,
            particle_v2: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.20.5", &v);
    }
    { // layout #16 @ 1.21.0
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_0PlayClientbound;
        let v = P {
            long_distance: true,
            x_v3: -3.25f64,
            y_v3: -3.25f64,
            z_v3: -3.25f64,
            offset_x_v3: 1.5f32,
            offset_y_v3: 1.5f32,
            offset_z_v3: 1.5f32,
            velocity_offset_v2: 1.5f32,
            amount_v2: -123456i32,
            particle_v3: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.0", &v);
    }
    { // layout #17 @ 1.21.2
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_2PlayClientbound;
        let v = P {
            long_distance: true,
            x_v3: -3.25f64,
            y_v3: -3.25f64,
            z_v3: -3.25f64,
            offset_x_v3: 1.5f32,
            offset_y_v3: 1.5f32,
            offset_z_v3: 1.5f32,
            velocity_offset_v2: 1.5f32,
            amount_v2: -123456i32,
            particle_v4: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.2", &v);
    }
    { // layout #18 @ 1.21.4
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_4PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle_v5: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.4", &v);
    }
    { // layout #19 @ 1.21.5
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_5PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle_v6: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.5", &v);
    }
    { // layout #20 @ 1.21.6
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_6PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle_v7: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.6", &v);
    }
    { // layout #21 @ 1.21.7
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_7PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle_v8: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.7", &v);
    }
    { // layout #22 @ 1.21.9
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_9PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle_v9: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.9", &v);
    }
    { // layout #23 @ 1.21.11
        type P = qexed_protocol::packets::level_particles::LevelParticles1_21_11PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle_v10: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @1.21.11", &v);
    }
    { // layout #24 @ 26.1.0
        type P = qexed_protocol::packets::level_particles::LevelParticles26_1_0PlayClientbound;
        let v = P {
            long_distance: true,
            always_show: true,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            offset_x: 1.5f32,
            offset_y: 1.5f32,
            offset_z: 1.5f32,
            velocity_offset: 1.5f32,
            amount: -123456i32,
            particle: Box::default(),
        };
        assert_roundtrip("minecraft:level_particles/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_light_update_play_clientbound() {
    // minecraft:light_update / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::light_update::light_update_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", light_update_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.16.0",
        "1.17.0",
        "1.20.0",
    ].iter().map(|v| format!("{:?}", light_update_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:light_update/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_light_update_play_clientbound() {
    // minecraft:light_update / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::light_update::LightUpdate1_14_0PlayClientbound;
        let v = P {
            chunk_x: VarInt(300),
            chunk_z: VarInt(300),
            sky_light_mask: VarInt(300),
            block_light_mask: VarInt(300),
            empty_sky_light_mask: VarInt(300),
            empty_block_light_mask: VarInt(300),
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:light_update/play/clientbound @1.14.0", &v);
    }
    { // layout #2 @ 1.16.0
        type P = qexed_protocol::packets::light_update::LightUpdate1_16_0PlayClientbound;
        let v = P {
            chunk_x: VarInt(300),
            chunk_z: VarInt(300),
            trust_edges: true,
            sky_light_mask: VarInt(300),
            block_light_mask: VarInt(300),
            empty_sky_light_mask: VarInt(300),
            empty_block_light_mask: VarInt(300),
            data_v2: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:light_update/play/clientbound @1.16.0", &v);
    }
    { // layout #3 @ 1.17.0
        type P = qexed_protocol::packets::light_update::LightUpdate1_17_0PlayClientbound;
        let v = P {
            chunk_x: VarInt(300),
            chunk_z: VarInt(300),
            trust_edges: true,
            sky_light_mask: vec![-1i64, 123456789],
            block_light_mask: vec![-1i64, 123456789],
            empty_sky_light_mask: vec![-1i64, 123456789],
            empty_block_light_mask: vec![-1i64, 123456789],
            sky_light: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:light_update/play/clientbound @1.17.0", &v);
    }
    { // layout #4 @ 1.20.0
        type P = qexed_protocol::packets::light_update::LightUpdate1_20_0PlayClientbound;
        let v = P {
            chunk_x: VarInt(300),
            chunk_z: VarInt(300),
            sky_light_mask: vec![-1i64, 123456789],
            block_light_mask: vec![-1i64, 123456789],
            empty_sky_light_mask: vec![-1i64, 123456789],
            empty_block_light_mask: vec![-1i64, 123456789],
            sky_light: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
            block_light: vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]],
        };
        assert_roundtrip("minecraft:light_update/play/clientbound @1.20.0", &v);
    }
}

#[test]
fn coverage_lock_difficulty_play_serverbound() {
    // minecraft:lock_difficulty / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::lock_difficulty::lock_difficulty_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", lock_difficulty_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
    ].iter().map(|v| format!("{:?}", lock_difficulty_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:lock_difficulty/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_lock_difficulty_play_serverbound() {
    // minecraft:lock_difficulty / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::lock_difficulty::LockDifficulty1_14_0PlayServerbound;
        let v = P {
            locked: true,
        };
        assert_roundtrip("minecraft:lock_difficulty/play/serverbound @1.14.0", &v);
    }
}

#[test]
fn coverage_login_play_clientbound() {
    // minecraft:login / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::login::login_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", login_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.2",
        "1.14.0",
        "1.15.0",
        "1.16.0",
        "1.16.2",
        "1.17.0",
        "1.18.0",
        "1.19.0",
        "1.20.0",
        "1.20.2",
        "1.20.5",
        "1.21.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", login_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:login/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_login_play_clientbound() {
    // minecraft:login / play / clientbound, tier=typed, distinct layouts=17
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::login::Login1_7_2PlayClientbound;
        let v = P {
            player_id: -123456i32,
            game_mode: 200u8,
            dimension_id_i8: -5i8,
            difficulty: 200u8,
            max_players_u8: 200u8,
            level_type: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::login::Login1_8_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            game_mode: 200u8,
            dimension_id_i8: -5i8,
            difficulty: 200u8,
            max_players_u8: 200u8,
            level_type: "中文abc".to_string(),
            reduced_debug_info: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.2
        type P = qexed_protocol::packets::login::Login1_9_2PlayClientbound;
        let v = P {
            player_id: -123456i32,
            game_mode: 200u8,
            dimension_id_i32: -123456i32,
            difficulty: 200u8,
            max_players_u8: 200u8,
            level_type: "中文abc".to_string(),
            reduced_debug_info: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.9.2", &v);
    }
    { // layout #4 @ 1.14.0
        type P = qexed_protocol::packets::login::Login1_14_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            game_mode: 200u8,
            dimension_id_i32: -123456i32,
            max_players_u8: 200u8,
            level_type: "中文abc".to_string(),
            chunk_radius_old: VarInt(300),
            reduced_debug_info: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.14.0", &v);
    }
    { // layout #5 @ 1.15.0
        type P = qexed_protocol::packets::login::Login1_15_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            game_mode: 200u8,
            dimension_id_i32: -123456i32,
            hashed_seed_old: -1234567890123i64,
            max_players_u8: 200u8,
            level_type: "中文abc".to_string(),
            chunk_radius_old: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.15.0", &v);
    }
    { // layout #6 @ 1.16.0
        type P = qexed_protocol::packets::login::Login1_16_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            game_mode: 200u8,
            previous_game_mode_u8: 200u8,
            levels: vec!["a".to_string(), "中文".to_string()],
            dimension_codec: Tag::Int(-42),
            dimension_legacy_name: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            max_players_u8: 200u8,
            chunk_radius_old: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            is_debug: true,
            is_flat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.16.0", &v);
    }
    { // layout #7 @ 1.16.2
        type P = qexed_protocol::packets::login::Login1_16_2PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            game_mode: 200u8,
            previous_game_mode_u8: 200u8,
            levels: vec!["a".to_string(), "中文".to_string()],
            dimension_codec: Tag::Int(-42),
            dimension_nbt: Tag::Int(-42),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            max_players_legacy: VarInt(300),
            chunk_radius_old: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            is_debug: true,
            is_flat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.16.2", &v);
    }
    { // layout #8 @ 1.17.0
        type P = qexed_protocol::packets::login::Login1_17_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            game_mode: 200u8,
            previous_game_mode: -5i8,
            levels: vec!["a".to_string(), "中文".to_string()],
            dimension_codec: Tag::Int(-42),
            dimension_nbt: Tag::Int(-42),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            max_players_legacy: VarInt(300),
            chunk_radius_old: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            is_debug: true,
            is_flat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.17.0", &v);
    }
    { // layout #9 @ 1.18.0
        type P = qexed_protocol::packets::login::Login1_18_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            game_mode: 200u8,
            previous_game_mode: -5i8,
            levels: vec!["a".to_string(), "中文".to_string()],
            dimension_codec: Tag::Int(-42),
            dimension_nbt: Tag::Int(-42),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            max_players_legacy: VarInt(300),
            chunk_radius_old: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            is_debug: true,
            is_flat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.18.0", &v);
    }
    { // layout #10 @ 1.19.0
        type P = qexed_protocol::packets::login::Login1_19_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            game_mode: 200u8,
            previous_game_mode: -5i8,
            levels: vec!["a".to_string(), "中文".to_string()],
            dimension_codec: Tag::Int(-42),
            world_type_old: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            max_players_legacy: VarInt(300),
            chunk_radius_old: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.19.0", &v);
    }
    { // layout #11 @ 1.20.0
        type P = qexed_protocol::packets::login::Login1_20_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            game_mode: 200u8,
            previous_game_mode: -5i8,
            levels: vec!["a".to_string(), "中文".to_string()],
            dimension_codec: Tag::Int(-42),
            world_type_old: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            max_players_legacy: VarInt(300),
            chunk_radius_old: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.20.0", &v);
    }
    { // layout #12 @ 1.20.2
        type P = qexed_protocol::packets::login::Login1_20_2PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            levels: vec!["a".to_string(), "中文".to_string()],
            max_players: VarInt(300),
            chunk_radius: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            do_limited_crafting: true,
            world_type: "中文abc".to_string(),
            world_name: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_mode_764: -5i8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.20.2", &v);
    }
    { // layout #13 @ 1.20.5
        type P = qexed_protocol::packets::login::Login1_20_5PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            levels: vec!["a".to_string(), "中文".to_string()],
            max_players: VarInt(300),
            chunk_radius: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            do_limited_crafting: true,
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type_byte: 200u8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            enforces_secure_chat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.20.5", &v);
    }
    { // layout #14 @ 1.21.2
        type P = qexed_protocol::packets::login::Login1_21_2PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            levels: vec!["a".to_string(), "中文".to_string()],
            max_players: VarInt(300),
            chunk_radius: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            do_limited_crafting: true,
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type_byte: 200u8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            enforces_secure_chat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @1.21.2", &v);
    }
    { // layout #15 @ 26.2.0
        type P = qexed_protocol::packets::login::Login26_2_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            levels: vec!["a".to_string(), "中文".to_string()],
            max_players: VarInt(300),
            chunk_radius: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            do_limited_crafting: true,
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type_byte: 200u8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            online_mode: true,
            enforces_secure_chat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @26.2.0", &v);
    }
    { // layout #16 @ 26.3.0
        type P = qexed_protocol::packets::login::Login26_3_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            levels: vec!["a".to_string(), "中文".to_string()],
            max_players: VarInt(300),
            chunk_radius: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            do_limited_crafting: true,
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type: OptionalVarInt(Some(VarInt(300))),
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            online_mode: true,
            enforces_secure_chat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @26.3.0", &v);
    }
    { // layout #17 @ 26.4.0
        type P = qexed_protocol::packets::login::Login26_4_0PlayClientbound;
        let v = P {
            player_id: -123456i32,
            hardcore: true,
            levels: vec!["a".to_string(), "中文".to_string()],
            max_players: VarInt(300),
            chunk_radius: VarInt(300),
            simulation_distance: VarInt(300),
            reduced_debug_info: true,
            show_death_screen: true,
            do_limited_crafting: true,
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            game_type: VarInt(300),
            previous_game_type: OptionalVarInt(Some(VarInt(300))),
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            online_mode: true,
            enforces_secure_chat: true,
        };
        assert_roundtrip("minecraft:login/play/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_login_acknowledged_login_serverbound() {
    // minecraft:login_acknowledged / login / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::login_acknowledged::login_acknowledged_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", login_acknowledged_layout(v, "login", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", login_acknowledged_layout(v, "login", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:login_acknowledged/login/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_login_acknowledged_login_serverbound() {
    // minecraft:login_acknowledged / login / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::login_acknowledged::LoginAcknowledged1_20_2LoginServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:login_acknowledged/login/serverbound @1.20.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:login_acknowledged/login/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_login_compression_login_clientbound() {
    // minecraft:login_compression / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::login_compression::login_compression_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", login_compression_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", login_compression_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:login_compression/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_login_compression_login_clientbound() {
    // minecraft:login_compression / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::login_compression::LoginCompression1_8_0LoginClientbound;
        let v = P {
            threshold: VarInt(300),
        };
        assert_roundtrip("minecraft:login_compression/login/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_login_disconnect_login_clientbound() {
    // minecraft:login_disconnect / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::login_disconnect::login_disconnect_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", login_disconnect_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", login_disconnect_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:login_disconnect/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_login_disconnect_login_clientbound() {
    // minecraft:login_disconnect / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::login_disconnect::LoginDisconnect1_7_2LoginClientbound;
        let v = P {
            reason: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:login_disconnect/login/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_login_finished_login_clientbound() {
    // minecraft:login_finished / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::login_finished::login_finished_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", login_finished_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.16.0",
        "1.19.0",
        "1.20.5",
        "26.2.0",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", login_finished_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:login_finished/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_login_finished_login_clientbound() {
    // minecraft:login_finished / login / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::login_finished::LoginFinished1_7_2LoginClientbound;
        let v = P {
            uuid_str: "中文abc".to_string(),
            username: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:login_finished/login/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.16.0
        type P = qexed_protocol::packets::login_finished::LoginFinished1_16_0LoginClientbound;
        let v = P {
            uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            username: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:login_finished/login/clientbound @1.16.0", &v);
    }
    { // layout #3 @ 1.19.0
        type P = qexed_protocol::packets::login_finished::LoginFinished1_19_0LoginClientbound;
        let v = P {
            game_profile: GameProfile { uuid: Uuid::from_u128(0x00112233445566778899aabbccddeeff), username: "测试玩家".to_string(), properties: vec![ProfileProperty { name: "k".to_string(), value: "v".to_string(), signature: Some("sig".to_string()) }] },
        };
        assert_roundtrip("minecraft:login_finished/login/clientbound @1.19.0", &v);
    }
    { // layout #4 @ 1.20.5
        type P = qexed_protocol::packets::login_finished::LoginFinished1_20_5LoginClientbound;
        let v = P {
            game_profile: GameProfile { uuid: Uuid::from_u128(0x00112233445566778899aabbccddeeff), username: "测试玩家".to_string(), properties: vec![ProfileProperty { name: "k".to_string(), value: "v".to_string(), signature: Some("sig".to_string()) }] },
            strict_error_handling: true,
        };
        assert_roundtrip("minecraft:login_finished/login/clientbound @1.20.5", &v);
    }
    { // layout #5 @ 26.2.0
        type P = qexed_protocol::packets::login_finished::LoginFinished26_2_0LoginClientbound;
        let v = P {
            game_profile: GameProfile { uuid: Uuid::from_u128(0x00112233445566778899aabbccddeeff), username: "测试玩家".to_string(), properties: vec![ProfileProperty { name: "k".to_string(), value: "v".to_string(), signature: Some("sig".to_string()) }] },
            session_id: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
        };
        assert_roundtrip("minecraft:login_finished/login/clientbound @26.2.0", &v);
    }
    { // layout #6 @ 26.4.0
        type P = qexed_protocol::packets::login_finished::LoginFinished26_4_0LoginClientbound;
        let v = P {
            game_profile: GameProfile { uuid: Uuid::from_u128(0x00112233445566778899aabbccddeeff), username: "测试玩家".to_string(), properties: vec![ProfileProperty { name: "k".to_string(), value: "v".to_string(), signature: Some("sig".to_string()) }] },
            session_id: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            options: 200u8,
        };
        assert_roundtrip("minecraft:login_finished/login/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_low_disk_space_warning_play_clientbound() {
    // minecraft:low_disk_space_warning / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::low_disk_space_warning::low_disk_space_warning_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", low_disk_space_warning_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.1.0",
    ].iter().map(|v| format!("{:?}", low_disk_space_warning_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:low_disk_space_warning/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_low_disk_space_warning_play_clientbound() {
    // minecraft:low_disk_space_warning / play / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 26.1.0
        type P = qexed_protocol::packets::low_disk_space_warning::LowDiskSpaceWarning26_1_0PlayClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:low_disk_space_warning/play/clientbound @26.1.0: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:low_disk_space_warning/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_map_chunk_bulk_play_clientbound() {
    // minecraft:map_chunk_bulk / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::map_chunk_bulk::map_chunk_bulk_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
    ].iter().map(|v| format!("{:?}", map_chunk_bulk_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", map_chunk_bulk_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:map_chunk_bulk/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_map_chunk_bulk_play_clientbound() {
    // minecraft:map_chunk_bulk / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::map_chunk_bulk::MapChunkBulk1_7_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:map_chunk_bulk/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::map_chunk_bulk::MapChunkBulk1_8_0PlayClientbound;
        let v = P {
            sky_light_sent: true,
            meta: vec![Default::default()],
            data: RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F]),
        };
        assert_roundtrip("minecraft:map_chunk_bulk/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_map_item_data_play_clientbound() {
    // minecraft:map_item_data / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::map_item_data::map_item_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", map_item_data_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.13.0",
        "1.14.0",
        "1.17.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", map_item_data_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:map_item_data/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_map_item_data_play_clientbound() {
    // minecraft:map_item_data / play / clientbound, tier=typed, distinct layouts=7
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::map_item_data::MapItemData1_7_2PlayClientbound;
        let v = P {
            item_damage: VarInt(300),
            data: ShortByteArray(vec![0x01, 0x02, 0x03]),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::map_item_data::MapItemData1_8_0PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::map_item_data::MapItemData1_9_0PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.13.0
        type P = qexed_protocol::packets::map_item_data::MapItemData1_13_0PlayClientbound;
        let v = P {
            body_v4: Default::default(),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.13.0", &v);
    }
    { // layout #5 @ 1.14.0
        type P = qexed_protocol::packets::map_item_data::MapItemData1_14_0PlayClientbound;
        let v = P {
            body_v5: Default::default(),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.14.0", &v);
    }
    { // layout #6 @ 1.17.0
        type P = qexed_protocol::packets::map_item_data::MapItemData1_17_0PlayClientbound;
        let v = P {
            body_v6: Default::default(),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.17.0", &v);
    }
    { // layout #7 @ 1.20.3
        type P = qexed_protocol::packets::map_item_data::MapItemData1_20_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:map_item_data/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_merchant_offers_play_clientbound() {
    // minecraft:merchant_offers / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::merchant_offers::merchant_offers_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", merchant_offers_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.3",
        "1.14.4",
        "1.19.0",
        "1.20.2",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", merchant_offers_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:merchant_offers/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_merchant_offers_play_clientbound() {
    // minecraft:merchant_offers / play / clientbound, tier=typed, distinct layouts=15
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_14_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.14.0", &v);
    }
    { // layout #2 @ 1.14.3
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_14_3PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v2: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.14.3", &v);
    }
    { // layout #3 @ 1.14.4
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_14_4PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.14.4", &v);
    }
    { // layout #4 @ 1.19.0
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_19_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v3: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.19.0", &v);
    }
    { // layout #5 @ 1.20.2
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_20_2PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v4: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.20.2", &v);
    }
    { // layout #6 @ 1.20.5
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v5: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.20.5", &v);
    }
    { // layout #7 @ 1.21.0
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v6: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.0", &v);
    }
    { // layout #8 @ 1.21.2
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_2PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v7: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.2", &v);
    }
    { // layout #9 @ 1.21.4
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_4PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v8: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.4", &v);
    }
    { // layout #10 @ 1.21.5
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v9: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.5", &v);
    }
    { // layout #11 @ 1.21.6
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_6PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v10: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.6", &v);
    }
    { // layout #12 @ 1.21.7
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_7PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v11: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.7", &v);
    }
    { // layout #13 @ 1.21.9
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_9PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v12: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.9", &v);
    }
    { // layout #14 @ 1.21.11
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers1_21_11PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v13: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @1.21.11", &v);
    }
    { // layout #15 @ 26.1.0
        type P = qexed_protocol::packets::merchant_offers::MerchantOffers26_1_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            trades: vec![Default::default()],
            villager_level: VarInt(300),
            experience: VarInt(300),
            is_regular_villager: true,
            can_restock_v14: true,
        };
        assert_roundtrip("minecraft:merchant_offers/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_message_header_play_clientbound() {
    // minecraft:message_header / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::message_header::message_header_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.1",
        "1.19.2",
    ].iter().map(|v| format!("{:?}", message_header_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.1",
    ].iter().map(|v| format!("{:?}", message_header_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:message_header/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_message_header_play_clientbound() {
    // minecraft:message_header / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.1
        type P = qexed_protocol::packets::message_header::MessageHeader1_19_1PlayClientbound;
        let v = P {
            previous_signature: Some(ByteArray(vec![0x01, 0x02, 0x03])),
            sender_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            signature: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
            message_hash: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:message_header/play/clientbound @1.19.1", &v);
    }
}

#[test]
fn coverage_mount_screen_open_play_clientbound() {
    // minecraft:mount_screen_open / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::mount_screen_open::mount_screen_open_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", mount_screen_open_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", mount_screen_open_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:mount_screen_open/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_mount_screen_open_play_clientbound() {
    // minecraft:mount_screen_open / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::mount_screen_open::MountScreenOpen1_14_0PlayClientbound;
        let v = P {
            window_id: 200u8,
            nb_slots: VarInt(300),
            entity_id: -123456i32,
        };
        assert_roundtrip("minecraft:mount_screen_open/play/clientbound @1.14.0", &v);
    }
    { // layout #2 @ 1.20.5
        type P = qexed_protocol::packets::mount_screen_open::MountScreenOpen1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            nb_slots: VarInt(300),
            entity_id: -123456i32,
        };
        assert_roundtrip("minecraft:mount_screen_open/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_move_entity_pos_play_clientbound() {
    // minecraft:move_entity_pos / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_entity_pos::move_entity_pos_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_entity_pos_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "26.3.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_entity_pos_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_entity_pos/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_entity_pos_play_clientbound() {
    // minecraft:move_entity_pos / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_entity_pos::MoveEntityPos1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            d_x_v2: -5i8,
            d_y_v2: -5i8,
            d_z_v2: -5i8,
        };
        assert_roundtrip("minecraft:move_entity_pos/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::move_entity_pos::MoveEntityPos1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            d_x_v3: -5i8,
            d_y_v3: -5i8,
            d_z_v3: -5i8,
            on_ground_v2: true,
        };
        assert_roundtrip("minecraft:move_entity_pos/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::move_entity_pos::MoveEntityPos1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            d_x: -1234i16,
            d_y: -1234i16,
            d_z: -1234i16,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_entity_pos/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 26.3.0
        type P = qexed_protocol::packets::move_entity_pos::MoveEntityPos26_3_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            delta: MoveEntityDelta { on_ground: true, linear: Vec3i16 { x: -1, y: 2, z: -3 }, steps: vec![VecDeltaStep { tick_offset: VarInt(300), delta: Vec3i16 { x: 10, y: -20, z: 30 } }] },
        };
        assert_roundtrip("minecraft:move_entity_pos/play/clientbound @26.3.0", &v);
    }
    { // layout #5 @ 26.4.1
        type P = qexed_protocol::packets::move_entity_pos::MoveEntityPos26_4_1PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            delta_v2: MoveEntityDelta779 { on_ground: true, start_immediately: true, linear: Vec3i16 { x: -1, y: 2, z: -3 }, steps: vec![VecDeltaStep { tick_offset: VarInt(300), delta: Vec3i16 { x: 10, y: -20, z: 30 } }] },
        };
        assert_roundtrip("minecraft:move_entity_pos/play/clientbound @26.4.1", &v);
    }
}

#[test]
fn coverage_move_entity_pos_rot_play_clientbound() {
    // minecraft:move_entity_pos_rot / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_entity_pos_rot::move_entity_pos_rot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_entity_pos_rot_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "26.3.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_entity_pos_rot_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_entity_pos_rot/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_entity_pos_rot_play_clientbound() {
    // minecraft:move_entity_pos_rot / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_entity_pos_rot::MoveEntityPosRot1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            d_x_v2: -5i8,
            d_y_v2: -5i8,
            d_z_v2: -5i8,
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:move_entity_pos_rot/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::move_entity_pos_rot::MoveEntityPosRot1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            d_x_v3: -5i8,
            d_y_v3: -5i8,
            d_z_v3: -5i8,
            yaw: -5i8,
            pitch: -5i8,
            on_ground_v2: true,
        };
        assert_roundtrip("minecraft:move_entity_pos_rot/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::move_entity_pos_rot::MoveEntityPosRot1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            d_x: -1234i16,
            d_y: -1234i16,
            d_z: -1234i16,
            yaw: -5i8,
            pitch: -5i8,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_entity_pos_rot/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 26.3.0
        type P = qexed_protocol::packets::move_entity_pos_rot::MoveEntityPosRot26_3_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            delta: MoveEntityDelta { on_ground: true, linear: Vec3i16 { x: -1, y: 2, z: -3 }, steps: vec![VecDeltaStep { tick_offset: VarInt(300), delta: Vec3i16 { x: 10, y: -20, z: 30 } }] },
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:move_entity_pos_rot/play/clientbound @26.3.0", &v);
    }
    { // layout #5 @ 26.4.1
        type P = qexed_protocol::packets::move_entity_pos_rot::MoveEntityPosRot26_4_1PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            delta_v2: MoveEntityDelta779 { on_ground: true, start_immediately: true, linear: Vec3i16 { x: -1, y: 2, z: -3 }, steps: vec![VecDeltaStep { tick_offset: VarInt(300), delta: Vec3i16 { x: 10, y: -20, z: 30 } }] },
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:move_entity_pos_rot/play/clientbound @26.4.1", &v);
    }
}

#[test]
fn coverage_move_entity_rot_play_clientbound() {
    // minecraft:move_entity_rot / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_entity_rot::move_entity_rot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_entity_rot_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", move_entity_rot_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_entity_rot/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_entity_rot_play_clientbound() {
    // minecraft:move_entity_rot / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_entity_rot::MoveEntityRot1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:move_entity_rot/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::move_entity_rot::MoveEntityRot1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            yaw: -5i8,
            pitch: -5i8,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_entity_rot/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 26.3.0
        type P = qexed_protocol::packets::move_entity_rot::MoveEntityRot26_3_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            on_ground: true,
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:move_entity_rot/play/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_move_minecart_along_track_play_clientbound() {
    // minecraft:move_minecart_along_track / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_minecart_along_track::move_minecart_along_track_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_minecart_along_track_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
    ].iter().map(|v| format!("{:?}", move_minecart_along_track_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_minecart_along_track/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_minecart_along_track_play_clientbound() {
    // minecraft:move_minecart_along_track / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::move_minecart_along_track::MoveMinecartAlongTrack1_21_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            steps: vec![MinecartMoveStep { position: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, velocity: Vec3f64 { x: 0.5, y: 0.25, z: -0.75 }, yaw: -5i8, pitch: 12i8, weight: 2.0 }],
        };
        assert_roundtrip("minecraft:move_minecart_along_track/play/clientbound @1.21.2", &v);
    }
}

#[test]
fn coverage_move_player_pos_play_serverbound() {
    // minecraft:move_player_pos / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_player_pos::move_player_pos_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_player_pos_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", move_player_pos_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_player_pos/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_player_pos_play_serverbound() {
    // minecraft:move_player_pos / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_player_pos::MovePlayerPos1_7_2PlayServerbound;
        let v = P {
            x: -3.25f64,
            stance: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_player_pos/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::move_player_pos::MovePlayerPos1_8_0PlayServerbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_player_pos/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.21.2
        type P = qexed_protocol::packets::move_player_pos::MovePlayerPos1_21_2PlayServerbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            flags: 200u8,
        };
        assert_roundtrip("minecraft:move_player_pos/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_move_player_pos_rot_play_serverbound() {
    // minecraft:move_player_pos_rot / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_player_pos_rot::move_player_pos_rot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_player_pos_rot_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", move_player_pos_rot_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_player_pos_rot/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_player_pos_rot_play_serverbound() {
    // minecraft:move_player_pos_rot / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_player_pos_rot::MovePlayerPosRot1_7_2PlayServerbound;
        let v = P {
            x: -3.25f64,
            stance: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_player_pos_rot/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::move_player_pos_rot::MovePlayerPosRot1_8_0PlayServerbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_player_pos_rot/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.21.2
        type P = qexed_protocol::packets::move_player_pos_rot::MovePlayerPosRot1_21_2PlayServerbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags: 200u8,
        };
        assert_roundtrip("minecraft:move_player_pos_rot/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_move_player_rot_play_serverbound() {
    // minecraft:move_player_rot / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_player_rot::move_player_rot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_player_rot_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", move_player_rot_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_player_rot/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_player_rot_play_serverbound() {
    // minecraft:move_player_rot / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_player_rot::MovePlayerRot1_7_2PlayServerbound;
        let v = P {
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_player_rot/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.21.2
        type P = qexed_protocol::packets::move_player_rot::MovePlayerRot1_21_2PlayServerbound;
        let v = P {
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags: 200u8,
        };
        assert_roundtrip("minecraft:move_player_rot/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_move_player_status_only_play_serverbound() {
    // minecraft:move_player_status_only / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_player_status_only::move_player_status_only_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_player_status_only_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", move_player_status_only_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_player_status_only/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_player_status_only_play_serverbound() {
    // minecraft:move_player_status_only / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::move_player_status_only::MovePlayerStatusOnly1_7_2PlayServerbound;
        let v = P {
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_player_status_only/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.21.2
        type P = qexed_protocol::packets::move_player_status_only::MovePlayerStatusOnly1_21_2PlayServerbound;
        let v = P {
            flags: 200u8,
        };
        assert_roundtrip("minecraft:move_player_status_only/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_move_vehicle_play_clientbound() {
    // minecraft:move_vehicle / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_vehicle::move_vehicle_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_vehicle_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
    ].iter().map(|v| format!("{:?}", move_vehicle_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_vehicle/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_vehicle_play_clientbound() {
    // minecraft:move_vehicle / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::move_vehicle::MoveVehiclePlayClientbound1_9_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:move_vehicle/play/clientbound @1.9.0", &v);
    }
}

#[test]
fn coverage_move_vehicle_play_serverbound() {
    // minecraft:move_vehicle / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::move_vehicle::move_vehicle_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", move_vehicle_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.21.4",
    ].iter().map(|v| format!("{:?}", move_vehicle_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:move_vehicle/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_move_vehicle_play_serverbound() {
    // minecraft:move_vehicle / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::move_vehicle::MoveVehiclePlayServerbound1_9_0PlayServerbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:move_vehicle/play/serverbound @1.9.0", &v);
    }
    { // layout #2 @ 1.21.4
        type P = qexed_protocol::packets::move_vehicle::MoveVehiclePlayServerbound1_21_4PlayServerbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:move_vehicle/play/serverbound @1.21.4", &v);
    }
}

#[test]
fn coverage_named_entity_spawn_play_clientbound() {
    // minecraft:named_entity_spawn / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::named_entity_spawn::named_entity_spawn_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
    ].iter().map(|v| format!("{:?}", named_entity_spawn_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.12.0",
        "1.13.0",
        "1.13.2",
        "1.14.0",
        "1.15.0",
    ].iter().map(|v| format!("{:?}", named_entity_spawn_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:named_entity_spawn/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_named_entity_spawn_play_clientbound() {
    // minecraft:named_entity_spawn / play / clientbound, tier=typed, distinct layouts=8
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: "中文abc".to_string(),
            player_name: "中文abc".to_string(),
            data: vec![Default::default()],
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
            current_item_v2: -1234i16,
            metadata_v2: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
            current_item: -1234i16,
            metadata_v3: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.12.0
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_12_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            metadata_v4: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.12.0", &v);
    }
    { // layout #5 @ 1.13.0
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_13_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            metadata_v5: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.13.0", &v);
    }
    { // layout #6 @ 1.13.2
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_13_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            metadata_v6: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.13.2", &v);
    }
    { // layout #7 @ 1.14.0
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_14_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            metadata_v7: Box::default(),
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.14.0", &v);
    }
    { // layout #8 @ 1.15.0
        type P = qexed_protocol::packets::named_entity_spawn::NamedEntitySpawn1_15_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            player_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:named_entity_spawn/play/clientbound @1.15.0", &v);
    }
}

#[test]
fn coverage_named_sound_effect_play_clientbound() {
    // minecraft:named_sound_effect / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::named_sound_effect::named_sound_effect_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
    ].iter().map(|v| format!("{:?}", named_sound_effect_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.9.0",
        "1.10.0",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", named_sound_effect_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:named_sound_effect/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_named_sound_effect_play_clientbound() {
    // minecraft:named_sound_effect / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::named_sound_effect::NamedSoundEffect1_7_2PlayClientbound;
        let v = P {
            sound_name: "中文abc".to_string(),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 200u8,
        };
        assert_roundtrip("minecraft:named_sound_effect/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.9.0
        type P = qexed_protocol::packets::named_sound_effect::NamedSoundEffect1_9_0PlayClientbound;
        let v = P {
            sound_name: "中文abc".to_string(),
            sound_category: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 200u8,
        };
        assert_roundtrip("minecraft:named_sound_effect/play/clientbound @1.9.0", &v);
    }
    { // layout #3 @ 1.10.0
        type P = qexed_protocol::packets::named_sound_effect::NamedSoundEffect1_10_0PlayClientbound;
        let v = P {
            sound_name: "中文abc".to_string(),
            sound_category: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:named_sound_effect/play/clientbound @1.10.0", &v);
    }
    { // layout #4 @ 1.19.0
        type P = qexed_protocol::packets::named_sound_effect::NamedSoundEffect1_19_0PlayClientbound;
        let v = P {
            sound_name: "中文abc".to_string(),
            sound_category: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 1.5f32,
            seed: -1234567890123i64,
        };
        assert_roundtrip("minecraft:named_sound_effect/play/clientbound @1.19.0", &v);
    }
}

#[test]
fn coverage_open_book_play_clientbound() {
    // minecraft:open_book / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::open_book::open_book_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", open_book_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
    ].iter().map(|v| format!("{:?}", open_book_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:open_book/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_open_book_play_clientbound() {
    // minecraft:open_book / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::open_book::OpenBook1_14_0PlayClientbound;
        let v = P {
            hand: VarInt(300),
        };
        assert_roundtrip("minecraft:open_book/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_open_screen_play_clientbound() {
    // minecraft:open_screen / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::open_screen::open_screen_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", open_screen_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", open_screen_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:open_screen/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_open_screen_play_clientbound() {
    // minecraft:open_screen / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::open_screen::OpenScreen1_7_2PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:open_screen/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::open_screen::OpenScreen1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:open_screen/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::open_screen::OpenScreen1_14_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            inventory_type: VarInt(300),
            window_title: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:open_screen/play/clientbound @1.14.0", &v);
    }
    { // layout #4 @ 1.20.3
        type P = qexed_protocol::packets::open_screen::OpenScreen1_20_3PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            inventory_type: VarInt(300),
            window_title_v2: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:open_screen/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_open_sign_editor_play_clientbound() {
    // minecraft:open_sign_editor / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::open_sign_editor::open_sign_editor_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", open_sign_editor_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
        "1.20.0",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", open_sign_editor_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:open_sign_editor/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_open_sign_editor_play_clientbound() {
    // minecraft:open_sign_editor / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::open_sign_editor::OpenSignEditor1_7_2PlayClientbound;
        let v = P {
            location: Vec3i32 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:open_sign_editor/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::open_sign_editor::OpenSignEditor1_8_0PlayClientbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:open_sign_editor/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::open_sign_editor::OpenSignEditor1_14_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:open_sign_editor/play/clientbound @1.14.0", &v);
    }
    { // layout #4 @ 1.20.0
        type P = qexed_protocol::packets::open_sign_editor::OpenSignEditor1_20_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            is_front_text: true,
        };
        assert_roundtrip("minecraft:open_sign_editor/play/clientbound @1.20.0", &v);
    }
    { // layout #5 @ 26.3.0
        type P = qexed_protocol::packets::open_sign_editor::OpenSignEditor26_3_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            text_slot: VarInt(300),
        };
        assert_roundtrip("minecraft:open_sign_editor/play/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_options_applied_login_serverbound() {
    // minecraft:options_applied / login / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::options_applied::options_applied_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", options_applied_layout(v, "login", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.4.0",
    ].iter().map(|v| format!("{:?}", options_applied_layout(v, "login", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:options_applied/login/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_options_applied_login_serverbound() {
    // minecraft:options_applied / login / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 26.4.0
        type P = qexed_protocol::packets::options_applied::OptionsApplied26_4_0LoginServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:options_applied/login/serverbound @26.4.0: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:options_applied/login/serverbound @26.4.0", &v);
    }
}

#[test]
fn coverage_paddle_boat_play_serverbound() {
    // minecraft:paddle_boat / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::paddle_boat::paddle_boat_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", paddle_boat_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
    ].iter().map(|v| format!("{:?}", paddle_boat_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:paddle_boat/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_paddle_boat_play_serverbound() {
    // minecraft:paddle_boat / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::paddle_boat::PaddleBoat1_9_0PlayServerbound;
        let v = P {
            left_paddle: true,
            right_paddle: true,
        };
        assert_roundtrip("minecraft:paddle_boat/play/serverbound @1.9.0", &v);
    }
}

#[test]
fn coverage_pick_item_play_serverbound() {
    // minecraft:pick_item / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pick_item::pick_item_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
    ].iter().map(|v| format!("{:?}", pick_item_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", pick_item_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pick_item/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pick_item_play_serverbound() {
    // minecraft:pick_item / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::pick_item::PickItem1_13_0PlayServerbound;
        let v = P {
            slot: VarInt(300),
        };
        assert_roundtrip("minecraft:pick_item/play/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_pick_item_from_block_play_serverbound() {
    // minecraft:pick_item_from_block / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pick_item_from_block::pick_item_from_block_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", pick_item_from_block_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.4",
    ].iter().map(|v| format!("{:?}", pick_item_from_block_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pick_item_from_block/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pick_item_from_block_play_serverbound() {
    // minecraft:pick_item_from_block / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.4
        type P = qexed_protocol::packets::pick_item_from_block::PickItemFromBlock1_21_4PlayServerbound;
        let v = P {
            position: Position { x: 100, y: 200, z: 300 },
            include_data: true,
        };
        assert_roundtrip("minecraft:pick_item_from_block/play/serverbound @1.21.4", &v);
    }
}

#[test]
fn coverage_pick_item_from_entity_play_serverbound() {
    // minecraft:pick_item_from_entity / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pick_item_from_entity::pick_item_from_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", pick_item_from_entity_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.4",
    ].iter().map(|v| format!("{:?}", pick_item_from_entity_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pick_item_from_entity/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pick_item_from_entity_play_serverbound() {
    // minecraft:pick_item_from_entity / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.4
        type P = qexed_protocol::packets::pick_item_from_entity::PickItemFromEntity1_21_4PlayServerbound;
        let v = P {
            entity_id: VarInt(300),
            include_data: true,
        };
        assert_roundtrip("minecraft:pick_item_from_entity/play/serverbound @1.21.4", &v);
    }
}

#[test]
fn coverage_ping_configuration_clientbound() {
    // minecraft:ping / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::ping::ping_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", ping_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", ping_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:ping/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_ping_configuration_clientbound() {
    // minecraft:ping / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::ping::PingConfigurationClientbound1_20_2ConfigurationClientbound;
        let v = P {
            id: -123456i32,
        };
        assert_roundtrip("minecraft:ping/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_ping_play_clientbound() {
    // minecraft:ping / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::ping::ping_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", ping_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", ping_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:ping/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_ping_play_clientbound() {
    // minecraft:ping / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::ping::PingPlayClientbound1_17_0PlayClientbound;
        let v = P {
            id: -123456i32,
        };
        assert_roundtrip("minecraft:ping/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_ping_request_play_serverbound() {
    // minecraft:ping_request / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::ping_request::ping_request_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", ping_request_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", ping_request_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:ping_request/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_ping_request_play_serverbound() {
    // minecraft:ping_request / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::ping_request::PingRequest1_20_2PlayServerbound;
        let v = P {
            id: -1234567890123i64,
        };
        assert_roundtrip("minecraft:ping_request/play/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_ping_request_status_serverbound() {
    // minecraft:ping_request / status / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::ping_request::ping_request_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", ping_request_layout(v, "status", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", ping_request_layout(v, "status", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:ping_request/status/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_ping_request_status_serverbound() {
    // minecraft:ping_request / status / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::ping_request::PingRequest1_7_2StatusServerbound;
        let v = P {
            time: -1234567890123i64,
        };
        assert_roundtrip("minecraft:ping_request/status/serverbound @1.7.2", &v);
    }
}

#[test]
fn coverage_place_ghost_recipe_play_clientbound() {
    // minecraft:place_ghost_recipe / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::place_ghost_recipe::place_ghost_recipe_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", place_ghost_recipe_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.1",
        "1.13.0",
        "1.20.5",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", place_ghost_recipe_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:place_ghost_recipe/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_place_ghost_recipe_play_clientbound() {
    // minecraft:place_ghost_recipe / play / clientbound, tier=typed, distinct layouts=11
    { // layout #1 @ 1.12.1
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_12_1PlayClientbound;
        let v = P {
            window_id: -5i8,
            recipe_v2: VarInt(300),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.12.1", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_13_0PlayClientbound;
        let v = P {
            window_id: -5i8,
            recipe: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.13.0", &v);
    }
    { // layout #3 @ 1.20.5
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_20_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_v3: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.20.5", &v);
    }
    { // layout #4 @ 1.21.2
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_2PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v2: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.2", &v);
    }
    { // layout #5 @ 1.21.4
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_4PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v3: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.4", &v);
    }
    { // layout #6 @ 1.21.5
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_5PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v4: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.5", &v);
    }
    { // layout #7 @ 1.21.6
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_6PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v5: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.6", &v);
    }
    { // layout #8 @ 1.21.7
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_7PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v6: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.7", &v);
    }
    { // layout #9 @ 1.21.9
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_9PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v7: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.9", &v);
    }
    { // layout #10 @ 1.21.11
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe1_21_11PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display_v8: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @1.21.11", &v);
    }
    { // layout #11 @ 26.1.0
        type P = qexed_protocol::packets::place_ghost_recipe::PlaceGhostRecipe26_1_0PlayClientbound;
        let v = P {
            window_id: VarInt(300),
            recipe_display: Box::default(),
        };
        assert_roundtrip("minecraft:place_ghost_recipe/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_place_recipe_play_serverbound() {
    // minecraft:place_recipe / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::place_recipe::place_recipe_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", place_recipe_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.1",
        "1.13.0",
        "1.21.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", place_recipe_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:place_recipe/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_place_recipe_play_serverbound() {
    // minecraft:place_recipe / play / serverbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.12.1
        type P = qexed_protocol::packets::place_recipe::PlaceRecipe1_12_1PlayServerbound;
        let v = P {
            window_id: -5i8,
            recipe_v2: VarInt(300),
            make_all: true,
        };
        assert_roundtrip("minecraft:place_recipe/play/serverbound @1.12.1", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::place_recipe::PlaceRecipe1_13_0PlayServerbound;
        let v = P {
            window_id: -5i8,
            recipe: "中文abc".to_string(),
            make_all: true,
        };
        assert_roundtrip("minecraft:place_recipe/play/serverbound @1.13.0", &v);
    }
    { // layout #3 @ 1.21.0
        type P = qexed_protocol::packets::place_recipe::PlaceRecipe1_21_0PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            recipe_v3: "中文abc".to_string(),
            make_all: true,
        };
        assert_roundtrip("minecraft:place_recipe/play/serverbound @1.21.0", &v);
    }
    { // layout #4 @ 1.21.2
        type P = qexed_protocol::packets::place_recipe::PlaceRecipe1_21_2PlayServerbound;
        let v = P {
            window_id: VarInt(300),
            recipe_id: VarInt(300),
            make_all: true,
        };
        assert_roundtrip("minecraft:place_recipe/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_player_abilities_play_clientbound() {
    // minecraft:player_abilities / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_abilities::player_abilities_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_abilities_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", player_abilities_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_abilities/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_abilities_play_clientbound() {
    // minecraft:player_abilities / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::player_abilities::PlayerAbilitiesPlayClientbound1_7_2PlayClientbound;
        let v = P {
            flags: -5i8,
            flying_speed: 1.5f32,
            walking_speed: 1.5f32,
        };
        assert_roundtrip("minecraft:player_abilities/play/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_player_abilities_play_serverbound() {
    // minecraft:player_abilities / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_abilities::player_abilities_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_abilities_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.16.0",
    ].iter().map(|v| format!("{:?}", player_abilities_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_abilities/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_abilities_play_serverbound() {
    // minecraft:player_abilities / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::player_abilities::PlayerAbilitiesPlayServerbound1_7_2PlayServerbound;
        let v = P {
            flags: -5i8,
            flying_speed: 1.5f32,
            walking_speed: 1.5f32,
        };
        assert_roundtrip("minecraft:player_abilities/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.16.0
        type P = qexed_protocol::packets::player_abilities::PlayerAbilitiesPlayServerbound1_16_0PlayServerbound;
        let v = P {
            flags: -5i8,
        };
        assert_roundtrip("minecraft:player_abilities/play/serverbound @1.16.0", &v);
    }
}

#[test]
fn coverage_player_action_play_serverbound() {
    // minecraft:player_action / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_action::player_action_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_action_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", player_action_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_action/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_action_play_serverbound() {
    // minecraft:player_action / play / serverbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::player_action::PlayerAction1_7_2PlayServerbound;
        let v = P {
            status: -5i8,
            location: PositionIbi { x: 100, y: 64, z: -300 },
            face: -5i8,
        };
        assert_roundtrip("minecraft:player_action/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::player_action::PlayerAction1_8_0PlayServerbound;
        let v = P {
            status: VarInt(300),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            face: -5i8,
        };
        assert_roundtrip("minecraft:player_action/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::player_action::PlayerAction1_14_0PlayServerbound;
        let v = P {
            status: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            face: -5i8,
        };
        assert_roundtrip("minecraft:player_action/play/serverbound @1.14.0", &v);
    }
    { // layout #4 @ 1.19.0
        type P = qexed_protocol::packets::player_action::PlayerAction1_19_0PlayServerbound;
        let v = P {
            status: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            face: -5i8,
            sequence: VarInt(300),
        };
        assert_roundtrip("minecraft:player_action/play/serverbound @1.19.0", &v);
    }
}

#[test]
fn coverage_player_chat_play_clientbound() {
    // minecraft:player_chat / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_chat::player_chat_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_chat_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.3",
        "1.20.3",
        "1.21.0",
        "1.21.5",
    ].iter().map(|v| format!("{:?}", player_chat_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_chat/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_chat_play_clientbound() {
    // minecraft:player_chat / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::player_chat::PlayerChat1_19_0PlayClientbound;
        let v = P {
            signed_chat_content: "中文abc".to_string(),
            unsigned_chat_content: Some("中文opt".to_string()),
            type_: VarInt(300),
            sender_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            sender_name: "中文abc".to_string(),
            sender_team: Some("中文opt".to_string()),
            timestamp: -1234567890123i64,
            salt: -1234567890123i64,
            signature: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:player_chat/play/clientbound @1.19.0", &v);
    }
    { // layout #2 @ 1.19.1
        type P = qexed_protocol::packets::player_chat::PlayerChat1_19_1PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:player_chat/play/clientbound @1.19.1", &v);
    }
    { // layout #3 @ 1.19.3
        type P = qexed_protocol::packets::player_chat::PlayerChat1_19_3PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:player_chat/play/clientbound @1.19.3", &v);
    }
    { // layout #4 @ 1.20.3
        type P = qexed_protocol::packets::player_chat::PlayerChat1_20_3PlayClientbound;
        let v = P {
            body_v4: Default::default(),
        };
        assert_roundtrip("minecraft:player_chat/play/clientbound @1.20.3", &v);
    }
    { // layout #5 @ 1.21.0
        type P = qexed_protocol::packets::player_chat::PlayerChat1_21_0PlayClientbound;
        let v = P {
            body_v5: Default::default(),
        };
        assert_roundtrip("minecraft:player_chat/play/clientbound @1.21.0", &v);
    }
    { // layout #6 @ 1.21.5
        type P = qexed_protocol::packets::player_chat::PlayerChat1_21_5PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:player_chat/play/clientbound @1.21.5", &v);
    }
}

#[test]
fn coverage_player_combat_end_play_clientbound() {
    // minecraft:player_combat_end / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_combat_end::player_combat_end_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_combat_end_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.20.0",
    ].iter().map(|v| format!("{:?}", player_combat_end_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_combat_end/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_combat_end_play_clientbound() {
    // minecraft:player_combat_end / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::player_combat_end::PlayerCombatEnd1_17_0PlayClientbound;
        let v = P {
            duration: VarInt(300),
            entity_id: -123456i32,
        };
        assert_roundtrip("minecraft:player_combat_end/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.20.0
        type P = qexed_protocol::packets::player_combat_end::PlayerCombatEnd1_20_0PlayClientbound;
        let v = P {
            duration: VarInt(300),
        };
        assert_roundtrip("minecraft:player_combat_end/play/clientbound @1.20.0", &v);
    }
}

#[test]
fn coverage_player_combat_enter_play_clientbound() {
    // minecraft:player_combat_enter / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_combat_enter::player_combat_enter_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_combat_enter_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", player_combat_enter_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_combat_enter/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_combat_enter_play_clientbound() {
    // minecraft:player_combat_enter / play / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::player_combat_enter::PlayerCombatEnter1_17_0PlayClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:player_combat_enter/play/clientbound @1.17.0: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:player_combat_enter/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_player_combat_kill_play_clientbound() {
    // minecraft:player_combat_kill / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_combat_kill::player_combat_kill_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_combat_kill_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.20.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", player_combat_kill_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_combat_kill/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_combat_kill_play_clientbound() {
    // minecraft:player_combat_kill / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::player_combat_kill::PlayerCombatKill1_17_0PlayClientbound;
        let v = P {
            player_id: VarInt(300),
            entity_id: -123456i32,
            message: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:player_combat_kill/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.20.0
        type P = qexed_protocol::packets::player_combat_kill::PlayerCombatKill1_20_0PlayClientbound;
        let v = P {
            player_id: VarInt(300),
            message: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:player_combat_kill/play/clientbound @1.20.0", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::player_combat_kill::PlayerCombatKill1_20_3PlayClientbound;
        let v = P {
            player_id: VarInt(300),
            message: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:player_combat_kill/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_player_command_play_serverbound() {
    // minecraft:player_command / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_command::player_command_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_command_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", player_command_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_command/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_command_play_serverbound() {
    // minecraft:player_command / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::player_command::PlayerCommand1_7_2PlayServerbound;
        let v = P {
            entity_id: -123456i32,
            action_id: -5i8,
            jump_boost: -123456i32,
        };
        assert_roundtrip("minecraft:player_command/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::player_command::PlayerCommand1_8_0PlayServerbound;
        let v = P {
            entity_id: VarInt(300),
            action_id: VarInt(300),
            jump_boost: VarInt(300),
        };
        assert_roundtrip("minecraft:player_command/play/serverbound @1.8.0", &v);
    }
}

#[test]
fn coverage_player_info_remove_play_clientbound() {
    // minecraft:player_info_remove / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_info_remove::player_info_remove_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_info_remove_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.3",
    ].iter().map(|v| format!("{:?}", player_info_remove_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_info_remove/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_info_remove_play_clientbound() {
    // minecraft:player_info_remove / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.3
        type P = qexed_protocol::packets::player_info_remove::PlayerInfoRemove1_19_3PlayClientbound;
        let v = P {
            players: vec![Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10), Uuid::from_u128(0xffffffffffffffffffffffffffffffff)],
        };
        assert_roundtrip("minecraft:player_info_remove/play/clientbound @1.19.3", &v);
    }
}

#[test]
fn coverage_player_info_update_play_clientbound() {
    // minecraft:player_info_update / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_info_update::player_info_update_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_info_update_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.19.0",
        "1.19.3",
        "1.20.3",
        "1.21.2",
        "1.21.4",
        "1.21.9",
    ].iter().map(|v| format!("{:?}", player_info_update_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_info_update/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_info_update_play_clientbound() {
    // minecraft:player_info_update / play / clientbound, tier=typed, distinct layouts=8
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_7_2PlayClientbound;
        let v = P {
            player_name: "中文abc".to_string(),
            online: true,
            ping: -1234i16,
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.19.0
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_19_0PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.19.0", &v);
    }
    { // layout #4 @ 1.19.3
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_19_3PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.19.3", &v);
    }
    { // layout #5 @ 1.20.3
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_20_3PlayClientbound;
        let v = P {
            body_v4: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.20.3", &v);
    }
    { // layout #6 @ 1.21.2
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_21_2PlayClientbound;
        let v = P {
            body_v5: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.21.2", &v);
    }
    { // layout #7 @ 1.21.4
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_21_4PlayClientbound;
        let v = P {
            body_v6: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.21.4", &v);
    }
    { // layout #8 @ 1.21.9
        type P = qexed_protocol::packets::player_info_update::PlayerInfoUpdate1_21_9PlayClientbound;
        let v = P {
            body_v7: Default::default(),
        };
        assert_roundtrip("minecraft:player_info_update/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_player_input_play_serverbound() {
    // minecraft:player_input / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_input::player_input_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_input_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
    ].iter().map(|v| format!("{:?}", player_input_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_input/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_input_play_serverbound() {
    // minecraft:player_input / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::player_input::PlayerInput1_21_2PlayServerbound;
        let v = P {
            inputs: 200u8,
        };
        assert_roundtrip("minecraft:player_input/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_player_loaded_play_serverbound() {
    // minecraft:player_loaded / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_loaded::player_loaded_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_loaded_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.4",
    ].iter().map(|v| format!("{:?}", player_loaded_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_loaded/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_loaded_play_serverbound() {
    // minecraft:player_loaded / play / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.21.4
        type P = qexed_protocol::packets::player_loaded::PlayerLoaded1_21_4PlayServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:player_loaded/play/serverbound @1.21.4: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:player_loaded/play/serverbound @1.21.4", &v);
    }
}

#[test]
fn coverage_player_look_at_play_clientbound() {
    // minecraft:player_look_at / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_look_at::player_look_at_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_look_at_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", player_look_at_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_look_at/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_look_at_play_clientbound() {
    // minecraft:player_look_at / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::player_look_at::PlayerLookAt1_13_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:player_look_at/play/clientbound @1.13.0", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::player_look_at::PlayerLookAt1_20_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:player_look_at/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_player_position_play_clientbound() {
    // minecraft:player_position / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_position::player_position_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_position_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.17.0",
        "1.20.5",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", player_position_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_position/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_position_play_clientbound() {
    // minecraft:player_position / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::player_position::PlayerPosition1_7_2PlayClientbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            on_ground: true,
        };
        assert_roundtrip("minecraft:player_position/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::player_position::PlayerPosition1_8_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags: -5i8,
        };
        assert_roundtrip("minecraft:player_position/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::player_position::PlayerPosition1_9_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags: -5i8,
            teleport_id: VarInt(300),
        };
        assert_roundtrip("minecraft:player_position/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.17.0
        type P = qexed_protocol::packets::player_position::PlayerPosition1_17_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags: -5i8,
            teleport_id: VarInt(300),
            dismount_vehicle: true,
        };
        assert_roundtrip("minecraft:player_position/play/clientbound @1.17.0", &v);
    }
    { // layout #5 @ 1.20.5
        type P = qexed_protocol::packets::player_position::PlayerPosition1_20_5PlayClientbound;
        let v = P {
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags_v2: 200u8,
            teleport_id_v2: VarInt(300),
        };
        assert_roundtrip("minecraft:player_position/play/clientbound @1.20.5", &v);
    }
    { // layout #6 @ 1.21.2
        type P = qexed_protocol::packets::player_position::PlayerPosition1_21_2PlayClientbound;
        let v = P {
            teleport_id_v2: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            dx: -3.25f64,
            dy: -3.25f64,
            dz: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags_v3: 4000000000u32,
        };
        assert_roundtrip("minecraft:player_position/play/clientbound @1.21.2", &v);
    }
}

#[test]
fn coverage_player_rotation_play_clientbound() {
    // minecraft:player_rotation / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::player_rotation::player_rotation_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", player_rotation_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.9",
    ].iter().map(|v| format!("{:?}", player_rotation_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:player_rotation/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_player_rotation_play_clientbound() {
    // minecraft:player_rotation / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::player_rotation::PlayerRotation1_21_2PlayClientbound;
        let v = P {
            yaw: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:player_rotation/play/clientbound @1.21.2", &v);
    }
    { // layout #2 @ 1.21.9
        type P = qexed_protocol::packets::player_rotation::PlayerRotation1_21_9PlayClientbound;
        let v = P {
            yaw: 1.5f32,
            relative_yaw: true,
            pitch: 1.5f32,
            relative_pitch: true,
        };
        assert_roundtrip("minecraft:player_rotation/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_pong_configuration_serverbound() {
    // minecraft:pong / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pong::pong_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", pong_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", pong_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pong/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pong_configuration_serverbound() {
    // minecraft:pong / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::pong::PongConfigurationServerbound1_20_2ConfigurationServerbound;
        let v = P {
            id: -123456i32,
        };
        assert_roundtrip("minecraft:pong/configuration/serverbound @1.20.2", &v);
    }
}

#[test]
fn coverage_pong_play_serverbound() {
    // minecraft:pong / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pong::pong_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", pong_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", pong_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pong/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pong_play_serverbound() {
    // minecraft:pong / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::pong::PongPlayServerbound1_17_0PlayServerbound;
        let v = P {
            id: -123456i32,
        };
        assert_roundtrip("minecraft:pong/play/serverbound @1.17.0", &v);
    }
}

#[test]
fn coverage_pong_response_play_clientbound() {
    // minecraft:pong_response / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pong_response::pong_response_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", pong_response_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", pong_response_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pong_response/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pong_response_play_clientbound() {
    // minecraft:pong_response / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::pong_response::PongResponse1_20_2PlayClientbound;
        let v = P {
            id: -1234567890123i64,
        };
        assert_roundtrip("minecraft:pong_response/play/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_pong_response_status_clientbound() {
    // minecraft:pong_response / status / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::pong_response::pong_response_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", pong_response_layout(v, "status", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", pong_response_layout(v, "status", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:pong_response/status/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_pong_response_status_clientbound() {
    // minecraft:pong_response / status / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::pong_response::PongResponse1_7_2StatusClientbound;
        let v = P {
            time: -1234567890123i64,
        };
        assert_roundtrip("minecraft:pong_response/status/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_post_effects_configuration_clientbound() {
    // minecraft:post_effects / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::post_effects::post_effects_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", post_effects_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.3.0",
    ].iter().map(|v| format!("{:?}", post_effects_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:post_effects/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_post_effects_configuration_clientbound() {
    // minecraft:post_effects / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.3.0
        type P = qexed_protocol::packets::post_effects::PostEffectsConfigurationClientbound26_3_0ConfigurationClientbound;
        let v = P {
            post_effects: vec!["a".to_string(), "中文".to_string()],
        };
        assert_roundtrip("minecraft:post_effects/configuration/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_post_effects_play_clientbound() {
    // minecraft:post_effects / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::post_effects::post_effects_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", post_effects_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.3.0",
    ].iter().map(|v| format!("{:?}", post_effects_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:post_effects/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_post_effects_play_clientbound() {
    // minecraft:post_effects / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.3.0
        type P = qexed_protocol::packets::post_effects::PostEffectsPlayClientbound26_3_0PlayClientbound;
        let v = P {
            post_effects: vec!["a".to_string(), "中文".to_string()],
        };
        assert_roundtrip("minecraft:post_effects/play/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_prepare_crafting_grid_play_serverbound() {
    // minecraft:prepare_crafting_grid / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::prepare_crafting_grid::prepare_crafting_grid_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.0",
    ].iter().map(|v| format!("{:?}", prepare_crafting_grid_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.0",
    ].iter().map(|v| format!("{:?}", prepare_crafting_grid_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:prepare_crafting_grid/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_prepare_crafting_grid_play_serverbound() {
    // minecraft:prepare_crafting_grid / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.12.0
        type P = qexed_protocol::packets::prepare_crafting_grid::PrepareCraftingGrid1_12_0PlayServerbound;
        let v = P {
            window_id: 200u8,
            action_number: 60000u16,
            return_entry: vec![Default::default()],
            prepare_entry: vec![Default::default()],
        };
        assert_roundtrip("minecraft:prepare_crafting_grid/play/serverbound @1.12.0", &v);
    }
}

#[test]
fn coverage_projectile_power_play_clientbound() {
    // minecraft:projectile_power / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::projectile_power::projectile_power_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", projectile_power_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.21.0",
    ].iter().map(|v| format!("{:?}", projectile_power_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:projectile_power/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_projectile_power_play_clientbound() {
    // minecraft:projectile_power / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::projectile_power::ProjectilePower1_20_5PlayClientbound;
        let v = P {
            id: VarInt(300),
            power: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 },
        };
        assert_roundtrip("minecraft:projectile_power/play/clientbound @1.20.5", &v);
    }
    { // layout #2 @ 1.21.0
        type P = qexed_protocol::packets::projectile_power::ProjectilePower1_21_0PlayClientbound;
        let v = P {
            id: VarInt(300),
            acceleration_power: -3.25f64,
        };
        assert_roundtrip("minecraft:projectile_power/play/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_punch_play_serverbound() {
    // minecraft:punch / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::punch::punch_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", punch_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.3.0",
    ].iter().map(|v| format!("{:?}", punch_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:punch/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_punch_play_serverbound() {
    // minecraft:punch / play / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 26.3.0
        type P = qexed_protocol::packets::punch::Punch26_3_0PlayServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:punch/play/serverbound @26.3.0: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:punch/play/serverbound @26.3.0", &v);
    }
}

#[test]
fn coverage_recipe_book_add_play_clientbound() {
    // minecraft:recipe_book_add / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::recipe_book_add::recipe_book_add_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", recipe_book_add_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", recipe_book_add_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:recipe_book_add/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_recipe_book_add_play_clientbound() {
    // minecraft:recipe_book_add / play / clientbound, tier=typed, distinct layouts=8
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_2PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.2", &v);
    }
    { // layout #2 @ 1.21.4
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_4PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.4", &v);
    }
    { // layout #3 @ 1.21.5
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_5PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.5", &v);
    }
    { // layout #4 @ 1.21.6
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_6PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.6", &v);
    }
    { // layout #5 @ 1.21.7
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_7PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.7", &v);
    }
    { // layout #6 @ 1.21.9
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_9PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.9", &v);
    }
    { // layout #7 @ 1.21.11
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd1_21_11PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @1.21.11", &v);
    }
    { // layout #8 @ 26.1.0
        type P = qexed_protocol::packets::recipe_book_add::RecipeBookAdd26_1_0PlayClientbound;
        let v = P {
            entries: vec![Default::default()],
            replace: true,
        };
        assert_roundtrip("minecraft:recipe_book_add/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_recipe_book_change_settings_play_serverbound() {
    // minecraft:recipe_book_change_settings / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::recipe_book_change_settings::recipe_book_change_settings_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", recipe_book_change_settings_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.16.2",
    ].iter().map(|v| format!("{:?}", recipe_book_change_settings_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:recipe_book_change_settings/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_recipe_book_change_settings_play_serverbound() {
    // minecraft:recipe_book_change_settings / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.16.2
        type P = qexed_protocol::packets::recipe_book_change_settings::RecipeBookChangeSettings1_16_2PlayServerbound;
        let v = P {
            book_id: VarInt(300),
            book_open: true,
            filter_active: true,
        };
        assert_roundtrip("minecraft:recipe_book_change_settings/play/serverbound @1.16.2", &v);
    }
}

#[test]
fn coverage_recipe_book_remove_play_clientbound() {
    // minecraft:recipe_book_remove / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::recipe_book_remove::recipe_book_remove_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", recipe_book_remove_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
    ].iter().map(|v| format!("{:?}", recipe_book_remove_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:recipe_book_remove/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_recipe_book_remove_play_clientbound() {
    // minecraft:recipe_book_remove / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::recipe_book_remove::RecipeBookRemove1_21_2PlayClientbound;
        let v = P {
            recipe_ids: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:recipe_book_remove/play/clientbound @1.21.2", &v);
    }
}

#[test]
fn coverage_recipe_book_seen_recipe_play_serverbound() {
    // minecraft:recipe_book_seen_recipe / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::recipe_book_seen_recipe::recipe_book_seen_recipe_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", recipe_book_seen_recipe_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.16.2",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", recipe_book_seen_recipe_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:recipe_book_seen_recipe/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_recipe_book_seen_recipe_play_serverbound() {
    // minecraft:recipe_book_seen_recipe / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.16.2
        type P = qexed_protocol::packets::recipe_book_seen_recipe::RecipeBookSeenRecipe1_16_2PlayServerbound;
        let v = P {
            recipe_id: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:recipe_book_seen_recipe/play/serverbound @1.16.2", &v);
    }
    { // layout #2 @ 1.21.2
        type P = qexed_protocol::packets::recipe_book_seen_recipe::RecipeBookSeenRecipe1_21_2PlayServerbound;
        let v = P {
            recipe_id: VarInt(300),
        };
        assert_roundtrip("minecraft:recipe_book_seen_recipe/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_recipe_book_settings_play_clientbound() {
    // minecraft:recipe_book_settings / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::recipe_book_settings::recipe_book_settings_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", recipe_book_settings_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.6",
    ].iter().map(|v| format!("{:?}", recipe_book_settings_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:recipe_book_settings/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_recipe_book_settings_play_clientbound() {
    // minecraft:recipe_book_settings / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::recipe_book_settings::RecipeBookSettings1_21_2PlayClientbound;
        let v = P {
            crafting_gui_open: true,
            crafting_filtering_craftable: true,
            smelting_gui_open: true,
            smelting_filtering_craftable: true,
            blast_gui_open: true,
            blast_filtering_craftable: true,
            smoker_gui_open: true,
            smoker_filtering_craftable: true,
        };
        assert_roundtrip("minecraft:recipe_book_settings/play/clientbound @1.21.2", &v);
    }
    { // layout #2 @ 1.21.6
        type P = qexed_protocol::packets::recipe_book_settings::RecipeBookSettings1_21_6PlayClientbound;
        let v = P {
            crafting: RecipeBookSetting { open: true, filtering: false },
            furnace: RecipeBookSetting { open: true, filtering: false },
            blast: RecipeBookSetting { open: true, filtering: false },
            smoker: RecipeBookSetting { open: true, filtering: false },
        };
        assert_roundtrip("minecraft:recipe_book_settings/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_registry_data_configuration_clientbound() {
    // minecraft:registry_data / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::registry_data::registry_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", registry_data_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", registry_data_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:registry_data/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_registry_data_configuration_clientbound() {
    // minecraft:registry_data / configuration / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::registry_data::RegistryData1_20_2ConfigurationClientbound;
        let v = P {
            codec: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:registry_data/configuration/clientbound @1.20.2", &v);
    }
    { // layout #2 @ 1.20.5
        type P = qexed_protocol::packets::registry_data::RegistryData1_20_5ConfigurationClientbound;
        let v = P {
            id: "中文abc".to_string(),
            entries: vec![RegistryDataEntry { key: "minecraft:dimension_type".to_string(), value: Some(Tag::Int(-3)) }],
        };
        assert_roundtrip("minecraft:registry_data/configuration/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_remove_entities_play_clientbound() {
    // minecraft:remove_entities / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::remove_entities::remove_entities_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", remove_entities_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", remove_entities_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:remove_entities/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_remove_entities_play_clientbound() {
    // minecraft:remove_entities / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::remove_entities::RemoveEntities1_7_2PlayClientbound;
        let v = P {
            entity_ids: I8PrefixedVec(vec![-1i32, 123456, 0]),
        };
        assert_roundtrip("minecraft:remove_entities/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::remove_entities::RemoveEntities1_8_0PlayClientbound;
        let v = P {
            entity_ids: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:remove_entities/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_remove_mob_effect_play_clientbound() {
    // minecraft:remove_mob_effect / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::remove_mob_effect::remove_mob_effect_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", remove_mob_effect_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.18.2",
    ].iter().map(|v| format!("{:?}", remove_mob_effect_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:remove_mob_effect/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_remove_mob_effect_play_clientbound() {
    // minecraft:remove_mob_effect / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::remove_mob_effect::RemoveMobEffect1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            effect_id: -5i8,
        };
        assert_roundtrip("minecraft:remove_mob_effect/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::remove_mob_effect::RemoveMobEffect1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: -5i8,
        };
        assert_roundtrip("minecraft:remove_mob_effect/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.18.2
        type P = qexed_protocol::packets::remove_mob_effect::RemoveMobEffect1_18_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: VarInt(300),
        };
        assert_roundtrip("minecraft:remove_mob_effect/play/clientbound @1.18.2", &v);
    }
}

#[test]
fn coverage_rename_item_play_serverbound() {
    // minecraft:rename_item / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::rename_item::rename_item_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", rename_item_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", rename_item_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:rename_item/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_rename_item_play_serverbound() {
    // minecraft:rename_item / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::rename_item::RenameItem1_13_0PlayServerbound;
        let v = P {
            name: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:rename_item/play/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_reset_chat_configuration_clientbound() {
    // minecraft:reset_chat / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::reset_chat::reset_chat_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", reset_chat_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", reset_chat_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:reset_chat/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_reset_chat_configuration_clientbound() {
    // minecraft:reset_chat / configuration / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::reset_chat::ResetChat1_20_5ConfigurationClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:reset_chat/configuration/clientbound @1.20.5: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:reset_chat/configuration/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_reset_score_play_clientbound() {
    // minecraft:reset_score / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::reset_score::reset_score_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", reset_score_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", reset_score_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:reset_score/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_reset_score_play_clientbound() {
    // minecraft:reset_score / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::reset_score::ResetScore1_20_3PlayClientbound;
        let v = P {
            entity_name: "中文abc".to_string(),
            objective_name: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:reset_score/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_configuration_serverbound() {
    // minecraft:resource_pack / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack::resource_pack_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", resource_pack_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", resource_pack_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_configuration_serverbound() {
    // minecraft:resource_pack / configuration / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::resource_pack::ResourcePackConfigurationServerbound1_20_2ConfigurationServerbound;
        let v = P {
            result: VarInt(300),
        };
        assert_roundtrip("minecraft:resource_pack/configuration/serverbound @1.20.2", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::resource_pack::ResourcePackConfigurationServerbound1_20_3ConfigurationServerbound;
        let v = P {
            uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            result: VarInt(300),
        };
        assert_roundtrip("minecraft:resource_pack/configuration/serverbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_play_serverbound() {
    // minecraft:resource_pack / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack::resource_pack_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", resource_pack_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.10.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", resource_pack_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_play_serverbound() {
    // minecraft:resource_pack / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::resource_pack::ResourcePackPlayServerbound1_8_0PlayServerbound;
        let v = P {
            hash: "中文abc".to_string(),
            result: VarInt(300),
        };
        assert_roundtrip("minecraft:resource_pack/play/serverbound @1.8.0", &v);
    }
    { // layout #2 @ 1.10.0
        type P = qexed_protocol::packets::resource_pack::ResourcePackPlayServerbound1_10_0PlayServerbound;
        let v = P {
            result: VarInt(300),
        };
        assert_roundtrip("minecraft:resource_pack/play/serverbound @1.10.0", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::resource_pack::ResourcePackPlayServerbound1_20_3PlayServerbound;
        let v = P {
            uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            result: VarInt(300),
        };
        assert_roundtrip("minecraft:resource_pack/play/serverbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_pop_configuration_clientbound() {
    // minecraft:resource_pack_pop / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack_pop::resource_pack_pop_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", resource_pack_pop_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", resource_pack_pop_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack_pop/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_pop_configuration_clientbound() {
    // minecraft:resource_pack_pop / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::resource_pack_pop::ResourcePackPopConfigurationClientbound1_20_3ConfigurationClientbound;
        let v = P {
            uuid: Some(Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10)),
        };
        assert_roundtrip("minecraft:resource_pack_pop/configuration/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_pop_play_clientbound() {
    // minecraft:resource_pack_pop / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack_pop::resource_pack_pop_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", resource_pack_pop_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", resource_pack_pop_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack_pop/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_pop_play_clientbound() {
    // minecraft:resource_pack_pop / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::resource_pack_pop::ResourcePackPopPlayClientbound1_20_3PlayClientbound;
        let v = P {
            uuid: Some(Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10)),
        };
        assert_roundtrip("minecraft:resource_pack_pop/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_push_configuration_clientbound() {
    // minecraft:resource_pack_push / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack_push::resource_pack_push_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", resource_pack_push_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", resource_pack_push_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack_push/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_push_configuration_clientbound() {
    // minecraft:resource_pack_push / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::resource_pack_push::ResourcePackPushConfigurationClientbound1_20_3ConfigurationClientbound;
        let v = P {
            uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            url: "中文abc".to_string(),
            hash: "中文abc".to_string(),
            forced: true,
            prompt_message: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:resource_pack_push/configuration/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_push_play_clientbound() {
    // minecraft:resource_pack_push / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack_push::resource_pack_push_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", resource_pack_push_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", resource_pack_push_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack_push/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_push_play_clientbound() {
    // minecraft:resource_pack_push / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::resource_pack_push::ResourcePackPushPlayClientbound1_20_3PlayClientbound;
        let v = P {
            uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            url: "中文abc".to_string(),
            hash: "中文abc".to_string(),
            forced: true,
            prompt_message: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:resource_pack_push/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_resource_pack_send_configuration_clientbound() {
    // minecraft:resource_pack_send / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack_send::resource_pack_send_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", resource_pack_send_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", resource_pack_send_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack_send/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_send_configuration_clientbound() {
    // minecraft:resource_pack_send / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::resource_pack_send::ResourcePackSendConfigurationClientbound1_20_2ConfigurationClientbound;
        let v = P {
            url: "中文abc".to_string(),
            hash: "中文abc".to_string(),
            forced: true,
            prompt_message: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:resource_pack_send/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_resource_pack_send_play_clientbound() {
    // minecraft:resource_pack_send / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::resource_pack_send::resource_pack_send_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
    ].iter().map(|v| format!("{:?}", resource_pack_send_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.17.0",
    ].iter().map(|v| format!("{:?}", resource_pack_send_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:resource_pack_send/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_resource_pack_send_play_clientbound() {
    // minecraft:resource_pack_send / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::resource_pack_send::ResourcePackSendPlayClientbound1_8_0PlayClientbound;
        let v = P {
            url: "中文abc".to_string(),
            hash: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:resource_pack_send/play/clientbound @1.8.0", &v);
    }
    { // layout #2 @ 1.17.0
        type P = qexed_protocol::packets::resource_pack_send::ResourcePackSendPlayClientbound1_17_0PlayClientbound;
        let v = P {
            url: "中文abc".to_string(),
            hash: "中文abc".to_string(),
            forced: true,
            prompt_message: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:resource_pack_send/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_respawn_play_clientbound() {
    // minecraft:respawn / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::respawn::respawn_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", respawn_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.14.0",
        "1.15.0",
        "1.16.0",
        "1.16.2",
        "1.19.0",
        "1.19.1",
        "1.20.0",
        "1.20.2",
        "1.20.5",
        "1.21.2",
        "26.3.0",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", respawn_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:respawn/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_respawn_play_clientbound() {
    // minecraft:respawn / play / clientbound, tier=typed, distinct layouts=13
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::respawn::Respawn1_7_2PlayClientbound;
        let v = P {
            dimension_id: -123456i32,
            difficulty: 200u8,
            game_mode: 200u8,
            level_type: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.14.0
        type P = qexed_protocol::packets::respawn::Respawn1_14_0PlayClientbound;
        let v = P {
            dimension_id: -123456i32,
            game_mode: 200u8,
            level_type: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.14.0", &v);
    }
    { // layout #3 @ 1.15.0
        type P = qexed_protocol::packets::respawn::Respawn1_15_0PlayClientbound;
        let v = P {
            dimension_id: -123456i32,
            hashed_seed_old: -1234567890123i64,
            game_mode: 200u8,
            level_type: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.15.0", &v);
    }
    { // layout #4 @ 1.16.0
        type P = qexed_protocol::packets::respawn::Respawn1_16_0PlayClientbound;
        let v = P {
            dimension_legacy_name: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            game_mode: 200u8,
            previous_gamemode: 200u8,
            is_debug: true,
            is_flat: true,
            copy_metadata_early: true,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.16.0", &v);
    }
    { // layout #5 @ 1.16.2
        type P = qexed_protocol::packets::respawn::Respawn1_16_2PlayClientbound;
        let v = P {
            dimension_nbt: Tag::Int(-42),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            game_mode: 200u8,
            previous_gamemode: 200u8,
            is_debug: true,
            is_flat: true,
            copy_metadata_early: true,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.16.2", &v);
    }
    { // layout #6 @ 1.19.0
        type P = qexed_protocol::packets::respawn::Respawn1_19_0PlayClientbound;
        let v = P {
            dimension_legacy_string: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            game_mode: 200u8,
            previous_gamemode: 200u8,
            is_debug: true,
            is_flat: true,
            copy_metadata_early: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.19.0", &v);
    }
    { // layout #7 @ 1.19.1
        type P = qexed_protocol::packets::respawn::Respawn1_19_1PlayClientbound;
        let v = P {
            dimension_legacy_string: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            game_mode_signed: -5i8,
            previous_gamemode: 200u8,
            is_debug: true,
            is_flat: true,
            copy_metadata_early: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.19.1", &v);
    }
    { // layout #8 @ 1.20.0
        type P = qexed_protocol::packets::respawn::Respawn1_20_0PlayClientbound;
        let v = P {
            dimension_legacy_string: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            game_mode_signed: -5i8,
            previous_gamemode: 200u8,
            is_debug: true,
            is_flat: true,
            copy_metadata_early: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.20.0", &v);
    }
    { // layout #9 @ 1.20.2
        type P = qexed_protocol::packets::respawn::Respawn1_20_2PlayClientbound;
        let v = P {
            dimension_legacy_string: "中文abc".to_string(),
            world_name_old: "中文abc".to_string(),
            hashed_seed_old: -1234567890123i64,
            game_mode_signed: -5i8,
            previous_gamemode: 200u8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            copy_metadata_764: true,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.20.2", &v);
    }
    { // layout #10 @ 1.20.5
        type P = qexed_protocol::packets::respawn::Respawn1_20_5PlayClientbound;
        let v = P {
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type_byte: 200u8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            data_to_keep: 200u8,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.20.5", &v);
    }
    { // layout #11 @ 1.21.2
        type P = qexed_protocol::packets::respawn::Respawn1_21_2PlayClientbound;
        let v = P {
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type_byte: 200u8,
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            data_to_keep: 200u8,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @1.21.2", &v);
    }
    { // layout #12 @ 26.3.0
        type P = qexed_protocol::packets::respawn::Respawn26_3_0PlayClientbound;
        let v = P {
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            spawn_hashed_seed: -1234567890123i64,
            game_type: VarInt(300),
            previous_game_type: OptionalVarInt(Some(VarInt(300))),
            is_debug: true,
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            data_to_keep: 200u8,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @26.3.0", &v);
    }
    { // layout #13 @ 26.4.0
        type P = qexed_protocol::packets::respawn::Respawn26_4_0PlayClientbound;
        let v = P {
            dimension_type: VarInt(300),
            dimension: "中文abc".to_string(),
            game_type: VarInt(300),
            previous_game_type: OptionalVarInt(Some(VarInt(300))),
            is_flat: true,
            last_death_location: Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }),
            portal_cooldown: VarInt(300),
            sea_level: VarInt(300),
            data_to_keep: 200u8,
        };
        assert_roundtrip("minecraft:respawn/play/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_rotate_head_play_clientbound() {
    // minecraft:rotate_head / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::rotate_head::rotate_head_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", rotate_head_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", rotate_head_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:rotate_head/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_rotate_head_play_clientbound() {
    // minecraft:rotate_head / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::rotate_head::RotateHead1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            head_yaw: -5i8,
        };
        assert_roundtrip("minecraft:rotate_head/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::rotate_head::RotateHead1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            head_yaw: -5i8,
        };
        assert_roundtrip("minecraft:rotate_head/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_scoreboard_team_play_clientbound() {
    // minecraft:scoreboard_team / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::scoreboard_team::scoreboard_team_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
    ].iter().map(|v| format!("{:?}", scoreboard_team_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", scoreboard_team_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:scoreboard_team/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_scoreboard_team_play_clientbound() {
    // minecraft:scoreboard_team / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::scoreboard_team::ScoreboardTeam1_7_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:scoreboard_team/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::scoreboard_team::ScoreboardTeam1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:scoreboard_team/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_sculk_vibration_signal_play_clientbound() {
    // minecraft:sculk_vibration_signal / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::sculk_vibration_signal::sculk_vibration_signal_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
    ].iter().map(|v| format!("{:?}", sculk_vibration_signal_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", sculk_vibration_signal_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:sculk_vibration_signal/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_sculk_vibration_signal_play_clientbound() {
    // minecraft:sculk_vibration_signal / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::sculk_vibration_signal::SculkVibrationSignal1_17_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:sculk_vibration_signal/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_section_blocks_update_play_clientbound() {
    // minecraft:section_blocks_update / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::section_blocks_update::section_blocks_update_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", section_blocks_update_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.16.2",
        "1.19.0",
        "1.19.1",
        "1.20.0",
    ].iter().map(|v| format!("{:?}", section_blocks_update_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:section_blocks_update/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_section_blocks_update_play_clientbound() {
    // minecraft:section_blocks_update / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::section_blocks_update::SectionBlocksUpdate1_7_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:section_blocks_update/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::section_blocks_update::SectionBlocksUpdate1_8_0PlayClientbound;
        let v = P {
            chunk_x: -123456i32,
            chunk_z: -123456i32,
            records: vec![Default::default()],
        };
        assert_roundtrip("minecraft:section_blocks_update/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.16.2
        type P = qexed_protocol::packets::section_blocks_update::SectionBlocksUpdate1_16_2PlayClientbound;
        let v = P {
            chunk_coordinates: 4000000000u64,
            not_trust_edges: true,
            records_v2: vec![VarLong(-1234567890123)],
        };
        assert_roundtrip("minecraft:section_blocks_update/play/clientbound @1.16.2", &v);
    }
    { // layout #4 @ 1.19.0
        type P = qexed_protocol::packets::section_blocks_update::SectionBlocksUpdate1_19_0PlayClientbound;
        let v = P {
            chunk_coordinates: 4000000000u64,
            not_trust_edges: true,
            records_v3: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:section_blocks_update/play/clientbound @1.19.0", &v);
    }
    { // layout #5 @ 1.19.1
        type P = qexed_protocol::packets::section_blocks_update::SectionBlocksUpdate1_19_1PlayClientbound;
        let v = P {
            chunk_coordinates: 4000000000u64,
            suppress_light_updates: true,
            records_v4: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:section_blocks_update/play/clientbound @1.19.1", &v);
    }
    { // layout #6 @ 1.20.0
        type P = qexed_protocol::packets::section_blocks_update::SectionBlocksUpdate1_20_0PlayClientbound;
        let v = P {
            chunk_coordinates: 4000000000u64,
            records_v4: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:section_blocks_update/play/clientbound @1.20.0", &v);
    }
}

#[test]
fn coverage_seen_advancements_play_serverbound() {
    // minecraft:seen_advancements / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::seen_advancements::seen_advancements_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", seen_advancements_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.0",
    ].iter().map(|v| format!("{:?}", seen_advancements_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:seen_advancements/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_seen_advancements_play_serverbound() {
    // minecraft:seen_advancements / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.12.0
        type P = qexed_protocol::packets::seen_advancements::SeenAdvancements1_12_0PlayServerbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:seen_advancements/play/serverbound @1.12.0", &v);
    }
}

#[test]
fn coverage_select_advancements_tab_play_clientbound() {
    // minecraft:select_advancements_tab / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::select_advancements_tab::select_advancements_tab_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", select_advancements_tab_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.0",
    ].iter().map(|v| format!("{:?}", select_advancements_tab_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:select_advancements_tab/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_select_advancements_tab_play_clientbound() {
    // minecraft:select_advancements_tab / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.12.0
        type P = qexed_protocol::packets::select_advancements_tab::SelectAdvancementsTab1_12_0PlayClientbound;
        let v = P {
            id: Some("中文opt".to_string()),
        };
        assert_roundtrip("minecraft:select_advancements_tab/play/clientbound @1.12.0", &v);
    }
}

#[test]
fn coverage_select_known_packs_configuration_clientbound() {
    // minecraft:select_known_packs / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::select_known_packs::select_known_packs_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", select_known_packs_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", select_known_packs_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:select_known_packs/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_select_known_packs_configuration_clientbound() {
    // minecraft:select_known_packs / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::select_known_packs::SelectKnownPacksConfigurationClientbound1_20_5ConfigurationClientbound;
        let v = P {
            packs: vec![KnownPack { namespace: "minecraft".to_string(), id: "core".to_string(), version: "26.4.1".to_string() }],
        };
        assert_roundtrip("minecraft:select_known_packs/configuration/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_select_known_packs_configuration_serverbound() {
    // minecraft:select_known_packs / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::select_known_packs::select_known_packs_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", select_known_packs_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", select_known_packs_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:select_known_packs/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_select_known_packs_configuration_serverbound() {
    // minecraft:select_known_packs / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::select_known_packs::SelectKnownPacksConfigurationServerbound1_20_5ConfigurationServerbound;
        let v = P {
            packs: vec![KnownPack { namespace: "minecraft".to_string(), id: "core".to_string(), version: "26.4.1".to_string() }],
        };
        assert_roundtrip("minecraft:select_known_packs/configuration/serverbound @1.20.5", &v);
    }
}

#[test]
fn coverage_select_trade_play_serverbound() {
    // minecraft:select_trade / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::select_trade::select_trade_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", select_trade_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", select_trade_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:select_trade/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_select_trade_play_serverbound() {
    // minecraft:select_trade / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::select_trade::SelectTrade1_13_0PlayServerbound;
        let v = P {
            slot: VarInt(300),
        };
        assert_roundtrip("minecraft:select_trade/play/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_server_data_play_clientbound() {
    // minecraft:server_data / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::server_data::server_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", server_data_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.3",
        "1.19.4",
        "1.20.3",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", server_data_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:server_data/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_server_data_play_clientbound() {
    // minecraft:server_data / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::server_data::ServerData1_19_0PlayClientbound;
        let v = P {
            motd: Some("中文opt".to_string()),
            icon: Some("中文opt".to_string()),
            previews_chat: true,
        };
        assert_roundtrip("minecraft:server_data/play/clientbound @1.19.0", &v);
    }
    { // layout #2 @ 1.19.1
        type P = qexed_protocol::packets::server_data::ServerData1_19_1PlayClientbound;
        let v = P {
            motd: Some("中文opt".to_string()),
            icon: Some("中文opt".to_string()),
            previews_chat: true,
            enforces_secure_chat_v2: true,
        };
        assert_roundtrip("minecraft:server_data/play/clientbound @1.19.1", &v);
    }
    { // layout #3 @ 1.19.3
        type P = qexed_protocol::packets::server_data::ServerData1_19_3PlayClientbound;
        let v = P {
            motd: Some("中文opt".to_string()),
            icon: Some("中文opt".to_string()),
            enforces_secure_chat_v2: true,
        };
        assert_roundtrip("minecraft:server_data/play/clientbound @1.19.3", &v);
    }
    { // layout #4 @ 1.19.4
        type P = qexed_protocol::packets::server_data::ServerData1_19_4PlayClientbound;
        let v = P {
            motd: "中文abc".to_string(),
            icon_bytes_v2: Some(ByteArray(vec![0x01, 0x02, 0x03])),
            enforces_secure_chat: true,
        };
        assert_roundtrip("minecraft:server_data/play/clientbound @1.19.4", &v);
    }
    { // layout #5 @ 1.20.3
        type P = qexed_protocol::packets::server_data::ServerData1_20_3PlayClientbound;
        let v = P {
            motd: Tag::Int(-42),
            icon_bytes: Some(ByteArray(vec![0x01, 0x02, 0x03])),
            enforces_secure_chat_v3: true,
        };
        assert_roundtrip("minecraft:server_data/play/clientbound @1.20.3", &v);
    }
    { // layout #6 @ 1.20.5
        type P = qexed_protocol::packets::server_data::ServerData1_20_5PlayClientbound;
        let v = P {
            motd: Tag::Int(-42),
            icon_bytes: Some(ByteArray(vec![0x01, 0x02, 0x03])),
        };
        assert_roundtrip("minecraft:server_data/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_server_links_configuration_clientbound() {
    // minecraft:server_links / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::server_links::server_links_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", server_links_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.0",
    ].iter().map(|v| format!("{:?}", server_links_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:server_links/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_server_links_configuration_clientbound() {
    // minecraft:server_links / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.0
        type P = qexed_protocol::packets::server_links::ServerLinksConfigurationClientbound1_21_0ConfigurationClientbound;
        let v = P {
            links: vec![ServerLink { known_type: Some(VarInt(3)), unknown_type: None, link: "https://example.com".to_string() }, ServerLink { known_type: None, unknown_type: Some(Tag::Int(-7)), link: "https://qexed.example".to_string() }],
        };
        assert_roundtrip("minecraft:server_links/configuration/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_server_links_configuration_serverbound() {
    // minecraft:server_links / configuration / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::server_links::server_links_configuration_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
    ].iter().map(|v| format!("{:?}", server_links_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.0",
    ].iter().map(|v| format!("{:?}", server_links_configuration_serverbound_layout(v, "configuration", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:server_links/configuration/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_server_links_configuration_serverbound() {
    // minecraft:server_links / configuration / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.0
        type P = qexed_protocol::packets::server_links::ServerLinksConfigurationServerbound1_21_0ConfigurationServerbound;
        let v = P {
            links: vec![ServerLink { known_type: Some(VarInt(3)), unknown_type: None, link: "https://example.com".to_string() }, ServerLink { known_type: None, unknown_type: Some(Tag::Int(-7)), link: "https://qexed.example".to_string() }],
        };
        assert_roundtrip("minecraft:server_links/configuration/serverbound @1.21.0", &v);
    }
}

#[test]
fn coverage_server_links_play_clientbound() {
    // minecraft:server_links / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::server_links::server_links_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", server_links_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.0",
    ].iter().map(|v| format!("{:?}", server_links_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:server_links/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_server_links_play_clientbound() {
    // minecraft:server_links / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.0
        type P = qexed_protocol::packets::server_links::ServerLinksPlayClientbound1_21_0PlayClientbound;
        let v = P {
            links: vec![ServerLink { known_type: Some(VarInt(3)), unknown_type: None, link: "https://example.com".to_string() }, ServerLink { known_type: None, unknown_type: Some(Tag::Int(-7)), link: "https://qexed.example".to_string() }],
        };
        assert_roundtrip("minecraft:server_links/play/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_set_action_bar_text_play_clientbound() {
    // minecraft:set_action_bar_text / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_action_bar_text::set_action_bar_text_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_action_bar_text_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", set_action_bar_text_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_action_bar_text/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_action_bar_text_play_clientbound() {
    // minecraft:set_action_bar_text / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_action_bar_text::SetActionBarText1_17_0PlayClientbound;
        let v = P {
            text: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_action_bar_text/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::set_action_bar_text::SetActionBarText1_20_3PlayClientbound;
        let v = P {
            text: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:set_action_bar_text/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_set_beacon_play_serverbound() {
    // minecraft:set_beacon / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_beacon::set_beacon_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_beacon_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", set_beacon_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_beacon/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_beacon_play_serverbound() {
    // minecraft:set_beacon / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::set_beacon::SetBeacon1_13_0PlayServerbound;
        let v = P {
            primary_effect: VarInt(300),
            secondary_effect: VarInt(300),
        };
        assert_roundtrip("minecraft:set_beacon/play/serverbound @1.13.0", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::set_beacon::SetBeacon1_19_0PlayServerbound;
        let v = P {
            primary_effect: Some(VarInt(300)),
            secondary_effect: Some(VarInt(300)),
        };
        assert_roundtrip("minecraft:set_beacon/play/serverbound @1.19.0", &v);
    }
}

#[test]
fn coverage_set_border_center_play_clientbound() {
    // minecraft:set_border_center / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_border_center::set_border_center_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_border_center_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", set_border_center_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_border_center/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_border_center_play_clientbound() {
    // minecraft:set_border_center / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_border_center::SetBorderCenter1_17_0PlayClientbound;
        let v = P {
            x: -3.25f64,
            z: -3.25f64,
        };
        assert_roundtrip("minecraft:set_border_center/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_set_border_lerp_size_play_clientbound() {
    // minecraft:set_border_lerp_size / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_border_lerp_size::set_border_lerp_size_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_border_lerp_size_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", set_border_lerp_size_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_border_lerp_size/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_border_lerp_size_play_clientbound() {
    // minecraft:set_border_lerp_size / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_border_lerp_size::SetBorderLerpSize1_17_0PlayClientbound;
        let v = P {
            old_diameter: -3.25f64,
            new_diameter: -3.25f64,
            speed: VarLong(-1234567890123),
        };
        assert_roundtrip("minecraft:set_border_lerp_size/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::set_border_lerp_size::SetBorderLerpSize1_19_0PlayClientbound;
        let v = P {
            old_diameter: -3.25f64,
            new_diameter: -3.25f64,
            speed: VarInt(300),
        };
        assert_roundtrip("minecraft:set_border_lerp_size/play/clientbound @1.19.0", &v);
    }
}

#[test]
fn coverage_set_border_size_play_clientbound() {
    // minecraft:set_border_size / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_border_size::set_border_size_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_border_size_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", set_border_size_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_border_size/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_border_size_play_clientbound() {
    // minecraft:set_border_size / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_border_size::SetBorderSize1_17_0PlayClientbound;
        let v = P {
            diameter: -3.25f64,
        };
        assert_roundtrip("minecraft:set_border_size/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_set_border_warning_delay_play_clientbound() {
    // minecraft:set_border_warning_delay / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_border_warning_delay::set_border_warning_delay_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_border_warning_delay_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", set_border_warning_delay_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_border_warning_delay/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_border_warning_delay_play_clientbound() {
    // minecraft:set_border_warning_delay / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_border_warning_delay::SetBorderWarningDelay1_17_0PlayClientbound;
        let v = P {
            warning_time: VarInt(300),
        };
        assert_roundtrip("minecraft:set_border_warning_delay/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_set_border_warning_distance_play_clientbound() {
    // minecraft:set_border_warning_distance / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_border_warning_distance::set_border_warning_distance_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_border_warning_distance_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", set_border_warning_distance_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_border_warning_distance/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_border_warning_distance_play_clientbound() {
    // minecraft:set_border_warning_distance / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_border_warning_distance::SetBorderWarningDistance1_17_0PlayClientbound;
        let v = P {
            warning_blocks: VarInt(300),
        };
        assert_roundtrip("minecraft:set_border_warning_distance/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_set_camera_play_clientbound() {
    // minecraft:set_camera / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_camera::set_camera_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_camera_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", set_camera_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_camera/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_camera_play_clientbound() {
    // minecraft:set_camera / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::set_camera::SetCamera1_8_0PlayClientbound;
        let v = P {
            camera_id: VarInt(300),
        };
        assert_roundtrip("minecraft:set_camera/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_set_carried_item_play_serverbound() {
    // minecraft:set_carried_item / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_carried_item::set_carried_item_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_carried_item_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", set_carried_item_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_carried_item/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_carried_item_play_serverbound() {
    // minecraft:set_carried_item / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_carried_item::SetCarriedItem1_7_2PlayServerbound;
        let v = P {
            slot_id: -1234i16,
        };
        assert_roundtrip("minecraft:set_carried_item/play/serverbound @1.7.2", &v);
    }
}

#[test]
fn coverage_set_chunk_cache_center_play_clientbound() {
    // minecraft:set_chunk_cache_center / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_chunk_cache_center::set_chunk_cache_center_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_chunk_cache_center_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
    ].iter().map(|v| format!("{:?}", set_chunk_cache_center_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_chunk_cache_center/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_chunk_cache_center_play_clientbound() {
    // minecraft:set_chunk_cache_center / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::set_chunk_cache_center::SetChunkCacheCenter1_14_0PlayClientbound;
        let v = P {
            chunk_x: VarInt(300),
            chunk_z: VarInt(300),
        };
        assert_roundtrip("minecraft:set_chunk_cache_center/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_set_chunk_cache_radius_play_clientbound() {
    // minecraft:set_chunk_cache_radius / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_chunk_cache_radius::set_chunk_cache_radius_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_chunk_cache_radius_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
    ].iter().map(|v| format!("{:?}", set_chunk_cache_radius_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_chunk_cache_radius/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_chunk_cache_radius_play_clientbound() {
    // minecraft:set_chunk_cache_radius / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::set_chunk_cache_radius::SetChunkCacheRadius1_14_0PlayClientbound;
        let v = P {
            view_distance: VarInt(300),
        };
        assert_roundtrip("minecraft:set_chunk_cache_radius/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_set_command_block_play_serverbound() {
    // minecraft:set_command_block / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_command_block::set_command_block_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_command_block_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", set_command_block_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_command_block/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_command_block_play_serverbound() {
    // minecraft:set_command_block / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::set_command_block::SetCommandBlock1_13_0PlayServerbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            command: "中文abc".to_string(),
            mode: VarInt(300),
            flags: 200u8,
        };
        assert_roundtrip("minecraft:set_command_block/play/serverbound @1.13.0", &v);
    }
    { // layout #2 @ 1.14.0
        type P = qexed_protocol::packets::set_command_block::SetCommandBlock1_14_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            command: "中文abc".to_string(),
            mode: VarInt(300),
            flags: 200u8,
        };
        assert_roundtrip("minecraft:set_command_block/play/serverbound @1.14.0", &v);
    }
}

#[test]
fn coverage_set_command_minecart_play_serverbound() {
    // minecraft:set_command_minecart / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_command_minecart::set_command_minecart_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_command_minecart_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", set_command_minecart_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_command_minecart/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_command_minecart_play_serverbound() {
    // minecraft:set_command_minecart / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::set_command_minecart::SetCommandMinecart1_13_0PlayServerbound;
        let v = P {
            entity_id: VarInt(300),
            command: "中文abc".to_string(),
            track_output: true,
        };
        assert_roundtrip("minecraft:set_command_minecart/play/serverbound @1.13.0", &v);
    }
}

#[test]
fn coverage_set_compression_play_clientbound() {
    // minecraft:set_compression / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_compression::set_compression_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
    ].iter().map(|v| format!("{:?}", set_compression_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", set_compression_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_compression/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_compression_play_clientbound() {
    // minecraft:set_compression / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::set_compression::SetCompression1_8_0PlayClientbound;
        let v = P {
            threshold: VarInt(300),
        };
        assert_roundtrip("minecraft:set_compression/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_set_creative_mode_slot_play_serverbound() {
    // minecraft:set_creative_mode_slot / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_creative_mode_slot::set_creative_mode_slot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_creative_mode_slot_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.13.0",
        "1.13.2",
        "1.20.2",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
    ].iter().map(|v| format!("{:?}", set_creative_mode_slot_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_creative_mode_slot/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_creative_mode_slot_play_serverbound() {
    // minecraft:set_creative_mode_slot / play / serverbound, tier=typed, distinct layouts=10
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_7_2PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_8_0PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.13.0
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_13_0PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.13.0", &v);
    }
    { // layout #4 @ 1.13.2
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_13_2PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.13.2", &v);
    }
    { // layout #5 @ 1.20.2
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_20_2PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.20.2", &v);
    }
    { // layout #6 @ 1.20.5
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_20_5PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.20.5", &v);
    }
    { // layout #7 @ 1.21.0
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_21_0PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.21.0", &v);
    }
    { // layout #8 @ 1.21.2
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_21_2PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.21.2", &v);
    }
    { // layout #9 @ 1.21.4
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_21_4PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Default::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.21.4", &v);
    }
    { // layout #10 @ 1.21.5
        type P = qexed_protocol::packets::set_creative_mode_slot::SetCreativeModeSlot1_21_5PlayServerbound;
        let v = P {
            slot: -1234i16,
            item: Box::default(),
        };
        assert_roundtrip("minecraft:set_creative_mode_slot/play/serverbound @1.21.5", &v);
    }
}

#[test]
fn coverage_set_cursor_item_play_clientbound() {
    // minecraft:set_cursor_item / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_cursor_item::set_cursor_item_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_cursor_item_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", set_cursor_item_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_cursor_item/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_cursor_item_play_clientbound() {
    // minecraft:set_cursor_item / play / clientbound, tier=typed, distinct layouts=8
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_2PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.2", &v);
    }
    { // layout #2 @ 1.21.4
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_4PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.4", &v);
    }
    { // layout #3 @ 1.21.5
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_5PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.5", &v);
    }
    { // layout #4 @ 1.21.6
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_6PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.6", &v);
    }
    { // layout #5 @ 1.21.7
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_7PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.7", &v);
    }
    { // layout #6 @ 1.21.9
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_9PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.9", &v);
    }
    { // layout #7 @ 1.21.11
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem1_21_11PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @1.21.11", &v);
    }
    { // layout #8 @ 26.1.0
        type P = qexed_protocol::packets::set_cursor_item::SetCursorItem26_1_0PlayClientbound;
        let v = P {
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_cursor_item/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_set_default_spawn_position_play_clientbound() {
    // minecraft:set_default_spawn_position / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_default_spawn_position::set_default_spawn_position_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_default_spawn_position_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
        "1.17.0",
        "1.21.9",
    ].iter().map(|v| format!("{:?}", set_default_spawn_position_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_default_spawn_position/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_default_spawn_position_play_clientbound() {
    // minecraft:set_default_spawn_position / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_default_spawn_position::SetDefaultSpawnPosition1_7_2PlayClientbound;
        let v = P {
            location_v2: Vec3i32 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:set_default_spawn_position/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_default_spawn_position::SetDefaultSpawnPosition1_8_0PlayClientbound;
        let v = P {
            location_v3: LegacyPosition { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:set_default_spawn_position/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::set_default_spawn_position::SetDefaultSpawnPosition1_14_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
        };
        assert_roundtrip("minecraft:set_default_spawn_position/play/clientbound @1.14.0", &v);
    }
    { // layout #4 @ 1.17.0
        type P = qexed_protocol::packets::set_default_spawn_position::SetDefaultSpawnPosition1_17_0PlayClientbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            angle: 1.5f32,
        };
        assert_roundtrip("minecraft:set_default_spawn_position/play/clientbound @1.17.0", &v);
    }
    { // layout #5 @ 1.21.9
        type P = qexed_protocol::packets::set_default_spawn_position::SetDefaultSpawnPosition1_21_9PlayClientbound;
        let v = P {
            global_pos: GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } },
            yaw: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:set_default_spawn_position/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_set_display_objective_play_clientbound() {
    // minecraft:set_display_objective / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_display_objective::set_display_objective_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_display_objective_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.20.2",
    ].iter().map(|v| format!("{:?}", set_display_objective_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_display_objective/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_display_objective_play_clientbound() {
    // minecraft:set_display_objective / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_display_objective::SetDisplayObjective1_7_2PlayClientbound;
        let v = P {
            position: -5i8,
            name: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_display_objective/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.20.2
        type P = qexed_protocol::packets::set_display_objective::SetDisplayObjective1_20_2PlayClientbound;
        let v = P {
            position: VarInt(300),
            name: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_display_objective/play/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_set_entity_data_play_clientbound() {
    // minecraft:set_entity_data / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_entity_data::set_entity_data_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_entity_data_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.12.0",
        "1.13.0",
        "1.13.2",
        "1.14.0",
        "1.16.0",
        "1.17.0",
        "1.18.0",
        "1.19.0",
        "1.19.1",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.2",
        "1.20.3",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", set_entity_data_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_entity_data/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_entity_data_play_clientbound() {
    // minecraft:set_entity_data / play / clientbound, tier=typed, distinct layouts=27
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.12.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_12_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.12.0", &v);
    }
    { // layout #5 @ 1.13.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_13_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.13.0", &v);
    }
    { // layout #6 @ 1.13.2
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_13_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.13.2", &v);
    }
    { // layout #7 @ 1.14.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_14_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.14.0", &v);
    }
    { // layout #8 @ 1.16.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_16_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.16.0", &v);
    }
    { // layout #9 @ 1.17.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_17_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.17.0", &v);
    }
    { // layout #10 @ 1.18.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_18_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.18.0", &v);
    }
    { // layout #11 @ 1.19.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_19_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.19.0", &v);
    }
    { // layout #12 @ 1.19.1
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_19_1PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.19.1", &v);
    }
    { // layout #13 @ 1.19.3
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_19_3PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.19.3", &v);
    }
    { // layout #14 @ 1.19.4
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_19_4PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.19.4", &v);
    }
    { // layout #15 @ 1.20.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_20_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.20.0", &v);
    }
    { // layout #16 @ 1.20.2
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_20_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.20.2", &v);
    }
    { // layout #17 @ 1.20.3
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_20_3PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.20.3", &v);
    }
    { // layout #18 @ 1.20.5
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_20_5PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.20.5", &v);
    }
    { // layout #19 @ 1.21.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.0", &v);
    }
    { // layout #20 @ 1.21.2
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.2", &v);
    }
    { // layout #21 @ 1.21.4
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_4PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.4", &v);
    }
    { // layout #22 @ 1.21.5
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_5PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.5", &v);
    }
    { // layout #23 @ 1.21.6
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_6PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.6", &v);
    }
    { // layout #24 @ 1.21.7
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_7PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.7", &v);
    }
    { // layout #25 @ 1.21.9
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_9PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.9", &v);
    }
    { // layout #26 @ 1.21.11
        type P = qexed_protocol::packets::set_entity_data::SetEntityData1_21_11PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @1.21.11", &v);
    }
    { // layout #27 @ 26.1.0
        type P = qexed_protocol::packets::set_entity_data::SetEntityData26_1_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:set_entity_data/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_set_entity_link_play_clientbound() {
    // minecraft:set_entity_link / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_entity_link::set_entity_link_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_entity_link_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.9.0",
    ].iter().map(|v| format!("{:?}", set_entity_link_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_entity_link/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_entity_link_play_clientbound() {
    // minecraft:set_entity_link / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_entity_link::SetEntityLink1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            vehicle_id: -123456i32,
            leash: true,
        };
        assert_roundtrip("minecraft:set_entity_link/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.9.0
        type P = qexed_protocol::packets::set_entity_link::SetEntityLink1_9_0PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            vehicle_id: -123456i32,
        };
        assert_roundtrip("minecraft:set_entity_link/play/clientbound @1.9.0", &v);
    }
}

#[test]
fn coverage_set_entity_motion_play_clientbound() {
    // minecraft:set_entity_motion / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_entity_motion::set_entity_motion_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_entity_motion_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.21.9",
    ].iter().map(|v| format!("{:?}", set_entity_motion_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_entity_motion/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_entity_motion_play_clientbound() {
    // minecraft:set_entity_motion / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_entity_motion::SetEntityMotion1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            velocity: Vec3i16 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:set_entity_motion/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_entity_motion::SetEntityMotion1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            velocity: Vec3i16 { x: -1, y: 2, z: -3 },
        };
        assert_roundtrip("minecraft:set_entity_motion/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.21.9
        type P = qexed_protocol::packets::set_entity_motion::SetEntityMotion1_21_9PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            velocity: LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A]),
        };
        assert_roundtrip("minecraft:set_entity_motion/play/clientbound @1.21.9", &v);
    }
}

#[test]
fn coverage_set_equipment_play_clientbound() {
    // minecraft:set_equipment / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_equipment::set_equipment_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_equipment_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.13.0",
        "1.13.2",
        "1.16.0",
        "1.20.2",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", set_equipment_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_equipment/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_equipment_play_clientbound() {
    // minecraft:set_equipment / play / clientbound, tier=typed, distinct layouts=17
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            slot_v2: -1234i16,
            item_v2: Box::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            slot_v3: -1234i16,
            item_v3: Box::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            slot: VarInt(300),
            item: Box::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.13.0
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_13_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            slot: VarInt(300),
            item_v4: Box::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.13.0", &v);
    }
    { // layout #5 @ 1.13.2
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_13_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            slot: VarInt(300),
            item_v5: Box::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.13.2", &v);
    }
    { // layout #6 @ 1.16.0
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_16_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.16.0", &v);
    }
    { // layout #7 @ 1.20.2
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_20_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v2: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.20.2", &v);
    }
    { // layout #8 @ 1.20.5
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_20_5PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v3: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.20.5", &v);
    }
    { // layout #9 @ 1.21.0
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v4: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.0", &v);
    }
    { // layout #10 @ 1.21.2
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v5: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.2", &v);
    }
    { // layout #11 @ 1.21.4
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_4PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v6: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.4", &v);
    }
    { // layout #12 @ 1.21.5
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_5PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v7: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.5", &v);
    }
    { // layout #13 @ 1.21.6
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_6PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v8: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.6", &v);
    }
    { // layout #14 @ 1.21.7
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_7PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v9: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.7", &v);
    }
    { // layout #15 @ 1.21.9
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_9PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v10: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.9", &v);
    }
    { // layout #16 @ 1.21.11
        type P = qexed_protocol::packets::set_equipment::SetEquipment1_21_11PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v11: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @1.21.11", &v);
    }
    { // layout #17 @ 26.1.0
        type P = qexed_protocol::packets::set_equipment::SetEquipment26_1_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            equipments_v12: Default::default(),
        };
        assert_roundtrip("minecraft:set_equipment/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_set_experience_play_clientbound() {
    // minecraft:set_experience / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_experience::set_experience_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_experience_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", set_experience_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_experience/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_experience_play_clientbound() {
    // minecraft:set_experience / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_experience::SetExperience1_7_2PlayClientbound;
        let v = P {
            experience_bar: 1.5f32,
            level: -1234i16,
            total_experience: -1234i16,
        };
        assert_roundtrip("minecraft:set_experience/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_experience::SetExperience1_8_0PlayClientbound;
        let v = P {
            experience_bar: 1.5f32,
            level: VarInt(300),
            total_experience: VarInt(300),
        };
        assert_roundtrip("minecraft:set_experience/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_set_game_rule_play_serverbound() {
    // minecraft:set_game_rule / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_game_rule::set_game_rule_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_game_rule_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.1.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_game_rule_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_game_rule/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_game_rule_play_serverbound() {
    // minecraft:set_game_rule / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 26.1.0
        type P = qexed_protocol::packets::set_game_rule::SetGameRule26_1_0PlayServerbound;
        let v = P {
            entries: vec![GameRule { name: "rule".to_string(), value: "true".to_string() }],
        };
        assert_roundtrip("minecraft:set_game_rule/play/serverbound @26.1.0", &v);
    }
    { // layout #2 @ 26.4.0
        type P = qexed_protocol::packets::set_game_rule::SetGameRule26_4_0PlayServerbound;
        let v = P {
            entries: vec![GameRuleByKey { rule_key: "key".to_string(), value: "true".to_string() }],
        };
        assert_roundtrip("minecraft:set_game_rule/play/serverbound @26.4.0", &v);
    }
    { // layout #3 @ 26.4.1
        type P = qexed_protocol::packets::set_game_rule::SetGameRule26_4_1PlayServerbound;
        let v = P {
            entries: vec![GameRuleById { rule_id: VarInt(300), value: "true".to_string() }],
        };
        assert_roundtrip("minecraft:set_game_rule/play/serverbound @26.4.1", &v);
    }
}

#[test]
fn coverage_set_health_play_clientbound() {
    // minecraft:set_health / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_health::set_health_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_health_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", set_health_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_health/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_health_play_clientbound() {
    // minecraft:set_health / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_health::SetHealth1_7_2PlayClientbound;
        let v = P {
            health: 1.5f32,
            food: -1234i16,
            food_saturation: 1.5f32,
        };
        assert_roundtrip("minecraft:set_health/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_health::SetHealth1_8_0PlayClientbound;
        let v = P {
            health: 1.5f32,
            food: VarInt(300),
            food_saturation: 1.5f32,
        };
        assert_roundtrip("minecraft:set_health/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_set_held_slot_play_clientbound() {
    // minecraft:set_held_slot / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_held_slot::set_held_slot_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_held_slot_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.21.4",
    ].iter().map(|v| format!("{:?}", set_held_slot_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_held_slot/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_held_slot_play_clientbound() {
    // minecraft:set_held_slot / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_held_slot::SetHeldSlot1_7_2PlayClientbound;
        let v = P {
            slot: -5i8,
        };
        assert_roundtrip("minecraft:set_held_slot/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.21.4
        type P = qexed_protocol::packets::set_held_slot::SetHeldSlot1_21_4PlayClientbound;
        let v = P {
            slot: VarInt(300),
        };
        assert_roundtrip("minecraft:set_held_slot/play/clientbound @1.21.4", &v);
    }
}

#[test]
fn coverage_set_jigsaw_block_play_serverbound() {
    // minecraft:set_jigsaw_block / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_jigsaw_block::set_jigsaw_block_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_jigsaw_block_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.16.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", set_jigsaw_block_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_jigsaw_block/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_jigsaw_block_play_serverbound() {
    // minecraft:set_jigsaw_block / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::set_jigsaw_block::SetJigsawBlock1_14_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            attachment_type: "中文abc".to_string(),
            target_pool: "中文abc".to_string(),
            final_state: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_jigsaw_block/play/serverbound @1.14.0", &v);
    }
    { // layout #2 @ 1.16.0
        type P = qexed_protocol::packets::set_jigsaw_block::SetJigsawBlock1_16_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            name: "中文abc".to_string(),
            target: "中文abc".to_string(),
            pool: "中文abc".to_string(),
            final_state: "中文abc".to_string(),
            joint_type: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_jigsaw_block/play/serverbound @1.16.0", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::set_jigsaw_block::SetJigsawBlock1_20_3PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            name: "中文abc".to_string(),
            target: "中文abc".to_string(),
            pool: "中文abc".to_string(),
            final_state: "中文abc".to_string(),
            joint_type: "中文abc".to_string(),
            selection_priority: VarInt(300),
            placement_priority: VarInt(300),
        };
        assert_roundtrip("minecraft:set_jigsaw_block/play/serverbound @1.20.3", &v);
    }
}

#[test]
fn coverage_set_objective_play_clientbound() {
    // minecraft:set_objective / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_objective::set_objective_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_objective_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.13.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", set_objective_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_objective/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_objective_play_clientbound() {
    // minecraft:set_objective / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_objective::SetObjective1_7_2PlayClientbound;
        let v = P {
            name: "中文abc".to_string(),
            display_text: "中文abc".to_string(),
            action: -5i8,
        };
        assert_roundtrip("minecraft:set_objective/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_objective::SetObjective1_8_0PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:set_objective/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.13.0
        type P = qexed_protocol::packets::set_objective::SetObjective1_13_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_objective/play/clientbound @1.13.0", &v);
    }
    { // layout #4 @ 1.20.3
        type P = qexed_protocol::packets::set_objective::SetObjective1_20_3PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:set_objective/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_set_passengers_play_clientbound() {
    // minecraft:set_passengers / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_passengers::set_passengers_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_passengers_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
    ].iter().map(|v| format!("{:?}", set_passengers_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_passengers/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_passengers_play_clientbound() {
    // minecraft:set_passengers / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::set_passengers::SetPassengers1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            passengers: vec![VarInt(300), VarInt(-1), VarInt(0)],
        };
        assert_roundtrip("minecraft:set_passengers/play/clientbound @1.9.0", &v);
    }
}

#[test]
fn coverage_set_player_inventory_play_clientbound() {
    // minecraft:set_player_inventory / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_player_inventory::set_player_inventory_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_player_inventory_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", set_player_inventory_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_player_inventory/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_player_inventory_play_clientbound() {
    // minecraft:set_player_inventory / play / clientbound, tier=typed, distinct layouts=8
    { // layout #1 @ 1.21.2
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_2PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.2", &v);
    }
    { // layout #2 @ 1.21.4
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_4PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.4", &v);
    }
    { // layout #3 @ 1.21.5
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_5PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.5", &v);
    }
    { // layout #4 @ 1.21.6
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_6PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.6", &v);
    }
    { // layout #5 @ 1.21.7
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_7PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.7", &v);
    }
    { // layout #6 @ 1.21.9
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_9PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.9", &v);
    }
    { // layout #7 @ 1.21.11
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory1_21_11PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @1.21.11", &v);
    }
    { // layout #8 @ 26.1.0
        type P = qexed_protocol::packets::set_player_inventory::SetPlayerInventory26_1_0PlayClientbound;
        let v = P {
            slot_id: VarInt(300),
            contents: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_inventory/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_set_player_team_play_clientbound() {
    // minecraft:set_player_team / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_player_team::set_player_team_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_player_team_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.13.0",
        "1.20.3",
        "1.21.5",
        "1.21.6",
        "26.2.0",
    ].iter().map(|v| format!("{:?}", set_player_team_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_player_team/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_player_team_play_clientbound() {
    // minecraft:set_player_team / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::set_player_team::SetPlayerTeam1_9_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_team/play/clientbound @1.9.0", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::set_player_team::SetPlayerTeam1_13_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_team/play/clientbound @1.13.0", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::set_player_team::SetPlayerTeam1_20_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_team/play/clientbound @1.20.3", &v);
    }
    { // layout #4 @ 1.21.5
        type P = qexed_protocol::packets::set_player_team::SetPlayerTeam1_21_5PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_team/play/clientbound @1.21.5", &v);
    }
    { // layout #5 @ 1.21.6
        type P = qexed_protocol::packets::set_player_team::SetPlayerTeam1_21_6PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_team/play/clientbound @1.21.6", &v);
    }
    { // layout #6 @ 26.2.0
        type P = qexed_protocol::packets::set_player_team::SetPlayerTeam26_2_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_player_team/play/clientbound @26.2.0", &v);
    }
}

#[test]
fn coverage_set_score_play_clientbound() {
    // minecraft:set_score / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_score::set_score_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_score_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", set_score_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_score/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_score_play_clientbound() {
    // minecraft:set_score / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_score::SetScore1_7_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_score/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::set_score::SetScore1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_score/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::set_score::SetScore1_20_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:set_score/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_set_simulation_distance_play_clientbound() {
    // minecraft:set_simulation_distance / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_simulation_distance::set_simulation_distance_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_simulation_distance_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.18.0",
    ].iter().map(|v| format!("{:?}", set_simulation_distance_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_simulation_distance/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_simulation_distance_play_clientbound() {
    // minecraft:set_simulation_distance / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.18.0
        type P = qexed_protocol::packets::set_simulation_distance::SetSimulationDistance1_18_0PlayClientbound;
        let v = P {
            distance: VarInt(300),
        };
        assert_roundtrip("minecraft:set_simulation_distance/play/clientbound @1.18.0", &v);
    }
}

#[test]
fn coverage_set_structure_block_play_serverbound() {
    // minecraft:set_structure_block / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_structure_block::set_structure_block_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_structure_block_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.14.0",
        "1.19.0",
    ].iter().map(|v| format!("{:?}", set_structure_block_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_structure_block/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_structure_block_play_serverbound() {
    // minecraft:set_structure_block / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::set_structure_block::SetStructureBlock1_13_0PlayServerbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            action: VarInt(300),
            mode: VarInt(300),
            name: "中文abc".to_string(),
            offset_x: -5i8,
            offset_y: -5i8,
            offset_z: -5i8,
            size_x: -5i8,
            size_y: -5i8,
            size_z: -5i8,
            mirror: VarInt(300),
            rotation: VarInt(300),
            metadata: "中文abc".to_string(),
            integrity: 1.5f32,
            seed: VarLong(-1234567890123),
            flags: 200u8,
        };
        assert_roundtrip("minecraft:set_structure_block/play/serverbound @1.13.0", &v);
    }
    { // layout #2 @ 1.14.0
        type P = qexed_protocol::packets::set_structure_block::SetStructureBlock1_14_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            action: VarInt(300),
            mode: VarInt(300),
            name: "中文abc".to_string(),
            offset_x: -5i8,
            offset_y: -5i8,
            offset_z: -5i8,
            size_x: -5i8,
            size_y: -5i8,
            size_z: -5i8,
            mirror: VarInt(300),
            rotation: VarInt(300),
            metadata: "中文abc".to_string(),
            integrity: 1.5f32,
            seed: VarLong(-1234567890123),
            flags: 200u8,
        };
        assert_roundtrip("minecraft:set_structure_block/play/serverbound @1.14.0", &v);
    }
    { // layout #3 @ 1.19.0
        type P = qexed_protocol::packets::set_structure_block::SetStructureBlock1_19_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            action: VarInt(300),
            mode: VarInt(300),
            name: "中文abc".to_string(),
            offset_x: -5i8,
            offset_y: -5i8,
            offset_z: -5i8,
            size_x: -5i8,
            size_y: -5i8,
            size_z: -5i8,
            mirror: VarInt(300),
            rotation: VarInt(300),
            metadata: "中文abc".to_string(),
            integrity: 1.5f32,
            seed: VarInt(300),
            flags: 200u8,
        };
        assert_roundtrip("minecraft:set_structure_block/play/serverbound @1.19.0", &v);
    }
}

#[test]
fn coverage_set_subtitle_text_play_clientbound() {
    // minecraft:set_subtitle_text / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_subtitle_text::set_subtitle_text_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_subtitle_text_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", set_subtitle_text_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_subtitle_text/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_subtitle_text_play_clientbound() {
    // minecraft:set_subtitle_text / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_subtitle_text::SetSubtitleText1_17_0PlayClientbound;
        let v = P {
            text: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_subtitle_text/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::set_subtitle_text::SetSubtitleText1_20_3PlayClientbound;
        let v = P {
            text: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:set_subtitle_text/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_set_test_block_play_serverbound() {
    // minecraft:set_test_block / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_test_block::set_test_block_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_test_block_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.5",
    ].iter().map(|v| format!("{:?}", set_test_block_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_test_block/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_test_block_play_serverbound() {
    // minecraft:set_test_block / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.5
        type P = qexed_protocol::packets::set_test_block::SetTestBlock1_21_5PlayServerbound;
        let v = P {
            position: Position { x: 100, y: 200, z: 300 },
            mode: VarInt(300),
            message: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_test_block/play/serverbound @1.21.5", &v);
    }
}

#[test]
fn coverage_set_time_play_clientbound() {
    // minecraft:set_time / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_time::set_time_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_time_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.21.2",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", set_time_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_time/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_time_play_clientbound() {
    // minecraft:set_time / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::set_time::SetTime1_7_2PlayClientbound;
        let v = P {
            age: -1234567890123i64,
            time: -1234567890123i64,
        };
        assert_roundtrip("minecraft:set_time/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.21.2
        type P = qexed_protocol::packets::set_time::SetTime1_21_2PlayClientbound;
        let v = P {
            age: -1234567890123i64,
            time: -1234567890123i64,
            tick_day_time: true,
        };
        assert_roundtrip("minecraft:set_time/play/clientbound @1.21.2", &v);
    }
    { // layout #3 @ 26.1.0
        type P = qexed_protocol::packets::set_time::SetTime26_1_0PlayClientbound;
        let v = P {
            age: -1234567890123i64,
            clock_updates: vec![WorldClockUpdate { id: VarInt(300), total_ticks: VarLong(-1234567890123), partial_tick: 1.5, rate: -0.25 }],
        };
        assert_roundtrip("minecraft:set_time/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_set_title_text_play_clientbound() {
    // minecraft:set_title_text / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_title_text::set_title_text_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_title_text_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", set_title_text_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_title_text/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_title_text_play_clientbound() {
    // minecraft:set_title_text / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_title_text::SetTitleText1_17_0PlayClientbound;
        let v = P {
            text: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:set_title_text/play/clientbound @1.17.0", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::set_title_text::SetTitleText1_20_3PlayClientbound;
        let v = P {
            text: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:set_title_text/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_set_titles_animation_play_clientbound() {
    // minecraft:set_titles_animation / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::set_titles_animation::set_titles_animation_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", set_titles_animation_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.17.0",
    ].iter().map(|v| format!("{:?}", set_titles_animation_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:set_titles_animation/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_set_titles_animation_play_clientbound() {
    // minecraft:set_titles_animation / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.17.0
        type P = qexed_protocol::packets::set_titles_animation::SetTitlesAnimation1_17_0PlayClientbound;
        let v = P {
            fade_in: -123456i32,
            stay: -123456i32,
            fade_out: -123456i32,
        };
        assert_roundtrip("minecraft:set_titles_animation/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_setup_compression_login_clientbound() {
    // minecraft:setup_compression / login / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::setup_compression::setup_compression_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", setup_compression_layout(v, "login", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.4.0",
    ].iter().map(|v| format!("{:?}", setup_compression_layout(v, "login", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:setup_compression/login/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_setup_compression_login_clientbound() {
    // minecraft:setup_compression / login / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.4.0
        type P = qexed_protocol::packets::setup_compression::SetupCompression26_4_0LoginClientbound;
        let v = P {
            threshold: VarInt(300),
        };
        assert_roundtrip("minecraft:setup_compression/login/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_should_display_chat_preview_play_clientbound() {
    // minecraft:should_display_chat_preview / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::should_display_chat_preview::should_display_chat_preview_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
    ].iter().map(|v| format!("{:?}", should_display_chat_preview_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
    ].iter().map(|v| format!("{:?}", should_display_chat_preview_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:should_display_chat_preview/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_should_display_chat_preview_play_clientbound() {
    // minecraft:should_display_chat_preview / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::should_display_chat_preview::ShouldDisplayChatPreview1_19_0PlayClientbound;
        let v = P {
            should_display_chat_preview: true,
        };
        assert_roundtrip("minecraft:should_display_chat_preview/play/clientbound @1.19.0", &v);
    }
}

#[test]
fn coverage_show_dialog_configuration_clientbound() {
    // minecraft:show_dialog / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::show_dialog::show_dialog_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", show_dialog_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
    ].iter().map(|v| format!("{:?}", show_dialog_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:show_dialog/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_show_dialog_configuration_clientbound() {
    // minecraft:show_dialog / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::show_dialog::ShowDialogConfigurationClientbound1_21_6ConfigurationClientbound;
        let v = P {
            dialog: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:show_dialog/configuration/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_show_dialog_play_clientbound() {
    // minecraft:show_dialog / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::show_dialog::show_dialog_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", show_dialog_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
    ].iter().map(|v| format!("{:?}", show_dialog_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:show_dialog/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_show_dialog_play_clientbound() {
    // minecraft:show_dialog / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::show_dialog::ShowDialogPlayClientbound1_21_6PlayClientbound;
        let v = P {
            dialog: Default::default(),
        };
        assert_roundtrip("minecraft:show_dialog/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_sign_update_play_clientbound() {
    // minecraft:sign_update / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::sign_update::sign_update_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
    ].iter().map(|v| format!("{:?}", sign_update_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", sign_update_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:sign_update/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_sign_update_play_clientbound() {
    // minecraft:sign_update / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayClientbound1_7_2PlayClientbound;
        let v = P {
            location: PositionIsi { x: 100, y: 64, z: -300 },
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:sign_update/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayClientbound1_8_0PlayClientbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:sign_update/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_sign_update_play_serverbound() {
    // minecraft:sign_update / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::sign_update::sign_update_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", sign_update_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.14.0",
        "1.20.0",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", sign_update_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:sign_update/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_sign_update_play_serverbound() {
    // minecraft:sign_update / play / serverbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayServerbound1_7_2PlayServerbound;
        let v = P {
            location: PositionIsi { x: 100, y: 64, z: -300 },
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:sign_update/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayServerbound1_8_0PlayServerbound;
        let v = P {
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:sign_update/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayServerbound1_14_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:sign_update/play/serverbound @1.14.0", &v);
    }
    { // layout #4 @ 1.20.0
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayServerbound1_20_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            is_front_text: true,
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:sign_update/play/serverbound @1.20.0", &v);
    }
    { // layout #5 @ 26.3.0
        type P = qexed_protocol::packets::sign_update::SignUpdatePlayServerbound26_3_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            text1: "中文abc".to_string(),
            text2: "中文abc".to_string(),
            text3: "中文abc".to_string(),
            text4: "中文abc".to_string(),
            text_slot: VarInt(300),
        };
        assert_roundtrip("minecraft:sign_update/play/serverbound @26.3.0", &v);
    }
}

#[test]
fn coverage_sound_play_clientbound() {
    // minecraft:sound / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::sound::sound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", sound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.10.0",
        "1.19.0",
        "1.19.3",
    ].iter().map(|v| format!("{:?}", sound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:sound/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_sound_play_clientbound() {
    // minecraft:sound / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::sound::Sound1_9_0PlayClientbound;
        let v = P {
            sound_id: VarInt(300),
            sound_category: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 200u8,
        };
        assert_roundtrip("minecraft:sound/play/clientbound @1.9.0", &v);
    }
    { // layout #2 @ 1.10.0
        type P = qexed_protocol::packets::sound::Sound1_10_0PlayClientbound;
        let v = P {
            sound_id: VarInt(300),
            sound_category: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:sound/play/clientbound @1.10.0", &v);
    }
    { // layout #3 @ 1.19.0
        type P = qexed_protocol::packets::sound::Sound1_19_0PlayClientbound;
        let v = P {
            sound_id: VarInt(300),
            sound_category: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 1.5f32,
            seed_v2: -1234567890123i64,
        };
        assert_roundtrip("minecraft:sound/play/clientbound @1.19.0", &v);
    }
    { // layout #4 @ 1.19.3
        type P = qexed_protocol::packets::sound::Sound1_19_3PlayClientbound;
        let v = P {
            sound: Box::default(),
            sound_category: Box::default(),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            volume: 1.5f32,
            pitch: 1.5f32,
            seed: -1234567890123i64,
        };
        assert_roundtrip("minecraft:sound/play/clientbound @1.19.3", &v);
    }
}

#[test]
fn coverage_sound_entity_play_clientbound() {
    // minecraft:sound_entity / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::sound_entity::sound_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", sound_entity_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.14.0",
        "1.19.0",
        "1.19.3",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", sound_entity_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:sound_entity/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_sound_entity_play_clientbound() {
    // minecraft:sound_entity / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.14.0
        type P = qexed_protocol::packets::sound_entity::SoundEntity1_14_0PlayClientbound;
        let v = P {
            sound_id: VarInt(300),
            sound_category: VarInt(300),
            entity_id: VarInt(300),
            volume: 1.5f32,
            pitch: 1.5f32,
        };
        assert_roundtrip("minecraft:sound_entity/play/clientbound @1.14.0", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::sound_entity::SoundEntity1_19_0PlayClientbound;
        let v = P {
            sound_id: VarInt(300),
            sound_category: VarInt(300),
            entity_id: VarInt(300),
            volume: 1.5f32,
            pitch: 1.5f32,
            seed_v2: -1234567890123i64,
        };
        assert_roundtrip("minecraft:sound_entity/play/clientbound @1.19.0", &v);
    }
    { // layout #3 @ 1.19.3
        type P = qexed_protocol::packets::sound_entity::SoundEntity1_19_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:sound_entity/play/clientbound @1.19.3", &v);
    }
    { // layout #4 @ 1.20.5
        type P = qexed_protocol::packets::sound_entity::SoundEntity1_20_5PlayClientbound;
        let v = P {
            sound: Box::default(),
            sound_category_v2: Box::default(),
            entity_id_v2: VarInt(300),
            volume_v2: 1.5f32,
            pitch_v2: 1.5f32,
            seed: -1234567890123i64,
        };
        assert_roundtrip("minecraft:sound_entity/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_spawn_entity_experience_orb_play_clientbound() {
    // minecraft:spawn_entity_experience_orb / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::spawn_entity_experience_orb::spawn_entity_experience_orb_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
    ].iter().map(|v| format!("{:?}", spawn_entity_experience_orb_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.9.0",
    ].iter().map(|v| format!("{:?}", spawn_entity_experience_orb_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:spawn_entity_experience_orb/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_spawn_entity_experience_orb_play_clientbound() {
    // minecraft:spawn_entity_experience_orb / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::spawn_entity_experience_orb::SpawnEntityExperienceOrb1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            count: -1234i16,
        };
        assert_roundtrip("minecraft:spawn_entity_experience_orb/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.9.0
        type P = qexed_protocol::packets::spawn_entity_experience_orb::SpawnEntityExperienceOrb1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            count: -1234i16,
        };
        assert_roundtrip("minecraft:spawn_entity_experience_orb/play/clientbound @1.9.0", &v);
    }
}

#[test]
fn coverage_spawn_entity_living_play_clientbound() {
    // minecraft:spawn_entity_living / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::spawn_entity_living::spawn_entity_living_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
    ].iter().map(|v| format!("{:?}", spawn_entity_living_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.11.0",
        "1.12.0",
        "1.13.0",
        "1.13.2",
        "1.14.0",
        "1.15.0",
    ].iter().map(|v| format!("{:?}", spawn_entity_living_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:spawn_entity_living/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_spawn_entity_living_play_clientbound() {
    // minecraft:spawn_entity_living / play / clientbound, tier=typed, distinct layouts=9
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            type_: 200u8,
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v2: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            type_: 200u8,
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: 200u8,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v3: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.11.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_11_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v4: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.11.0", &v);
    }
    { // layout #5 @ 1.12.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_12_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v5: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.12.0", &v);
    }
    { // layout #6 @ 1.13.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_13_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v6: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.13.0", &v);
    }
    { // layout #7 @ 1.13.2
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_13_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v7: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.13.2", &v);
    }
    { // layout #8 @ 1.14.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_14_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
            metadata_v8: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.14.0", &v);
    }
    { // layout #9 @ 1.15.0
        type P = qexed_protocol::packets::spawn_entity_living::SpawnEntityLiving1_15_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            type_: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            head_pitch: -5i8,
            velocity: Box::default(),
        };
        assert_roundtrip("minecraft:spawn_entity_living/play/clientbound @1.15.0", &v);
    }
}

#[test]
fn coverage_spawn_entity_painting_play_clientbound() {
    // minecraft:spawn_entity_painting / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::spawn_entity_painting::spawn_entity_painting_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
    ].iter().map(|v| format!("{:?}", spawn_entity_painting_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.13.0",
        "1.14.0",
    ].iter().map(|v| format!("{:?}", spawn_entity_painting_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:spawn_entity_painting/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_spawn_entity_painting_play_clientbound() {
    // minecraft:spawn_entity_painting / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::spawn_entity_painting::SpawnEntityPainting1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            title: "中文abc".to_string(),
            location: Vec3i32 { x: -1, y: 2, z: -3 },
            direction: -123456i32,
        };
        assert_roundtrip("minecraft:spawn_entity_painting/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::spawn_entity_painting::SpawnEntityPainting1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            title: "中文abc".to_string(),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            direction: 200u8,
        };
        assert_roundtrip("minecraft:spawn_entity_painting/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::spawn_entity_painting::SpawnEntityPainting1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            title: "中文abc".to_string(),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            direction: 200u8,
        };
        assert_roundtrip("minecraft:spawn_entity_painting/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.13.0
        type P = qexed_protocol::packets::spawn_entity_painting::SpawnEntityPainting1_13_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            title: VarInt(300),
            location: LegacyPosition { x: 100, y: 200, z: 300 },
            direction: 200u8,
        };
        assert_roundtrip("minecraft:spawn_entity_painting/play/clientbound @1.13.0", &v);
    }
    { // layout #5 @ 1.14.0
        type P = qexed_protocol::packets::spawn_entity_painting::SpawnEntityPainting1_14_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            entity_uuid: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
            title: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            direction: 200u8,
        };
        assert_roundtrip("minecraft:spawn_entity_painting/play/clientbound @1.14.0", &v);
    }
}

#[test]
fn coverage_spawn_entity_weather_play_clientbound() {
    // minecraft:spawn_entity_weather / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::spawn_entity_weather::spawn_entity_weather_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
    ].iter().map(|v| format!("{:?}", spawn_entity_weather_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.9.0",
    ].iter().map(|v| format!("{:?}", spawn_entity_weather_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:spawn_entity_weather/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_spawn_entity_weather_play_clientbound() {
    // minecraft:spawn_entity_weather / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::spawn_entity_weather::SpawnEntityWeather1_7_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            type_: -5i8,
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
        };
        assert_roundtrip("minecraft:spawn_entity_weather/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.9.0
        type P = qexed_protocol::packets::spawn_entity_weather::SpawnEntityWeather1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            type_: -5i8,
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
        };
        assert_roundtrip("minecraft:spawn_entity_weather/play/clientbound @1.9.0", &v);
    }
}

#[test]
fn coverage_spectate_entity_play_serverbound() {
    // minecraft:spectate_entity / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::spectate_entity::spectate_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.1.0",
        "26.1.1",
        "26.1.2",
    ].iter().map(|v| format!("{:?}", spectate_entity_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.1.0",
    ].iter().map(|v| format!("{:?}", spectate_entity_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:spectate_entity/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_spectate_entity_play_serverbound() {
    // minecraft:spectate_entity / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.1.0
        type P = qexed_protocol::packets::spectate_entity::SpectateEntity26_1_0PlayServerbound;
        let v = P {
            entity_id: VarInt(300),
        };
        assert_roundtrip("minecraft:spectate_entity/play/serverbound @26.1.0", &v);
    }
}

#[test]
fn coverage_spectator_action_play_serverbound() {
    // minecraft:spectator_action / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::spectator_action::spectator_action_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", spectator_action_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.2.0",
    ].iter().map(|v| format!("{:?}", spectator_action_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:spectator_action/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_spectator_action_play_serverbound() {
    // minecraft:spectator_action / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.2.0
        type P = qexed_protocol::packets::spectator_action::SpectatorAction26_2_0PlayServerbound;
        let v = P {
            spectate_entity_id: OptionalVarInt(Some(VarInt(300))),
        };
        assert_roundtrip("minecraft:spectator_action/play/serverbound @26.2.0", &v);
    }
}

#[test]
fn coverage_start_configuration_play_clientbound() {
    // minecraft:start_configuration / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::start_configuration::start_configuration_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", start_configuration_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", start_configuration_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:start_configuration/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_start_configuration_play_clientbound() {
    // minecraft:start_configuration / play / clientbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::start_configuration::StartConfiguration1_20_2PlayClientbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:start_configuration/play/clientbound @1.20.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:start_configuration/play/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_status_request_status_serverbound() {
    // minecraft:status_request / status / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::status_request::status_request_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", status_request_layout(v, "status", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", status_request_layout(v, "status", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:status_request/status/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_status_request_status_serverbound() {
    // minecraft:status_request / status / serverbound, tier=empty, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::status_request::StatusRequest1_7_2StatusServerbound;
        let v = P {};
        assert_eq!(encode(&v).len(), 0, "minecraft:status_request/status/serverbound @1.7.2: empty packet must be 0 bytes");
        assert_roundtrip("minecraft:status_request/status/serverbound @1.7.2", &v);
    }
}

#[test]
fn coverage_status_response_status_clientbound() {
    // minecraft:status_response / status / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::status_response::status_response_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", status_response_layout(v, "status", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", status_response_layout(v, "status", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:status_response/status/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_status_response_status_clientbound() {
    // minecraft:status_response / status / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::status_response::StatusResponse1_7_2StatusClientbound;
        let v = P {
            json_response: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:status_response/status/clientbound @1.7.2", &v);
    }
}

#[test]
fn coverage_steer_vehicle_play_serverbound() {
    // minecraft:steer_vehicle / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::steer_vehicle::steer_vehicle_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
    ].iter().map(|v| format!("{:?}", steer_vehicle_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", steer_vehicle_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:steer_vehicle/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_steer_vehicle_play_serverbound() {
    // minecraft:steer_vehicle / play / serverbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::steer_vehicle::SteerVehicle1_7_2PlayServerbound;
        let v = P {
            sideways: 1.5f32,
            forward: 1.5f32,
            jump: true,
            unmount: true,
        };
        assert_roundtrip("minecraft:steer_vehicle/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::steer_vehicle::SteerVehicle1_8_0PlayServerbound;
        let v = P {
            sideways: 1.5f32,
            forward: 1.5f32,
            jump: 200u8,
        };
        assert_roundtrip("minecraft:steer_vehicle/play/serverbound @1.8.0", &v);
    }
}

#[test]
fn coverage_stop_sound_play_clientbound() {
    // minecraft:stop_sound / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::stop_sound::stop_sound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", stop_sound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", stop_sound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:stop_sound/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_stop_sound_play_clientbound() {
    // minecraft:stop_sound / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::stop_sound::StopSound1_13_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:stop_sound/play/clientbound @1.13.0", &v);
    }
}

#[test]
fn coverage_store_cookie_configuration_clientbound() {
    // minecraft:store_cookie / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::store_cookie::store_cookie_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", store_cookie_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", store_cookie_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:store_cookie/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_store_cookie_configuration_clientbound() {
    // minecraft:store_cookie / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::store_cookie::StoreCookieConfigurationClientbound1_20_5ConfigurationClientbound;
        let v = P {
            key: "中文abc".to_string(),
            value: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:store_cookie/configuration/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_store_cookie_play_clientbound() {
    // minecraft:store_cookie / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::store_cookie::store_cookie_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", store_cookie_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
    ].iter().map(|v| format!("{:?}", store_cookie_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:store_cookie/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_store_cookie_play_clientbound() {
    // minecraft:store_cookie / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::store_cookie::StoreCookiePlayClientbound1_20_5PlayClientbound;
        let v = P {
            key: "中文abc".to_string(),
            value: ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]),
        };
        assert_roundtrip("minecraft:store_cookie/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_swing_play_serverbound() {
    // minecraft:swing / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::swing::swing_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
    ].iter().map(|v| format!("{:?}", swing_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
    ].iter().map(|v| format!("{:?}", swing_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:swing/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_swing_play_serverbound() {
    // minecraft:swing / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::swing::Swing1_7_2PlayServerbound;
        let v = P {
            entity_id: -123456i32,
            animation: -5i8,
        };
        assert_roundtrip("minecraft:swing/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::swing::Swing1_8_0PlayServerbound;
        let v = P {};
        assert_roundtrip("minecraft:swing/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::swing::Swing1_9_0PlayServerbound;
        let v = P {
            hand: VarInt(300),
        };
        assert_roundtrip("minecraft:swing/play/serverbound @1.9.0", &v);
    }
}

#[test]
fn coverage_swing_animation_play_clientbound() {
    // minecraft:swing_animation / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::swing_animation::swing_animation_layout;
    let all: std::collections::BTreeSet<String> = [
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", swing_animation_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "26.3.0",
    ].iter().map(|v| format!("{:?}", swing_animation_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:swing_animation/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_swing_animation_play_clientbound() {
    // minecraft:swing_animation / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 26.3.0
        type P = qexed_protocol::packets::swing_animation::SwingAnimation26_3_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            hand: VarInt(300),
            animation_type: VarInt(300),
            duration: VarInt(300),
        };
        assert_roundtrip("minecraft:swing_animation/play/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_system_chat_play_clientbound() {
    // minecraft:system_chat / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::system_chat::system_chat_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", system_chat_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.0",
        "1.19.1",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", system_chat_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:system_chat/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_system_chat_play_clientbound() {
    // minecraft:system_chat / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.19.0
        type P = qexed_protocol::packets::system_chat::SystemChat1_19_0PlayClientbound;
        let v = P {
            content: "中文abc".to_string(),
            type_: VarInt(300),
        };
        assert_roundtrip("minecraft:system_chat/play/clientbound @1.19.0", &v);
    }
    { // layout #2 @ 1.19.1
        type P = qexed_protocol::packets::system_chat::SystemChat1_19_1PlayClientbound;
        let v = P {
            content: "中文abc".to_string(),
            is_action_bar_v2: true,
        };
        assert_roundtrip("minecraft:system_chat/play/clientbound @1.19.1", &v);
    }
    { // layout #3 @ 1.20.3
        type P = qexed_protocol::packets::system_chat::SystemChat1_20_3PlayClientbound;
        let v = P {
            content: Tag::Int(-42),
            is_action_bar: true,
        };
        assert_roundtrip("minecraft:system_chat/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_tab_list_play_clientbound() {
    // minecraft:tab_list / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::tab_list::tab_list_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", tab_list_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.20.3",
    ].iter().map(|v| format!("{:?}", tab_list_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:tab_list/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_tab_list_play_clientbound() {
    // minecraft:tab_list / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::tab_list::TabList1_8_0PlayClientbound;
        let v = P {
            header: "中文abc".to_string(),
            footer: "中文abc".to_string(),
        };
        assert_roundtrip("minecraft:tab_list/play/clientbound @1.8.0", &v);
    }
    { // layout #2 @ 1.20.3
        type P = qexed_protocol::packets::tab_list::TabList1_20_3PlayClientbound;
        let v = P {
            header: Tag::Int(-42),
            footer: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:tab_list/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_tag_query_play_clientbound() {
    // minecraft:tag_query / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::tag_query::tag_query_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", tag_query_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
    ].iter().map(|v| format!("{:?}", tag_query_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:tag_query/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_tag_query_play_clientbound() {
    // minecraft:tag_query / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::tag_query::TagQuery1_13_0PlayClientbound;
        let v = P {
            transaction_id: VarInt(300),
            nbt: OptionalNbt(Some(Tag::Int(-42))),
        };
        assert_roundtrip("minecraft:tag_query/play/clientbound @1.13.0", &v);
    }
}

#[test]
fn coverage_take_item_entity_play_clientbound() {
    // minecraft:take_item_entity / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::take_item_entity::take_item_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", take_item_entity_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.11.0",
    ].iter().map(|v| format!("{:?}", take_item_entity_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:take_item_entity/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_take_item_entity_play_clientbound() {
    // minecraft:take_item_entity / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::take_item_entity::TakeItemEntity1_7_2PlayClientbound;
        let v = P {
            collected_entity_id: -123456i32,
            collector_entity_id: -123456i32,
        };
        assert_roundtrip("minecraft:take_item_entity/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::take_item_entity::TakeItemEntity1_8_0PlayClientbound;
        let v = P {
            collected_entity_id: VarInt(300),
            collector_entity_id: VarInt(300),
        };
        assert_roundtrip("minecraft:take_item_entity/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.11.0
        type P = qexed_protocol::packets::take_item_entity::TakeItemEntity1_11_0PlayClientbound;
        let v = P {
            collected_entity_id: VarInt(300),
            collector_entity_id: VarInt(300),
            pickup_item_count: VarInt(300),
        };
        assert_roundtrip("minecraft:take_item_entity/play/clientbound @1.11.0", &v);
    }
}

#[test]
fn coverage_teleport_entity_play_clientbound() {
    // minecraft:teleport_entity / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::teleport_entity::teleport_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", teleport_entity_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", teleport_entity_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:teleport_entity/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_teleport_entity_play_clientbound() {
    // minecraft:teleport_entity / play / clientbound, tier=typed, distinct layouts=4
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::teleport_entity::TeleportEntity1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
        };
        assert_roundtrip("minecraft:teleport_entity/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::teleport_entity::TeleportEntity1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            x: -123456i32,
            y: -123456i32,
            z: -123456i32,
            yaw: -5i8,
            pitch: -5i8,
            on_ground_v2: true,
        };
        assert_roundtrip("minecraft:teleport_entity/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::teleport_entity::TeleportEntity1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            yaw: -5i8,
            pitch: -5i8,
            on_ground: true,
        };
        assert_roundtrip("minecraft:teleport_entity/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.21.2
        type P = qexed_protocol::packets::teleport_entity::TeleportEntity1_21_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            x: -3.25f64,
            y: -3.25f64,
            z: -3.25f64,
            dx: -3.25f64,
            dy: -3.25f64,
            dz: -3.25f64,
            yaw: 1.5f32,
            pitch: 1.5f32,
            flags: 4000000000u32,
            on_ground_v3: true,
        };
        assert_roundtrip("minecraft:teleport_entity/play/clientbound @1.21.2", &v);
    }
}

#[test]
fn coverage_teleport_to_entity_play_serverbound() {
    // minecraft:teleport_to_entity / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::teleport_to_entity::teleport_to_entity_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", teleport_to_entity_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", teleport_to_entity_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:teleport_to_entity/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_teleport_to_entity_play_serverbound() {
    // minecraft:teleport_to_entity / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::teleport_to_entity::TeleportToEntity1_8_0PlayServerbound;
        let v = P {
            target: Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10),
        };
        assert_roundtrip("minecraft:teleport_to_entity/play/serverbound @1.8.0", &v);
    }
}

#[test]
fn coverage_test_instance_block_action_play_serverbound() {
    // minecraft:test_instance_block_action / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::test_instance_block_action::test_instance_block_action_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", test_instance_block_action_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.5",
    ].iter().map(|v| format!("{:?}", test_instance_block_action_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:test_instance_block_action/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_test_instance_block_action_play_serverbound() {
    // minecraft:test_instance_block_action / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.5
        type P = qexed_protocol::packets::test_instance_block_action::TestInstanceBlockAction1_21_5PlayServerbound;
        let v = P {
            pos: Position { x: 100, y: 200, z: 300 },
            action: VarInt(300),
            data: TestInstanceBlockData { test: Some("qexed:test".to_string()), size: Vec3i { x: VarInt(1), y: VarInt(2), z: VarInt(3) }, rotation: VarInt(2), ignore_entities: true, status: VarInt(1), error_message: Some(Tag::String("err".into())) },
        };
        assert_roundtrip("minecraft:test_instance_block_action/play/serverbound @1.21.5", &v);
    }
}

#[test]
fn coverage_test_instance_block_status_play_clientbound() {
    // minecraft:test_instance_block_status / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::test_instance_block_status::test_instance_block_status_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", test_instance_block_status_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.5",
        "26.3.0",
    ].iter().map(|v| format!("{:?}", test_instance_block_status_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:test_instance_block_status/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_test_instance_block_status_play_clientbound() {
    // minecraft:test_instance_block_status / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.21.5
        type P = qexed_protocol::packets::test_instance_block_status::TestInstanceBlockStatus1_21_5PlayClientbound;
        let v = P {
            status: Tag::Int(-42),
            size: Some(Vec3i { x: VarInt(300), y: VarInt(-1), z: VarInt(7) }),
        };
        assert_roundtrip("minecraft:test_instance_block_status/play/clientbound @1.21.5", &v);
    }
    { // layout #2 @ 26.3.0
        type P = qexed_protocol::packets::test_instance_block_status::TestInstanceBlockStatus26_3_0PlayClientbound;
        let v = P {
            status: Tag::Int(-42),
            size: OptionalVec3f64(Some(Vec3f64 { x: 1.5, y: -2.5, z: 3.5 })),
        };
        assert_roundtrip("minecraft:test_instance_block_status/play/clientbound @26.3.0", &v);
    }
}

#[test]
fn coverage_ticking_state_play_clientbound() {
    // minecraft:ticking_state / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::ticking_state::ticking_state_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", ticking_state_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", ticking_state_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:ticking_state/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_ticking_state_play_clientbound() {
    // minecraft:ticking_state / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::ticking_state::TickingState1_20_3PlayClientbound;
        let v = P {
            tick_rate: 1.5f32,
            is_frozen: true,
        };
        assert_roundtrip("minecraft:ticking_state/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_ticking_step_play_clientbound() {
    // minecraft:ticking_step / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::ticking_step::ticking_step_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", ticking_step_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.3",
    ].iter().map(|v| format!("{:?}", ticking_step_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:ticking_step/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_ticking_step_play_clientbound() {
    // minecraft:ticking_step / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.3
        type P = qexed_protocol::packets::ticking_step::TickingStep1_20_3PlayClientbound;
        let v = P {
            tick_steps: VarInt(300),
        };
        assert_roundtrip("minecraft:ticking_step/play/clientbound @1.20.3", &v);
    }
}

#[test]
fn coverage_title_play_clientbound() {
    // minecraft:title / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::title::title_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
    ].iter().map(|v| format!("{:?}", title_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.11.0",
    ].iter().map(|v| format!("{:?}", title_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:title/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_title_play_clientbound() {
    // minecraft:title / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::title::Title1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:title/play/clientbound @1.8.0", &v);
    }
    { // layout #2 @ 1.11.0
        type P = qexed_protocol::packets::title::Title1_11_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:title/play/clientbound @1.11.0", &v);
    }
}

#[test]
fn coverage_transaction_play_clientbound() {
    // minecraft:transaction / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::transaction::transaction_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
    ].iter().map(|v| format!("{:?}", transaction_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
    ].iter().map(|v| format!("{:?}", transaction_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:transaction/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_transaction_play_clientbound() {
    // minecraft:transaction / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::transaction::TransactionPlayClientbound1_7_2PlayClientbound;
        let v = P {
            window_id: 200u8,
            action: -1234i16,
            accepted: true,
        };
        assert_roundtrip("minecraft:transaction/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::transaction::TransactionPlayClientbound1_8_0PlayClientbound;
        let v = P {
            window_id: -5i8,
            action: -1234i16,
            accepted: true,
        };
        assert_roundtrip("minecraft:transaction/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_transaction_play_serverbound() {
    // minecraft:transaction / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::transaction::transaction_play_serverbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
    ].iter().map(|v| format!("{:?}", transaction_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
    ].iter().map(|v| format!("{:?}", transaction_play_serverbound_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:transaction/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_transaction_play_serverbound() {
    // minecraft:transaction / play / serverbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::transaction::TransactionPlayServerbound1_7_2PlayServerbound;
        let v = P {
            window_id: -5i8,
            action: -1234i16,
            accepted: true,
        };
        assert_roundtrip("minecraft:transaction/play/serverbound @1.7.2", &v);
    }
}

#[test]
fn coverage_transfer_configuration_clientbound() {
    // minecraft:transfer / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::transfer::transfer_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", transfer_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", transfer_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:transfer/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_transfer_configuration_clientbound() {
    // minecraft:transfer / configuration / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::transfer::TransferConfigurationClientbound1_20_5ConfigurationClientbound;
        let v = P {
            host: "中文abc".to_string(),
            port: VarInt(300),
        };
        assert_roundtrip("minecraft:transfer/configuration/clientbound @1.20.5", &v);
    }
    { // layout #2 @ 26.4.0
        type P = qexed_protocol::packets::transfer::TransferConfigurationClientbound26_4_0ConfigurationClientbound;
        let v = P {
            host: "中文abc".to_string(),
            port: VarInt(300),
            properties: StringMap(vec![("k".to_string(), "v".to_string()), ("中文".to_string(), "值".to_string())]),
        };
        assert_roundtrip("minecraft:transfer/configuration/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_transfer_play_clientbound() {
    // minecraft:transfer / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::transfer::transfer_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", transfer_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.5",
        "26.4.0",
    ].iter().map(|v| format!("{:?}", transfer_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:transfer/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_transfer_play_clientbound() {
    // minecraft:transfer / play / clientbound, tier=typed, distinct layouts=2
    { // layout #1 @ 1.20.5
        type P = qexed_protocol::packets::transfer::TransferPlayClientbound1_20_5PlayClientbound;
        let v = P {
            host: "中文abc".to_string(),
            port: VarInt(300),
        };
        assert_roundtrip("minecraft:transfer/play/clientbound @1.20.5", &v);
    }
    { // layout #2 @ 26.4.0
        type P = qexed_protocol::packets::transfer::TransferPlayClientbound26_4_0PlayClientbound;
        let v = P {
            host: "中文abc".to_string(),
            port: VarInt(300),
            properties: StringMap(vec![("k".to_string(), "v".to_string()), ("中文".to_string(), "值".to_string())]),
        };
        assert_roundtrip("minecraft:transfer/play/clientbound @26.4.0", &v);
    }
}

#[test]
fn coverage_unlock_recipes_play_clientbound() {
    // minecraft:unlock_recipes / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::unlock_recipes::unlock_recipes_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
    ].iter().map(|v| format!("{:?}", unlock_recipes_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.13.0",
        "1.16.2",
    ].iter().map(|v| format!("{:?}", unlock_recipes_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:unlock_recipes/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_unlock_recipes_play_clientbound() {
    // minecraft:unlock_recipes / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.12.0
        type P = qexed_protocol::packets::unlock_recipes::UnlockRecipes1_12_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:unlock_recipes/play/clientbound @1.12.0", &v);
    }
    { // layout #2 @ 1.13.0
        type P = qexed_protocol::packets::unlock_recipes::UnlockRecipes1_13_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:unlock_recipes/play/clientbound @1.13.0", &v);
    }
    { // layout #3 @ 1.16.2
        type P = qexed_protocol::packets::unlock_recipes::UnlockRecipes1_16_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:unlock_recipes/play/clientbound @1.16.2", &v);
    }
}

#[test]
fn coverage_update_advancements_play_clientbound() {
    // minecraft:update_advancements / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_advancements::update_advancements_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_advancements_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.12.0",
        "1.20.0",
        "1.20.2",
        "1.20.3",
        "1.20.5",
        "1.21.5",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", update_advancements_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_advancements/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_advancements_play_clientbound() {
    // minecraft:update_advancements / play / clientbound, tier=typed, distinct layouts=7
    { // layout #1 @ 1.12.0
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements1_12_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @1.12.0", &v);
    }
    { // layout #2 @ 1.20.0
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements1_20_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @1.20.0", &v);
    }
    { // layout #3 @ 1.20.2
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements1_20_2PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @1.20.2", &v);
    }
    { // layout #4 @ 1.20.3
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements1_20_3PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @1.20.3", &v);
    }
    { // layout #5 @ 1.20.5
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements1_20_5PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @1.20.5", &v);
    }
    { // layout #6 @ 1.21.5
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements1_21_5PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @1.21.5", &v);
    }
    { // layout #7 @ 26.1.0
        type P = qexed_protocol::packets::update_advancements::UpdateAdvancements26_1_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_advancements/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_update_attributes_play_clientbound() {
    // minecraft:update_attributes / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_attributes::update_attributes_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_attributes_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.17.0",
        "1.20.5",
        "1.21.0",
    ].iter().map(|v| format!("{:?}", update_attributes_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_attributes/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_attributes_play_clientbound() {
    // minecraft:update_attributes / play / clientbound, tier=typed, distinct layouts=5
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::update_attributes::UpdateAttributes1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            properties: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_attributes/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::update_attributes::UpdateAttributes1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            properties: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_attributes/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.17.0
        type P = qexed_protocol::packets::update_attributes::UpdateAttributes1_17_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            properties: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_attributes/play/clientbound @1.17.0", &v);
    }
    { // layout #4 @ 1.20.5
        type P = qexed_protocol::packets::update_attributes::UpdateAttributes1_20_5PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            properties: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_attributes/play/clientbound @1.20.5", &v);
    }
    { // layout #5 @ 1.21.0
        type P = qexed_protocol::packets::update_attributes::UpdateAttributes1_21_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            properties: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_attributes/play/clientbound @1.21.0", &v);
    }
}

#[test]
fn coverage_update_enabled_features_configuration_clientbound() {
    // minecraft:update_enabled_features / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_enabled_features::update_enabled_features_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_enabled_features_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", update_enabled_features_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_enabled_features/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_enabled_features_configuration_clientbound() {
    // minecraft:update_enabled_features / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::update_enabled_features::UpdateEnabledFeaturesConfigurationClientbound1_20_2ConfigurationClientbound;
        let v = P {
            features: vec!["a".to_string(), "中文".to_string()],
        };
        assert_roundtrip("minecraft:update_enabled_features/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_update_enabled_features_play_clientbound() {
    // minecraft:update_enabled_features / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_enabled_features::update_enabled_features_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
    ].iter().map(|v| format!("{:?}", update_enabled_features_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.19.3",
    ].iter().map(|v| format!("{:?}", update_enabled_features_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_enabled_features/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_enabled_features_play_clientbound() {
    // minecraft:update_enabled_features / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.19.3
        type P = qexed_protocol::packets::update_enabled_features::UpdateEnabledFeaturesPlayClientbound1_19_3PlayClientbound;
        let v = P {
            features: vec!["a".to_string(), "中文".to_string()],
        };
        assert_roundtrip("minecraft:update_enabled_features/play/clientbound @1.19.3", &v);
    }
}

#[test]
fn coverage_update_entity_nbt_play_clientbound() {
    // minecraft:update_entity_nbt / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_entity_nbt::update_entity_nbt_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
    ].iter().map(|v| format!("{:?}", update_entity_nbt_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", update_entity_nbt_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_entity_nbt/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_entity_nbt_play_clientbound() {
    // minecraft:update_entity_nbt / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::update_entity_nbt::UpdateEntityNbt1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            tag: Tag::Int(-42),
        };
        assert_roundtrip("minecraft:update_entity_nbt/play/clientbound @1.8.0", &v);
    }
}

#[test]
fn coverage_update_mob_effect_play_clientbound() {
    // minecraft:update_mob_effect / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_mob_effect::update_mob_effect_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_mob_effect_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.18.2",
        "1.19.0",
        "1.20.5",
    ].iter().map(|v| format!("{:?}", update_mob_effect_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_mob_effect/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_mob_effect_play_clientbound() {
    // minecraft:update_mob_effect / play / clientbound, tier=typed, distinct layouts=6
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::update_mob_effect::UpdateMobEffect1_7_2PlayClientbound;
        let v = P {
            entity_id: -123456i32,
            effect_id: -5i8,
            amplifier: -5i8,
            duration: -1234i16,
        };
        assert_roundtrip("minecraft:update_mob_effect/play/clientbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::update_mob_effect::UpdateMobEffect1_8_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: -5i8,
            amplifier: -5i8,
            duration: VarInt(300),
            hide_particles_v2: true,
        };
        assert_roundtrip("minecraft:update_mob_effect/play/clientbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::update_mob_effect::UpdateMobEffect1_9_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: -5i8,
            amplifier: -5i8,
            duration: VarInt(300),
            hide_particles: -5i8,
        };
        assert_roundtrip("minecraft:update_mob_effect/play/clientbound @1.9.0", &v);
    }
    { // layout #4 @ 1.18.2
        type P = qexed_protocol::packets::update_mob_effect::UpdateMobEffect1_18_2PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: VarInt(300),
            amplifier: -5i8,
            duration: VarInt(300),
            hide_particles_v3: -5i8,
        };
        assert_roundtrip("minecraft:update_mob_effect/play/clientbound @1.18.2", &v);
    }
    { // layout #5 @ 1.19.0
        type P = qexed_protocol::packets::update_mob_effect::UpdateMobEffect1_19_0PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: VarInt(300),
            amplifier: -5i8,
            duration: VarInt(300),
            hide_particles_v3: -5i8,
            factor_codec: Some(Tag::Int(-42)),
        };
        assert_roundtrip("minecraft:update_mob_effect/play/clientbound @1.19.0", &v);
    }
    { // layout #6 @ 1.20.5
        type P = qexed_protocol::packets::update_mob_effect::UpdateMobEffect1_20_5PlayClientbound;
        let v = P {
            entity_id: VarInt(300),
            effect_id: VarInt(300),
            amplifier: VarInt(300),
            duration: VarInt(300),
            flags: 200u8,
        };
        assert_roundtrip("minecraft:update_mob_effect/play/clientbound @1.20.5", &v);
    }
}

#[test]
fn coverage_update_recipes_play_clientbound() {
    // minecraft:update_recipes / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_recipes::update_recipes_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_recipes_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.2",
        "1.14.0",
        "1.16.0",
        "1.16.2",
        "1.17.0",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.2",
        "1.20.3",
        "1.20.5",
        "1.21.0",
        "1.21.2",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.9",
        "1.21.11",
        "26.1.0",
    ].iter().map(|v| format!("{:?}", update_recipes_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_recipes/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_recipes_play_clientbound() {
    // minecraft:update_recipes / play / clientbound, tier=typed, distinct layouts=21
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_13_0PlayClientbound;
        let v = P {
            body_v2: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.13.0", &v);
    }
    { // layout #2 @ 1.13.2
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_13_2PlayClientbound;
        let v = P {
            body_v3: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.13.2", &v);
    }
    { // layout #3 @ 1.14.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_14_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.14.0", &v);
    }
    { // layout #4 @ 1.16.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_16_0PlayClientbound;
        let v = P {
            body_v4: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.16.0", &v);
    }
    { // layout #5 @ 1.16.2
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_16_2PlayClientbound;
        let v = P {
            body_v5: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.16.2", &v);
    }
    { // layout #6 @ 1.17.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_17_0PlayClientbound;
        let v = P {
            body_v6: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.17.0", &v);
    }
    { // layout #7 @ 1.19.3
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_19_3PlayClientbound;
        let v = P {
            body_v7: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.19.3", &v);
    }
    { // layout #8 @ 1.19.4
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_19_4PlayClientbound;
        let v = P {
            body_v8: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.19.4", &v);
    }
    { // layout #9 @ 1.20.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_20_0PlayClientbound;
        let v = P {
            body_v9: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.20.0", &v);
    }
    { // layout #10 @ 1.20.2
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_20_2PlayClientbound;
        let v = P {
            body_v10: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.20.2", &v);
    }
    { // layout #11 @ 1.20.3
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_20_3PlayClientbound;
        let v = P {
            body_v11: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.20.3", &v);
    }
    { // layout #12 @ 1.20.5
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_20_5PlayClientbound;
        let v = P {
            body_v12: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.20.5", &v);
    }
    { // layout #13 @ 1.21.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_0PlayClientbound;
        let v = P {
            body_v13: Default::default(),
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.0", &v);
    }
    { // layout #14 @ 1.21.2
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_2PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v2: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.2", &v);
    }
    { // layout #15 @ 1.21.4
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_4PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v3: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.4", &v);
    }
    { // layout #16 @ 1.21.5
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_5PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v4: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.5", &v);
    }
    { // layout #17 @ 1.21.6
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_6PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v5: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.6", &v);
    }
    { // layout #18 @ 1.21.7
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_7PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v6: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.7", &v);
    }
    { // layout #19 @ 1.21.9
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_9PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v7: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.9", &v);
    }
    { // layout #20 @ 1.21.11
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes1_21_11PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes_v8: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @1.21.11", &v);
    }
    { // layout #21 @ 26.1.0
        type P = qexed_protocol::packets::update_recipes::UpdateRecipes26_1_0PlayClientbound;
        let v = P {
            recipes: vec![Default::default()],
            stone_cutter_recipes: vec![Default::default()],
        };
        assert_roundtrip("minecraft:update_recipes/play/clientbound @26.1.0", &v);
    }
}

#[test]
fn coverage_update_tags_configuration_clientbound() {
    // minecraft:update_tags / configuration / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_tags::update_tags_configuration_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_tags_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.20.2",
    ].iter().map(|v| format!("{:?}", update_tags_configuration_clientbound_layout(v, "configuration", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_tags/configuration/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_tags_configuration_clientbound() {
    // minecraft:update_tags / configuration / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.20.2
        type P = qexed_protocol::packets::update_tags::UpdateTagsConfigurationClientbound1_20_2ConfigurationClientbound;
        let v = P {
            tags: vec![TagGroup { tag_type: "minecraft:block".to_string(), tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }] }],
        };
        assert_roundtrip("minecraft:update_tags/configuration/clientbound @1.20.2", &v);
    }
}

#[test]
fn coverage_update_tags_play_clientbound() {
    // minecraft:update_tags / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::update_tags::update_tags_play_clientbound_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", update_tags_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.13.0",
        "1.14.0",
        "1.17.0",
    ].iter().map(|v| format!("{:?}", update_tags_play_clientbound_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:update_tags/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_update_tags_play_clientbound() {
    // minecraft:update_tags / play / clientbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.13.0
        type P = qexed_protocol::packets::update_tags::UpdateTagsPlayClientbound1_13_0PlayClientbound;
        let v = P {
            block_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
            item_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
            fluid_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
        };
        assert_roundtrip("minecraft:update_tags/play/clientbound @1.13.0", &v);
    }
    { // layout #2 @ 1.14.0
        type P = qexed_protocol::packets::update_tags::UpdateTagsPlayClientbound1_14_0PlayClientbound;
        let v = P {
            block_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
            item_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
            fluid_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
            entity_tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }],
        };
        assert_roundtrip("minecraft:update_tags/play/clientbound @1.14.0", &v);
    }
    { // layout #3 @ 1.17.0
        type P = qexed_protocol::packets::update_tags::UpdateTagsPlayClientbound1_17_0PlayClientbound;
        let v = P {
            tags: vec![TagGroup { tag_type: "minecraft:block".to_string(), tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }] }],
        };
        assert_roundtrip("minecraft:update_tags/play/clientbound @1.17.0", &v);
    }
}

#[test]
fn coverage_use_item_play_serverbound() {
    // minecraft:use_item / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::use_item::use_item_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", use_item_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.9.0",
        "1.19.0",
        "1.21.0",
    ].iter().map(|v| format!("{:?}", use_item_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:use_item/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_use_item_play_serverbound() {
    // minecraft:use_item / play / serverbound, tier=typed, distinct layouts=3
    { // layout #1 @ 1.9.0
        type P = qexed_protocol::packets::use_item::UseItem1_9_0PlayServerbound;
        let v = P {
            hand: VarInt(300),
        };
        assert_roundtrip("minecraft:use_item/play/serverbound @1.9.0", &v);
    }
    { // layout #2 @ 1.19.0
        type P = qexed_protocol::packets::use_item::UseItem1_19_0PlayServerbound;
        let v = P {
            hand: VarInt(300),
            sequence: VarInt(300),
        };
        assert_roundtrip("minecraft:use_item/play/serverbound @1.19.0", &v);
    }
    { // layout #3 @ 1.21.0
        type P = qexed_protocol::packets::use_item::UseItem1_21_0PlayServerbound;
        let v = P {
            hand: VarInt(300),
            sequence: VarInt(300),
            rotation: Vec2f { x: 1.5, y: -2.5 },
        };
        assert_roundtrip("minecraft:use_item/play/serverbound @1.21.0", &v);
    }
}

#[test]
fn coverage_use_item_on_play_serverbound() {
    // minecraft:use_item_on / play / serverbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::use_item_on::use_item_on_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.7.4",
        "1.7.5",
        "1.7.6",
        "1.7.7",
        "1.7.8",
        "1.7.9",
        "1.7.10",
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
        "1.17.0",
        "1.17.1",
        "1.18.0",
        "1.18.1",
        "1.18.2",
        "1.19.0",
        "1.19.1",
        "1.19.2",
        "1.19.3",
        "1.19.4",
        "1.20.0",
        "1.20.1",
        "1.20.2",
        "1.20.3",
        "1.20.4",
        "1.20.5",
        "1.20.6",
        "1.21.0",
        "1.21.1",
        "1.21.2",
        "1.21.3",
        "1.21.4",
        "1.21.5",
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", use_item_on_layout(v, "play", "serverbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.7.2",
        "1.8.0",
        "1.9.0",
        "1.11.0",
        "1.14.0",
        "1.19.0",
        "1.21.2",
    ].iter().map(|v| format!("{:?}", use_item_on_layout(v, "play", "serverbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:use_item_on/play/serverbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_use_item_on_play_serverbound() {
    // minecraft:use_item_on / play / serverbound, tier=typed, distinct layouts=7
    { // layout #1 @ 1.7.2
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_7_2PlayServerbound;
        let v = P {
            location: Box::default(),
            direction: -5i8,
            held_item_v2: Default::default(),
            cursor_x: -5i8,
            cursor_y: -5i8,
            cursor_z: -5i8,
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.7.2", &v);
    }
    { // layout #2 @ 1.8.0
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_8_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            direction: -5i8,
            held_item: Default::default(),
            cursor_x: -5i8,
            cursor_y: -5i8,
            cursor_z: -5i8,
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.8.0", &v);
    }
    { // layout #3 @ 1.9.0
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_9_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            direction: VarInt(300),
            hand: VarInt(300),
            cursor_x: -5i8,
            cursor_y: -5i8,
            cursor_z: -5i8,
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.9.0", &v);
    }
    { // layout #4 @ 1.11.0
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_11_0PlayServerbound;
        let v = P {
            location: Position { x: 100, y: 200, z: 300 },
            direction: VarInt(300),
            hand: VarInt(300),
            cursor_x: 1.5f32,
            cursor_y: 1.5f32,
            cursor_z: 1.5f32,
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.11.0", &v);
    }
    { // layout #5 @ 1.14.0
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_14_0PlayServerbound;
        let v = P {
            hand: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            direction: VarInt(300),
            cursor_x: 1.5f32,
            cursor_y: 1.5f32,
            cursor_z: 1.5f32,
            inside_block: true,
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.14.0", &v);
    }
    { // layout #6 @ 1.19.0
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_19_0PlayServerbound;
        let v = P {
            hand: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            direction: VarInt(300),
            cursor_x: 1.5f32,
            cursor_y: 1.5f32,
            cursor_z: 1.5f32,
            inside_block: true,
            sequence_v2: VarInt(300),
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.19.0", &v);
    }
    { // layout #7 @ 1.21.2
        type P = qexed_protocol::packets::use_item_on::UseItemOn1_21_2PlayServerbound;
        let v = P {
            hand: VarInt(300),
            location: Position { x: 100, y: 200, z: 300 },
            direction: VarInt(300),
            cursor_x: 1.5f32,
            cursor_y: 1.5f32,
            cursor_z: 1.5f32,
            inside_block: true,
            world_border_hit: true,
            sequence: VarInt(300),
        };
        assert_roundtrip("minecraft:use_item_on/play/serverbound @1.21.2", &v);
    }
}

#[test]
fn coverage_waypoint_play_clientbound() {
    // minecraft:waypoint / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::waypoint::waypoint_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.21.6",
        "1.21.7",
        "1.21.8",
        "1.21.9",
        "1.21.10",
        "1.21.11",
        "26.1.0",
        "26.1.1",
        "26.1.2",
        "26.2.0",
        "26.3.0",
        "26.4.0",
        "26.4.1",
    ].iter().map(|v| format!("{:?}", waypoint_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.21.6",
    ].iter().map(|v| format!("{:?}", waypoint_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:waypoint/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_waypoint_play_clientbound() {
    // minecraft:waypoint / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.21.6
        type P = qexed_protocol::packets::waypoint::Waypoint1_21_6PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:waypoint/play/clientbound @1.21.6", &v);
    }
}

#[test]
fn coverage_world_border_play_clientbound() {
    // minecraft:world_border / play / clientbound：证明代表版本覆盖全部 distinct 布局（宏运行时判别）
    use qexed_protocol::packets::world_border::world_border_layout;
    let all: std::collections::BTreeSet<String> = [
        "1.8.0",
        "1.8.1",
        "1.8.2",
        "1.8.3",
        "1.8.4",
        "1.8.5",
        "1.8.6",
        "1.8.7",
        "1.8.8",
        "1.8.9",
        "1.9.0",
        "1.9.1",
        "1.9.2",
        "1.9.3",
        "1.9.4",
        "1.10.0",
        "1.10.1",
        "1.10.2",
        "1.11.0",
        "1.11.1",
        "1.11.2",
        "1.12.0",
        "1.12.1",
        "1.12.2",
        "1.13.0",
        "1.13.1",
        "1.13.2",
        "1.14.0",
        "1.14.1",
        "1.14.2",
        "1.14.3",
        "1.14.4",
        "1.15.0",
        "1.15.1",
        "1.15.2",
        "1.16.0",
        "1.16.1",
        "1.16.2",
        "1.16.3",
        "1.16.4",
        "1.16.5",
    ].iter().map(|v| format!("{:?}", world_border_layout(v, "play", "clientbound").unwrap())).collect();
    let reps: std::collections::BTreeSet<String> = [
        "1.8.0",
    ].iter().map(|v| format!("{:?}", world_border_layout(v, "play", "clientbound").unwrap())).collect();
    assert_eq!(all, reps, "minecraft:world_border/play/clientbound: 代表版本未覆盖全部 distinct 布局");
}

#[test]
fn roundtrip_world_border_play_clientbound() {
    // minecraft:world_border / play / clientbound, tier=typed, distinct layouts=1
    { // layout #1 @ 1.8.0
        type P = qexed_protocol::packets::world_border::WorldBorder1_8_0PlayClientbound;
        let v = P {
            body: Default::default(),
        };
        assert_roundtrip("minecraft:world_border/play/clientbound @1.8.0", &v);
    }
}
