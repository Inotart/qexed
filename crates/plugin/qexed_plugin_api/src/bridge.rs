//! 宿主与可选外部事件插件之间的中性批量协议。
//!
//! 本模块只依赖 `serde`，不含任何具体插件实现或第三方存储依赖；
//! 服务端本体通过 `CoreSdk::call_remote`（进程插件帧协议）调用，
//! 属于冷路径、粗粒度、带超时的批量接口。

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
    PlayerDeath { player: ExternalPlayer, cause: String },
    PlayerAttack { player: ExternalPlayer, target: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExternalAction {
    SystemMessage(String),
    Teleport {
        x: f64,
        y: f64,
        z: f64,
        yaw: Option<f32>,
        pitch: Option<f32>,
    },
    GiveItem { item: String, count: i32 },
    ResetInventory,
    Velocity { x: f64, y: f64, z: f64, additive: bool },
    DamagePlayer(f32),
    SetTitle(String),
    OpenMenu(String),
    SetBlock { dimension: String, x: i32, y: i32, z: i32, block: String },
    BreakBlock { dimension: String, x: i32, y: i32, z: i32 },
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
