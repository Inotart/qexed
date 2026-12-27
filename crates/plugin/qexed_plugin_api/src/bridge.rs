//! 宿主与可选外部事件插件之间的中性批量协议。
//!
//! 本模块只依赖 `serde`，不含任何具体插件实现或第三方存储依赖；
//! 服务端本体通过 `CoreSdk::call_remote`（进程插件帧协议）调用，
//! 属于冷路径、粗粒度、带超时的批量接口。

use crate::payload::{BlockDropItem, BlockDropPosition};
use serde::{Deserialize, Serialize};

/// 外部事件插件在进程插件清单中声明的默认服务名。
pub const PLAY_EVENTS_SERVICE: &str = "qexed.play.events";
/// 批量事件派发方法名。
pub const DISPATCH_METHOD: &str = "dispatch";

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
    PlayerJoin { player: ExternalPlayer },
    PlayerLeave { player: ExternalPlayer },
    PlayerTick { tick: u64, player: ExternalPlayer },
    PlayerMove {
        player: ExternalPlayer,
        previous: ExternalPose,
        block_name: String,
    },
    Chat { player: ExternalPlayer, message: String },
    Command { player: ExternalPlayer, command: String },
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
    ContainerClick { player: ExternalPlayer, slot: i16, button: i8 },
    ContainerClose { player: ExternalPlayer, window_id: i32 },
    PlayerDeath { player: ExternalPlayer, cause: String },
    /// 玩家攻击目标实体（对齐 v4 `PlayerAttackQuery`；新字段均带默认值以兼容旧 JSON）。
    PlayerAttack {
        player: ExternalPlayer,
        /// 目标类型名（旧字段；受管实体取 `entity_type`）。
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
    /// 玩家脚下踩到的方块位置发生变化（对齐 v4 `player_block_step`）。
    BlockStep {
        player: ExternalPlayer,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
        block_name: String,
    },
    /// 玩家使用物品/右键点击方块（对齐 v4 `player_block_interact`，坐标为点击的方块）。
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
    /// 玩家与受管实体（NPC/小游戏实体）交互（对齐 v4 `handle_plugin_npc_interact`）。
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
        /// 已按交互手解析的事件名（对齐 v4 `handle_npc_interact(action=configured_event)`）。
        action: String,
        hand: String,
        configured_event: String,
    },
    /// 生存挖掘速度查询（对齐 v4 `MiningSpeedQuery`；新字段带默认值兼容旧 JSON）。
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
        /// 原版方块硬度（宿主计算 `PendingDig` 所需时长用）。
        #[serde(default)]
        hardness: f32,
        /// 基础挖掘速度（对齐 v4 `MiningSpeedQuery.speed`；r1 默认为 1.0）。
        #[serde(default = "default_mining_speed")]
        speed: f32,
    },
    /// 生存方块破坏掉落查询（对齐 v4 `BlockDropQuery`；新字段带默认值兼容旧 JSON）。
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExternalAction {
    SystemMessage(String),
    Teleport {
        /// 为空表示保持当前维度；非空时先切换维度再落地坐标。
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
    Velocity { x: f64, y: f64, z: f64, additive: bool },
    DamagePlayer(f32),
    SetTitle(String),
    OpenMenu(String),
    SetBlock { dimension: String, x: i32, y: i32, z: i32, block: String },
    BreakBlock { dimension: String, x: i32, y: i32, z: i32 },
    /// 注册/替换插件编辑区域（运行时保护小游戏场馆，避免玩家破坏/放置）。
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
    RemoveBossBar { id: String },
    SetPlayersVisible { visible: bool },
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
    /// 新增或替换受管实体（NPC/小游戏棋子/运行时实体）；宿主按 key 复用稳定实体 ID。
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
    EntityRemove { key: String },
    /// 外部插件对玩家攻击结果的修正（对齐 v4 `PlayerAttackResponse`）。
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
    /// 外部插件对挖掘速度的修正结果（对齐 v4 `MiningSpeedQuery`/`MiningSpeedResponse` 的最终速度）。
    /// 宿主仅在 `speed` 有限且 > 0 时按 `required = hardness / speed` 缩短/延长挖掘时间。
    MiningSpeedResult { speed: f32 },
    /// 外部插件对生存方块掉落的结果（对齐 v4 `BlockDropResponse`）。
    /// `cancel` 对应 `replace`：true 时用 `items` 替代内置掉落，false 时在内置掉落基础上追加。
    BlockDropsResult {
        #[serde(default)]
        cancel: bool,
        #[serde(default)]
        items: Vec<BlockDropItem>,
        /// 对应 v4 `break_positions`；宿主当前仅透传，暂未落地连锁破坏。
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
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|err| format!("invalid event batch: {err}"))
    }
}

impl ActionBatch {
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

    #[test]
    fn player_attack_json_roundtrip_accepts_legacy_payload() {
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
    fn player_attack_and_entity_attack_result_json_roundtrip() {
        let target_uuid = [11u8; 16];
        let event = ExternalEvent::PlayerAttack {
            player: sample_player(),
            target: "minecraft:villager".into(),
            target_entity_id: 0x4000_0001,
            target_uuid,
            target_player: None,
            weapon_item: "minecraft:diamond_sword".into(),
            weapon_count: 1,
            damage: 7.0,
            knockback: 0.5,
            fire_ticks: 80,
        };
        let events = EventBatch {
            events: vec![event.clone()],
        };
        assert_eq!(EventBatch::from_json(&events.to_json()).unwrap(), events);

        let actions = ActionBatch {
            actions: vec![ExternalAction::EntityAttackResult {
                entity_id: 0x4000_0001,
                cancel: false,
                damage: Some(5.0),
                knockback: None,
                fire_ticks: Some(20),
            }],
        };
        assert_eq!(ActionBatch::from_json(&actions.to_json()).unwrap(), actions);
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
    fn mining_speed_and_block_drops_json_roundtrip_accepts_legacy_payload() {
        let legacy = r#"{"events":[
            {"MiningSpeed":{"player":{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Alice",
                "entity_id":7,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
                "on_ground":true},"x":1,"y":64,"z":2,"block_state":3,"block_name":"minecraft:stone"}},
            {"BlockDrops":{"player":{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Alice",
                "entity_id":7,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
                "on_ground":true},"x":1,"y":64,"z":2,"block_state":3,"block_name":"minecraft:stone"}}
        ]}"#;
        let decoded = EventBatch::from_json(legacy.as_bytes()).unwrap();
        assert_eq!(decoded.events.len(), 2);
        assert_eq!(
            decoded.events[0],
            ExternalEvent::MiningSpeed {
                player: sample_player(),
                dimension: String::new(),
                x: 1,
                y: 64,
                z: 2,
                block_state: 3,
                block_name: "minecraft:stone".into(),
                tool_item: String::new(),
                tool_count: 0,
                tool_item_id: None,
                hardness: 0.0,
                speed: 1.0,
            }
        );
        assert_eq!(
            decoded.events[1],
            ExternalEvent::BlockDrops {
                player: sample_player(),
                dimension: String::new(),
                x: 1,
                y: 64,
                z: 2,
                block_state: 3,
                block_name: "minecraft:stone".into(),
                tool_item: String::new(),
                tool_count: 0,
                tool_item_id: None,
                default_item: String::new(),
                default_item_id: None,
            }
        );

        let events = EventBatch {
            events: vec![
                ExternalEvent::MiningSpeed {
                    player: sample_player(),
                    dimension: "minecraft:overworld".into(),
                    x: 1,
                    y: 64,
                    z: 2,
                    block_state: 3,
                    block_name: "minecraft:stone".into(),
                    tool_item: "minecraft:diamond_pickaxe".into(),
                    tool_count: 1,
                    tool_item_id: Some(777),
                    hardness: 1.5,
                    speed: 1.0,
                },
                ExternalEvent::BlockDrops {
                    player: sample_player(),
                    dimension: "minecraft:overworld".into(),
                    x: 1,
                    y: 64,
                    z: 2,
                    block_state: 3,
                    block_name: "minecraft:stone".into(),
                    tool_item: "minecraft:diamond_pickaxe".into(),
                    tool_count: 1,
                    tool_item_id: Some(777),
                    default_item: "minecraft:cobblestone".into(),
                    default_item_id: Some(12),
                },
            ],
        };
        assert_eq!(EventBatch::from_json(&events.to_json()).unwrap(), events);

        let actions = ActionBatch {
            actions: vec![
                ExternalAction::MiningSpeedResult { speed: 2.5 },
                ExternalAction::BlockDropsResult {
                    cancel: true,
                    items: vec![BlockDropItem {
                        item_id: 55,
                        item_name: "minecraft:diamond".into(),
                        count: 3,
                    }],
                    break_positions: vec![BlockDropPosition {
                        x: 2,
                        y: 64,
                        z: 2,
                    }],
                },
            ],
        };
        assert_eq!(ActionBatch::from_json(&actions.to_json()).unwrap(), actions);
        let legacy_actions = r#"{"actions":[
            {"MiningSpeedResult":{"speed":4.0}},
            {"BlockDropsResult":{"cancel":false,"items":[{"item_id":-1,"item_name":"minecraft:coal"}]}}
        ]}"#;
        assert_eq!(
            ActionBatch::from_json(legacy_actions.as_bytes()).unwrap(),
            ActionBatch {
                actions: vec![
                    ExternalAction::MiningSpeedResult { speed: 4.0 },
                    ExternalAction::BlockDropsResult {
                        cancel: false,
                        items: vec![BlockDropItem {
                            item_id: -1,
                            item_name: "minecraft:coal".into(),
                            count: 1,
                        }],
                        break_positions: Vec::new(),
                    },
                ],
            }
        );
    }
}
