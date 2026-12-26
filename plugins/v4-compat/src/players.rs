//! v4 插件事件载荷兼容类型（与 `qexed_plugin_api` 的 wire ABI 对齐）。

use qexed_packet::net_types::GameProfile;
use qexed_plugin_api::{
    PlayerInputState, PlayerPayload, PlayerPayloadOwned, PlayerPositionPayload,
};

/// 与 v4 `qexed_protocol::to_client::play::add_entity::EntityPosition` 字段一致。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EntityPosition {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

#[derive(Debug, Clone)]
pub struct OnlinePlayer {
    pub profile: GameProfile,
    pub entity_id: i32,
    pub game_mode: i32,
    pub position: EntityPosition,
    pub dimension: String,
    pub language: String,
}

pub fn player_payload(player: &OnlinePlayer) -> PlayerPayload {
    PlayerPayload {
        uuid: player.profile.uuid.to_string(),
        username: player.profile.username.clone(),
        entity_id: player.entity_id,
        language: player.language.clone(),
        dimension: player.dimension.clone(),
    }
}

pub fn player_payload_owned(player: &OnlinePlayer) -> PlayerPayloadOwned {
    PlayerPayloadOwned {
        uuid: player.profile.uuid.to_string(),
        username: player.profile.username.clone(),
        entity_id: player.entity_id,
        language: player.language.clone(),
        dimension: player.dimension.clone(),
    }
}

pub fn player_position_payload(position: EntityPosition) -> PlayerPositionPayload {
    PlayerPositionPayload {
        x: position.x,
        y: position.y,
        z: position.z,
        yaw: position.yaw,
        pitch: position.pitch,
        on_ground: position.on_ground,
    }
}

pub fn player_input_state(flags: u8) -> PlayerInputState {
    PlayerInputState {
        forward: flags & 0x01 != 0,
        backward: flags & 0x02 != 0,
        left: flags & 0x04 != 0,
        right: flags & 0x08 != 0,
        jump: flags & 0x10 != 0,
        shift: flags & 0x20 != 0,
        sprint: flags & 0x40 != 0,
    }
}

/// 掉落物兼容视图，供 `handle_player_item_pickup` 使用。
#[derive(Debug, Clone, Default)]
pub struct DroppedItemEntity {
    pub entity_id: i32,
    pub dimension: String,
    pub item_id: Option<i32>,
    pub item_count: i32,
}
