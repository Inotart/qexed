//! 26.3（协议 777）/ 26.4.1（协议 779）P0 修正包的字段往返与黄金字节断言。
//!
//! 权威依据：
//! - `.opencode/docs/wiki_protocol/Java_Edition_protocol_Packets.txt`（26.3 / 777）；
//! - 官方 `joined-26.4.1.jar` 的 `STREAM_CODEC` 字节码（26.4.1 / 779）。
//!
//! 审计明细见 `.opencode/docs/qexed_protocol_audit.md`。

use bytes::{Bytes, BytesMut};
use qexed_nbt::Tag;
use qexed_packet::net_types::{LengthPrefixed, OptionalNbt, Position, VarInt, VarLong};
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};
use qexed_protocol::net_extra::{
    MoveEntityDelta, MoveEntityDelta779, OptionalVec3f64, PositionPath, PositionPath779,
    PositionStep, Vec3f64, Vec3i16, VecDeltaStep,
};

fn encode<T: PacketCodec>(value: &T) -> Vec<u8> {
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(value).unwrap();
    buf.to_vec()
}

fn decode<T: PacketCodec>(bytes: &[u8]) -> T {
    let mut cursor = Bytes::copy_from_slice(bytes);
    let mut reader = PacketReader::new(&mut cursor);
    let value = reader.deserialize().unwrap();
    assert_eq!(bytes::Buf::remaining(&cursor), 0, "decoder must consume all bytes");
    value
}

#[test]
fn accept_teleportation_26_3_and_26_4_1_exact_bytes() {
    use qexed_protocol::packets::accept_teleportation::{
        AcceptTeleportation26_3_0PlayServerbound, AcceptTeleportation26_4_1PlayServerbound,
    };
    let expected = hex("2a3ff8000000000000c004000000000000400c00000000000042b40000c1780000");
    let v777 = AcceptTeleportation26_3_0PlayServerbound {
        teleport_id: VarInt(42),
        x: 1.5,
        y: -2.5,
        z: 3.5,
        yaw: 90.0,
        pitch: -15.5,
    };
    assert_eq!(encode(&v777), expected);
    let d: AcceptTeleportation26_3_0PlayServerbound = decode(&expected);
    assert_eq!(d.teleport_id, VarInt(42));
    assert_eq!((d.x, d.y, d.z, d.yaw, d.pitch), (1.5, -2.5, 3.5, 90.0, -15.5));
    let d779: AcceptTeleportation26_4_1PlayServerbound = decode(&expected);
    assert_eq!(encode(&d779), expected);
}

#[test]
fn move_entity_pos_and_pos_rot_26_3_and_26_4_1_exact_bytes() {
    use qexed_protocol::packets::move_entity_pos::{
        MoveEntityPos26_3_0PlayClientbound, MoveEntityPos26_4_1PlayClientbound,
    };
    use qexed_protocol::packets::move_entity_pos_rot::{
        MoveEntityPosRot26_3_0PlayClientbound, MoveEntityPosRot26_4_1PlayClientbound,
    };
    let linear = MoveEntityDelta {
        on_ground: true,
        linear: Vec3i16 { x: -5, y: 10, z: -20 },
        steps: Vec::new(),
    };
    let expected_linear = hex("2a01fffb000affec");
    let p777 = MoveEntityPos26_3_0PlayClientbound { entity_id: VarInt(42), delta: linear.clone() };
    assert_eq!(encode(&p777), expected_linear);
    assert_eq!(encode(&decode::<MoveEntityPos26_3_0PlayClientbound>(&expected_linear)), expected_linear);

    let expected_rot = hex("2a01fffb000affecfb0c");
    let pr777 = MoveEntityPosRot26_3_0PlayClientbound {
        entity_id: VarInt(42),
        delta: linear.clone(),
        yaw: -5,
        pitch: 12,
    };
    assert_eq!(encode(&pr777), expected_rot);
    let dr: MoveEntityPosRot26_3_0PlayClientbound = decode(&expected_rot);
    assert_eq!((dr.yaw, dr.pitch), (-5, 12));
    assert_eq!(encode(&decode::<MoveEntityPosRot26_4_1PlayClientbound>(&expected_rot)), expected_rot);

    // 26.3 stepped：properties=2（stepCount=1, onGround=false）+ VarInt tickOffset + 3×Short
    let stepped = MoveEntityDelta {
        on_ground: false,
        linear: Vec3i16::default(),
        steps: vec![VecDeltaStep {
            tick_offset: VarInt(300),
            delta: Vec3i16 { x: -5, y: 10, z: -20 },
        }],
    };
    let expected_stepped_777 = hex("2a02ac02fffb000affec");
    assert_eq!(
        encode(&MoveEntityPos26_3_0PlayClientbound { entity_id: VarInt(42), delta: stepped.clone() }),
        expected_stepped_777
    );
    assert_eq!(
        encode(&decode::<MoveEntityPos26_3_0PlayClientbound>(&expected_stepped_777)),
        expected_stepped_777
    );

    // 26.4.1 stepped：properties 后额外 1 字节 startImmediately（官方 VecDelta.read）
    let stepped779 = MoveEntityDelta779 {
        on_ground: false,
        start_immediately: true,
        linear: Vec3i16::default(),
        steps: stepped.steps.clone(),
    };
    let expected_stepped_779 = hex("2a0201ac02fffb000affec");
    assert_eq!(
        encode(&MoveEntityPos26_4_1PlayClientbound { entity_id: VarInt(42), delta_v2: stepped779.clone() }),
        expected_stepped_779
    );
    let d779: MoveEntityPos26_4_1PlayClientbound = decode(&expected_stepped_779);
    assert!(d779.delta_v2.start_immediately);
    assert_eq!(encode(&d779), expected_stepped_779);
}

#[test]
fn move_entity_rot_26_3_on_ground_before_angles() {
    use qexed_protocol::packets::move_entity_rot::{
        MoveEntityRot26_3_0PlayClientbound, MoveEntityRot26_4_1PlayClientbound,
    };
    let expected = hex("2a01fb0c");
    for pkt in [
        encode(&MoveEntityRot26_3_0PlayClientbound {
            entity_id: VarInt(42),
            on_ground: true,
            yaw: -5,
            pitch: 12,
        }),
        encode(&MoveEntityRot26_4_1PlayClientbound {
            entity_id: VarInt(42),
            on_ground: true,
            yaw: -5,
            pitch: 12,
        }),
    ] {
        assert_eq!(pkt, expected);
    }
    let d: MoveEntityRot26_3_0PlayClientbound = decode(&expected);
    assert_eq!((d.entity_id, d.on_ground, d.yaw, d.pitch), (VarInt(42), true, -5, 12));
}

#[test]
fn entity_position_sync_26_3_and_26_4_1_exact_bytes() {
    use qexed_protocol::packets::entity_position_sync::{
        EntityPositionSync26_3_0PlayClientbound, EntityPositionSync26_4_1PlayClientbound,
    };
    let expected_777 = hex("2a003ff8000000000000c004000000000000400c00000000000042b40000c178000001");
    let p777 = EntityPositionSync26_3_0PlayClientbound {
        entity_id: VarInt(42),
        position: PositionPath {
            path_type: VarInt(0),
            linear: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 },
            steps: Vec::new(),
        },
        yaw: 90.0,
        pitch: -15.5,
        on_ground: true,
    };
    assert_eq!(encode(&p777), expected_777);
    assert_eq!(
        encode(&decode::<EntityPositionSync26_3_0PlayClientbound>(&expected_777)),
        expected_777
    );

    // 26.4.1 官方增加 yHeadRot（Float）
    let expected_779 = hex("2a003ff8000000000000c004000000000000400c00000000000042b40000c17800004234000001");
    let p779 = EntityPositionSync26_4_1PlayClientbound {
        entity_id: VarInt(42),
        position_v2: PositionPath779 {
            path_type: VarInt(0),
            linear: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 },
            steps: Vec::new(),
            start_immediately: false,
        },
        yaw: 90.0,
        pitch: -15.5,
        head_yaw: 45.0,
        on_ground: true,
    };
    assert_eq!(encode(&p779), expected_779);
    let d779: EntityPositionSync26_4_1PlayClientbound = decode(&expected_779);
    assert_eq!(d779.head_yaw, 45.0);
    assert_eq!(encode(&d779), expected_779);

    // 26.3 stepped：path_type=1 + VarInt 计数 + 每项 (3×Double + VarInt tickOffset)
    let expected_step = hex("2a01013ff8000000000000c004000000000000400c000000000000ac0242b40000c178000001");
    let ps = EntityPositionSync26_3_0PlayClientbound {
        entity_id: VarInt(42),
        position: PositionPath {
            path_type: VarInt(1),
            linear: Vec3f64::default(),
            steps: vec![PositionStep {
                position: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 },
                tick_offset: VarInt(300),
            }],
        },
        yaw: 90.0,
        pitch: -15.5,
        on_ground: true,
    };
    assert_eq!(encode(&ps), expected_step);
    assert_eq!(
        encode(&decode::<EntityPositionSync26_3_0PlayClientbound>(&expected_step)),
        expected_step
    );
}

#[test]
fn sign_update_and_open_sign_editor_26_3_text_slot_at_end() {
    use qexed_protocol::packets::open_sign_editor::{
        OpenSignEditor26_3_0PlayClientbound, OpenSignEditor26_4_1PlayClientbound,
    };
    use qexed_protocol::packets::sign_update::{
        SignUpdatePlayServerbound26_3_0PlayServerbound, SignUpdatePlayServerbound26_4_1PlayServerbound,
    };
    let pos = Position { x: 1, y: 2, z: 3 };
    let expected_open = hex("000000400000300201");
    assert_eq!(encode(&OpenSignEditor26_3_0PlayClientbound { location: pos.clone(), text_slot: VarInt(1) }), expected_open);
    let d: OpenSignEditor26_3_0PlayClientbound = decode(&expected_open);
    assert_eq!(d.text_slot, VarInt(1));
    assert_eq!(encode(&decode::<OpenSignEditor26_4_1PlayClientbound>(&expected_open)), expected_open);

    let expected_update = hex("0000004000003002036f6e650374776f05746872656504666f757201");
    let p = SignUpdatePlayServerbound26_3_0PlayServerbound {
        location: pos,
        text1: "one".to_string(),
        text2: "two".to_string(),
        text3: "three".to_string(),
        text4: "four".to_string(),
        text_slot: VarInt(1),
    };
    assert_eq!(encode(&p), expected_update);
    let d: SignUpdatePlayServerbound26_3_0PlayServerbound = decode(&expected_update);
    assert_eq!((d.text1.as_str(), d.text4.as_str(), d.text_slot.0), ("one", "four", 1));
    assert_eq!(encode(&decode::<SignUpdatePlayServerbound26_4_1PlayServerbound>(&expected_update)), expected_update);
}

#[test]
fn world_border_varlong_speed_26_3_and_26_4_1() {
    use qexed_protocol::packets::initialize_border::{
        InitializeBorder26_3_0PlayClientbound, InitializeBorder26_4_1PlayClientbound,
    };
    use qexed_protocol::packets::set_border_lerp_size::{
        SetBorderLerpSize26_3_0PlayClientbound, SetBorderLerpSize26_4_1PlayClientbound,
    };
    // VarLong(2000000000000) = 80 c0 a8 ca 9a 3a（6 字节，VarInt 无法表示）
    let expected_init = hex("3ff8000000000000c0040000000000004059000000000000406900000000000080c0a8ca9a3af086a70e050f");
    let p = InitializeBorder26_3_0PlayClientbound {
        x: 1.5,
        z: -2.5,
        old_diameter: 100.0,
        new_diameter: 200.0,
        speed: VarLong(2_000_000_000_000),
        portal_teleport_boundary: VarInt(29_999_984),
        warning_blocks: VarInt(5),
        warning_time: VarInt(15),
    };
    assert_eq!(encode(&p), expected_init);
    let d: InitializeBorder26_3_0PlayClientbound = decode(&expected_init);
    assert_eq!(d.speed, VarLong(2_000_000_000_000));
    assert_eq!(encode(&decode::<InitializeBorder26_4_1PlayClientbound>(&expected_init)), expected_init);

    let expected_lerp = hex("4059000000000000406900000000000080c0a8ca9a3a");
    let p2 = SetBorderLerpSize26_3_0PlayClientbound {
        old_diameter: 100.0,
        new_diameter: 200.0,
        speed: VarLong(2_000_000_000_000),
    };
    assert_eq!(encode(&p2), expected_lerp);
    assert_eq!(encode(&decode::<SetBorderLerpSize26_4_1PlayClientbound>(&expected_lerp)), expected_lerp);
}

#[test]
fn set_structure_block_seed_varlong_26_3_and_26_4_1() {
    use qexed_protocol::packets::set_structure_block::{
        SetStructureBlock26_3_0PlayServerbound, SetStructureBlock26_4_1PlayServerbound,
    };
    let expected = hex("00000040000030020001046e616d650102030405060102046d6574613f00000080a0e5b9c291010f");
    let p = SetStructureBlock26_3_0PlayServerbound {
        location: Position { x: 1, y: 2, z: 3 },
        action: VarInt(0),
        mode: VarInt(1),
        name: "name".to_string(),
        offset_x: 1,
        offset_y: 2,
        offset_z: 3,
        size_x: 4,
        size_y: 5,
        size_z: 6,
        mirror: VarInt(1),
        rotation: VarInt(2),
        metadata: "meta".to_string(),
        integrity: 0.5,
        seed: VarLong(5_000_000_000_000),
        flags: 15,
    };
    assert_eq!(encode(&p), expected);
    let d: SetStructureBlock26_3_0PlayServerbound = decode(&expected);
    assert_eq!(d.seed, VarLong(5_000_000_000_000));
    assert_eq!(encode(&decode::<SetStructureBlock26_4_1PlayServerbound>(&expected)), expected);
}

#[test]
fn test_instance_block_status_26_3_vs_26_4_1() {
    use qexed_protocol::packets::test_instance_block_status::{
        TestInstanceBlockStatus26_3_0PlayClientbound, TestInstanceBlockStatus26_4_1PlayClientbound,
    };
    // 26.3 Wiki：has_size bool + 3×Optional Double
    let expected_777 = hex("00013ff8000000000000c004000000000000400c000000000000");
    let p777 = TestInstanceBlockStatus26_3_0PlayClientbound {
        status: Tag::End,
        size: OptionalVec3f64(Some(Vec3f64 { x: 1.5, y: -2.5, z: 3.5 })),
    };
    assert_eq!(encode(&p777), expected_777);
    let d777: TestInstanceBlockStatus26_3_0PlayClientbound = decode(&expected_777);
    assert_eq!(d777.size.0, Some(Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }));

    // 26.4.1 官方：Optional<Vec3i>（bool + 3×VarInt）
    let expected_779 = hex("0001010203");
    let p779 = TestInstanceBlockStatus26_4_1PlayClientbound {
        status: Tag::End,
        size: Some(qexed_protocol::net_extra::Vec3i {
            x: VarInt(1),
            y: VarInt(2),
            z: VarInt(3),
        }),
    };
    assert_eq!(encode(&p779), expected_779);
    assert_eq!(encode(&decode::<TestInstanceBlockStatus26_4_1PlayClientbound>(&expected_779)), expected_779);
}

#[test]
fn custom_click_action_length_prefixed_nbt_26_3_and_26_4_1() {
    use qexed_protocol::packets::custom_click_action::{
        CustomClickActionPlayServerbound26_3_0PlayServerbound,
        CustomClickActionPlayServerbound26_4_1PlayServerbound,
    };
    // id String + VarInt(5) + NBT Tag::Int(-42) = 03 00 00 00 00
    let expected = hex("0e6d696e6563726166743a746573740503ffffffd6");
    let payload = LengthPrefixed { value: OptionalNbt(Some(Tag::Int(-42))) };
    let p = CustomClickActionPlayServerbound26_3_0PlayServerbound {
        id: "minecraft:test".to_string(),
        payload: payload.clone(),
    };
    assert_eq!(encode(&p), expected);
    let d: CustomClickActionPlayServerbound26_3_0PlayServerbound = decode(&expected);
    assert_eq!(d.payload, payload);
    assert_eq!(
        encode(&decode::<CustomClickActionPlayServerbound26_4_1PlayServerbound>(&expected)),
        expected
    );
}

#[test]
fn move_minecart_along_track_uses_double_position_and_byte_angles() {
    use qexed_protocol::packets::move_minecart_along_track::{
        MoveMinecartAlongTrack26_3_0PlayClientbound, MoveMinecartAlongTrack26_4_1PlayClientbound,
    };
    use qexed_protocol::net_extra::MinecartMoveStep;
    let expected = hex("2a013ff8000000000000c004000000000000400c0000000000003fe00000000000003fd0000000000000bfe8000000000000fb0c40000000");
    let step = MinecartMoveStep {
        position: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 },
        velocity: Vec3f64 { x: 0.5, y: 0.25, z: -0.75 },
        yaw: -5,
        pitch: 12,
        weight: 2.0,
    };
    let p = MoveMinecartAlongTrack26_3_0PlayClientbound { entity_id: VarInt(42), steps: vec![step] };
    assert_eq!(encode(&p), expected);
    let d: MoveMinecartAlongTrack26_3_0PlayClientbound = decode(&expected);
    assert_eq!(d.steps.len(), 1);
    assert_eq!(d.steps[0].position, Vec3f64 { x: 1.5, y: -2.5, z: 3.5 });
    assert_eq!((d.steps[0].yaw, d.steps[0].pitch), (-5, 12));
    assert_eq!(encode(&decode::<MoveMinecartAlongTrack26_4_1PlayClientbound>(&expected)), expected);
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
