//! `entity_level`：实体/玩家等级读写、override、命令与 `qexed:entity_meta` 推送。

use std::collections::BTreeMap;

use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer};

use crate::config::Config;
use crate::kv::{kv_int, kv_opt};
use crate::runtime::{LevelChange, Runtime, Target, parse_command};

pub const META_CHANNEL: &str = "qexed:entity_meta";
pub const META_KEY: &str = "entity_level";

#[derive(Debug, Clone, Default)]
pub struct EntityLevelState {
    /// 内存等级缓存（Java `levels: ConcurrentHashMap<UUID,Integer>`）。
    pub levels: BTreeMap<String, i32>,
    /// 玩家持久化等级的进程内镜像（对应 Java 玩家 PDC `entity_level:entity_level`）。
    pub persisted: BTreeMap<String, i32>,
}

fn sanitize_id(id: &str) -> String {
    id.replace(['|', '\n', '\r'], "_")
}

pub fn meta_payload(id: &str, level: i32) -> Vec<u8> {
    format!("{}|{}||false", sanitize_id(id), level).into_bytes()
}

impl EntityLevelState {
    /// 对齐 Java `EntityLevelAPI.getLevel`：内存 → 玩家 PDC → override/默认。
    pub fn get_level(&mut self, config: &Config, target: &Target) -> i32 {
        if let Some(level) = self.levels.get(&target.id) {
            return *level;
        }
        if target.is_player
            && config.entity_level.persist_players
            && let Some(stored) = self.persisted.get(&target.id).copied()
            && stored > 0
        {
            self.levels.insert(target.id.clone(), stored);
            return stored;
        }
        config.entity_level.override_for(&target.entity_type)
    }

    #[must_use]
    pub fn has_level(&self, id: &str) -> bool {
        self.levels.contains_key(id)
    }

    /// 对齐 Java `EntityLevelAPI.setLevel`：`level <= 0` 视为默认等级，等级不变则无动作。
    pub fn set_level(
        &mut self,
        config: &Config,
        target: &Target,
        level: i32,
        actions: &mut Vec<ExternalAction>,
    ) -> Option<LevelChange> {
        let nv = if level <= 0 {
            config.entity_level.default_level.max(1)
        } else {
            level
        };
        let old = self.get_level(config, target);
        if old == nv {
            return None;
        }
        self.levels.insert(target.id.clone(), nv);
        if target.is_player && config.entity_level.persist_players {
            self.persisted.insert(target.id.clone(), nv);
            actions.push(ExternalAction::SetPlayerMeta {
                player_uuid: target.id.clone(),
                namespace: config.entity_level.meta_namespace.clone(),
                key: META_KEY.into(),
                value: kv_opt(kv_int(i64::from(nv))),
            });
        } else if !target.is_player {
            actions.push(ExternalAction::SetEntityMeta {
                entity_uuid: target.id.clone(),
                namespace: config.entity_level.meta_namespace.clone(),
                key: META_KEY.into(),
                value: kv_opt(kv_int(i64::from(nv))),
            });
        }
        actions.push(ExternalAction::SendPluginMessage {
            channel: META_CHANNEL.into(),
            data: meta_payload(&target.id, nv),
            viewer: None,
        });
        Some(LevelChange {
            id: target.id.clone(),
            old_level: old,
            new_level: nv,
            is_player: target.is_player,
        })
    }

    pub fn add_level(
        &mut self,
        config: &Config,
        target: &Target,
        delta: i32,
        actions: &mut Vec<ExternalAction>,
    ) -> Option<LevelChange> {
        let nv = (self.get_level(config, target) + delta).max(1);
        self.set_level(config, target, nv, actions)
    }

    /// 对齐 Java `clearLevel`：清内存和玩家 PDC，但不触发事件/不推 meta。
    pub fn clear_level(&mut self, config: &Config, target: &Target, actions: &mut Vec<ExternalAction>) {
        self.levels.remove(&target.id);
        if target.is_player {
            self.persisted.remove(&target.id);
            actions.push(ExternalAction::SetPlayerMeta {
                player_uuid: target.id.clone(),
                namespace: config.entity_level.meta_namespace.clone(),
                key: META_KEY.into(),
                value: None,
            });
        } else {
            actions.push(ExternalAction::SetEntityMeta {
                entity_uuid: target.id.clone(),
                namespace: config.entity_level.meta_namespace.clone(),
                key: META_KEY.into(),
                value: None,
            });
        }
    }

    pub fn forget(&mut self, id: &str) {
        // 对齐 Java：死亡/退出只清内存，玩家 PDC 保留。
        self.levels.remove(id);
    }

    /// 对应 Java `EntitySpawnEvent`/`setLevel` 的 `pushMeta`（向所有在线玩家广播）。
    pub fn push_meta(
        &mut self,
        config: &Config,
        target: &Target,
        actions: &mut Vec<ExternalAction>,
    ) {
        let level = self.get_level(config, target);
        if target.is_player && config.entity_level.persist_players {
            actions.push(ExternalAction::SetPlayerMeta {
                player_uuid: target.id.clone(),
                namespace: config.entity_level.meta_namespace.clone(),
                key: META_KEY.into(),
                value: kv_opt(kv_int(i64::from(level))),
            });
        }
        actions.push(ExternalAction::SendPluginMessage {
            channel: META_CHANNEL.into(),
            data: meta_payload(&target.id, level),
            viewer: None,
        });
    }
}

pub fn handle(runtime: &mut Runtime, event: &ExternalEvent, actions: &mut Vec<ExternalAction>) {
    match event {
        ExternalEvent::PlayerJoin { player } => {
            runtime.online.insert(player.uuid.clone(), player.clone());
            let target = Target::from_player(player);
            runtime.entity_level.push_meta(&runtime.config, &target, actions);
        }
        ExternalEvent::PlayerLeave { player } => {
            runtime.online.remove(&player.uuid);
            runtime.last_target.remove(&player.uuid);
            runtime.entity_level.forget(&player.uuid);
        }
        ExternalEvent::PlayerDeath { player, .. } => {
            // 对齐 Java EntityDeathEvent：清内存、不清玩家 PDC。
            runtime.entity_level.forget(&player.uuid);
        }
        ExternalEvent::BlockBreak { player, .. } => {
            // r1 无 EntitySpawnEvent；破坏方块事件作为等级 meta 的自愈联动点。
            let target = Target::from_player(player);
            runtime.entity_level.push_meta(&runtime.config, &target, actions);
        }
        ExternalEvent::NpcInteract {
            player,
            key,
            dimension,
            x,
            y,
            z,
            yaw,
            pitch,
            ..
        } => {
            let target = Target {
                id: key.clone(),
                is_player: false,
                entity_type: "minecraft:zombie".into(),
                dimension: dimension.clone(),
                x: *x,
                y: *y,
                z: *z,
                yaw: *yaw,
                pitch: *pitch,
                display_name: String::new(),
            };
            runtime.remember_target(&player.uuid, target.clone());
            runtime.entity_level.push_meta(&runtime.config, &target, actions);
        }
        ExternalEvent::PlayerAttack {
            player,
            target,
            target_uuid,
            target_entity_id,
            ..
        } => {
            let id = if target_uuid.iter().any(|b| *b != 0) {
                let bytes = *target_uuid;
                format!(
                    "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
                    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
                    u16::from_be_bytes([bytes[4], bytes[5]]),
                    u16::from_be_bytes([bytes[6], bytes[7]]),
                    u16::from_be_bytes([bytes[8], bytes[9]]),
                    u64::from_be_bytes([
                        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15], 0, 0
                    ]) >> 16
                )
            } else if *target_entity_id != 0 {
                format!("eid:{target_entity_id}")
            } else {
                target.clone()
            };
            let pos = runtime
                .known_entities
                .get(&id)
                .map(|t| (t.x, t.y, t.z, t.dimension.clone()))
                .unwrap_or((player.x, player.y, player.z, player.dimension.clone()));
            let snapshot = Target {
                id: id.clone(),
                is_player: false,
                entity_type: target.clone(),
                dimension: pos.3,
                x: pos.0,
                y: pos.1,
                z: pos.2,
                yaw: 0.0,
                pitch: 0.0,
                display_name: String::new(),
            };
            runtime.remember_target(&player.uuid, snapshot.clone());
            runtime.entity_level.push_meta(&runtime.config, &snapshot, actions);
        }
        ExternalEvent::Command { player, command } => {
            let (name, args) = parse_command(command);
            if !matches!(name.as_str(), "entitylevel" | "elevel" | "lv") {
                return;
            }
            handle_command(runtime, player, &args, actions);
        }
        _ => {}
    }
}

fn handle_command(
    runtime: &mut Runtime,
    player: &ExternalPlayer,
    args: &[String],
    actions: &mut Vec<ExternalAction>,
) {
    let Some(sub) = args.first().map(|s| s.to_ascii_lowercase()) else {
        actions.push(ExternalAction::SystemMessage(
            "§6[Level] §f/entitylevel get|set <等级>|add <数量>|reload  （默认作用于最近的生物）".into(),
        ));
        return;
    };
    if sub == "reload" {
        // /entitylevel reload 任意发送者可用；只重读本模块配置。
        let fresh = Config::load(&Config::qexed_root()).entity_level;
        runtime.config.entity_level = fresh;
        actions.push(ExternalAction::SystemMessage(format!(
            "§6[Level] §f已重载，default={}",
            runtime.config.entity_level.default_level
        )));
        return;
    }
    if !runtime.config.permissions.can_admin(player) {
        actions.push(ExternalAction::SystemMessage("§c你没有权限".into()));
        return;
    }
    let explicit = args.get(2).map(String::as_str);
    let target = runtime.target_for_command(player, explicit);
    let label = if target.is_player {
        player.username.clone()
    } else {
        target.label().to_string()
    };
    match sub.as_str() {
        "get" => {
            let level = runtime.entity_level.get_level(&runtime.config, &target);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Level] §f{label} = {level}"
            )));
        }
        "set" => {
            let Some(value) = args.get(1).and_then(|s| s.trim().parse::<i32>().ok()) else {
                actions.push(ExternalAction::SystemMessage("§c用法: /entitylevel set <等级>".into()));
                return;
            };
            if let Some(change) =
                runtime
                    .entity_level
                    .set_level(&runtime.config, &target, value, actions)
            {
                runtime.pending_level_changes.push(change);
            }
            let level = runtime.entity_level.get_level(&runtime.config, &target);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Level] §f{label} -> {level}"
            )));
        }
        "add" => {
            let Some(delta) = args.get(1).and_then(|s| s.trim().parse::<i32>().ok()) else {
                actions.push(ExternalAction::SystemMessage("§c用法: /entitylevel add <数量>".into()));
                return;
            };
            if let Some(change) =
                runtime
                    .entity_level
                    .add_level(&runtime.config, &target, delta, actions)
            {
                runtime.pending_level_changes.push(change);
            }
            let level = runtime.entity_level.get_level(&runtime.config, &target);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Level] §f{label} -> {level}"
            )));
        }
        _ => actions.push(ExternalAction::SystemMessage("§c未知子命令".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, META_NAMESPACE_LEVEL};
    use crate::runtime::Runtime;
    use qexed_plugin_api::ExternalPlayer;

    fn player() -> ExternalPlayer {
        ExternalPlayer {
            uuid: "00000000-0000-0000-0000-000000000001".into(),
            username: "Alice".into(),
            entity_id: 7,
            dimension: "minecraft:overworld".into(),
            language: "zh-CN".into(),
            game_mode: 0,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }

    #[test]
    fn override_prefers_namespaced_then_simple_then_default() {
        let mut cfg = Config::default_rpg1();
        cfg.entity_level.default_level = 0; // 夹到 1
        cfg.entity_level.overrides.insert("minecraft:zombie".into(), 5);
        cfg.entity_level.overrides.insert("skeleton".into(), 3);
        assert_eq!(cfg.entity_level.default_level, 0);
        let mut state = EntityLevelState::default();
        assert_eq!(state.get_level(&cfg, &Target::from_player(&player())), 1);
        assert_eq!(
            state.get_level(
                &cfg,
                &Target {
                    id: "m1".into(),
                    is_player: false,
                    entity_type: "minecraft:zombie".into(),
                    ..Target::from_player(&player())
                }
            ),
            5
        );
        assert_eq!(
            state.get_level(
                &cfg,
                &Target {
                    id: "m2".into(),
                    is_player: false,
                    entity_type: "minecraft:skeleton".into(),
                    ..Target::from_player(&player())
                }
            ),
            3
        );
    }

    #[test]
    fn set_add_clear_and_meta_actions() {
        let mut runtime = Runtime::default();
        let target = Target::from_player(&player());
        let mut actions = Vec::new();
        let change = runtime
            .entity_level
            .set_level(&runtime.config, &target, 7, &mut actions)
            .unwrap();
        assert_eq!((change.old_level, change.new_level), (1, 7));
        assert_eq!(
            actions,
            vec![
                ExternalAction::SetPlayerMeta {
                    player_uuid: target.id.clone(),
                    namespace: META_NAMESPACE_LEVEL.into(),
                    key: META_KEY.into(),
                    value: kv_opt(kv_int(7)),
                },
                ExternalAction::SendPluginMessage {
                    channel: META_CHANNEL.into(),
                    data: b"00000000-0000-0000-0000-000000000001|7||false".to_vec(),
                    viewer: None,
                }
            ]
        );
        actions.clear();
        assert!(runtime.entity_level.add_level(&runtime.config, &target, 3, &mut actions).is_some());
        assert_eq!(runtime.entity_level.get_level(&runtime.config, &target), 10);
        actions.clear();
        runtime.entity_level.clear_level(&runtime.config, &target, &mut actions);
        assert!(!runtime.entity_level.has_level(&target.id));
        assert_eq!(runtime.entity_level.get_level(&runtime.config, &target), 1);
        assert_eq!(actions.len(), 1);
    }

    #[test]
    fn commands_and_permission_check() {
        let mut runtime = Runtime::default();
        runtime.config.permissions.admins = vec!["Alice".into()];
        let mut actions = Vec::new();
        handle(
            &mut runtime,
            &ExternalEvent::Command {
                player: player(),
                command: "/entitylevel set 12".into(),
            },
            &mut actions,
        );
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SystemMessage(s) if s.contains("-> 12"))));
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SendPluginMessage { channel, .. } if channel == META_CHANNEL)));

        actions.clear();
        let mut bob = player();
        bob.username = "Bob".into();
        bob.uuid = "00000000-0000-0000-0000-000000000002".into();
        handle(
            &mut runtime,
            &ExternalEvent::Command {
                player: bob.clone(),
                command: "/entitylevel add 5".into(),
            },
            &mut actions,
        );
        assert_eq!(actions, vec![ExternalAction::SystemMessage("§c你没有权限".into())]);

        actions.clear();
        handle(
            &mut runtime,
            &ExternalEvent::Command {
                player: bob,
                command: "/entitylevel reload".into(),
            },
            &mut actions,
        );
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SystemMessage(s) if s.contains("已重载"))));
    }
}
