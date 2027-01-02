//! 大厅运行期状态：服务器状态聚合、在线玩家快照、周期刷新时间戳与动作队列。

use std::collections::BTreeMap;

use qexed_plugin_api::{ExternalAction, ExternalPlayer};

use crate::config::{LobbyConfig, ServerStatus};

/// 运行期玩家快照（仅保存 HUD/保护所需字段）。
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSnapshot {
    pub uuid: String,
    pub username: String,
    pub dimension: String,
    pub language: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl From<&ExternalPlayer> for PlayerSnapshot {
    fn from(player: &ExternalPlayer) -> Self {
        Self {
            uuid: player.uuid.clone(),
            username: player.username.clone(),
            dimension: player.dimension.clone(),
            language: player.language.clone(),
            x: player.x,
            y: player.y,
            z: player.z,
        }
    }
}

/// 服务器状态聚合快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub online_servers: usize,
    pub total_servers: usize,
    pub summary: String,
    pub labels: Vec<String>,
}

/// 插件实例状态（`qexed_native_tick` 与 `qexed_native_call` 共享）。
#[derive(Debug)]
pub struct LobbyState {
    pub config: LobbyConfig,
    pub config_raw: Vec<u8>,
    pub config_loaded: bool,
    /// 运行期状态覆盖（来自 `status_channel` 或 E5 后的代理透传）。
    pub status_overrides: BTreeMap<String, ServerStatus>,
    pub snapshot: StatusSnapshot,
    pub players: BTreeMap<String, PlayerSnapshot>,
    /// `qexed_native_tick` 产生的按玩家定向动作，在下一次该玩家的 `dispatch` 中刷出。
    pub pending: BTreeMap<String, Vec<ExternalAction>>,
    /// 与玩家无关的动作（如 `RegisterEditRegion` / `EntityUpsert`），只刷出一次。
    pub broadcast_pending: Vec<ExternalAction>,
    pub now_ms: u64,
    pub last_status_ms: u64,
    pub last_config_poll_ms: u64,
    pub last_boss_ms: u64,
    pub last_announce_ms: u64,
    pub announcement_cursor: usize,
    pub boss_dirty: bool,
    pub regions_dirty: bool,
    pub npc_dirty: bool,
    pub ticks: u64,
    pub reloads: u32,
    pub enabled: bool,
}

impl Default for LobbyState {
    fn default() -> Self {
        let config = LobbyConfig::default();
        let snapshot = Self::compute_snapshot(&config, &BTreeMap::new());
        Self {
            config,
            config_raw: Vec::new(),
            config_loaded: false,
            status_overrides: BTreeMap::new(),
            snapshot,
            players: BTreeMap::new(),
            pending: BTreeMap::new(),
            broadcast_pending: Vec::new(),
            now_ms: 0,
            last_status_ms: 0,
            last_config_poll_ms: 0,
            last_boss_ms: 0,
            last_announce_ms: 0,
            announcement_cursor: 0,
            boss_dirty: false,
            regions_dirty: false,
            npc_dirty: false,
            ticks: 0,
            reloads: 0,
            enabled: true,
        }
    }
}

impl LobbyState {
    /// 由配置基线与运行期覆盖计算聚合快照。
    #[must_use]
    pub fn compute_snapshot(
        config: &LobbyConfig,
        overrides: &BTreeMap<String, ServerStatus>,
    ) -> StatusSnapshot {
        let entries = config.server_entries();
        let mut online_servers = 0usize;
        let mut labels = Vec::with_capacity(entries.len());
        for entry in entries {
            let status = overrides.get(&entry.id).copied().unwrap_or(entry.status);
            if status == ServerStatus::Online {
                online_servers += 1;
            }
            let label = format!("{} ({})：{}", entry.display_name, entry.id, status.label());
            labels.push(label);
        }
        let summary = if entries.is_empty() {
            "未配置后端".to_string()
        } else {
            entries
                .iter()
                .map(|entry| {
                    let status = overrides.get(&entry.id).copied().unwrap_or(entry.status);
                    format!("{}({})", entry.id, status.label())
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        StatusSnapshot {
            online_servers,
            total_servers: entries.len(),
            summary,
            labels,
        }
    }

    /// 重新聚合状态并标记 HUD 需要刷新。
    pub fn refresh_snapshot(&mut self) {
        self.snapshot = Self::compute_snapshot(&self.config, &self.status_overrides);
        self.last_status_ms = self.now_ms;
        self.boss_dirty = true;
    }

    /// 替换配置并标记保护区域/NPC/HUD 需要重建。
    pub fn apply_config(&mut self, config: LobbyConfig, raw: Vec<u8>) {
        self.config = config;
        self.config_raw = raw;
        self.config_loaded = true;
        self.reloads = self.reloads.saturating_add(1);
        self.status_overrides.clear();
        self.snapshot = Self::compute_snapshot(&self.config, &self.status_overrides);
        self.enabled = self.config.enable;
        self.regions_dirty = true;
        self.npc_dirty = true;
        self.boss_dirty = true;
        self.last_status_ms = self.now_ms;
        self.last_boss_ms = 0;
        self.last_announce_ms = 0;
    }

    /// 记录玩家快照。
    pub fn upsert_player(&mut self, player: &ExternalPlayer) {
        let uuid = player.uuid.clone();
        self.players.insert(uuid, PlayerSnapshot::from(player));
    }

    /// 移除玩家及其待发动作。
    pub fn remove_player(&mut self, uuid: &str) {
        self.players.remove(uuid);
        self.pending.remove(uuid);
    }

    /// 取该玩家的待发动作（清空队列）。
    pub fn take_player_pending(&mut self, uuid: &str) -> Vec<ExternalAction> {
        self.pending.remove(uuid).unwrap_or_default()
    }

    /// 取全局广播动作（清空队列）。
    pub fn take_broadcast_pending(&mut self) -> Vec<ExternalAction> {
        std::mem::take(&mut self.broadcast_pending)
    }

    /// 为指定玩家排队一个动作。
    pub fn queue_player(&mut self, uuid: &str, action: ExternalAction) {
        self.pending.entry(uuid.to_string()).or_default().push(action);
    }

    /// 卸载清理：清空所有运行期状态，保留配置以免误报。
    pub fn clear_runtime(&mut self) {
        self.players.clear();
        self.pending.clear();
        self.broadcast_pending.clear();
        self.status_overrides.clear();
        self.snapshot = Self::compute_snapshot(&self.config, &self.status_overrides);
        self.boss_dirty = false;
        self.regions_dirty = false;
        self.npc_dirty = false;
        self.enabled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ServerEntry, ServerStatus};

    #[test]
    fn snapshot_counts_online_and_builds_labels() {
        let mut config = LobbyConfig::default();
        config.servers.list.push(ServerEntry {
            id: "survival".into(),
            display_name: "生存".into(),
            status: ServerStatus::Online,
            aliases: vec!["smp".into()],
            allowed: true,
        });
        config.servers.list.push(ServerEntry {
            id: "creative".into(),
            display_name: "创造".into(),
            status: ServerStatus::Offline,
            aliases: vec![],
            allowed: true,
        });
        let mut overrides = BTreeMap::new();
        overrides.insert("creative".into(), ServerStatus::Online);
        let snapshot = LobbyState::compute_snapshot(&config, &overrides);
        assert_eq!(snapshot.online_servers, 2);
        assert_eq!(snapshot.total_servers, 2);
        assert_eq!(snapshot.labels.len(), 2);
        assert!(snapshot.summary.contains("survival(在线)"));
    }

    #[test]
    fn pending_actions_are_isolated_per_player() {
        let mut state = LobbyState::default();
        state.queue_player("a", ExternalAction::SetActionBar { text: "A".into() });
        state.queue_player("b", ExternalAction::SetActionBar { text: "B".into() });
        assert_eq!(state.take_player_pending("a").len(), 1);
        assert_eq!(state.take_player_pending("a").len(), 0);
        assert_eq!(state.take_player_pending("b").len(), 1);
    }
}
