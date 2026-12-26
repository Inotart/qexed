//! 配置驱动的箱子菜单（对齐 v4 `config/qexed_menus.toml` 的 `[menus]` 模型）。
//!
//! r1 宿主只保留通用菜单引擎：`qexed_menus.toml` 未配置或 `enable=false` 时
//! `OpenMenu` 不打开任何窗口（对齐 v4 `Ok(None)`），不在服务端硬编码具体游戏菜单。

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_OPEN_SCREEN, MenuItemStack,
    container_set_content_menu_payload, open_screen_payload,
};
use crate::registry::Registry;

const MENU_WINDOW_ID: i32 = 2;
const CONFIG_FILE_NAME: &str = "qexed_menus.toml";

#[derive(Debug, Clone, Default, Deserialize)]
struct MenusFile {
    #[serde(default)]
    menus: Menus,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Menus {
    #[serde(default)]
    pub enable: bool,
    #[serde(default)]
    pub reset_inventory_on_join: bool,
    #[serde(default = "default_true")]
    pub fixed_slots_only: bool,
    #[serde(default)]
    pub hotbar_items: Vec<MenuHotbarItem>,
    #[serde(default)]
    pub chests: Vec<ChestMenu>,
}

impl Default for Menus {
    fn default() -> Self {
        Self {
            enable: false,
            reset_inventory_on_join: false,
            fixed_slots_only: true,
            hotbar_items: Vec::new(),
            chests: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_menu_title() -> String {
    "Menu".to_string()
}

fn default_menu_rows() -> u8 {
    3
}

fn default_menu_item() -> String {
    "minecraft:paper".to_string()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MenuHotbarItem {
    #[serde(default)]
    pub slot: u8,
    #[serde(default = "default_menu_item")]
    pub item: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub lore: Vec<String>,
    #[serde(default)]
    pub action: MenuAction,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChestMenu {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_menu_title")]
    pub title: String,
    #[serde(default = "default_menu_rows")]
    pub rows: u8,
    #[serde(default)]
    pub items: Vec<MenuItem>,
}

impl Default for ChestMenu {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: default_menu_title(),
            rows: default_menu_rows(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuItem {
    #[serde(default)]
    pub slot: u8,
    #[serde(default = "default_menu_item")]
    pub item: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub lore: Vec<String>,
    #[serde(default)]
    pub action: MenuAction,
}

impl Default for MenuItem {
    fn default() -> Self {
        Self {
            slot: 0,
            item: default_menu_item(),
            name: String::new(),
            lore: Vec::new(),
            action: MenuAction::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MenuAction {
    #[serde(default)]
    pub kind: MenuActionKind,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuActionKind {
    #[default]
    None,
    OpenMenu,
    Transfer,
    Command,
    Message,
    HidePlayers,
    ShowPlayers,
    TogglePlayers,
}

/// 宿主配置根目录：`QEXED_CONFIG_ROOT` 优先，其次 `QEXED_ROOT/config`，最后 `./config`。
pub fn config_root() -> PathBuf {
    if let Ok(raw) = std::env::var("QEXED_CONFIG_ROOT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(raw) = std::env::var("QEXED_ROOT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("config");
        }
    }
    PathBuf::from("config")
}

impl Menus {
    /// 读取 `<config root>/qexed_menus.toml`；文件缺失或解析失败时回退默认（关闭）。
    pub fn load() -> Self {
        Self::load_from(&config_root())
    }

    pub fn load_from(root: &Path) -> Self {
        let path = root.join(CONFIG_FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => match Self::from_toml(&text) {
                Ok(menus) => menus,
                Err(err) => {
                    log::warn!(
                        "[qexed_play_world] invalid menu config {}: {err}",
                        path.display()
                    );
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        let document = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|err| format!("parse TOML: {err}"))?;
        let file: MenusFile = toml_edit::de::from_document(document)
            .map_err(|err| format!("deserialize menus: {err}"))?;
        Ok(file.menus)
    }

    pub fn enabled(&self) -> bool {
        self.enable
    }

    /// 空 id 取首个菜单，其余大小写不敏感匹配（对齐 v4 `resolve_menu`）。
    pub fn resolve_menu(&self, menu_id: &str) -> Option<&ChestMenu> {
        let requested = menu_id.trim();
        if requested.is_empty() {
            return self.chests.first();
        }
        self.chests
            .iter()
            .find(|menu| menu.id.eq_ignore_ascii_case(requested))
    }

    pub fn menu_type(menu: &ChestMenu) -> i32 {
        i32::from(menu.rows.clamp(1, 6).saturating_sub(1))
    }

    pub fn slots(&self, registry: &Registry, menu: &ChestMenu) -> Vec<MenuItemStack> {
        let rows = usize::from(menu.rows.clamp(1, 6));
        let mut slots = vec![MenuItemStack::empty(); rows * 9];
        for item in &menu.items {
            let slot = usize::from(item.slot);
            if slot >= slots.len() {
                continue;
            }
            let key = normalize_resource_key(&item.item);
            let item_id = registry
                .item_id(&key)
                .or_else(|| registry.item_id("minecraft:paper"))
                .unwrap_or(1);
            slots[slot] = MenuItemStack {
                item_id,
                count: 1,
                custom_id: key,
                name: item.name.clone(),
                lore: item.lore.clone(),
            };
        }
        slots
    }

    pub fn open_frames(
        &self,
        registry: &Registry,
        menu: &ChestMenu,
    ) -> Vec<(&'static str, Vec<u8>)> {
        let slots = self.slots(registry, menu);
        vec![
            (
                PACKET_OPEN_SCREEN,
                open_screen_payload(MENU_WINDOW_ID, Self::menu_type(menu), &menu.title),
            ),
            (
                PACKET_CONTAINER_SET_CONTENT,
                container_set_content_menu_payload(
                    MENU_WINDOW_ID,
                    0,
                    &slots,
                    &MenuItemStack::empty(),
                ),
            ),
        ]
    }

    pub fn content_payload(&self, registry: &Registry, menu: &ChestMenu) -> Vec<u8> {
        let slots = self.slots(registry, menu);
        container_set_content_menu_payload(MENU_WINDOW_ID, 0, &slots, &MenuItemStack::empty())
    }
}

pub fn menu_window_id() -> i32 {
    MENU_WINDOW_ID
}

fn normalize_resource_key(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("minecraft:{trimmed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v4_compatible_menu_toml_and_builds_slots() {
        let menus = Menus::from_toml(
            r#"
[menus]
enable = true

[[menus.chests]]
id = "xiangqi_select"
title = "中国象棋"
rows = 3

[[menus.chests.items]]
slot = 10
item = "red_concrete"
name = "开始人机对弈"
lore = ["与浅屿棋手对战", "你执红先行"]

[menus.chests.items.action]
kind = "command"
target = "/xiangqi bot"
"#,
        )
        .unwrap();
        assert!(menus.enabled());
        let menu = menus.resolve_menu("XIANGQI_SELECT").unwrap();
        assert_eq!(menu.title, "中国象棋");
        assert_eq!(Menus::menu_type(menu), 2);
        let registry = Registry::get();
        let slots = menus.slots(registry, menu);
        assert_eq!(slots.len(), 27);
        assert!(slots[0].is_empty());
        assert_eq!(slots[10].item_id, registry.item_id("minecraft:red_concrete").unwrap());
        assert_eq!(slots[10].custom_id, "minecraft:red_concrete");
        assert_eq!(slots[10].name, "开始人机对弈");
        assert_eq!(slots[10].lore, vec!["与浅屿棋手对战", "你执红先行"]);
        assert_eq!(menu.items[0].action.kind, MenuActionKind::Command);
        assert_eq!(menu.items[0].action.target, "/xiangqi bot");
    }

    #[test]
    fn missing_or_disabled_config_does_not_open_menus() {
        let menus = Menus::default();
        assert!(!menus.enabled());
        assert!(menus.resolve_menu("").is_none());
        let loaded = Menus::load_from(Path::new("Z:/definitely-missing-dir"));
        assert!(!loaded.enabled());
    }
}
