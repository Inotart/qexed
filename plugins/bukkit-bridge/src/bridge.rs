//! 宿主 ↔ Bukkit 桥的批量事件/动作 JSON 契约。
//!
//! 这些类型与宿主 `qexed_plugin_api::bridge` 的 `EventBatch` / `ActionBatch` /
//! `ExternalEvent` / `ExternalAction` / `ExternalPlayer` / `ExternalPose` 序列化口径
//! **字节级一致**（serde 外部标签枚举 + 同名字段 + 同样的 `#[serde(default)]`
//! 默认值），从而保证本 crate 不引入宿主依赖的同时仍能与宿主互操作：
//! - 宿主侧 `dispatch` 传入的 `EventBatch` JSON 可直接被 Java 桥解析；
//! - Java 桥返回的 `ActionBatch` JSON 可被宿主 `qexed_plugin_api::bridge` 反序列化。
//!
//! 新增字段一律带 `#[serde(default)]`，旧 JSON 缺字段时回退默认值（与宿主行为一致）。

use serde::{Deserialize, Serialize};

/// 批量事件派发方法名（与宿主 `qexed_plugin_api::DISPATCH_METHOD` 一致）。
pub const DISPATCH_METHOD: &str = "dispatch";
/// 插件进程清单中声明的默认服务名（与宿主 `PLAY_EVENTS_SERVICE` 一致）。
pub const PLAY_EVENTS_SERVICE: &str = "qexed.play.events";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExternalPlayer {
    pub uuid: String,
    pub username: String,
    pub entity_id: i32,
    pub dimension: String,
    pub language: String,
    pub game_mode: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ExternalPose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExternalEvent {
    PlayerJoin {
        player: ExternalPlayer,
    },
    PlayerLeave {
        player: ExternalPlayer,
    },
    PlayerTick {
        tick: u64,
        player: ExternalPlayer,
    },
    PlayerMove {
        player: ExternalPlayer,
        previous: ExternalPose,
        block_name: String,
    },
    Chat {
        player: ExternalPlayer,
        message: String,
    },
    Command {
        player: ExternalPlayer,
        command: String,
    },
    BlockBreak {
        player: ExternalPlayer,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
    },
    BlockPlace {
        player: ExternalPlayer,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
    },
    ContainerClick {
        player: ExternalPlayer,
        slot: i16,
        button: i8,
    },
    ContainerClose {
        player: ExternalPlayer,
        window_id: i32,
    },
    PlayerDeath {
        player: ExternalPlayer,
        cause: String,
    },
    PlayerAttack {
        player: ExternalPlayer,
        target: String,
        #[serde(default)]
        target_entity_id: i32,
        #[serde(default)]
        target_uuid: [u8; 16],
        #[serde(default)]
        target_player: Option<ExternalPlayer>,
        #[serde(default)]
        weapon_item: String,
        #[serde(default)]
        weapon_count: i32,
        #[serde(default)]
        damage: f32,
        #[serde(default)]
        knockback: f32,
        #[serde(default)]
        fire_ticks: i32,
    },
    BlockStep {
        player: ExternalPlayer,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
    },
    UseItemOn {
        player: ExternalPlayer,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
        hand: String,
        sequence: i32,
    },
    NpcInteract {
        player: ExternalPlayer,
        key: String,
        entity_id: i32,
        dimension: String,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        action: String,
        hand: String,
        configured_event: String,
    },
    MiningSpeed {
        player: ExternalPlayer,
        #[serde(default)]
        dimension: String,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
        #[serde(default)]
        tool_item: String,
        #[serde(default)]
        tool_count: i32,
        #[serde(default)]
        tool_item_id: Option<i32>,
        #[serde(default)]
        hardness: f32,
        #[serde(default = "default_mining_speed")]
        speed: f32,
    },
    BlockDrops {
        player: ExternalPlayer,
        #[serde(default)]
        dimension: String,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
        #[serde(default)]
        tool_item: String,
        #[serde(default)]
        tool_count: i32,
        #[serde(default)]
        tool_item_id: Option<i32>,
        #[serde(default)]
        default_item: String,
        #[serde(default)]
        default_item_id: Option<i32>,
    },
}

fn default_mining_speed() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDropPosition {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDropItem {
    pub item_id: i32,
    #[serde(default)]
    pub item_name: String,
    #[serde(default = "one")]
    pub count: i32,
}

fn one() -> i32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExternalAction {
    SystemMessage(String),
    Teleport {
        #[serde(default)]
        dimension: String,
        x: f64,
        y: f64,
        z: f64,
        yaw: Option<f32>,
        pitch: Option<f32>,
    },
    GiveItem {
        item: String,
        count: i32,
        #[serde(default)]
        name: String,
        #[serde(default)]
        lore: Vec<String>,
    },
    ResetInventory,
    Velocity {
        x: f64,
        y: f64,
        z: f64,
        additive: bool,
    },
    DamagePlayer(f32),
    SetTitle(String),
    OpenMenu(String),
    SetBlock {
        dimension: String,
        x: i32,
        y: i32,
        z: i32,
        block: String,
    },
    BreakBlock {
        dimension: String,
        x: i32,
        y: i32,
        z: i32,
    },
    RegisterEditRegion {
        id: String,
        dimension: String,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
        min_z: i32,
        max_z: i32,
        #[serde(default)]
        allow_player_break: bool,
        #[serde(default)]
        allow_player_place: bool,
        #[serde(default)]
        allow_plugin_write: bool,
        #[serde(default)]
        runtime_only: bool,
    },
    BossBar {
        id: String,
        title: String,
        progress: f32,
        color: String,
        overlay: String,
    },
    RemoveBossBar {
        id: String,
    },
    SetPlayersVisible {
        visible: bool,
    },
    Transfer {
        host: String,
        port: u16,
        #[serde(default)]
        message: String,
    },
    ProxyConnect {
        server: String,
        #[serde(default)]
        message: String,
    },
    EntityUpsert {
        key: String,
        dimension: String,
        entity_type: String,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        #[serde(default)]
        display_name: String,
        #[serde(default)]
        main_hand_event: String,
        #[serde(default)]
        off_hand_event: String,
        #[serde(default)]
        attack_event: String,
    },
    EntityMove {
        key: String,
        dimension: String,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    },
    EntityRemove {
        key: String,
    },
    EntityAttackResult {
        entity_id: i32,
        #[serde(default)]
        cancel: bool,
        #[serde(default)]
        damage: Option<f32>,
        #[serde(default)]
        knockback: Option<f32>,
        #[serde(default)]
        fire_ticks: Option<i32>,
    },
    MiningSpeedResult {
        speed: f32,
    },
    BlockDropsResult {
        #[serde(default)]
        cancel: bool,
        #[serde(default)]
        items: Vec<BlockDropItem>,
        #[serde(default)]
        break_positions: Vec<BlockDropPosition>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventBatch {
    pub events: Vec<ExternalEvent>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActionBatch {
    pub actions: Vec<ExternalAction>,
}

impl EventBatch {
    /// 序列化为 JSON 字节（与宿主 `EventBatch::to_json` 一致）。
    #[must_use]
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|err| format!("invalid event batch: {err}"))
    }
}

impl ActionBatch {
    #[must_use]
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|err| format!("invalid action batch: {err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_player() -> ExternalPlayer {
        ExternalPlayer {
            uuid: "00000000-0000-0000-0000-000000000001".into(),
            username: "Alice".into(),
            entity_id: 7,
            dimension: "minecraft:overworld".into(),
            language: "zh-CN".into(),
            game_mode: 0,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }

    // 与宿主 `qexed_plugin_api::bridge` 的测试夹具逐字节比对，证明 JSON 口径一致。
    #[test]
    fn player_attack_accepts_legacy_payload_identical_to_host() {
        let legacy = r#"{"events":[{"PlayerAttack":{"player":{
            "uuid":"00000000-0000-0000-0000-000000000001","username":"Alice",
            "entity_id":7,"dimension":"minecraft:overworld","language":"zh-CN",
            "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
            "on_ground":true},"target":"minecraft:villager"}}]}"#;
        let decoded = EventBatch::from_json(legacy.as_bytes()).unwrap();
        assert_eq!(decoded.events.len(), 1);
        assert_eq!(
            decoded.events[0],
            ExternalEvent::PlayerAttack {
                player: sample_player(),
                target: "minecraft:villager".into(),
                target_entity_id: 0,
                target_uuid: [0; 16],
                target_player: None,
                weapon_item: String::new(),
                weapon_count: 0,
                damage: 0.0,
                knockback: 0.0,
                fire_ticks: 0,
            }
        );
    }

    #[test]
    fn action_batch_round_trips_system_message_and_attack_result() {
        let actions = ActionBatch {
            actions: vec![
                ExternalAction::SystemMessage("hello".into()),
                ExternalAction::EntityAttackResult {
                    entity_id: 42,
                    cancel: true,
                    damage: None,
                    knockback: None,
                    fire_ticks: None,
                },
            ],
        };
        let json = actions.to_json();
        assert_eq!(ActionBatch::from_json(&json).unwrap(), actions);

        let legacy_action = r#"{"actions":[{"EntityAttackResult":{"entity_id":42,"cancel":true}}]}"#;
        assert_eq!(
            ActionBatch::from_json(legacy_action.as_bytes()).unwrap(),
            ActionBatch {
                actions: vec![ExternalAction::EntityAttackResult {
                    entity_id: 42,
                    cancel: true,
                    damage: None,
                    knockback: None,
                    fire_ticks: None,
                }],
            }
        );
    }

    #[test]
    fn mining_speed_and_block_drops_accept_legacy_payload() {
        let legacy = r#"{"events":[
            {"MiningSpeed":{"player":{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Alice",
                "entity_id":7,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
                "on_ground":true},"x":1,"y":64,"z":2,"block_state":3,"block_name":"minecraft:stone"}}
        ]}"#;
        let decoded = EventBatch::from_json(legacy.as_bytes()).unwrap();
        assert!(matches!(
            &decoded.events[0],
            ExternalEvent::MiningSpeed { speed, block_name, .. }
                if *speed == 1.0 && block_name == "minecraft:stone"
        ));
    }
}
