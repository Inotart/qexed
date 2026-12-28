//! 独立进程插件中的 v4 WASM 事件桥接。
//!
//! 把宿主的 [`ExternalEvent`] 批量翻译成 v4 `PluginEvent` 查询，再把插件返回的
//! `PlayerAction` 与世界编辑/实体控制请求翻译成 [`ExternalAction`] 由宿主 PlayWorld 落地。
//! 本 crate 是完全隔离的 GPL 插件，不进入 qexed 服务端本体的依赖图。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use log::{debug, info};
use qexed_packet::net_types::GameProfile;
use qexed_plugin_api::{
    ActionBatch, BedrockFormResponsePayload, BlockDropPosition, BlockDropQuery, BlockStepPosition,
    EventBatch, ExternalAction, ExternalEvent, ExternalPlayer, ItemStackPayload, MiningSpeedQuery,
    NpcEntityPayload, NpcMutationOp, PlayerAction, PlayerAttackQuery, PlayerClientPayload,
    PlayerInputState, PluginCommandResponse,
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
///
/// 世界编辑/实体控制服务必须在 `ensure_initialized` 之前安装，才能捕获插件
/// `qexed_plugin_init` 阶段注册的编辑区域与大厅方块；这些动作在首次事件批次
/// 开头连同 NPC 清单一起 drain 给宿主。
pub fn install(manager: Arc<PluginManager>) -> bool {
    let state = manager.bridge_state();
    manager.set_world_edit_service(Arc::new(WorldEditBridge {
        state: state.clone(),
    }));
    manager.set_entity_control_service(Arc::new(EntityControlBridge {
        state: state.clone(),
    }));
    manager.set_pathfinding_service(Arc::new(PathfindingBridge));
    manager.ensure_initialized("zh-CN");
    let count = manager.plugin_count();
    if count == 0 {
        debug!("[qexed_v4_compat] no wasm plugins found, bridge inactive");
        return false;
    }
    for operation in manager.query_npc_mutations("startup") {
        match operation {
            NpcMutationOp::Upsert { npc } => {
                let events = (
                    npc.main_hand_event.clone(),
                    npc.off_hand_event.clone(),
                    npc.attack_event.clone(),
                );
                state.track_entity(
                    &npc.key,
                    &npc.dimension,
                    npc.x,
                    npc.y,
                    npc.z,
                    npc.yaw,
                    npc.pitch,
                );
                state.push(ExternalAction::EntityUpsert {
                    key: npc.key,
                    dimension: npc.dimension,
                    entity_type: npc.entity_type,
                    x: npc.x,
                    y: npc.y,
                    z: npc.z,
                    yaw: npc.yaw,
                    pitch: npc.pitch,
                    display_name: npc.display_name,
                    main_hand_event: events.0,
                    off_hand_event: events.1,
                    attack_event: events.2,
                });
            }
            NpcMutationOp::Remove { key } => {
                if state.untrack_entity(&key) {
                    state.push(ExternalAction::EntityRemove { key });
                }
            }
        }
    }
    info!(
        "[qexed_v4_compat] loaded {count} wasm plugins: {:?}",
        manager.plugin_summaries()
    );
    true
}

/// 跨批次持久化的桥接状态：插件初始化/配置重载阶段产生的世界编辑与实体动作
/// 不会在下一次 `init` 覆盖服务时丢失，由宿主在每批事件前后 drain。
#[derive(Debug, Default)]
pub struct BridgeState {
    pending: Mutex<Vec<ExternalAction>>,
    tracked_entities: Mutex<HashMap<String, TrackedEntity>>,
}

#[derive(Debug, Clone)]
struct TrackedEntity {
    dimension: String,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
}

impl BridgeState {
    pub fn push(&self, action: ExternalAction) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.push(action);
        }
    }

    pub fn take_pending(&self) -> Vec<ExternalAction> {
        self.pending
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }

    fn track_entity(
        &self,
        key: &str,
        dimension: &str,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    ) {
        if let Ok(mut entities) = self.tracked_entities.lock() {
            entities.insert(
                key.to_string(),
                TrackedEntity {
                    dimension: dimension.to_string(),
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                },
            );
        }
    }

    fn untrack_entity(&self, key: &str) -> bool {
        self.tracked_entities
            .lock()
            .map(|mut entities| entities.remove(key).is_some())
            .unwrap_or(false)
    }

    fn move_entity(
        &self,
        key: &str,
        dimension: &str,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    ) -> bool {
        let Ok(mut entities) = self.tracked_entities.lock() else {
            return false;
        };
        let Some(entity) = entities.get_mut(key) else {
            return false;
        };
        entity.dimension = dimension.to_string();
        entity.x = x;
        entity.y = y;
        entity.z = z;
        entity.yaw = yaw;
        entity.pitch = pitch;
        true
    }
}

pub struct V4BridgeHost {
    manager: Arc<PluginManager>,
}

impl V4BridgeHost {
    pub fn new(manager: Arc<PluginManager>) -> Self {
        Self { manager }
    }

    /// 批量派发事件；世界编辑/实体动作与插件动作一起返回给宿主统一落地。
    pub fn dispatch_batch(&self, events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
        let state = self.manager.bridge_state();
        let mut actions = state.take_pending();
        let bridge = V4Bridge {
            manager: self.manager.clone(),
        };
        for event in events {
            actions.extend(bridge.handle(&event));
        }
        actions.extend(state.take_pending());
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
                let message = if text.trim().is_empty() {
                    translate
                } else {
                    text
                };
                (!message.trim().is_empty()).then_some(ExternalAction::SystemMessage(message))
            }
            PlayerAction::Teleport {
                dimension,
                x,
                y,
                z,
                yaw,
                pitch,
            } => Some(ExternalAction::Teleport {
                dimension,
                x,
                y,
                z,
                yaw,
                pitch,
            }),
            PlayerAction::Transfer {
                host,
                port,
                message,
            } => Some(ExternalAction::Transfer {
                host,
                port,
                message,
            }),
            PlayerAction::ProxyConnect { server, message } => {
                Some(ExternalAction::ProxyConnect { server, message })
            }
            PlayerAction::OpenMenu { menu } => Some(ExternalAction::OpenMenu(menu)),
            PlayerAction::GiveItem {
                item,
                count,
                name,
                lore,
                enchantments,
                ..
            } => Some(ExternalAction::GiveItem {
                item,
                count,
                name,
                lore,
                enchantments,
                custom_model_data: None,
                damage: None,
            }),
            PlayerAction::ResetInventory { .. } => Some(ExternalAction::ResetInventory),
            PlayerAction::SetPlayersVisible { visible } => {
                Some(ExternalAction::SetPlayersVisible { visible })
            }
            PlayerAction::Velocity { x, y, z, additive } => Some(ExternalAction::Velocity {
                x,
                y,
                z,
                additive,
            }),
            PlayerAction::DamagePlayer { amount, .. } => Some(ExternalAction::DamagePlayer(amount)),
            PlayerAction::BossBar {
                id,
                title,
                progress,
                color,
                overlay,
            } => Some(ExternalAction::BossBar {
                id,
                title,
                progress,
                color,
                overlay,
            }),
            PlayerAction::RemoveBossBar { id } => Some(ExternalAction::RemoveBossBar { id }),
            // Floodgate 基岩表单经 `floodgate:form` 插件消息通道下发，JSON 即表单定义。
            PlayerAction::SendBedrockForm {
                uuid,
                username: _,
                form_id: _,
                plugin_form_id: _,
                form_type: _,
                json,
            } => Some(ExternalAction::SendPluginMessage {
                channel: "floodgate:form".to_string(),
                data: json.into_bytes(),
                viewer: (!uuid.trim().is_empty()).then_some(uuid),
            }),
            PlayerAction::SpawnProjectile { .. } => None,
        })
        .collect()
}

struct V4Bridge {
    manager: Arc<PluginManager>,
}

impl V4Bridge {
    /// 对齐 v4 顺序：插件调用期间产生的世界编辑/实体动作（`pending`）先于
    /// 该插件返回的 `PlayerAction` 落地（例如先铺棋盘再传送）。
    fn handle(&self, event: &ExternalEvent) -> Vec<ExternalAction> {
        let actions = self.handle_inner(event);
        let mut pending = self.manager.bridge_state().take_pending();
        pending.extend(actions);
        pending
    }

    fn handle_inner(&self, event: &ExternalEvent) -> Vec<ExternalAction> {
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
            ExternalEvent::PlayerMove {
                player,
                previous,
                block_name: _,
            } => {
                let current = online(player);
                let previous_position = EntityPosition {
                    x: previous.x,
                    y: previous.y,
                    z: previous.z,
                    yaw: previous.yaw,
                    pitch: previous.pitch,
                    on_ground: previous.on_ground,
                };
                actions_from(
                    self.manager
                        .handle_player_move(&current, previous_position),
                )
            }
            ExternalEvent::BlockStep {
                player,
                x,
                y,
                z,
                block_state,
                block_name,
            } => {
                let current = online(player);
                actions_from(self.manager.handle_player_block_step(
                    &current,
                    *block_state as i32,
                    block_name.clone(),
                    BlockStepPosition {
                        x: *x,
                        y: *y,
                        z: *z,
                    },
                ))
            }
            ExternalEvent::UseItemOn {
                player,
                x,
                y,
                z,
                block_state,
                block_name,
                hand,
                sequence,
            } => {
                let current = online(player);
                actions_from(self.manager.handle_player_block_interact(
                    &current,
                    *block_state as i32,
                    block_name.clone(),
                    BlockDropPosition {
                        x: *x,
                        y: *y,
                        z: *z,
                    },
                    hand.clone(),
                    PlayerBlockHitPayload {
                        sequence: *sequence,
                        ..Default::default()
                    },
                    empty_input(),
                    empty_client(),
                ))
            }
            ExternalEvent::Chat { player, message } => {
                let current = online(player);
                let mut actions = Vec::new();
                if message.starts_with('/') {
                    actions
                        .extend(self.dispatch_command(&current, message.trim_start_matches('/')));
                }
                actions
            }
            ExternalEvent::Command { player, command } => {
                let current = online(player);
                self.dispatch_command(&current, command.trim_start_matches('/'))
            }
            ExternalEvent::BlockBreak {
                player,
                x,
                y,
                z,
                block_state,
                block_name,
            }
            | ExternalEvent::BlockPlace {
                player,
                x,
                y,
                z,
                block_state,
                block_name,
            } => {
                let current = online(player);
                actions_from(self.manager.handle_player_block_interact(
                    &current,
                    *block_state as i32,
                    block_name.clone(),
                    BlockDropPosition {
                        x: *x,
                        y: *y,
                        z: *z,
                    },
                    "main_hand".to_string(),
                    PlayerBlockHitPayload::default(),
                    empty_input(),
                    empty_client(),
                ))
            }
            ExternalEvent::NpcInteract {
                player,
                key,
                entity_id,
                dimension,
                x,
                y,
                z,
                yaw,
                pitch,
                action,
                hand,
                configured_event,
            } => {
                let current = online(player);
                actions_from(self.manager.handle_npc_interact(
                    &current,
                    NpcEntityPayload {
                        key: key.clone(),
                        entity_id: *entity_id,
                        dimension: dimension.clone(),
                        x: *x,
                        y: *y,
                        z: *z,
                        yaw: *yaw,
                        pitch: *pitch,
                    },
                    action,
                    hand,
                    configured_event,
                ))
            }
            ExternalEvent::ContainerClick {
                player,
                slot,
                button,
            } => {
                let current = online(player);
                let _ = (slot, button);
                self.manager
                    .emit_click_detected(&current, "container_click".to_string(), 1, 500);
                Vec::new()
            }
            ExternalEvent::PluginMessage {
                player,
                channel,
                data,
            } => {
                // v4 `PluginEvent` 42 个变体中没有通用 custom_payload / PluginMessage 事件，
                // 因此这里只做最小映射：`floodgate:form` 的表单响应 JSON 转入
                // `PluginEvent::BedrockFormResponse`；其余通道（如 `floodgate:netease`、
                // `qexed:entity_meta`）由宿主或其它进程插件直接透传，WASM 侧无通用入口。
                if channel == "floodgate:form" {
                    #[derive(serde::Deserialize)]
                    struct FormResponse {
                        #[serde(default)]
                        form_id: u16,
                        #[serde(default)]
                        plugin_form_id: String,
                        #[serde(default)]
                        response: String,
                    }
                    if let Ok(body) = serde_json::from_slice::<FormResponse>(data) {
                        let current = online(player);
                        self.manager.emit_bedrock_form_response(&BedrockFormResponsePayload {
                            player: player_payload_owned(&current),
                            form_id: body.form_id,
                            plugin_form_id: body.plugin_form_id,
                            response: body.response,
                        });
                    }
                }
                Vec::new()
            }
            ExternalEvent::ContainerClose { .. } => Vec::new(),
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
            ExternalEvent::PlayerAttack {
                player,
                target,
                target_entity_id,
                target_uuid,
                target_player,
                weapon_item,
                weapon_count,
                damage,
                knockback,
                fire_ticks,
            } => {
                let current = online(player);
                let weapon = if *weapon_count <= 0 || weapon_item.trim().is_empty() {
                    empty_item()
                } else {
                    ItemStackPayload {
                        item_id: 0,
                        item_name: weapon_item.clone(),
                        display_name: String::new(),
                        count: *weapon_count,
                        damage: 0,
                        max_damage: 0,
                        enchantments: Vec::new(),
                        plugin_enchantments: Vec::new(),
                    }
                };
                let response = self.manager.apply_player_attack(PlayerAttackQuery {
                    player: player_payload_owned(&current),
                    dimension: current.dimension.clone(),
                    position: crate::players::player_position_payload(current.position),
                    target_entity_id: *target_entity_id,
                    target_uuid: *target_uuid,
                    target_player: target_player.as_ref().map(|p| player_payload_owned(&online(p))),
                    target_type: target.clone(),
                    weapon,
                    damage: *damage,
                    knockback: *knockback,
                    fire_ticks: *fire_ticks,
                });
                let mut actions = actions_from(PluginCommandResponse {
                    handled: !response.actions.is_empty(),
                    actions: response.actions,
                });
                // 放在插件动作末尾：宿主先落地插件动作，再按修正值结算受管实体伤害。
                actions.push(ExternalAction::EntityAttackResult {
                    entity_id: *target_entity_id,
                    cancel: response.cancel,
                    damage: response.damage,
                    knockback: response.knockback,
                    fire_ticks: response.fire_ticks,
                });
                actions
            }
            ExternalEvent::MiningSpeed {
                player,
                dimension,
                x: _,
                y: _,
                z: _,
                block_state,
                block_name,
                tool_item: _,
                tool_count: _,
                tool_item_id,
                hardness: _,
                speed,
            } => {
                let mut current = online(player);
                if !dimension.trim().is_empty() {
                    current.dimension = dimension.clone();
                }
                let query = MiningSpeedQuery {
                    block_state: *block_state as i32,
                    block_name: block_name.clone(),
                    item_id: tool_item_id.filter(|id| *id > 0),
                    enchantments: Vec::new(),
                    plugin_enchantments: Vec::new(),
                    speed: *speed,
                };
                // v4 `apply_mining_speed` 已把 speed/multiplier/add 折算为最终有效速度
                // 并夹在 >= 0.01；宿主按 hardness/speed 调整所需挖掘时长。
                vec![ExternalAction::MiningSpeedResult {
                    speed: self.manager.apply_mining_speed(query),
                }]
            }
            ExternalEvent::BlockDrops {
                player,
                dimension,
                x,
                y,
                z,
                block_state,
                block_name,
                tool_item: _,
                tool_count: _,
                tool_item_id,
                default_item: _,
                default_item_id,
            } => {
                let mut current = online(player);
                if !dimension.trim().is_empty() {
                    current.dimension = dimension.clone();
                }
                let response = self.manager.apply_block_drops(BlockDropQuery {
                    player: Some(player_payload_owned(&current)),
                    player_position: Some(crate::players::player_position_payload(current.position)),
                    block_state: *block_state as i32,
                    block_name: block_name.clone(),
                    position: BlockDropPosition {
                        x: *x,
                        y: *y,
                        z: *z,
                    },
                    tool_item_id: tool_item_id.filter(|id| *id > 0),
                    enchantments: Vec::new(),
                    plugin_enchantments: Vec::new(),
                    default_item_id: default_item_id.filter(|id| *id > 0),
                });
                // 无插件响应：不返回结果动作，宿主回退内置掉落。
                match response {
                    Some(response) => vec![ExternalAction::BlockDropsResult {
                        // v4 `replace` 对应宿主 `cancel`：true 替换内置掉落，false 追加。
                        cancel: response.replace,
                        items: response.items,
                        break_positions: response
                            .break_positions
                            .into_iter()
                            .map(|position| BlockDropPosition {
                                x: position.x,
                                y: position.y,
                                z: position.z,
                            })
                            .collect(),
                    }],
                    None => Vec::new(),
                }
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
            // 没有插件声明该命令时直接交给宿主内置处理（如 /help 或未知命令提示），
            // 避免广播 CommandExecute 给不检查命令名的插件产生垃圾回复。
            return Vec::new();
        }
        actions
    }
}

/// 世界编辑服务：把 WASM 插件的方块编辑收集为宿主可执行动作，避免跨进程反向调用。
#[derive(Debug)]
struct WorldEditBridge {
    state: Arc<BridgeState>,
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
        self.state.push(ExternalAction::SetBlock {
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
        self.state.push(ExternalAction::BreakBlock {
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
        // SDK `bool_flag` 输出 "1"/"0"，同时兼容 "true"/"false"。
        let parse_flag = |raw: &str| -> Option<bool> {
            match raw.trim() {
                "1" | "true" | "TRUE" | "True" => Some(true),
                "0" | "false" | "FALSE" | "False" => Some(false),
                _ => None,
            }
        };
        let Some(allow_player_break) = parse_flag(fields[8]) else { return -1 };
        let Some(allow_player_place) = parse_flag(fields[9]) else { return -1 };
        let Some(allow_plugin_write) = parse_flag(fields[10]) else { return -1 };
        let Some(runtime_only) = parse_flag(fields[11]) else { return -1 };
        self.state.push(ExternalAction::RegisterEditRegion {
            id: id.to_string(),
            dimension: dimension.to_string(),
            min_x,
            max_x,
            min_y,
            max_y,
            min_z,
            max_z,
            allow_player_break,
            allow_player_place,
            allow_plugin_write,
            runtime_only,
        });
        0
    }
}

/// 实体控制服务：解析 SDK 查询字符串（版本 + 制表符分隔字段），转为宿主实体动作。
#[derive(Debug)]
struct EntityControlBridge {
    state: Arc<BridgeState>,
}

impl EntityControlBridge {
    fn handle_upsert(&self, _plugin_name: &str, query: &str) -> i32 {
        // SDK `entity_upsert` 12 字段 / `entity_upsert_with_events` 15 字段:
        // key dimension entity_type x y z yaw pitch display_name ai ai_params_json auto_jump
        // [main_hand_event off_hand_event attack_event]
        let fields: Vec<&str> = query.split('\t').collect();
        if fields.len() < 12 {
            return -1;
        }
        let key = fields[0].trim();
        let dimension = fields[1].trim();
        let entity_type = fields[2].trim();
        if key.is_empty() || dimension.is_empty() || entity_type.is_empty() {
            return -1;
        }
        let Ok(x) = fields[3].parse::<f64>() else { return -1 };
        let Ok(y) = fields[4].parse::<f64>() else { return -1 };
        let Ok(z) = fields[5].parse::<f64>() else { return -1 };
        let yaw = fields[6].parse::<f32>().unwrap_or(0.0);
        let pitch = fields[7].parse::<f32>().unwrap_or(0.0);
        let display_name = fields[8].trim().to_string();
        let event = |index: usize| {
            fields
                .get(index)
                .map(|value| value.trim().to_string())
                .unwrap_or_default()
        };
        self.state
            .track_entity(key, dimension, x, y, z, yaw, pitch);
        self.state.push(ExternalAction::EntityUpsert {
            key: key.to_string(),
            dimension: dimension.to_string(),
            entity_type: entity_type.to_string(),
            x,
            y,
            z,
            yaw,
            pitch,
            display_name,
            main_hand_event: event(12),
            off_hand_event: event(13),
            attack_event: event(14),
        });
        0
    }

    fn handle_move(&self, _plugin_name: &str, query: &str) -> i32 {
        // SDK `entity_move` 7 字段: key dimension x y z yaw pitch
        let fields: Vec<&str> = query.split('\t').collect();
        if fields.len() < 7 {
            return -1;
        }
        let key = fields[0].trim();
        let dimension = fields[1].trim();
        let Ok(x) = fields[2].parse::<f64>() else { return -1 };
        let Ok(y) = fields[3].parse::<f64>() else { return -1 };
        let Ok(z) = fields[4].parse::<f64>() else { return -1 };
        let yaw = fields[5].parse::<f32>().unwrap_or(0.0);
        let pitch = fields[6].parse::<f32>().unwrap_or(0.0);
        if !self
            .state
            .move_entity(key, dimension, x, y, z, yaw, pitch)
        {
            return -1;
        }
        self.state.push(ExternalAction::EntityMove {
            key: key.to_string(),
            dimension: dimension.to_string(),
            x,
            y,
            z,
            yaw,
            pitch,
        });
        0
    }

    fn handle_remove(&self, _plugin_name: &str, query: &str) -> i32 {
        let key = query.trim();
        if key.is_empty() || !self.state.untrack_entity(key) {
            return -1;
        }
        self.state.push(ExternalAction::EntityRemove {
            key: key.to_string(),
        });
        0
    }
}

impl EntityControlService for EntityControlBridge {
    fn upsert(&self, plugin_name: &str, query: &str) -> i32 {
        self.handle_upsert(plugin_name, query)
    }

    fn move_entity(&self, plugin_name: &str, query: &str) -> i32 {
        self.handle_move(plugin_name, query)
    }

    fn remove(&self, plugin_name: &str, query: &str) -> i32 {
        self.handle_remove(plugin_name, query)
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
pub fn test_pose() -> qexed_plugin_api::ExternalPose {
    qexed_plugin_api::ExternalPose {
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_edit_bridge_register_region_pushes_action() {
        let state = Arc::new(BridgeState::default());
        let bridge = WorldEditBridge {
            state: state.clone(),
        };
        // SDK bool_flag 输出 "1"/"0"
        let query = "arena\tqexed:tictactoe_game\t2048\t2063\t-60\t-40\t2032\t2047\t0\t0\t1\t1";
        assert_eq!(bridge.register_region(query), 0);
        assert_eq!(
            state.take_pending(),
            vec![ExternalAction::RegisterEditRegion {
                id: "arena".into(),
                dimension: "qexed:tictactoe_game".into(),
                min_x: 2048,
                max_x: 2063,
                min_y: -60,
                max_y: -40,
                min_z: 2032,
                max_z: 2047,
                allow_player_break: false,
                allow_player_place: false,
                allow_plugin_write: true,
                runtime_only: true,
            }]
        );
        // 兼容 "true"/"false" 布尔写法
        assert_eq!(
            bridge.register_region("lobby\tqexed:xiangqi_lobby\t0\t16\t-64\t64\t0\t16\ttrue\tfalse\ttrue\tfalse"),
            0
        );
        assert_eq!(
            state.take_pending(),
            vec![ExternalAction::RegisterEditRegion {
                id: "lobby".into(),
                dimension: "qexed:xiangqi_lobby".into(),
                min_x: 0,
                max_x: 16,
                min_y: -64,
                max_y: 64,
                min_z: 0,
                max_z: 16,
                allow_player_break: true,
                allow_player_place: false,
                allow_plugin_write: true,
                runtime_only: false,
            }]
        );
        // 非法字段不推送
        assert_eq!(
            bridge.register_region("bad\tqexed:arena\t10\t5\t0\t10\t0\t10\t1\t1\t1\t1"),
            -1
        );
        assert_eq!(
            bridge.register_region("bad\tqexed:arena\t0\t10\t0\t10\t0\t10\tmaybe\t1\t1\t1"),
            -1
        );
        assert!(state.take_pending().is_empty());
    }

    #[test]
    fn entity_control_bridge_parses_sdk_tab_fields_and_tracks_state() {
        let state = Arc::new(BridgeState::default());
        let bridge = EntityControlBridge {
            state: state.clone(),
        };
        let query = "chess_piece\tqexed:xiangqi\tminecraft:villager\t10.5\t64.0\t11.5\t90.0\t10.0\t棋手\tnone\t{}\t0\tmain_ev\toff_ev\tattack_ev";
        assert_eq!(bridge.upsert("chess", query), 0);
        let pending = state.take_pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(
            pending[0],
            ExternalAction::EntityUpsert {
                key: "chess_piece".into(),
                dimension: "qexed:xiangqi".into(),
                entity_type: "minecraft:villager".into(),
                x: 10.5,
                y: 64.0,
                z: 11.5,
                yaw: 90.0,
                pitch: 10.0,
                display_name: "棋手".into(),
                main_hand_event: "main_ev".into(),
                off_hand_event: "off_ev".into(),
                attack_event: "attack_ev".into(),
            }
        );
        assert_eq!(bridge.upsert("chess", "too\tshort"), -1);

        assert_eq!(
            bridge.move_entity("chess", "chess_piece\tqexed:xiangqi\t20.5\t65.0\t21.5\t180.0\t0.0"),
            0
        );
        assert_eq!(
            state.take_pending(),
            vec![ExternalAction::EntityMove {
                key: "chess_piece".into(),
                dimension: "qexed:xiangqi".into(),
                x: 20.5,
                y: 65.0,
                z: 21.5,
                yaw: 180.0,
                pitch: 0.0,
            }]
        );
        assert_eq!(bridge.move_entity("chess", "unknown\tqexed:xiangqi\t1\t2\t3\t0\t0"), -1);

        assert_eq!(bridge.remove("chess", "chess_piece"), 0);
        assert_eq!(
            state.take_pending(),
            vec![ExternalAction::EntityRemove {
                key: "chess_piece".into()
            }]
        );
        assert_eq!(bridge.remove("chess", "chess_piece"), -1);
    }

    #[test]
    fn bridge_state_pending_persists_across_batches() {
        let state = BridgeState::default();
        state.push(ExternalAction::SystemMessage("init".into()));
        state.push(ExternalAction::SetBlock {
            dimension: "minecraft:overworld".into(),
            x: 1,
            y: 64,
            z: 2,
            block: "minecraft:stone".into(),
        });
        let first = state.take_pending();
        assert_eq!(first.len(), 2);
        assert!(state.take_pending().is_empty());
        state.push(ExternalAction::OpenMenu("xiangqi_select".into()));
        assert_eq!(
            state.take_pending(),
            vec![ExternalAction::OpenMenu("xiangqi_select".into())]
        );
    }

    #[test]
    fn actions_from_maps_all_supported_player_actions() {
        let response = PluginCommandResponse {
            handled: true,
            actions: vec![
                PlayerAction::SystemMessage {
                    text: "hello".into(),
                    translate: String::new(),
                    with: Vec::new(),
                    overlay: false,
                },
                PlayerAction::Teleport {
                    dimension: "qexed:xiangqi".into(),
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    yaw: Some(90.0),
                    pitch: None,
                },
                PlayerAction::Transfer {
                    host: "127.0.0.1".into(),
                    port: 25566,
                    message: "go".into(),
                },
                PlayerAction::ProxyConnect {
                    server: "lobby".into(),
                    message: String::new(),
                },
                PlayerAction::OpenMenu {
                    menu: "xiangqi_select".into(),
                },
                PlayerAction::GiveItem {
                    item: "minecraft:paper".into(),
                    count: 3,
                    name: "Ticket".into(),
                    lore: vec!["L1".into()],
                    enchantments: Vec::new(),
                    plugin_enchantments: Vec::new(),
                },
                PlayerAction::ResetInventory {
                    restore_menu_items: false,
                },
                PlayerAction::SetPlayersVisible { visible: false },
                PlayerAction::Velocity {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    additive: true,
                },
                PlayerAction::DamagePlayer {
                    amount: 2.0,
                    uuid: String::new(),
                    username: String::new(),
                    kind: String::new(),
                    source_entity_id: 0,
                    source_x: 0.0,
                    source_y: 0.0,
                    source_z: 0.0,
                    knockback: 0.0,
                },
                PlayerAction::BossBar {
                    id: "timer".into(),
                    title: "Time".into(),
                    progress: 0.5,
                    color: "red".into(),
                    overlay: "progress".into(),
                },
                PlayerAction::RemoveBossBar { id: "timer".into() },
                PlayerAction::SpawnProjectile {
                    kind: String::new(),
                    configured_event: String::new(),
                    tag: String::new(),
                    dimension: String::new(),
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    velocity_x: 0.0,
                    velocity_y: 0.0,
                    velocity_z: 0.0,
                    source_entity_id: 0,
                    damage: 0.0,
                    knockback: 0.0,
                    gravity_per_tick: 0.0,
                    hit_radius: 0.0,
                    lifetime_ticks: 0,
                },
                PlayerAction::SendBedrockForm {
                    uuid: String::new(),
                    username: String::new(),
                    form_id: None,
                    plugin_form_id: String::new(),
                    form_type: String::new(),
                    json: "{}".into(),
                },
            ],
        };
        let mapped = actions_from(response);
        assert_eq!(mapped.len(), 13);
        assert_eq!(mapped[0], ExternalAction::SystemMessage("hello".into()));
        assert!(matches!(
            &mapped[1],
            ExternalAction::Teleport { dimension, x, .. }
                if dimension == "qexed:xiangqi" && *x == 1.0
        ));
        assert_eq!(
            mapped[2],
            ExternalAction::Transfer {
                host: "127.0.0.1".into(),
                port: 25566,
                message: "go".into(),
            }
        );
        assert_eq!(
            mapped[3],
            ExternalAction::ProxyConnect {
                server: "lobby".into(),
                message: String::new(),
            }
        );
        assert_eq!(mapped[4], ExternalAction::OpenMenu("xiangqi_select".into()));
        assert_eq!(
            mapped[5],
            ExternalAction::GiveItem {
                item: "minecraft:paper".into(),
                count: 3,
                name: "Ticket".into(),
                lore: vec!["L1".into()],
                enchantments: Vec::new(),
                custom_model_data: None,
                damage: None,
            }
        );
        assert_eq!(mapped[6], ExternalAction::ResetInventory);
        assert_eq!(mapped[7], ExternalAction::SetPlayersVisible { visible: false });
        assert_eq!(
            mapped[9],
            ExternalAction::DamagePlayer(2.0)
        );
        assert!(matches!(&mapped[10], ExternalAction::BossBar { id, .. } if id == "timer"));
        assert_eq!(mapped[11], ExternalAction::RemoveBossBar { id: "timer".into() });
        assert_eq!(
            mapped[12],
            ExternalAction::SendPluginMessage {
                channel: "floodgate:form".into(),
                data: b"{}".to_vec(),
                viewer: None,
            }
        );
    }

    #[test]
    fn send_bedrock_form_maps_to_floodgate_form_plugin_message() {
        let response = PluginCommandResponse {
            handled: true,
            actions: vec![PlayerAction::SendBedrockForm {
                uuid: "00000000-0000-0000-0000-000000000009".into(),
                username: "Steve".into(),
                form_id: Some(7),
                plugin_form_id: "shop".into(),
                form_type: "modal_form".into(),
                json: "{\"title\":\"Shop\"}".into(),
            }],
        };
        assert_eq!(
            actions_from(response),
            vec![ExternalAction::SendPluginMessage {
                channel: "floodgate:form".into(),
                data: b"{\"title\":\"Shop\"}".to_vec(),
                viewer: Some("00000000-0000-0000-0000-000000000009".into()),
            }]
        );
    }

    #[test]
    fn plugin_message_has_no_generic_v4_event() {
        let dir = tempfile::tempdir().unwrap();
        let manager = Arc::new(crate::plugins::PluginManager::from_dir(dir.path()));
        let host = V4BridgeHost::new(manager);
        let actions = host.dispatch_batch(vec![
            ExternalEvent::PluginMessage {
                player: test_player(),
                channel: "floodgate:netease".into(),
                data: b"msgpack".to_vec(),
            },
            ExternalEvent::PluginMessage {
                player: test_player(),
                channel: "floodgate:form".into(),
                data: br#"{"form_id":7,"plugin_form_id":"shop","response":"0"}"#.to_vec(),
            },
        ]);
        // v4 PluginEvent 无通用 custom_payload 事件；floodgate:form 响应只 emit 到插件，不产生宿主动作。
        assert!(actions.is_empty());
    }

    #[test]
    fn player_attack_dispatches_full_query_and_returns_attack_result() {
        let dir = tempfile::tempdir().unwrap();
        let manager = Arc::new(crate::plugins::PluginManager::from_dir(dir.path()));
        let player = test_player();
        let target_uuid = [0xAB; 16];
        let event = ExternalEvent::PlayerAttack {
            player: player.clone(),
            target: "minecraft:villager".into(),
            target_entity_id: 0x4000_0007,
            target_uuid,
            target_player: None,
            weapon_item: "minecraft:diamond_sword".into(),
            weapon_count: 1,
            damage: 7.0,
            knockback: 0.4,
            fire_ticks: 40,
        };
        let batch = EventBatch {
            events: vec![event.clone()],
        };
        let bytes = dispatch_bytes(&manager, &batch.to_json()).unwrap();
        let actions = ActionBatch::from_json(&bytes).unwrap().actions;
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0],
            ExternalAction::EntityAttackResult {
                entity_id: 0x4000_0007,
                cancel: false,
                damage: None,
                knockback: None,
                fire_ticks: None,
            }
        );
        // 旧 JSON（仅 player/target）也兼容并回传 entity_id=0 的默认结果。
        let legacy = r#"{"events":[{"PlayerAttack":{"player":{
            "uuid":"00000000-0000-0000-0000-000000000001","username":"Steve",
            "entity_id":1,"dimension":"minecraft:overworld","language":"zh-CN",
            "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
            "on_ground":true},"target":"minecraft:zombie"}}]}"#;
        let legacy_actions = ActionBatch::from_json(
            &dispatch_bytes(&manager, legacy.as_bytes()).unwrap(),
        )
        .unwrap()
        .actions;
        assert_eq!(legacy_actions.len(), 1);
        assert_eq!(
            legacy_actions[0],
            ExternalAction::EntityAttackResult {
                entity_id: 0,
                cancel: false,
                damage: None,
                knockback: None,
                fire_ticks: None,
            }
        );
    }

    #[test]
    fn mining_speed_and_block_drops_dispatch_default_without_plugins() {
        let dir = tempfile::tempdir().unwrap();
        let manager = Arc::new(crate::plugins::PluginManager::from_dir(dir.path()));
        let player = test_player();
        let batch = EventBatch {
            events: vec![
                ExternalEvent::MiningSpeed {
                    player: player.clone(),
                    dimension: "minecraft:overworld".into(),
                    x: 1,
                    y: 64,
                    z: 2,
                    block_state: 1,
                    block_name: "minecraft:stone".into(),
                    tool_item: "minecraft:diamond_pickaxe".into(),
                    tool_count: 1,
                    tool_item_id: Some(777),
                    hardness: 1.5,
                    speed: 1.0,
                },
                ExternalEvent::BlockDrops {
                    player: player.clone(),
                    dimension: "minecraft:overworld".into(),
                    x: 1,
                    y: 64,
                    z: 2,
                    block_state: 1,
                    block_name: "minecraft:stone".into(),
                    tool_item: "minecraft:diamond_pickaxe".into(),
                    tool_count: 1,
                    tool_item_id: Some(777),
                    default_item: "minecraft:cobblestone".into(),
                    default_item_id: Some(12),
                },
            ],
        };
        let actions = ActionBatch::from_json(&dispatch_bytes(&manager, &batch.to_json()).unwrap())
            .unwrap()
            .actions;
        // 无插件时 MiningSpeed 返回原速，BlockDrops 无响应（宿主回退内置掉落）。
        assert_eq!(
            actions,
            vec![ExternalAction::MiningSpeedResult { speed: 1.0 }]
        );

        // 仅含必填字段的旧 JSON 同样解析并保持默认结果。
        let legacy = r#"{"events":[
            {"MiningSpeed":{"player":{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Steve",
                "entity_id":1,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
                "on_ground":true},"x":1,"y":64,"z":2,"block_state":1,"block_name":"minecraft:stone"}},
            {"BlockDrops":{"player":{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Steve",
                "entity_id":1,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":8.5,"y":64.0,"z":8.5,"yaw":0.0,"pitch":0.0,
                "on_ground":true},"x":1,"y":64,"z":2,"block_state":1,"block_name":"minecraft:stone"}}
        ]}"#;
        let legacy_actions = ActionBatch::from_json(
            &dispatch_bytes(&manager, legacy.as_bytes()).unwrap(),
        )
        .unwrap()
        .actions;
        assert_eq!(
            legacy_actions,
            vec![ExternalAction::MiningSpeedResult { speed: 1.0 }]
        );
    }
}
