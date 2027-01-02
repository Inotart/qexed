//! Contract tests against 26.4.1 official bytecode-derived data, strict codecs and hooks.

use std::sync::Arc;

use qexed_entity::{
    generated::registry::{ENTITY_TYPE_KEYS as FACT_KEYS, EntityKind},
    metadata::EntityDataSerializerKind,
};
use qexed_entity_packet::{
    AddEntityPacket, EntityPacketError, EntityPacketHook, EntityPacketHookRegistry, HookError,
    HookSource, InteractPacket, LpVec3, METADATA_EOF, MetadataEntry, MetadataValue,
    RemoveEntitiesPacket, SetEntityDataPacket, SetEntityMotionPacket, TeleportEntityPacket,
    Vec3f64, decode_add_entity, decode_add_entity_with_hooks, decode_interact,
    decode_metadata_entries, decode_remove_entities, decode_set_entity_data,
    decode_set_entity_motion, decode_teleport_entity, encode_add_entity, encode_interact,
    encode_metadata_entries, encode_remove_entities, encode_set_entity_data,
    encode_set_entity_motion, encode_teleport_entity, generated::{
        ADD_ENTITY_PACKET_FIELDS, ADD_ENTITY_PACKET_ID, ENTITY_TYPE_COUNT, ENTITY_TYPE_KEYS,
        INTERACT_PACKET_FIELDS, INTERACT_PACKET_ID, REMOVE_ENTITIES_PACKET_ID,
        SERIALIZERS, SERIALIZER_COUNT, SET_ENTITY_DATA_PACKET_ID, SET_ENTITY_MOTION_PACKET_ID,
        TELEPORT_ENTITY_PACKET_ID,
    }, parse_hook_definitions,
};
use serde_json::json;

const PACKETS_JSON: &str = include_str!("../data/779/entity_packets.json");
const SERIALIZERS_JSON: &str = include_str!("../data/779/entity_data_serializers.json");

fn sample_add_entity() -> AddEntityPacket {
    AddEntityPacket {
        entity_id: 42,
        uuid: [0x11; 16],
        entity_type_id: 32, // minecraft:creeper
        x: 1.5,
        y: 64.0,
        z: -12.25,
        movement: LpVec3::from_doubles(1.0, 2.5, -3.0),
        x_rot: 10,
        y_rot: 128,
        y_head_rot: 200,
        data: 0,
    }
}

fn assert_truncation_rejected<F>(bytes: &[u8], decode: F)
where
    F: Fn(&[u8]) -> Result<(), EntityPacketError>,
{
    for len in 0..bytes.len() {
        assert!(
            decode(&bytes[..len]).is_err(),
            "truncated frame of length {len} must be rejected"
        );
    }
    let mut trailing = bytes.to_vec();
    trailing.push(0x00);
    assert!(decode(&trailing).is_err(), "trailing byte must be rejected");
}

// ── 1. 官方 jar 字段布局逐项对照 ────────────────────────────────────────────

#[test]
fn add_entity_layout_matches_official_bytecode() {
    assert_eq!(ADD_ENTITY_PACKET_ID, "minecraft:add_entity");
    let expected = [
        ("id", "varint", "i32"),
        ("uuid", "uuid", "[u8; 16]"),
        ("type", "varint_entity_type", "i32"),
        ("x", "f64_be", "f64"),
        ("y", "f64_be", "f64"),
        ("z", "f64_be", "f64"),
        ("movement", "lp_vec3", "LpVec3"),
        ("xRot", "u8", "u8"),
        ("yRot", "u8", "u8"),
        ("yHeadRot", "u8", "u8"),
        ("data", "varint", "i32"),
    ];
    assert_eq!(ADD_ENTITY_PACKET_FIELDS.len(), expected.len());
    for (i, (java, wire, rust)) in expected.iter().enumerate() {
        let f = ADD_ENTITY_PACKET_FIELDS[i];
        assert_eq!(f.index, i);
        assert_eq!(f.java_field, *java);
        assert_eq!(f.wire, *wire);
        assert_eq!(f.rust_type, *rust);
    }
}

#[test]
fn all_six_packet_layouts_match_official_bytecode() {
    assert_eq!(SET_ENTITY_DATA_PACKET_ID, "minecraft:set_entity_data");
    assert_eq!(REMOVE_ENTITIES_PACKET_ID, "minecraft:remove_entities");
    assert_eq!(TELEPORT_ENTITY_PACKET_ID, "minecraft:teleport_entity");
    assert_eq!(SET_ENTITY_MOTION_PACKET_ID, "minecraft:set_entity_motion");
    assert_eq!(INTERACT_PACKET_ID, "minecraft:interact");

    let data: serde_json::Value = serde_json::from_str(PACKETS_JSON).unwrap();
    let packets = data["packets"].as_array().unwrap();
    assert_eq!(packets.len(), 6);
    let expected: [(&str, &[(&str, &str)]); 6] = [
        ("minecraft:add_entity", &[
            ("id", "varint"), ("uuid", "uuid"), ("type", "varint_entity_type"),
            ("x", "f64_be"), ("y", "f64_be"), ("z", "f64_be"), ("movement", "lp_vec3"),
            ("xRot", "u8"), ("yRot", "u8"), ("yHeadRot", "u8"), ("data", "varint"),
        ]),
        ("minecraft:set_entity_data", &[("id", "varint"), ("packedItems", "metadata_entries")]),
        ("minecraft:remove_entities", &[("entityIds", "varint_list")]),
        ("minecraft:teleport_entity", &[
            ("id", "varint"), ("position", "vec3_f64"), ("deltaMovement", "vec3_f64"),
            ("yRot", "f32_be"), ("xRot", "f32_be"),
            ("relatives", "i32_relative_flags"), ("onGround", "bool"),
        ]),
        ("minecraft:set_entity_motion", &[("id", "varint"), ("movement", "lp_vec3")]),
        ("minecraft:interact", &[
            ("entityId", "varint"), ("hand", "varint_hand"),
            ("location", "lp_vec3"), ("usingSecondaryAction", "bool"),
        ]),
    ];
    for (packet, (id, fields)) in packets.iter().zip(expected) {
        assert_eq!(packet["packet_id"], id);
        let actual = packet["fields"].as_array().unwrap();
        assert_eq!(actual.len(), fields.len(), "field count drift for {id}");
        for (i, (java, wire)) in fields.iter().enumerate() {
            assert_eq!(actual[i]["java_field"], *java, "{id} field {i}");
            assert_eq!(actual[i]["wire"], *wire, "{id} field {i}");
            assert_eq!(actual[i]["index"], i);
        }
    }
    assert_eq!(INTERACT_PACKET_FIELDS.len(), 4);
}

// ── 2. 序列化器表与注册表 ID ──────────────────────────────────────────────

#[test]
fn serializer_table_covers_all_44_bootstrap_ids() {
    assert_eq!(SERIALIZER_COUNT, 44);
    for (id, def) in SERIALIZERS.iter().enumerate() {
        assert_eq!(def.id as usize, id);
        let kind = EntityDataSerializerKind::from_id(def.id).unwrap();
        assert_eq!(def.constant, format!("EntityDataSerializerKind::{}", def.java_field));
        assert_eq!(
            def.java_field.replace('_', "").to_lowercase(),
            format!("{:?}", kind).to_lowercase()
        );
    }
    assert_eq!(SERIALIZERS[7].java_field, "ITEM_STACK");
    assert_eq!(SERIALIZERS[12].java_field, "DIRECTION");
    assert_eq!(SERIALIZERS[33].java_field, "OPTIONAL_GLOBAL_POS");
    assert_eq!(SERIALIZERS[34].java_field, "PAINTING_VARIANT");
    assert_eq!(SERIALIZERS[43].java_field, "DYE_COLOR");

    let data: serde_json::Value = serde_json::from_str(SERIALIZERS_JSON).unwrap();
    assert_eq!(data["serializer_count"], 44);
    let entries = data["serializers"].as_array().unwrap();
    for (id, def) in SERIALIZERS.iter().enumerate() {
        assert_eq!(entries[id]["id"], id);
        assert_eq!(entries[id]["java_field"], def.java_field);
        assert_eq!(entries[id]["value_encoding"], def.value_encoding);
    }
}

#[test]
fn entity_type_ids_match_tsv_and_qexed_entity_facts() {
    assert_eq!(ENTITY_TYPE_COUNT, FACT_KEYS.len());
    for id in 0..ENTITY_TYPE_COUNT {
        assert_eq!(ENTITY_TYPE_KEYS[id], FACT_KEYS[id]);
        assert_eq!(EntityKind::from_id(id as u16).unwrap().key(), FACT_KEYS[id]);
        let builtin = qexed_entity_packet::builtin_definition(id as i32).unwrap();
        assert_eq!(builtin.key, FACT_KEYS[id]);
        assert_eq!(builtin.source, HookSource::BuiltIn);
        assert!(!builtin.metadata_slots.is_empty());
    }
    assert!(qexed_entity_packet::builtin_definition(ENTITY_TYPE_COUNT as i32).is_none());
}

// ── 3. 包编解码往返与线格式 ────────────────────────────────────────────────

#[test]
fn add_entity_roundtrip_and_exact_wire_layout() {
    let pkt = sample_add_entity();
    let bytes = encode_add_entity(&pkt).unwrap();
    assert_eq!(bytes[0], 42); // VarInt entity_id
    assert_eq!(&bytes[1..17], &[0x11; 16]); // uuid
    assert_eq!(bytes[17], 32); // VarInt type
    assert_eq!(&bytes[18..26], &1.5_f64.to_be_bytes());
    assert_eq!(&bytes[26..34], &64.0_f64.to_be_bytes());
    assert_eq!(&bytes[34..42], &(-12.25_f64).to_be_bytes());
    // LP Vec3 for scale=3 has no continuation: 6 bytes (header=3, packed=(21844,30036,0)).
    assert_eq!(bytes[42..48], [0xA3, 0xAA, 0x00, 0x01, 0xD5, 0x52]);
    assert_eq!(&bytes[48..51], &[10, 128, 200]);
    assert_eq!(bytes[51], 0); // data

    let decoded = decode_add_entity(&bytes).unwrap();
    assert_eq!(decoded, pkt);
    assert_eq!(encode_add_entity(&decoded).unwrap(), bytes);
}

#[test]
fn lp_vec3_quantization_matches_lpvec3_bytecode() {
    let zero = LpVec3::from_doubles(0.0, 0.0, 0.0);
    assert_eq!(zero, LpVec3::default());
    assert_eq!(zero.to_doubles(), (0.0, 0.0, 0.0));
    assert_eq!(encode_set_entity_motion(&SetEntityMotionPacket {
        entity_id: 1,
        movement: zero,
    })
    .unwrap(), [1, 0]);

    let tiny = LpVec3::from_doubles(1e-5, 0.0, 0.0);
    assert_eq!(tiny.scale, 0);

    // Java LpVec3.write(1.0, 2.5, -3.0) -> scale=3, packed=(21844, 30036, 0)
    let v = LpVec3::from_doubles(1.0, 2.5, -3.0);
    assert_eq!(v.scale, 3);
    assert_eq!(v.packed, [21844, 30036, 0]);
    let (x, y, z) = v.to_doubles();
    assert!((x - 1.0).abs() < 1e-4);
    assert!((y - 2.5).abs() < 1e-4);
    assert!((z + 3.0).abs() < 1e-4);

    let motion = SetEntityMotionPacket { entity_id: 7, movement: v };
    let bytes = encode_set_entity_motion(&motion).unwrap();
    assert_eq!(decode_set_entity_motion(&bytes).unwrap(), motion);
    assert_eq!(encode_set_entity_motion(&decode_set_entity_motion(&bytes).unwrap()).unwrap(), bytes);

    // Java LpVec3.write(1000.0, -250.0, 7.0) -> scale=1000 (no continuation),
    // packed=(32766, 12287, 16498)
    let big = LpVec3::from_doubles(1000.0, -250.0, 7.0);
    assert_eq!(big.scale, 1000);
    assert_eq!(big.packed, [32766, 12287, 16498]);
    let big_bytes = encode_set_entity_motion(&SetEntityMotionPacket {
        entity_id: 8,
        movement: big,
    })
    .unwrap();
    assert_eq!(big_bytes.len(), 9); // VarInt(8) + 6-byte LpVec3 + VarInt(250)
    assert_eq!(decode_set_entity_motion(&big_bytes).unwrap().movement, big);
}

#[test]
fn set_entity_data_roundtrip_across_serializer_families() {
    let entries = vec![
        MetadataEntry::new(0, 0, MetadataValue::Byte(0x1F)),
        MetadataEntry::new(1, 1, MetadataValue::Int(-300)),
        MetadataEntry::new(2, 2, MetadataValue::Long(i64::MIN)),
        MetadataEntry::new(3, 3, MetadataValue::Float(20.0)),
        MetadataEntry::new(4, 4, MetadataValue::String("hello 中文".into())),
        MetadataEntry::new(5, 5, MetadataValue::Component("{\"text\":\"hi\"}".into())),
        MetadataEntry::new(6, 6, MetadataValue::OptionalComponent(None)),
        MetadataEntry::new(7, 8, MetadataValue::Boolean(true)),
        MetadataEntry::new(8, 9, MetadataValue::Rotations(1.0, 2.0, 3.0)),
        MetadataEntry::new(9, 10, MetadataValue::BlockPos(123456789)),
        MetadataEntry::new(10, 11, MetadataValue::OptionalBlockPos(Some(42))),
        MetadataEntry::new(11, 12, MetadataValue::EnumVarint(3)), // DIRECTION
        MetadataEntry::new(12, 13, MetadataValue::OptionalLivingEntityReference(Some(99))),
        MetadataEntry::new(13, 14, MetadataValue::BlockState(3834)),
        MetadataEntry::new(14, 15, MetadataValue::OptionalBlockState(Some(12))),
        MetadataEntry::new(15, 18, MetadataValue::VillagerData {
            villager_type: 1,
            profession: 5,
            level: 3,
        }),
        MetadataEntry::new(16, 19, MetadataValue::OptionalUnsignedInt(Some(7))),
        MetadataEntry::new(17, 20, MetadataValue::EnumVarint(1)), // POSE
        MetadataEntry::new(18, 21, MetadataValue::RegistryHolder(4)), // CAT_VARIANT
        MetadataEntry::new(19, 33, MetadataValue::OptionalGlobalPos(Some(("minecraft:overworld".into(), 99)))),
        MetadataEntry::new(20, 34, MetadataValue::RegistryHolder(17)), // PAINTING_VARIANT
        MetadataEntry::new(21, 35, MetadataValue::EnumVarint(2)), // SNIFFER_STATE
        MetadataEntry::new(22, 39, MetadataValue::Vector3(1.0, 2.0, 3.0)),
        MetadataEntry::new(23, 40, MetadataValue::Quaternion(0.0, 0.0, 0.0, 1.0)),
        MetadataEntry::new(24, 42, MetadataValue::EnumVarint(0)), // HUMANOID_ARM
        MetadataEntry::new(25, 43, MetadataValue::EnumVarint(15)), // DYE_COLOR
        MetadataEntry::new(26, 6, MetadataValue::OptionalComponent(Some("{\"text\":\"a\"}".into()))),
        MetadataEntry::new(27, 11, MetadataValue::OptionalBlockPos(None)),
        MetadataEntry::new(28, 13, MetadataValue::OptionalLivingEntityReference(None)),
        MetadataEntry::new(29, 15, MetadataValue::OptionalBlockState(None)),
        MetadataEntry::new(30, 19, MetadataValue::OptionalUnsignedInt(None)),
        MetadataEntry::new(31, 33, MetadataValue::OptionalGlobalPos(None)),
    ];
    for (i, entry) in entries.iter().enumerate() {
        let single = encode_metadata_entries(std::slice::from_ref(entry)).unwrap();
        assert_eq!(
            decode_metadata_entries(&single).unwrap(),
            vec![entry.clone()],
            "single entry {i} (slot {}, serializer {})",
            entry.slot,
            entry.serializer
        );
    }
    let pkt = SetEntityDataPacket { entity_id: 999, packed_items: entries.clone() };
    let bytes = encode_set_entity_data(&pkt).unwrap();
    assert_eq!(bytes.last(), Some(&METADATA_EOF));
    let decoded = decode_set_entity_data(&bytes).unwrap();
    assert_eq!(decoded, pkt);
    assert_eq!(encode_set_entity_data(&decoded).unwrap(), bytes);
}

#[test]
fn raw_item_stack_encode_and_strict_decode_rejection() {
    let entry = MetadataEntry::new(8, 7, MetadataValue::Raw { bytes: vec![0x01, 0x99, 0x01, 0x01] });
    let bytes = encode_metadata_entries(&[entry]).unwrap();
    assert_eq!(bytes, [8, 7, 0x01, 0x99, 0x01, 0x01, 0xFF]);
    assert!(matches!(
        decode_metadata_entries(&bytes),
        Err(EntityPacketError::UnsupportedSerializerValue(7))
    ));
    for opaque in [16, 17, 41] {
        let bytes = encode_metadata_entries(&[MetadataEntry::new(
            0,
            opaque,
            MetadataValue::Raw { bytes: vec![0x00] },
        )])
        .unwrap();
        assert!(matches!(
            decode_metadata_entries(&bytes),
            Err(EntityPacketError::UnsupportedSerializerValue(id)) if id == opaque
        ));
    }
}

#[test]
fn other_five_packets_roundtrip() {
    let remove = RemoveEntitiesPacket { entity_ids: vec![1, 2, 300, -1] };
    let bytes = encode_remove_entities(&remove).unwrap();
    assert_eq!(bytes, [4, 1, 2, 0xAC, 0x02, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
    assert_eq!(decode_remove_entities(&bytes).unwrap(), remove);

    let tp = TeleportEntityPacket {
        entity_id: 12,
        position: Vec3f64::new(1.0, 2.0, 3.0),
        delta_movement: Vec3f64::new(0.1, 0.2, 0.3),
        y_rot: 90.0,
        x_rot: -45.0,
        relatives: 0x1FF,
        on_ground: true,
    };
    let bytes = encode_teleport_entity(&tp).unwrap();
    assert_eq!(bytes.len(), 1 + 48 + 4 + 4 + 4 + 1);
    assert_eq!(decode_teleport_entity(&bytes).unwrap(), tp);

    let interact = InteractPacket {
        entity_id: 55,
        hand: 1,
        location: LpVec3::from_doubles(1000.0, -250.0, 7.0),
        using_secondary_action: true,
    };
    let bytes = encode_interact(&interact).unwrap();
    assert_eq!(decode_interact(&bytes).unwrap(), interact);
}

// ── 4. 严格解码拒绝畸形帧 ─────────────────────────────────────────────────

#[test]
fn strict_decode_rejects_truncation_and_trailing_bytes() {
    assert_truncation_rejected(&encode_add_entity(&sample_add_entity()).unwrap(), |b| {
        decode_add_entity(b).map(|_| ())
    });
    assert_truncation_rejected(
        &encode_set_entity_data(&SetEntityDataPacket {
            entity_id: 1,
            packed_items: vec![MetadataEntry::new(9, 3, MetadataValue::Float(20.0))],
        })
        .unwrap(),
        |b| decode_set_entity_data(b).map(|_| ()),
    );
    assert_truncation_rejected(
        &encode_remove_entities(&RemoveEntitiesPacket { entity_ids: vec![1, 2] }).unwrap(),
        |b| decode_remove_entities(b).map(|_| ()),
    );
    assert_truncation_rejected(
        &encode_teleport_entity(&TeleportEntityPacket::default()).unwrap(),
        |b| decode_teleport_entity(b).map(|_| ()),
    );
    assert_truncation_rejected(
        &encode_set_entity_motion(&SetEntityMotionPacket {
            entity_id: 3,
            movement: LpVec3::from_doubles(1.0, 2.5, -3.0),
        })
        .unwrap(),
        |b| decode_set_entity_motion(b).map(|_| ()),
    );
    assert_truncation_rejected(
        &encode_interact(&InteractPacket { entity_id: 5, hand: 0, ..Default::default() }).unwrap(),
        |b| decode_interact(b).map(|_| ()),
    );
}

#[test]
fn strict_decode_rejects_illegal_utf8() {
    // slot 4 = STRING(4), VarInt byte length 2, 0xFF 0xFE (illegal UTF-8), EOF
    let bytes = [1, 4, 4, 2, 0xFF, 0xFE, METADATA_EOF];
    assert!(matches!(
        decode_set_entity_data(&bytes),
        Err(EntityPacketError::Packet(qexed_packet::error::PacketError::InvalidUtf8(_)))
    ));
}

#[test]
fn strict_decode_rejects_out_of_range_ids_and_flags() {
    let mut pkt = sample_add_entity();
    pkt.entity_type_id = ENTITY_TYPE_COUNT as i32;
    assert!(matches!(
        decode_add_entity(&encode_add_entity(&pkt).unwrap()),
        Err(EntityPacketError::InvalidEntityTypeId(id)) if id == 163
    ));
    pkt.entity_type_id = -1;
    assert!(matches!(
        encode_add_entity(&pkt),
        Err(EntityPacketError::InvalidEntityTypeId(-1))
    ));
    let mut negative_bytes = vec![42];
    negative_bytes.extend_from_slice(&[0x11; 16]);
    negative_bytes.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]); // VarInt(-1)
    assert!(matches!(
        decode_add_entity(&negative_bytes),
        Err(EntityPacketError::InvalidEntityTypeId(-1))
    ));

    // serializer 44 (out of 0..=43) and negative serializer
    assert!(matches!(
        decode_set_entity_data(&[1, 0, 44, 0, METADATA_EOF]),
        Err(EntityPacketError::InvalidSerializerId(44))
    ));
    assert!(matches!(
        decode_set_entity_data(&[1, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0, METADATA_EOF]),
        Err(EntityPacketError::InvalidSerializerId(-1))
    ));
    // DIRECTION enum varint out of range
    assert!(matches!(
        decode_set_entity_data(&[1, 0, 12, 16, METADATA_EOF]),
        Err(EntityPacketError::InvalidEnumValue { serializer: 12, value: 16 })
    ));
    // hand ordinal 2
    assert!(matches!(
        decode_interact(&[1, 2, 0]),
        Err(EntityPacketError::InvalidHand(2))
    ));
    // relative flags bit 9 set: both encode and decode reject
    let bad_tp = TeleportEntityPacket { relatives: 0x200, ..Default::default() };
    assert!(matches!(
        encode_teleport_entity(&bad_tp),
        Err(EntityPacketError::InvalidRelativeFlags(0x200))
    ));
    let mut tp_bytes = encode_teleport_entity(&TeleportEntityPacket::default()).unwrap();
    let flag_offset = tp_bytes.len() - 5; // i32 BE relatives + bool on_ground
    tp_bytes[flag_offset..flag_offset + 4].copy_from_slice(&0x200_u32.to_be_bytes());
    assert!(matches!(
        decode_teleport_entity(&tp_bytes),
        Err(EntityPacketError::InvalidRelativeFlags(0x200))
    ));
    // metadata entry with slot 254 is valid; slot 255 is the terminator and cannot carry a value
    assert!(matches!(
        decode_metadata_entries(&[255, 0, 1]),
        Err(EntityPacketError::TrailingBytes { extra: 2 })
    ));
}

#[test]
fn lp_vec3_validation_rejects_invalid_wire_parameters() {
    assert!(matches!(
        LpVec3 { scale: -1, packed: [0; 3] }.validate(),
        Err(EntityPacketError::InvalidLpVec3Scale(-1))
    ));
    assert!(matches!(
        LpVec3 { scale: 17_179_869_184, packed: [0; 3] }.validate(),
        Err(EntityPacketError::InvalidLpVec3Scale(_))
    ));
    assert!(matches!(
        LpVec3 { scale: 4, packed: [32767, 0, 0] }.validate(),
        Err(EntityPacketError::InvalidLpVec3Packed(32767))
    ));
    // first=0x04 with continuation VarInt(0) -> scale 0, non-canonical
    assert!(matches!(
        decode_set_entity_motion(&[1, 0x04, 0, 0, 0, 0, 0, 0]),
        Err(EntityPacketError::InvalidLpVec3Scale(0))
    ));
}

// ── 5. 数据化 hook 接口 ────────────────────────────────────────────────────

struct RedstoneProbeHook {
    json: String,
}

impl EntityPacketHook for RedstoneProbeHook {
    fn name(&self) -> &'static str {
        "qexed:redstone_probe_hook"
    }
    fn definitions_json(&self) -> &str {
        &self.json
    }
}

#[test]
fn hook_json_registration_override_and_restore() {
    let registry = EntityPacketHookRegistry::new();
    // Redstone dust/wire/repeaters are blocks; this hypothetical custom entity
    // only demonstrates data-driven hook extension (no redstone-as-entity claim).
    let json = json!({
        "definitions": [
            {
                "entity_type_id": 9001,
                "key": "qexed:redstone_probe_orb",
                "add_data": 7,
                "metadata_slots": [
                    { "slot": 8, "serializer": 8, "name": "powered" },
                    { "slot": 9, "serializer": 1, "name": "signal_strength" }
                ],
                "initial_values": [
                    { "slot": 8, "serializer": 8, "value": false },
                    { "slot": 9, "serializer": 1, "value": 15 }
                ]
            },
            {
                "entity_type_id": 32,
                "key": "qexed:custom_creeper_overlay",
                "metadata_slots": [
                    { "slot": 16, "serializer": 1, "name": "custom_swell" }
                ],
                "initial_values": [
                    { "slot": 16, "serializer": 1, "value": -1 }
                ]
            }
        ]
    })
    .to_string();
    let hook: Arc<dyn EntityPacketHook> = Arc::new(RedstoneProbeHook { json });
    assert_eq!(registry.register(Arc::clone(&hook)).unwrap(), vec![9001, 32]);

    let custom = registry.resolve(9001).unwrap();
    assert_eq!(custom.source, HookSource::Hook);
    assert_eq!(custom.key, "qexed:redstone_probe_orb");
    assert_eq!(custom.add_data, 7);
    assert_eq!(custom.metadata_slots.len(), 2);
    assert_eq!(custom.metadata_slots[1].serializer, 1);

    // Built-in routing for creeper (32) is overridden by hook data.
    let overridden = registry.resolve(32).unwrap();
    assert_eq!(overridden.source, HookSource::Hook);
    assert_eq!(overridden.key, "qexed:custom_creeper_overlay");
    assert_eq!(qexed_entity_packet::builtin_definition(32).unwrap().source, HookSource::BuiltIn);

    // Core strict decoder rejects unknown ID; hook-aware decoder accepts it.
    let mut pkt = sample_add_entity();
    pkt.entity_type_id = 9001;
    let bytes = encode_add_entity(&pkt).unwrap();
    assert!(matches!(
        decode_add_entity(&bytes),
        Err(EntityPacketError::InvalidEntityTypeId(9001))
    ));
    assert_eq!(decode_add_entity_with_hooks(&bytes, &registry).unwrap(), pkt);
    registry.notify_add_entity(&pkt).unwrap();

    // Initial metadata encoded purely from JSON declarations.
    let initial = registry.encode_initial_metadata(9001).unwrap();
    assert_eq!(initial, [8, 8, 0, 9, 1, 15, METADATA_EOF]);
    assert_eq!(
        decode_metadata_entries(&initial).unwrap(),
        vec![
            MetadataEntry::new(8, 8, MetadataValue::Boolean(false)),
            MetadataEntry::new(9, 1, MetadataValue::Int(15)),
        ]
    );
    assert_eq!(registry.encode_initial_metadata(32).unwrap(), [16, 1, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, METADATA_EOF]);
    assert_eq!(registry.encode_initial_metadata(0).unwrap(), [METADATA_EOF]);

    // Unregister restores built-in routing.
    assert_eq!(registry.unregister("qexed:redstone_probe_hook").unwrap(), vec![32, 9001]);
    assert!(registry.resolve(9001).is_none());
    assert_eq!(registry.resolve(32).unwrap().source, HookSource::BuiltIn);
    assert!(matches!(
        decode_add_entity_with_hooks(&bytes, &registry),
        Err(EntityPacketError::InvalidEntityTypeId(9001))
    ));
    assert!(matches!(
        registry.unregister("qexed:redstone_probe_hook"),
        Err(HookError::NotRegistered(_))
    ));
}

#[test]
fn hook_rejects_malformed_definitions() {
    let bad_cases = [
        json!({"entity_type_id": 9002, "key": "a:b", "metadata_slots": [{"slot": 255, "serializer": 1, "name": "x"}]}).to_string(),
        json!({"entity_type_id": 9002, "key": "a:b", "metadata_slots": [{"slot": 8, "serializer": 44, "name": "x"}]}).to_string(),
        json!({"entity_type_id": 9002, "key": "a:b", "metadata_slots": [
            {"slot": 8, "serializer": 1, "name": "x"}, {"slot": 8, "serializer": 1, "name": "y"}
        ]}).to_string(),
        json!({"entity_type_id": 9002, "key": "a:b",
            "metadata_slots": [{"slot": 8, "serializer": 8, "name": "x"}],
            "initial_values": [{"slot": 8, "serializer": 1, "value": 1}]
        }).to_string(),
        json!({"entity_type_id": 9002, "key": "a:b",
            "metadata_slots": [{"slot": 8, "serializer": 8, "name": "x"}],
            "initial_values": [{"slot": 8, "serializer": 8, "value": "not a bool"}]
        }).to_string(),
        json!({"entity_type_id": -5, "key": "a:b"}).to_string(),
        "not json".into(),
        "[]".into(),
    ];
    for case in &bad_cases {
        assert!(parse_hook_definitions(case).is_err(), "should reject: {case}");
    }
}

#[test]
fn hook_initial_values_support_raw_and_optional_encodings() {
    let defs = parse_hook_definitions(
        &json!({
            "entity_type_id": 9100,
            "key": "qexed:custom_item_display",
            "metadata_slots": [
                { "slot": 8, "serializer": 7, "name": "item" },
                { "slot": 9, "serializer": 6, "name": "name" },
                { "slot": 10, "serializer": 33, "name": "home" },
                { "slot": 11, "serializer": 19, "name": "parrot" }
            ],
            "initial_values": [
                { "slot": 8, "serializer": 7, "value": [1, 2, 3] },
                { "slot": 9, "serializer": 6, "value": null },
                { "slot": 10, "serializer": 33, "value": ["minecraft:overworld", 42] },
                { "slot": 11, "serializer": 19, "value": 5 }
            ]
        })
        .to_string(),
    )
    .unwrap();
    let entries = defs[0].initial_metadata_entries().unwrap();
    assert_eq!(entries.len(), 4);
    let bytes = encode_metadata_entries(&entries).unwrap();
    assert_eq!(
        bytes,
        [
            8, 7, 1, 2, 3,
            9, 6, 0,
            10, 33, 1, 19, b'm', b'i', b'n', b'e', b'c', b'r', b'a', b'f', b't', b':', b'o', b'v', b'e', b'r', b'w', b'o', b'r', b'l', b'd',
            0, 0, 0, 0, 0, 0, 0, 42,
            11, 19, 6,
            METADATA_EOF,
        ]
    );
}
