//! 独立进程插件中的 v4 WASM 事件桥接。
//!
//! 把宿主的 [`ExternalEvent`] 批量翻译成 v4 `PluginEvent` 查询，再把插件返回的
//! `PlayerAction` 与世界编辑请求翻译成 [`ExternalAction`] 由宿主 PlayWorld 落地。
//! 本 crate 是完全隔离的 GPL 插件，不进入 qexed 服务端本体的依赖图。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use log::{debug, info};
use qexed_packet::net_types::GameProfile;
use qexed_plugin_api::{
    ActionBatch, BlockDropPosition, BlockStepPosition, EventBatch, ExternalAction, ExternalEvent,
    ExternalPlayer, ExternalPose, ItemStackPayload, PlayerAction, PlayerAttackQuery,
    PlayerClientPayload, PlayerInputState, PluginCommandResponse,
};

use crate::players::{EntityPosition, OnlinePlayer, player_input_state, player_payload_owned};
use crate::plugins::host::{EntityControlService, PathfindingService, WorldEditService};
use crate::plugins::{PlayerBlockHitPayload, PluginManager};

/// 处理宿主批量事件帧（`OP_CALL "dispatch"`）。
pub fn dispatch_bytes(manager: &Arc<PluginManager>, payload: &[u8]) -> Result<Vec<u8>, String> {
    let batch = EventBatch::from_json(payload)?;
    let host = V4BridgeHost::new(manager.clone());
    let actions = host.dispatch_batch(batch.events);
    Ok(ActionBatch { actions }.to_json())
}

/// 初始化并报告已加载的 v4 WASM 插件数量。
pub fn install(manager: Arc<PluginManager>) -> bool {
    manager.ensure_initialized("zh-CN");
    let count = manager.plugin_count();
    if count == 0 {
        debug!("[qexed_v4_compat] no wasm plugins found, bridge inactive");
        return false;
    }
    info!(
        "[qexed_v4_compat] loaded {count} wasm plugins: {:?}",
        manager.plugin_summaries()
    );
    manager.set_entity_control_service(Arc::new(EntityControlBridge::default()));
    manager.set_pathfinding_service(Arc::new(PathfindingBridge));
    true
}

pub struct V4BridgeHost {
    manager: Arc<PluginManager>,
}

impl V4BridgeHost {
    pub fn new(manager: Arc<PluginManager>) -> Self {
        Self { manager }
    }

    /// 批量派发事件；世界编辑动作与插件动作一起返回给宿主统一落地。
    pub fn dispatch_batch(&self, events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
        let pending: Arc<Mutex<Vec<ExternalAction>>> = Arc::new(Mutex::new(Vec::new()));
        self.manager
            .set_world_edit_service(Arc::new(WorldEditBridge { pending: pending.clone() }));
        let bridge = V4Bridge {
            manager: self.manager.clone(),
        };
        let mut actions = Vec::new();
        for event in events {
            actions.extend(bridge.handle(&event));
        }
        if let Ok(mut edits) = pending.lock() {
            actions.append(&mut edits);
        }
        actions
    }
}

fn online(player: &ExternalPlayer) -> OnlinePlayer {
    OnlinePlayer {
        profile: GameProfile {
            uuid: uuid::Uuid::parse_str(&player.uuid).unwrap_or_default(),
            username: player.username.clone(),
            properties: Vec::new(),
        },
        entity_id: player.entity_id,
        game_mode: player.game_mode,
        position: EntityPosition {
            x: player.x,
            y: player.y,
            z: player.z,
            yaw: player.yaw,
            pitch: player.pitch,
            on_ground: player.on_ground,
        },
        dimension: player.dimension.clone(),
        language: player.language.clone(),
    }
}

fn empty_input() -> PlayerInputState {
    player_input_state(0)
}

fn empty_client() -> PlayerClientPayload {
    PlayerClientPayload::default()
}

fn empty_item() -> ItemStackPayload {
    ItemStackPayload {
        item_id: 0,
        item_name: String::new(),
        display_name: String::new(),
        count: 0,
        damage: 0,
        max_damage: 0,
        enchantments: Vec::new(),
        plugin_enchantments: Vec::new(),
    }
}

fn actions_from(response: PluginCommandResponse) -> Vec<ExternalAction> {
    response
        .actions
        .into_iter()
        .filter_map(|action| match action {
            PlayerAction::SystemMessage { text, translate, .. } => {
                let message = if text.trim().is_empty() { translate } else { text };
                (!message.trim().is_empty()).then(|| ExternalAction::SystemMessage(message))
            }
            PlayerAction::Teleport { x, y, z, yaw, pitch, .. } => Some(ExternalAction::Teleport {
                x,
                y,
                z,
                yaw,
                pitch,
            }),
            PlayerAction::GiveItem { item, count, .. } => {
                Some(ExternalAction::GiveItem { item, count })
            }
            PlayerAction::ResetInventory { .. } => Some(ExternalAction::ResetInventory),
            PlayerAction::Velocity { x, y, z, additive } => Some(ExternalAction::Velocity {
                x,
                y,
                z,
                additive,
            }),
            PlayerAction::DamagePlayer { amount, .. } => Some(ExternalAction::DamagePlayer(amount)),
            PlayerAction::BossBar { title, .. } if !title.trim().is_empty() => {
                Some(ExternalAction::SetTitle(title))
            }
            PlayerAction::OpenMenu { menu } => Some(ExternalAction::OpenMenu(menu)),
            _ => None,
        })
        .collect()
}

struct V4Bridge {
    manager: Arc<PluginManager>,
}

impl V4Bridge {
    fn handle(&self, event: &ExternalEvent) -> Vec<ExternalAction> {
        match event {
            ExternalEvent::PlayerJoin { player } => {
                self.manager.emit_player_join(&online(player));
                let mut actions = Vec::new();
                for command in self.manager.plugin_commands() {
                    actions.push(ExternalAction::SystemMessage(format!(
                        "插件命令: /{}",
                        command.name
                    )));
                }
                actions
            }
            ExternalEvent::PlayerLeave { player } => {
                self.manager.emit_player_leave(&online(player));
                Vec::new()
            }
            ExternalEvent::PlayerTick { tick, player } => {
                actions_from(self.manager.handle_player_tick(&online(player), *tick))
            }
            ExternalEvent::PlayerMove { player, previous, block_name } => {
                let current = online(player);
                let previous_position = EntityPosition {
                    x: previous.x,
                    y: previous.y,
                    z: previous.z,
                    yaw: previous.yaw,
                    pitch: previous.pitch,
                    on_ground: previous.on_ground,
                };
                let mut actions = actions_from(
                    self.manager
                        .handle_player_move(&current, previous_position),
                );
                let step = self.manager.handle_player_block_step(
                    &current,
                    0,
                    block_name.clone(),
                    BlockStepPosition {
                        x: player.x.floor() as i32,
                        y: player.y.floor() as i32,
                        z: player.z.floor() as i32,
                    },
                );
                actions.extend(actions_from(step));
                actions
            }
            ExternalEvent::Chat { player, message } => {
                let current = online(player);
                let mut actions = Vec::new();
                if message.starts_with('/') {
                    actions.extend(self.dispatch_command(&current, message.trim_start_matches('/')));
                }
                actions
            }
            ExternalEvent::Command { player, command } => {
                let current = online(player);
                self.dispatch_command(&current, command.trim_start_matches('/'))
            }
            ExternalEvent::BlockBreak { player, x, y, z, block_state, block_name }
            | ExternalEvent::BlockPlace { player, x, y, z, block_state, block_name } => {
                let current = online(player);
                actions_from(self.manager.handle_player_block_interact(
                    &current,
                    *block_state as i32,
                    block_name.clone(),
                    BlockDropPosition { x: *x, y: *y, z: *z },
                    "main_hand".to_string(),
                    PlayerBlockHitPayload::default(),
                    empty_input(),
                    empty_client(),
                ))
            }
            ExternalEvent::ContainerClick { player, slot, button } => {
                let current = online(player);
                let _ = (slot, button);
                self.manager
                    .emit_click_detected(&current, "container_click".to_string(), 1, 500);
                Vec::new()
            }
            ExternalEvent::PlayerDeath { player, cause } => {
                let response = self.manager.handle_player_death(&online(player), cause.clone(), 0);
                if response.cancel {
                    Vec::new()
                } else if !response.message.trim().is_empty() {
                    vec![ExternalAction::SystemMessage(response.message)]
                } else {
                    Vec::new()
                }
            }
            ExternalEvent::PlayerAttack { player, target } => {
                let current = online(player);
                let response = self.manager.apply_player_attack(PlayerAttackQuery {
                    player: player_payload_owned(&current),
                    dimension: current.dimension.clone(),
                    position: crate::players::player_position_payload(current.position),
                    target_entity_id: 0,
                    target_uuid: [0; 16],
                    target_player: None,
                    target_type: target.clone(),
                    weapon: empty_item(),
                    damage: 1.0,
                    knockback: 0.0,
                    fire_ticks: 0,
                });
                actions_from(PluginCommandResponse {
                    handled: !response.actions.is_empty(),
                    actions: response.actions,
                })
            }
        }
    }

    fn dispatch_command(&self, player: &OnlinePlayer, line: &str) -> Vec<ExternalAction> {
        let mut parts = line.splitn(2, char::is_whitespace);
        let name = parts.next().unwrap_or_default().trim();
        if name.is_empty() {
            return Vec::new();
        }
        let argument = parts.next().unwrap_or_default().trim().to_string();
        let mut matched = false;
        let mut actions = Vec::new();
        for definition in self.manager.plugin_commands() {
            if definition.name == name {
                matched = true;
                let response = self.manager.execute_command(player, &definition.name, &argument);
                actions.extend(actions_from(response));
            }
        }
        if !matched {
            let response = self.manager.execute_command(player, name, &argument);
            actions.extend(actions_from(response));
        }
        actions
    }
}

/// 世界编辑服务：把 WASM 插件的方块编辑收集为宿主可执行动作，避免跨进程反向调用。
#[derive(Debug)]
struct WorldEditBridge {
    pending: Arc<Mutex<Vec<ExternalAction>>>,
}

impl WorldEditService for WorldEditBridge {
    fn set_block(&self, query: &str) -> i32 {
        let mut parts = query.split_whitespace();
        let Some((dimension, x, y, z, block)) = (|| {
            Some((
                parts.next()?,
                parts.next()?.parse::<i32>().ok()?,
                parts.next()?.parse::<i32>().ok()?,
                parts.next()?.parse::<i32>().ok()?,
                parts.next()?,
            ))
        })() else {
            return -1;
        };
        let Ok(mut pending) = self.pending.lock() else {
            return -1;
        };
        pending.push(ExternalAction::SetBlock {
            dimension: dimension.to_string(),
            x,
            y,
            z,
            block: block.to_string(),
        });
        0
    }

    fn set_blocks(&self, query: &str) -> i32 {
        for line in query.lines() {
            if !line.trim().is_empty() && self.set_block(line) != 0 {
                return -1;
            }
        }
        0
    }

    fn break_block(&self, query: &str) -> i32 {
        let mut parts = query.split_whitespace();
        let Some((dimension, x, y, z)) = (|| {
            Some((
                parts.next()?,
                parts.next()?.parse::<i32>().ok()?,
                parts.next()?.parse::<i32>().ok()?,
                parts.next()?.parse::<i32>().ok()?,
            ))
        })() else {
            return -1;
        };
        let Ok(mut pending) = self.pending.lock() else {
            return -1;
        };
        pending.push(ExternalAction::BreakBlock {
            dimension: dimension.to_string(),
            x,
            y,
            z,
        });
        0
    }

    fn register_region(&self, query: &str) -> i32 {
        let fields: Vec<&str> = query.split_whitespace().collect();
        if fields.len() < 12 {
            return -1;
        }
        let id = fields[0];
        let dimension = fields[1];
        if id.is_empty() || dimension.is_empty() {
            return -1;
        }
        let Ok(min_x) = fields[2].parse::<i32>() else { return -1 };
        let Ok(max_x) = fields[3].parse::<i32>() else { return -1 };
        let Ok(min_y) = fields[4].parse::<i32>() else { return -1 };
        let Ok(max_y) = fields[5].parse::<i32>() else { return -1 };
        let Ok(min_z) = fields[6].parse::<i32>() else { return -1 };
        let Ok(max_z) = fields[7].parse::<i32>() else { return -1 };
        if min_x > max_x || min_y > max_y || min_z > max_z {
            return -1;
        }
        0
    }
}

#[derive(Debug, Default)]
struct EntityControlBridge {
    entities: Mutex<HashMap<String, (String, String, f64, f64, f64)>>,
}

impl EntityControlService for EntityControlBridge {
    fn upsert(&self, plugin_name: &str, query: &str) -> i32 {
        let fields: Vec<&str> = query.split('\t').collect();
        if fields.len() < 8 {
            return -1;
        }
        let (Ok(x), Ok(y), Ok(z)) = (
            fields[4].parse::<f64>(),
            fields[5].parse::<f64>(),
            fields[6].parse::<f64>(),
        ) else {
            return -1;
        };
        let key = fields[0].to_string();
        if let Ok(mut map) = self.entities.lock() {
            map.insert(key, (plugin_name.to_string(), fields[1].to_string(), x, y, z));
            0
        } else {
            -1
        }
    }

    fn move_entity(&self, _plugin_name: &str, query: &str) -> i32 {
        let fields: Vec<&str> = query.split('\t').collect();
        if fields.len() < 7 {
            return -1;
        }
        let (Ok(x), Ok(y), Ok(z)) = (
            fields[2].parse::<f64>(),
            fields[3].parse::<f64>(),
            fields[4].parse::<f64>(),
        ) else {
            return -1;
        };
        if let Ok(mut map) = self.entities.lock() {
            if let Some(entry) = map.get_mut(fields[0]) {
                entry.2 = x;
                entry.3 = y;
                entry.4 = z;
                return 0;
            }
        }
        -1
    }

    fn remove(&self, _plugin_name: &str, query: &str) -> i32 {
        let key = query.trim();
        if let Ok(mut map) = self.entities.lock() {
            if map.remove(key).is_some() {
                return 0;
            }
        }
        -1
    }
}

#[derive(Debug)]
struct PathfindingBridge;

impl PathfindingService for PathfindingBridge {
    fn find_path(&self, _query: &str) -> Option<String> {
        None
    }
}

/// 测试辅助：构造中性玩家。
#[cfg(test)]
pub fn test_player() -> ExternalPlayer {
    ExternalPlayer {
        uuid: uuid::Uuid::new_v4().to_string(),
        username: "Steve".to_string(),
        entity_id: 1,
        dimension: "minecraft:overworld".to_string(),
        language: "zh-CN".to_string(),
        game_mode: 0,
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

/// 测试辅助：构造中性姿态。
#[cfg(test)]
pub fn test_pose() -> ExternalPose {
    ExternalPose {
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}
