//! 权限门与聊天限流的运行期状态（两个配置、玩家权限快照与聊天滑动窗口）。

use std::collections::BTreeMap;

use qexed_plugin_api::ExternalPlayer;

use crate::chat::RateWindow;
use crate::config::{ChatConfig, PermissionsConfig, PlaceholderConfig};
use crate::permissions::ResolvedPermissions;
use crate::placeholders::PlaceholderContext;

/// 单个玩家的运行期记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerRecord {
    pub uuid: String,
    pub username: String,
    pub permissions: ResolvedPermissions,
    pub chat_window: RateWindow,
}

/// 插件实例状态（`qexed_native_tick` 与 `qexed_native_call` 共享）。
#[derive(Debug)]
pub struct AclState {
    pub permissions_config: PermissionsConfig,
    pub permissions_raw: Vec<u8>,
    pub chat_config: ChatConfig,
    pub chat_raw: Vec<u8>,
    pub config_loaded: bool,
    /// 合并后的静态占位符配置（permissions 先、chat 覆盖）。
    pub placeholder_static: PlaceholderConfig,
    pub players: BTreeMap<String, PlayerRecord>,
    pub now_ms: u64,
    pub ticks: u64,
    pub last_config_poll_ms: u64,
    pub reloads: u32,
    pub enabled: bool,
}

impl Default for AclState {
    fn default() -> Self {
        Self {
            permissions_config: PermissionsConfig::default(),
            permissions_raw: Vec::new(),
            chat_config: ChatConfig::default(),
            chat_raw: Vec::new(),
            config_loaded: false,
            placeholder_static: PlaceholderConfig::default(),
            players: BTreeMap::new(),
            now_ms: 0,
            ticks: 0,
            last_config_poll_ms: 0,
            reloads: 0,
            enabled: true,
        }
    }
}

impl AclState {
    /// 替换两份配置、合并占位符，并为已在线玩家重算权限。
    pub fn apply_configs(
        &mut self,
        permissions: PermissionsConfig,
        permissions_raw: Vec<u8>,
        chat: ChatConfig,
        chat_raw: Vec<u8>,
    ) {
        let mut merged = permissions.placeholders.clone();
        merged.merge_extra_tokens(&chat.placeholders);
        self.placeholder_static = merged;
        self.permissions_config = permissions;
        self.permissions_raw = permissions_raw;
        self.chat_config = chat;
        self.chat_raw = chat_raw;
        self.config_loaded = true;
        self.reloads = self.reloads.saturating_add(1);
        for record in self.players.values_mut() {
            // 用最近的玩家快照重算；用户名、UUID 均保存在记录中。
            let dummy = ExternalPlayer::from(&*record);
            record.permissions = ResolvedPermissions::resolve(&self.permissions_config, &dummy);
        }
    }

    /// `PlayerJoin`：创建/更新玩家并按当前配置初始化权限组（重置聊天窗口）。
    pub fn initialize_join(&mut self, player: &ExternalPlayer) -> &mut PlayerRecord {
        let permissions = ResolvedPermissions::resolve(&self.permissions_config, player);
        let uuid = player.uuid.clone();
        let username = player.username.clone();
        self.players.entry(uuid.clone()).or_insert_with(|| PlayerRecord {
            uuid,
            username,
            permissions: permissions.clone(),
            chat_window: RateWindow::default(),
        });
        let record = self.players.get_mut(&player.uuid).expect("just inserted");
        record.username = player.username.clone();
        record.permissions = permissions;
        record.chat_window = RateWindow::default();
        record
    }

    /// 在任意事件中确保玩家记录存在；已存在时不重置限流窗口。
    pub fn ensure_player(&mut self, player: &ExternalPlayer) -> &mut PlayerRecord {
        if !self.players.contains_key(&player.uuid) {
            return self.initialize_join(player);
        }
        let record = self.players.get_mut(&player.uuid).expect("checked");
        if record.username != player.username {
            record.username = player.username.clone();
            record.permissions = ResolvedPermissions::resolve(&self.permissions_config, player);
        }
        record
    }

    pub fn remove_player(&mut self, uuid: &str) {
        self.players.remove(uuid);
    }

    /// 卸载清理：清空玩家状态并停用插件，保留配置供诊断。
    pub fn clear_runtime(&mut self) {
        self.players.clear();
        self.enabled = false;
    }

    /// 构造渲染上下文（在线人数来自运行期玩家表，静态值来自合并配置）。
    #[must_use]
    pub fn context<'a>(
        &'a self,
        player: Option<&'a ExternalPlayer>,
        command: Option<&'a str>,
        message: Option<&'a str>,
    ) -> PlaceholderContext<'a> {
        let group = player
            .and_then(|p| self.players.get(&p.uuid))
            .map_or(self.permissions_config.default_group.as_str(), |record| {
                record.permissions.primary_group.as_str()
            });
        PlaceholderContext {
            player,
            player_group: group,
            command,
            message,
            online_players: self.players.len(),
            max_players: self.placeholder_static.max_players,
            online_servers: self.placeholder_static.online_servers,
            total_servers: self.placeholder_static.total_servers,
            servers_summary: &self.placeholder_static.servers_summary,
            extra_tokens: &self.placeholder_static.extra_tokens,
        }
    }
}

// 由 PlayerRecord 重建最小 ExternalPlayer 所需的辅助转换。
impl From<&PlayerRecord> for ExternalPlayer {
    fn from(record: &PlayerRecord) -> Self {
        Self {
            uuid: record.uuid.clone(),
            username: record.username.clone(),
            entity_id: 0,
            dimension: "minecraft:overworld".into(),
            language: String::new(),
            game_mode: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(uuid: &str, username: &str) -> ExternalPlayer {
        ExternalPlayer {
            uuid: uuid.into(),
            username: username.into(),
            entity_id: 1,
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
    fn join_initializes_group_and_reload_recomputes_it() {
        let mut state = AclState::default();
        let perms = PermissionsConfig::from_core_json(
            r#"
            {
              "default_group": "guest",
              "groups": {
                "guest": { "permissions": ["help"] },
                "vip": { "permissions": ["*"] }
              },
              "users": { "u-1": { "group": "vip" } }
            }
            "#,
        )
        .expect("valid");
        state.apply_configs(perms, vec![], ChatConfig::default(), vec![]);
        let p = player("u-1", "Alice");
        state.initialize_join(&p);
        assert_eq!(state.context(Some(&p), None, None).player_group, "vip");
        assert!(state.players["u-1"].permissions.allows("gamemode"));

        let perms2 = PermissionsConfig::from_core_json(
            r#"
            {
              "default_group": "guest",
              "groups": {
                "guest": { "permissions": ["help"] },
                "vip": { "permissions": ["help"] }
              },
              "users": { "u-1": { "group": "vip" } }
            }
            "#,
        )
        .expect("valid");
        state.apply_configs(perms2, vec![], ChatConfig::default(), vec![]);
        assert!(!state.players["u-1"].permissions.allows("gamemode"));
        assert_eq!(state.reloads, 2);
    }

    #[test]
    fn clear_runtime_removes_players_and_disables() {
        let mut state = AclState::default();
        state.initialize_join(&player("u-1", "Alice"));
        assert_eq!(state.players.len(), 1);
        state.clear_runtime();
        assert!(state.players.is_empty());
        assert!(!state.enabled);
    }
}
