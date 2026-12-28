//! `entity_model`：`@cet_<短名>@<显示文本>` 编解码、`EntityModelAPI` 等价查询与中文名表。

use std::collections::BTreeMap;

use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer};

use crate::config::Config;
use crate::kv::{kv_opt, kv_str};
use crate::runtime::{Runtime, Target, parse_command};

#[derive(Debug, Clone, Default)]
pub struct ModelState {
    pub model_id: Option<String>,
    pub display: Option<String>,
    pub visible: Option<bool>,
    pub raw_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelRender {
    pub name: String,
    pub visible: bool,
}

#[derive(Debug, Clone, Default)]
pub struct EntityModelState {
    pub models: BTreeMap<String, ModelState>,
    pub names: BTreeMap<String, String>,
}

/// Java `EntityModelPlugin.shortKey`：`qexed:zombie` → `zombie`。
#[must_use]
pub fn short_key(model_id: Option<&str>) -> String {
    let Some(id) = model_id else {
        return String::new();
    };
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match trimmed.find(':') {
        Some(idx) => trimmed[idx + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

/// Java `stripColors`：循环剥离开头连续的 `§x` 两字符对。
#[must_use]
pub fn strip_colors(s: Option<&str>) -> String {
    let mut t = s.unwrap_or("");
    while let Some(rest) = t.strip_prefix('§') {
        let mut chars = rest.chars();
        chars.next(); // 吃掉颜色码字符（可能非 ASCII）
        t = chars.as_str();
    }
    t.to_string()
}

/// Java `split`：拆出 `(模型标记前缀含分隔符, 显示文本)`。
#[must_use]
pub fn split(config: &Config, name: Option<&str>) -> (String, String) {
    let t = strip_colors(name);
    let prefix = &config.entity_model.cet_prefix;
    let sep = &config.entity_model.cet_separator;
    if !t.starts_with(prefix) {
        return (String::new(), t);
    }
    let Some(end) = t[prefix.len()..].find(sep) else {
        return (String::new(), t);
    };
    let end = prefix.len() + end + sep.len();
    (t[..end].to_string(), t[end..].to_string())
}

/// Java `NumStyle.apply`：仅替换 ASCII 数字字符。
#[must_use]
pub fn num_style(s: &str, style: &str) -> String {
    if s.is_empty() || style.is_empty() || style.eq_ignore_ascii_case("normal") {
        return s.to_string();
    }
    let superscript = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let st = style.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if let Some(d) = c.to_digit(10) {
            let idx = d as usize;
            match st.as_str() {
                "fullwidth" => out.push(char::from_u32(0xFF10 + idx as u32).unwrap_or(c)),
                "circled" => {
                    let offset = if d == 0 { 9 } else { idx - 1 };
                    out.push(char::from_u32(0x2460 + offset as u32).unwrap_or(c));
                }
                "superscript" => out.push(superscript[idx]),
                "zero-as-o" => out.push(if d == 0 { 'O' } else { c }),
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Java `EntityNames.ZH` 内置 96 条中文名表，外加配置 `names` 覆盖。
#[must_use]
pub fn zh_name(key: &str, config: &Config) -> String {
    let lower = key.to_ascii_lowercase();
    let simple = lower.rsplit(':').next().unwrap_or(&lower);
    if let Some(v) = config.entity_model.names.get(simple) {
        return v.clone();
    }
    if let Some(v) = builtin_zh(simple) {
        return v.to_string();
    }
    if let Some(pos) = simple.rfind("_v") {
        let base = &simple[..pos];
        if simple[pos + 2..].chars().all(|c| c.is_ascii_digit()) && !simple[pos + 2..].is_empty() {
            if let Some(v) = config.entity_model.names.get(base) {
                return v.clone();
            }
            if let Some(v) = builtin_zh(base) {
                return v.to_string();
            }
        }
    }
    simple.replace('_', " ")
}

fn builtin_zh(key: &str) -> Option<&'static str> {
    Some(match key {
        "zombie" => "僵尸",
        "zombie_villager" => "僵尸村民",
        "husk" => "尸壳",
        "drowned" => "溺尸",
        "skeleton" => "骷髅",
        "stray" => "流浪者",
        "wither_skeleton" => "凋灵骷髅",
        "creeper" => "苦力怕",
        "spider" => "蜘蛛",
        "cave_spider" => "洞穴蜘蛛",
        "enderman" => "末影人",
        "endermite" => "末影螨",
        "slime" => "史莱姆",
        "magma_cube" => "岩浆怪",
        "blaze" => "烈焰人",
        "ghast" => "恶魂",
        "witch" => "女巫",
        "pillager" => "掠夺者",
        "vindicator" => "卫道士",
        "evoker" => "唤魔者",
        "illusioner" => "幻术师",
        "ravager" => "劫掠兽",
        "vex" => "恼鬼",
        "guardian" => "守卫者",
        "elder_guardian" => "远古守卫者",
        "shulker" => "潜影贝",
        "phantom" => "幻翼",
        "silverfish" => "蠹虫",
        "iron_golem" => "铁傀儡",
        "snow_golem" => "雪傀儡",
        "villager" => "村民",
        "wandering_trader" => "流浪商人",
        "cow" => "牛",
        "mooshroom" => "哞菇",
        "pig" => "猪",
        "sheep" => "羊",
        "chicken" => "鸡",
        "rabbit" => "兔子",
        "horse" => "马",
        "skeleton_horse" => "骷髅马",
        "zombie_horse" => "僵尸马",
        "donkey" => "驴",
        "mule" => "骡",
        "llama" => "羊驼",
        "trader_llama" => "行商羊驼",
        "wolf" => "狼",
        "ocelot" => "豹猫",
        "cat" => "猫",
        "fox" => "狐狸",
        "panda" => "熊猫",
        "polar_bear" => "北极熊",
        "turtle" => "海龟",
        "dolphin" => "海豚",
        "squid" => "鱿鱼",
        "glow_squid" => "发光鱿鱼",
        "bat" => "蝙蝠",
        "bee" => "蜜蜂",
        "parrot" => "鹦鹉",
        "allay" => "悦灵",
        "axolotl" => "美西螈",
        "goat" => "山羊",
        "frog" => "青蛙",
        "tadpole" => "蝌蚪",
        "warden" => "监守者",
        "wither" => "凋灵",
        "ender_dragon" => "末影龙",
        "armor_stand" => "盔甲架",
        "item" => "掉落物",
        "item_frame" => "物品展示框",
        "painting" => "画",
        "experience_orb" => "经验球",
        "dirt" => "泥土",
        "grass_block" => "草方块",
        "stone" => "石头",
        "cobblestone" => "圆石",
        "oak_log" => "橡木原木",
        "oak_planks" => "橡木木板",
        "sand" => "沙子",
        "gravel" => "沙砾",
        "coal" => "煤炭",
        "iron_ingot" => "铁锭",
        "gold_ingot" => "金锭",
        "diamond" => "钻石",
        "emerald" => "绿宝石",
        "bread" => "面包",
        "apple" => "苹果",
        "wheat" => "小麦",
        "carrot" => "胡萝卜",
        "potato" => "马铃薯",
        "beef" => "牛排",
        "porkchop" => "猪排",
        // 与 EntityNames.java 一致：chicken 键同时用于生物「鸡」与物品「鸡肉」。
        "rotten_flesh" => "腐肉",
        "bone" => "骨头",
        "string" => "线",
        "gunpowder" => "火药",
        _ => return None,
    })
}

impl EntityModelState {
    pub fn rebuild_names(&mut self, config: &Config) {
        // 修正原版 EntityNames.override 只增不清的残留：reload 时重建覆盖表。
        self.names.clear();
        for (k, v) in &config.entity_model.names {
            self.names.insert(k.to_lowercase(), v.clone());
        }
    }

    fn state(&mut self, id: &str) -> &mut ModelState {
        self.models.entry(id.to_string()).or_default()
    }

    /// Java `EntityModelAPI.composeName`。
    #[must_use]
    pub fn compose_name(&self, config: &Config, id: &str, fallback_raw: Option<&str>) -> String {
        let m = self.models.get(id);
        let model_id = m
            .and_then(|s| s.model_id.clone())
            .or_else(|| self.get_model(config, id, fallback_raw));
        let body = m
            .and_then(|s| s.display.clone())
            .unwrap_or_else(|| self.get_display(config, id, fallback_raw));
        let key = short_key(model_id.as_deref());
        let prefix = &config.entity_model.cet_prefix;
        let sep = &config.entity_model.cet_separator;
        if key.is_empty() {
            body
        } else {
            format!("{prefix}{key}{sep}{body}")
        }
    }

    #[must_use]
    pub fn get_model(&self, config: &Config, id: &str, fallback_raw: Option<&str>) -> Option<String> {
        if let Some(m) = self.models.get(id)
            && let Some(model_id) = &m.model_id
        {
            return Some(model_id.clone());
        }
        let (marker, _) = split(config, fallback_raw);
        if marker.is_empty() {
            None
        } else {
            let prefix = &config.entity_model.cet_prefix;
            let sep = &config.entity_model.cet_separator;
            let short = &marker[prefix.len()..marker.len() - sep.len()];
            Some(format!("qexed:{short}"))
        }
    }

    #[must_use]
    pub fn get_display(&self, config: &Config, id: &str, fallback_raw: Option<&str>) -> String {
        if let Some(m) = self.models.get(id)
            && let Some(display) = &m.display
        {
            return display.clone();
        }
        split(config, fallback_raw).1
    }

    /// Java `apply`：根据模型/显示文本/可见性计算要写入的实体名与可见性。
    pub fn apply(&mut self, config: &Config, id: &str) -> ModelRender {
        let m = self.state(id);
        let cfg = &config.entity_model;
        let key = short_key(m.model_id.as_deref());
        let body = m.display.clone().unwrap_or_default();
        let name = if key.is_empty() {
            body.clone()
        } else {
            format!("{}{}{}{}", cfg.cet_prefix, key, cfg.cet_separator, body)
        };
        let vis = if body.is_empty() {
            m.visible.unwrap_or(false)
        } else {
            m.visible.unwrap_or(true)
        };
        m.raw_name = Some(name.clone());
        ModelRender {
            name,
            visible: if cfg.manage_visible { vis } else { true },
        }
    }

    /// Java `setModel`：仅替换 `@cet_` 前缀，保留既有显示文本。
    pub fn set_model(
        &mut self,
        config: &Config,
        id: &str,
        model_id: Option<&str>,
        current_raw: Option<&str>,
    ) -> ModelRender {
        let cfg = &config.entity_model;
        let trimmed = model_id.map(str::trim).filter(|s| !s.is_empty());
        let old = split(config, current_raw);
        let key = short_key(trimmed);
        let marker = if key.is_empty() {
            String::new()
        } else {
            format!("{}{}{}", cfg.cet_prefix, key, cfg.cet_separator)
        };
        let body = old.1.clone();
        {
            let m = self.state(id);
            m.model_id = trimmed.map(str::to_string);
            m.display = Some(body.clone());
        }
        if marker == old.0 {
            return self.apply(config, id);
        }
        // 与原版一致：标记变化时沿用已有显示文本，不改写可见性。
        self.apply(config, id)
    }

    pub fn set_display(&mut self, config: &Config, id: &str, text: &str, current_raw: Option<&str>) -> ModelRender {
        let inherited = self.get_model(config, id, current_raw);
        let m = self.state(id);
        if m.model_id.is_none() {
            m.model_id = inherited;
        }
        m.display = Some(text.to_string());
        self.apply(config, id)
    }

    pub fn set(&mut self, config: &Config, id: &str, model_id: Option<&str>, text: &str) -> ModelRender {
        let m = self.state(id);
        m.model_id = model_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        m.display = Some(text.to_string());
        self.apply(config, id)
    }

    pub fn set_display_visible(&mut self, config: &Config, id: &str, visible: bool) -> ModelRender {
        self.state(id).visible = Some(visible);
        self.apply(config, id)
    }

    pub fn adopt(&mut self, config: &Config, id: &str, current_raw: Option<&str>) {
        let (marker, body) = split(config, current_raw);
        let m = self.state(id);
        if !marker.is_empty() {
            let prefix = &config.entity_model.cet_prefix;
            let sep = &config.entity_model.cet_separator;
            let short = &marker[prefix.len()..marker.len() - sep.len()];
            m.model_id = if short.is_empty() {
                None
            } else {
                Some(format!("qexed:{short}"))
            };
            m.display = Some(body);
        } else {
            m.display = Some(body);
        }
        m.raw_name = current_raw.map(str::to_string);
    }

    pub fn forget(&mut self, id: &str) {
        self.models.remove(id);
    }
}

fn emit_render(
    actions: &mut Vec<ExternalAction>,
    config: &Config,
    target: &Target,
    model_id: Option<&str>,
    render: &ModelRender,
) {
    let ns = config.entity_model.meta_namespace.clone();
    actions.push(ExternalAction::SetEntityMeta {
        entity_uuid: target.id.clone(),
        namespace: ns.clone(),
        key: "model_id".into(),
        value: model_id.and_then(|s| kv_opt(kv_str(s))),
    });
    actions.push(ExternalAction::SetEntityMeta {
        entity_uuid: target.id.clone(),
        namespace: ns.clone(),
        key: "display".into(),
        value: kv_opt(kv_str(render.name.clone())),
    });
    actions.push(ExternalAction::SetEntityMeta {
        entity_uuid: target.id.clone(),
        namespace: ns.clone(),
        key: "visible".into(),
        value: kv_opt(kv_str(render.visible.to_string())),
    });
    if !target.is_player {
        // r1 `EntityUpsert.display_name` 是设置受管实体客户端名的唯一动作。
        actions.push(ExternalAction::EntityUpsert {
            key: target.id.clone(),
            dimension: target.dimension.clone(),
            entity_type: target.entity_type.clone(),
            x: target.x,
            y: target.y,
            z: target.z,
            yaw: target.yaw,
            pitch: target.pitch,
            display_name: render.name.clone(),
            main_hand_event: String::new(),
            off_hand_event: String::new(),
            attack_event: String::new(),
        });
    } else {
        actions.push(ExternalAction::SetPlayerMeta {
            player_uuid: target.id.clone(),
            namespace: ns,
            key: "display".into(),
            value: kv_opt(kv_str(render.name.clone())),
        });
    }
}

pub fn emit_render_for_auto(
    actions: &mut Vec<ExternalAction>,
    config: &Config,
    target: &Target,
    render: &ModelRender,
) {
    let ns = config.entity_model.meta_namespace.clone();
    actions.push(ExternalAction::SetEntityMeta {
        entity_uuid: target.id.clone(),
        namespace: ns.clone(),
        key: "display".into(),
        value: kv_opt(kv_str(render.name.clone())),
    });
    actions.push(ExternalAction::SetEntityMeta {
        entity_uuid: target.id.clone(),
        namespace: ns.clone(),
        key: "visible".into(),
        value: kv_opt(kv_str(render.visible.to_string())),
    });
    if !target.is_player {
        actions.push(ExternalAction::EntityUpsert {
            key: target.id.clone(),
            dimension: target.dimension.clone(),
            entity_type: target.entity_type.clone(),
            x: target.x,
            y: target.y,
            z: target.z,
            yaw: target.yaw,
            pitch: target.pitch,
            display_name: render.name.clone(),
            main_hand_event: String::new(),
            off_hand_event: String::new(),
            attack_event: String::new(),
        });
    } else {
        actions.push(ExternalAction::SetPlayerMeta {
            player_uuid: target.id.clone(),
            namespace: ns,
            key: "display".into(),
            value: kv_opt(kv_str(render.name.clone())),
        });
    }
}

pub fn handle(runtime: &mut Runtime, event: &ExternalEvent, actions: &mut Vec<ExternalAction>) {
    match event {
        ExternalEvent::PlayerLeave { player } | ExternalEvent::PlayerDeath { player, .. } => {
            runtime.entity_model.forget(&player.uuid);
        }
        ExternalEvent::Command { player, command } => {
            let (name, args) = parse_command(command);
            if !matches!(name.as_str(), "entitymodel" | "emodel" | "em") {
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
    if !runtime.config.permissions.can_admin(player) {
        actions.push(ExternalAction::SystemMessage("§c你没有权限".into()));
        return;
    }
    let Some(sub) = args.first().map(|s| s.to_ascii_lowercase()) else {
        actions.push(ExternalAction::SystemMessage(
            "§6[Model] §f/entitymodel set <qexed:xxx> | clear | info | adopt | reload".into(),
        ));
        return;
    };
    if sub == "reload" {
        let fresh = Config::load(&Config::qexed_root()).entity_model;
        runtime.config.entity_model = fresh;
        runtime.entity_model.rebuild_names(&runtime.config);
        actions.push(ExternalAction::SystemMessage("§6[Model] §f已重载".into()));
        return;
    }
    let explicit = args.get(2).map(String::as_str);
    if explicit.is_none() && !runtime.last_target.contains_key(&player.uuid) {
        actions.push(ExternalAction::SystemMessage("§c附近没有实体".into()));
        return;
    }
    let target = runtime.target_for_command(player, explicit);
    let current_raw = runtime
        .known_entities
        .get(&target.id)
        .map(|t| t.display_name.as_str())
        .filter(|s| !s.is_empty());
    let config = runtime.config.clone();
    let state = &mut runtime.entity_model;
    match sub.as_str() {
        "set" => {
            let Some(model_id) = args.get(1) else {
                actions.push(ExternalAction::SystemMessage("§c用法: /entitymodel set <qexed:xxx>".into()));
                return;
            };
            let render = state.set_model(&config, &target.id, Some(model_id), current_raw);
            emit_render(
                actions,
                &config,
                &target,
                state.models.get(&target.id).and_then(|m| m.model_id.as_deref()),
                &render,
            );
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Model] §f{} -> {}",
                target.entity_type, render.name
            )));
        }
        "clear" => {
            let render = state.set_model(&config, &target.id, None, current_raw);
            emit_render(actions, &config, &target, None, &render);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Model] §f已清除模型，名字: {}",
                render.name
            )));
        }
        "adopt" | "info" => {
            state.adopt(&config, &target.id, current_raw);
            emit_render(
                actions,
                &config,
                &target,
                state.models.get(&target.id).and_then(|m| m.model_id.as_deref()),
                &ModelRender {
                    name: state.compose_name(&config, &target.id, current_raw),
                    visible: true,
                },
            );
            let model = state.get_model(&config, &target.id, current_raw).unwrap_or_default();
            let display = state.get_display(&config, &target.id, current_raw);
            let composed = state.compose_name(&config, &target.id, current_raw);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Model] §f类型={}",
                target.entity_type
            )));
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Model] §f实体名={}",
                current_raw.unwrap_or("null")
            )));
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Model] §f模型={model} 显示={display}"
            )));
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[Model] §f组合={composed} visible=true"
            )));
        }
        _ => actions.push(ExternalAction::SystemMessage("§c未知子命令".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_key_split_compose_and_strip_colors() {
        let cfg = Config::default_rpg1();
        assert_eq!(short_key(Some("qexed:zombie")), "zombie");
        assert_eq!(short_key(Some("  zombie  ")), "zombie");
        assert_eq!(short_key(Some("")), "");
        assert_eq!(strip_colors(Some("§a§b@cet_x@文本")), "@cet_x@文本");
        assert_eq!(
            split(&cfg, Some("§a@cet_zombie@[Lv.5]僵尸 5/20")),
            ("@cet_zombie@".into(), "[Lv.5]僵尸 5/20".into())
        );
        assert_eq!(split(&cfg, Some("@cet_zombie")), (String::new(), "@cet_zombie".into()));
        let mut state = EntityModelState::default();
        state.set(&cfg, "m1", Some("qexed:zombie"), "僵尸");
        assert_eq!(state.compose_name(&cfg, "m1", None), "@cet_zombie@僵尸");
        let render = state.set_model(&cfg, "m1", Some("qexed:skeleton"), Some("@cet_zombie@僵尸"));
        assert_eq!(render.name, "@cet_skeleton@僵尸");
        let render = state.set_model(&cfg, "m1", None, Some("@cet_skeleton@僵尸"));
        assert_eq!(render.name, "僵尸");
    }

    #[test]
    fn num_style_all_variants() {
        assert_eq!(num_style("Lv.90", "normal"), "Lv.90");
        assert_eq!(num_style("Lv.90", "fullwidth"), "Lv.９０");
        assert_eq!(num_style("Lv.90", "circled"), "Lv.⑨⑩");
        assert_eq!(num_style("Lv.90", "superscript"), "Lv.⁹⁰");
        assert_eq!(num_style("Lv.90", "zero-as-o"), "Lv.9O");
        assert_eq!(num_style("Lv.90", "unknown"), "Lv.90");
    }

    #[test]
    fn zh_name_table_and_overrides() {
        let mut cfg = Config::default_rpg1();
        assert_eq!(zh_name("minecraft:zombie", &cfg), "僵尸");
        assert_eq!(zh_name("minecraft:villager_v2", &cfg), "村民");
        assert_eq!(zh_name("foo_bar", &cfg), "foo bar");
        cfg.entity_model.names.insert("zombie".into(), "行尸".into());
        assert_eq!(zh_name("minecraft:zombie", &cfg), "行尸");
    }
}
