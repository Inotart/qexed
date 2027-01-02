// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --apply
// Sources: 779 entity registry + joined-26.4.1.jar (protocol 779).
#![allow(clippy::large_const_arrays)]
/// 779 (26.4.1) entity packet field layouts extracted from official bytecode.
pub const PROTOCOL_VERSION: u16 = 779;
pub const GAME_VERSION: &str = "26.4.1";
pub const ADD_ENTITY_PACKET_ID: &str = "minecraft:add_entity";
pub const ADD_ENTITY_PACKET_FIELD_COUNT: usize = 11;
pub const ADD_ENTITY_PACKET_FIELDS: [PacketField; 11] = [
    PacketField { index: 0, java_field: "id", name: "entity_id", wire: "varint", rust_type: "i32" },
    PacketField { index: 1, java_field: "uuid", name: "uuid", wire: "uuid", rust_type: "[u8; 16]" },
    PacketField { index: 2, java_field: "type", name: "entity_type_id", wire: "varint_entity_type", rust_type: "i32" },
    PacketField { index: 3, java_field: "x", name: "x", wire: "f64_be", rust_type: "f64" },
    PacketField { index: 4, java_field: "y", name: "y", wire: "f64_be", rust_type: "f64" },
    PacketField { index: 5, java_field: "z", name: "z", wire: "f64_be", rust_type: "f64" },
    PacketField { index: 6, java_field: "movement", name: "movement", wire: "lp_vec3", rust_type: "LpVec3" },
    PacketField { index: 7, java_field: "xRot", name: "x_rot", wire: "u8", rust_type: "u8" },
    PacketField { index: 8, java_field: "yRot", name: "y_rot", wire: "u8", rust_type: "u8" },
    PacketField { index: 9, java_field: "yHeadRot", name: "y_head_rot", wire: "u8", rust_type: "u8" },
    PacketField { index: 10, java_field: "data", name: "data", wire: "varint", rust_type: "i32" },
];

pub const SET_ENTITY_DATA_PACKET_ID: &str = "minecraft:set_entity_data";
pub const SET_ENTITY_DATA_PACKET_FIELD_COUNT: usize = 2;
pub const SET_ENTITY_DATA_PACKET_FIELDS: [PacketField; 2] = [
    PacketField { index: 0, java_field: "id", name: "entity_id", wire: "varint", rust_type: "i32" },
    PacketField { index: 1, java_field: "packedItems", name: "packed_items", wire: "metadata_entries", rust_type: "Vec<MetadataEntry>" },
];

pub const REMOVE_ENTITIES_PACKET_ID: &str = "minecraft:remove_entities";
pub const REMOVE_ENTITIES_PACKET_FIELD_COUNT: usize = 1;
pub const REMOVE_ENTITIES_PACKET_FIELDS: [PacketField; 1] = [
    PacketField { index: 0, java_field: "entityIds", name: "entity_ids", wire: "varint_list", rust_type: "Vec<i32>" },
];

pub const TELEPORT_ENTITY_PACKET_ID: &str = "minecraft:teleport_entity";
pub const TELEPORT_ENTITY_PACKET_FIELD_COUNT: usize = 7;
pub const TELEPORT_ENTITY_PACKET_FIELDS: [PacketField; 7] = [
    PacketField { index: 0, java_field: "id", name: "entity_id", wire: "varint", rust_type: "i32" },
    PacketField { index: 1, java_field: "position", name: "position", wire: "vec3_f64", rust_type: "Vec3f64" },
    PacketField { index: 2, java_field: "deltaMovement", name: "delta_movement", wire: "vec3_f64", rust_type: "Vec3f64" },
    PacketField { index: 3, java_field: "yRot", name: "y_rot", wire: "f32_be", rust_type: "f32" },
    PacketField { index: 4, java_field: "xRot", name: "x_rot", wire: "f32_be", rust_type: "f32" },
    PacketField { index: 5, java_field: "relatives", name: "relatives", wire: "i32_relative_flags", rust_type: "u32" },
    PacketField { index: 6, java_field: "onGround", name: "on_ground", wire: "bool", rust_type: "bool" },
];

pub const SET_ENTITY_MOTION_PACKET_ID: &str = "minecraft:set_entity_motion";
pub const SET_ENTITY_MOTION_PACKET_FIELD_COUNT: usize = 2;
pub const SET_ENTITY_MOTION_PACKET_FIELDS: [PacketField; 2] = [
    PacketField { index: 0, java_field: "id", name: "entity_id", wire: "varint", rust_type: "i32" },
    PacketField { index: 1, java_field: "movement", name: "movement", wire: "lp_vec3", rust_type: "LpVec3" },
];

pub const INTERACT_PACKET_ID: &str = "minecraft:interact";
pub const INTERACT_PACKET_FIELD_COUNT: usize = 4;
pub const INTERACT_PACKET_FIELDS: [PacketField; 4] = [
    PacketField { index: 0, java_field: "entityId", name: "entity_id", wire: "varint", rust_type: "i32" },
    PacketField { index: 1, java_field: "hand", name: "hand", wire: "varint_hand", rust_type: "u8" },
    PacketField { index: 2, java_field: "location", name: "location", wire: "lp_vec3", rust_type: "LpVec3" },
    PacketField { index: 3, java_field: "usingSecondaryAction", name: "using_secondary_action", wire: "bool", rust_type: "bool" },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PacketField {
    pub index: usize,
    pub java_field: &'static str,
    pub name: &'static str,
    pub wire: &'static str,
    pub rust_type: &'static str,
}
