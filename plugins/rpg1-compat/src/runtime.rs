//! 五模块共享运行时与 `EventBatch -> ActionBatch` 总派发。
//!
//! 所有状态均为进程内内存；宿主仅通过 `qexed_plugin_api::bridge` 的中性事件/动作通信，
//! 进程崩溃/重启不污染宿主存档。

use std::collections::BTreeMap;

use qexed_plugin_api::{ActionBatch, EventBatch, ExternalEvent, ExternalPlayer};

use crate::config::{CONFIG_SUBDIR, Config};
use crate::entity_level;
use crate::entity_model;
use crate::hudinfo;
use crate::level_stats;
use crate::nameplate;

#[derive(Debug, Clone)]
pub struct Target {
    pub id: String,
    pub is_player: bool,
    pub entity_type: String,
    pub dimension: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub display_name: String,
}

impl Target {
    #[must_use]
    pub fn from_player(p: &ExternalPlayer) -> Self {
        Self {
            id: p.uuid.clone(),
            is_player: true,
            entity_type: "minecraft:player".into(),
            dimension: p.dimension.clone(),
            x: p.x,
            y: p.y,
            z: p.z,
            yaw: p.yaw,
            pitch: p.pitch,
            display_name: p.username.clone(),
        }
    }
    #[must_use]
    pub fn label(&self) -> &str {
        if self.display_name.is_empty() {
            &self.id
        } else {
            &self.display_name
        }
    }
}

#[derive(Debug, Clone)]
pub struct LevelChange {
    pub id: String,
    pub old_level: i32,
    pub new_level: i32,
    pub is_player: bool,
}

#[derive(Debug, Clone, Default)]
pub struct EntityAttrs {
    pub max_health: f32,
    pub health: f32,
    pub attack_damage: f32,
    pub armor: f32,
}

pub struct Runtime {
    pub config: Config,
    pub tick: u64,
    pub last_periodic_tick: Option<u64>,
    pub online: BTreeMap<String, ExternalPlayer>,
    pub known_entities: BTreeMap<String, Target>,
    pub last_target: BTreeMap<String, String>,
    pub pending_level_changes: Vec<LevelChange>,
    pub entity_level: entity_level::EntityLevelState,
    pub entity_model: entity_model::EntityModelState,
    pub hudinfo: hudinfo::HudInfoState,
    pub level_stats: level_stats::LevelStatsState,
    pub nameplate: nameplate::NameplateState,
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new(Config::default_rpg1())
    }
}

impl Runtime {
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self {
            config,
            tick: 0,
            last_periodic_tick: None,
            online: BTreeMap::new(),
            known_entities: BTreeMap::new(),
            last_target: BTreeMap::new(),
            pending_level_changes: Vec::new(),
            entity_level: entity_level::EntityLevelState::default(),
            entity_model: entity_model::EntityModelState::default(),
            hudinfo: hudinfo::HudInfoState::default(),
            level_stats: level_stats::LevelStatsState::default(),
            nameplate: nameplate::NameplateState::default(),
        }
    }

    /// 从 `<QEXED_ROOT>/plugins/rpg1-compat/config/` 加载配置并重建运行时。
    #[must_use]
    pub fn from_env() -> Self {
        Self::new(Config::load(&Config::qexed_root()))
    }

    pub fn reload(&mut self) {
        self.config = Config::load(&Config::qexed_root());
        self.entity_model.rebuild_names(&self.config);
        self.hudinfo.reload();
        self.level_stats.clear_caches();
    }

    pub fn remember_target(&mut self, player_uuid: &str, target: Target) {
        if !target.is_player {
            self.known_entities.insert(target.id.clone(), target.clone());
            self.last_target
                .insert(player_uuid.to_string(), target.id.clone());
        }
    }

    /// 命令目标选择：原版按附近最近 LivingEntity；进程插件无世界实体查询，
    /// 退化为「最近一次攻击/交互的受管实体」→「命令玩家自身」，并支持显式 id 参数。
    #[must_use]
    pub fn target_for_command(&self, player: &ExternalPlayer, explicit: Option<&str>) -> Target {
        if let Some(id) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(target) = self.known_entities.get(id) {
                return target.clone();
            }
            if let Some(online) = self.online.get(id) {
                return Target::from_player(online);
            }
            if let Some(online) = self.online.values().find(|p| {
                p.username.eq_ignore_ascii_case(id) || p.uuid.eq_ignore_ascii_case(id)
            }) {
                return Target::from_player(online);
            }
            return Target {
                id: id.to_string(),
                is_player: false,
                entity_type: "minecraft:zombie".into(),
                dimension: player.dimension.clone(),
                x: player.x,
                y: player.y,
                z: player.z,
                yaw: player.yaw,
                pitch: player.pitch,
                display_name: id.to_string(),
            };
        }
        if let Some(id) = self.last_target.get(&player.uuid)
            && let Some(target) = self.known_entities.get(id)
        {
            return target.clone();
        }
        Target::from_player(player)
    }

    #[must_use]
    pub fn config_dir_hint(&self) -> String {
        format!("{CONFIG_SUBDIR}/<module>/config.yml")
    }
}

/// 单批次总入口：按模块顺序处理，使等级变化在同一批次内传播到属性/名牌模块。
pub fn dispatch(runtime: &mut Runtime, batch: &EventBatch) -> ActionBatch {
    let mut actions = Vec::new();
    for event in &batch.events {
        runtime.pending_level_changes.clear();
        if let ExternalEvent::PlayerTick { tick, player } = event {
            runtime.tick = *tick;
            runtime.online.insert(player.uuid.clone(), player.clone());
        }
        entity_level::handle(runtime, event, &mut actions);
        entity_model::handle(runtime, event, &mut actions);
        hudinfo::handle(runtime, event, &mut actions);
        level_stats::handle(runtime, event, &mut actions);
        nameplate::handle(runtime, event, &mut actions);
    }
    runtime.pending_level_changes.clear();
    ActionBatch { actions }
}

/// 便捷入口：直接解析 `EventBatch` JSON 帧并返回 `ActionBatch` JSON 字节。
pub fn dispatch_bytes(runtime: &mut Runtime, payload: &[u8]) -> Result<Vec<u8>, String> {
    let batch = EventBatch::from_json(payload)?;
    Ok(dispatch(runtime, &batch).to_json())
}

/// 解析 `/<cmd> ...` 为小写命令名与参数列表（支持前导 `/`）。
pub fn parse_command(command: &str) -> (String, Vec<String>) {
    let trimmed = command.trim().trim_start_matches('/');
    let mut parts = trimmed.split_whitespace();
    let name = parts.next().unwrap_or("").to_ascii_lowercase();
    let args: Vec<String> = parts.map(str::to_string).collect();
    (name, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_command_handles_slash_and_case() {
        assert_eq!(
            parse_command("/ENTITYLEVEL Set 5"),
            ("entitylevel".into(), vec!["Set".into(), "5".into()])
        );
        assert_eq!(parse_command("  "), (String::new(), Vec::new()));
    }
}
