//! `nameplate`：实体名称标签 / 血条同步（`qexed_nameplate` + BossBar + 自动改名）。
//!
//! 与 Java 原版差异：
//! - rpg1 实际部署为 `Nameplate-1.0.0.jar.disabled`，此处按源码树等价实现；
//! - 原版 `auto-name.format-entity`/`digit-style` 为死配置、显示由 Geyser 组装；
//!   本实现采用规格 §B.4 方案 A：真正使用 `format-entity`/`digit-style` 写实体名，
//!   同时发送 4 段 `qexed:entity_meta` 作为 Geyser 兼容补充；
//! - 原版 `set`/`remove` 按 48 格同世界广播、`cast` 发 trackedBy；宿主仅提供
//!   `SendPluginMessage{single/all}` 与按事件玩家的 `BossBar`，故退化为按当前事件玩家单发；
//! - 原生 BossBar 实体（Warden/Wither/末影龙）的 restore 分支暂不覆盖，
//!   仅支持自定义 Boss 的 BossBar 同步。

use std::collections::BTreeMap;

use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer};
use serde_json::{Value, json};

use crate::config::{Config, META_NAMESPACE_NAMEPLATE};
use crate::entity_model;
use crate::pyrpc::{PYRPC_CHANNEL, decode_mod_event, send_event};
use crate::runtime::{Runtime, Target, parse_command};

pub const NAMEPLATE_EVENT: &str = "qexed_nameplate";
pub const META_CHANNEL: &str = "qexed:entity_meta";
pub const BOSS_META_CHANNEL: &str = "qexed:nameplate_meta";
const BOSS_RANGE: f64 = 48.0;

#[derive(Debug, Clone, PartialEq)]
pub struct BossStyle {
    pub name: String,
    pub color: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BossMeta {
    pub wraith: Option<String>,
    pub fsm: Option<String>,
    pub guard: Option<String>,
    pub display: Option<String>,
    pub tags: Vec<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cast {
    pub skill: String,
    pub duration_ms: i64,
    pub interruptible: bool,
    pub deadline_tick: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlateState {
    pub name: Option<String>,
    pub name_only: bool,
    pub hp: Option<f64>,
    pub max: Option<f64>,
    pub cast: Option<Cast>,
}

#[derive(Debug, Clone, Default)]
pub struct NameplateState {
    pub states: BTreeMap<String, PlateState>,
    pub last_names: BTreeMap<String, String>,
    pub ui_pushed: BTreeMap<String, String>,
    pub last_meta: BTreeMap<String, String>,
    pub boss_bars: BTreeMap<String, String>,
    pub boss_meta: BTreeMap<String, BossMeta>,
    pub display_overrides: BTreeMap<String, String>,
    pub last_auto_tick: Option<u64>,
}

impl NameplateState {
    fn state(&mut self, eid: &str) -> &mut PlateState {
        self.states.entry(eid.to_string()).or_default()
    }

    pub fn set_name_only(&mut self, eid: &str) -> PlateState {
        let s = self.state(eid);
        s.name_only = true;
        s.clone()
    }

    pub fn set_combat(&mut self, eid: &str) -> PlateState {
        let s = self.state(eid);
        s.name_only = false;
        s.hp = None;
        s.max = None;
        s.clone()
    }

    pub fn set_name(&mut self, eid: &str, name: &str) -> PlateState {
        let s = self.state(eid);
        s.name = if name.is_empty() { None } else { Some(name.to_string()) };
        s.clone()
    }

    pub fn set_health(&mut self, eid: &str, hp: f64, max: f64) -> PlateState {
        let s = self.state(eid);
        s.name_only = false;
        s.hp = Some(hp);
        s.max = Some(max);
        s.clone()
    }

    pub fn start_cast(
        &mut self,
        eid: &str,
        skill: &str,
        duration_ms: i64,
        interruptible: bool,
        tick: u64,
    ) -> Cast {
        let total = duration_ms.max(200);
        let cast = Cast {
            skill: skill.to_string(),
            duration_ms: total,
            interruptible,
            deadline_tick: tick + (total as u64).div_ceil(50),
        };
        let s = self.state(eid);
        s.name_only = false;
        s.cast = Some(cast.clone());
        cast
    }

    pub fn end_cast(&mut self, eid: &str) -> bool {
        if let Some(s) = self.states.get_mut(eid)
            && s.cast.take().is_some()
        {
            return true;
        }
        false
    }

    pub fn remove(&mut self, eid: &str) {
        self.states.remove(eid);
        self.last_names.remove(eid);
        self.ui_pushed.remove(eid);
        self.last_meta.remove(eid);
        self.boss_meta.remove(eid);
        self.display_overrides.remove(eid);
    }
}

pub fn set_payload(eid: &str, state: &PlateState) -> Value {
    let mut data = json!({
        "event": NAMEPLATE_EVENT,
        "action": "set",
        "eid": eid,
        "mode": if state.name_only { "name" } else { "combat" },
    });
    if let Some(name) = &state.name {
        data["name"] = Value::String(name.clone());
    }
    if !state.name_only
        && let (Some(hp), Some(max)) = (state.hp, state.max)
    {
        data["hp"] = json!(hp);
        data["max"] = json!(max);
    }
    data
}

#[must_use]
pub fn remove_payload(eid: &str) -> Value {
    json!({"event": NAMEPLATE_EVENT, "action": "remove", "eid": eid})
}

#[must_use]
pub fn cast_payload(eid: &str, cast: &Cast) -> Value {
    json!({
        "event": NAMEPLATE_EVENT,
        "action": "cast",
        "skill": cast.skill,
        "eid": eid,
        "duration_ms": cast.duration_ms,
        "interruptible": cast.interruptible,
    })
}

#[must_use]
pub fn cast_end_payload(eid: &str) -> Value {
    json!({"event": NAMEPLATE_EVENT, "action": "cast_end", "eid": eid})
}

fn emit_event(config: &Config, data: &Value, viewer: Option<&str>, actions: &mut Vec<ExternalAction>) {
    send_event(config, NAMEPLATE_EVENT, data, viewer, NAMEPLATE_EVENT, actions);
}

fn push_set(config: &Config, eid: &str, viewer: Option<&str>, state: &PlateState, actions: &mut Vec<ExternalAction>) {
    emit_event(config, &set_payload(eid, state), viewer, actions);
}

fn push_remove(config: &Config, eid: &str, viewer: Option<&str>, actions: &mut Vec<ExternalAction>) {
    emit_event(config, &remove_payload(eid), viewer, actions);
}

/// 对应 EncounterBossBars.wraithStyle。
#[must_use]
pub fn wraith_style(kind: Option<&str>, fsm: Option<&str>) -> Option<BossStyle> {
    if kind != Some("boss_p1") && kind != Some("boss_p2") {
        return None;
    }
    let second = kind == Some("boss_p2")
        || fsm.is_some_and(|s| s.starts_with("ARRIVAL:") || s.starts_with("P2_"));
    Some(if second {
        BossStyle {
            name: "灵魂收割者 · 第二阶段".into(),
            color: "purple",
        }
    } else {
        BossStyle {
            name: "灵魂收割者 · 第一阶段".into(),
            color: "blue",
        }
    })
}

#[must_use]
pub fn identify_boss(meta: Option<&BossMeta>, target: &Target, viewer_uuid: &str) -> Option<BossStyle> {
    let meta = meta?;
    if let Some(style) = wraith_style(meta.wraith.as_deref(), meta.fsm.as_deref()) {
        return Some(style);
    }
    if meta.guard.as_deref() == Some("guard") {
        return Some(BossStyle {
            name: "附魔下界合金守卫".into(),
            color: "yellow",
        });
    }
    let tagged = meta.tags.iter().any(|t| t == "qexed_boss" || t == "qexed_contract_boss");
    let owned = meta.owner.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(viewer_uuid));
    if !tagged && !owned {
        return None;
    }
    let name = meta
        .display
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&target.display_name);
    Some(BossStyle {
        name: name.to_string(),
        color: "red",
    })
}

#[must_use]
pub fn boss_bar_title(style: &BossStyle, health: f64, maximum: f64) -> String {
    format!(
        "{}  {}/{}",
        style.name,
        health.ceil() as i64,
        maximum.round() as i64
    )
}

#[must_use]
pub fn boss_bar_progress(health: f64, maximum: f64) -> f32 {
    if maximum <= 0.0 {
        return 0.0;
    }
    (health / maximum).clamp(0.0, 1.0) as f32
}

/// Java `AutoNameService.cetPrefixOf`：剥离开头颜色码后取 `@cet_<短名>@`。
#[must_use]
pub fn cet_prefix_of(config: &Config, raw: &str) -> String {
    let t = entity_model::strip_colors(Some(raw));
    let prefix = &config.nameplate.cet_prefix;
    if !t.starts_with(prefix) {
        return String::new();
    }
    let Some(end) = t[prefix.len()..].find('@') else {
        return String::new();
    };
    t[..prefix.len() + end + 1].to_string()
}

/// Java `AutoNameService.baseNameOf`：PDC `qexed:display` 优先，其次 customName 最后一个 `@` 之后文本。
#[must_use]
pub fn base_name_of(
    target: &Target,
    overrides: &BTreeMap<String, String>,
    model_state: &entity_model::EntityModelState,
    _config: &Config,
) -> Option<String> {
    if let Some(v) = overrides.get(&target.id).filter(|s| !s.is_empty()) {
        return Some(v.clone());
    }
    if let Some(v) = model_state.names.get(&target.id).filter(|s| !s.is_empty()) {
        return Some(v.clone());
    }
    let raw = target.display_name.as_str();
    if raw.is_empty() {
        return None;
    }
    let stripped = entity_model::strip_colors(Some(raw));
    let t = match stripped.rfind('@') {
        Some(idx) => stripped[idx + 1..].trim().to_string(),
        None => stripped.trim().to_string(),
    };
    if t.is_empty() || t.starts_with("[Lv.") || t.contains('/') {
        return None;
    }
    Some(t)
}

#[derive(Debug, Clone, PartialEq)]
pub struct FormattedName {
    pub name: String,
    pub text: String,
    pub meta_line: String,
    pub meta_signature: String,
}

/// 对齐规格 §B.4 方案 A：真正使用 `format-entity` + `digit-style` 写实体名，
/// 同时生成 4 段 `qexed:entity_meta` 供 Geyser 侧消费。
#[must_use]
pub fn format_entity(
    target: &Target,
    level: i32,
    health: f64,
    max_health: f64,
    overrides: &BTreeMap<String, String>,
    model_state: &entity_model::EntityModelState,
    config: &Config,
) -> FormattedName {
    let cfg = &config.nameplate;
    let name = base_name_of(target, overrides, model_state, config)
        .unwrap_or_else(|| entity_model::zh_name(&target.entity_type, config));
    let level_s = entity_model::num_style(&level.to_string(), &cfg.digit_style);
    let hp_s = entity_model::num_style(&health.ceil().to_string(), &cfg.digit_style);
    let max_s = entity_model::num_style(&max_health.ceil().to_string(), &cfg.digit_style);
    let text = cfg
        .format_entity
        .replace("%level%", &level_s)
        .replace("%name%", &name)
        .replace("%hp%", &hp_s)
        .replace("%max%", &max_s);
    let id = target.id.replace(['|', '\n', '\r'], "_");
    let meta_line = format!("{id}|{level}|{name}|false");
    let meta_signature = format!("{level}|{name}");
    FormattedName {
        name,
        text,
        meta_line,
        meta_signature,
    }
}

fn push_meta(formatted: &FormattedName, last_meta: &mut BTreeMap<String, String>, eid: &str, actions: &mut Vec<ExternalAction>) {
    if last_meta.get(eid).is_some_and(|sig| sig == &formatted.meta_signature) {
        return;
    }
    last_meta.insert(eid.to_string(), formatted.meta_signature.clone());
    actions.push(ExternalAction::SendPluginMessage {
        channel: META_CHANNEL.into(),
        data: formatted.meta_line.as_bytes().to_vec(),
        viewer: None,
    });
}

fn apply_auto_name(runtime: &mut Runtime, target: &Target, viewer: &str, actions: &mut Vec<ExternalAction>) {
    let cfg = runtime.config.clone();
    let plate_cfg = &cfg.nameplate;
    if !plate_cfg.auto_name_enabled {
        return;
    }
    if target.is_player && !plate_cfg.include_players {
        return;
    }
    if !target.is_player && !plate_cfg.include_mobs {
        return;
    }
    let model = runtime
        .entity_model
        .models
        .get(&target.id)
        .and_then(|m| m.model_id.as_deref());
    if plate_cfg.skip_npcs && model == Some("qexed:npc") {
        return;
    }
    let raw = runtime
        .known_entities
        .get(&target.id)
        .map(|t| t.display_name.as_str())
        .filter(|s| !s.is_empty());
    let cet = raw.map(|r| cet_prefix_of(&cfg, r)).unwrap_or_default();
    if !cet.is_empty() {
        let real_mob = !target.is_player && target.entity_type != "minecraft:armor_stand";
        if !real_mob {
            if plate_cfg.cet_use_head_ui {
                apply_head_ui(runtime, target, &cet, viewer, actions);
            }
            return;
        }
    }
    if target.entity_type == "minecraft:armor_stand" {
        // 自愈：清理早期版本误写的 "[Lv.x].../..." 盔甲架名字。
        let plain = entity_model::strip_colors(Some(&target.display_name));
        if plain.starts_with("[Lv.") && plain.contains('/') {
            actions.push(ExternalAction::SetEntityMeta {
                entity_uuid: target.id.clone(),
                namespace: META_NAMESPACE_NAMEPLATE.into(),
                key: "display".into(),
                value: None,
            });
        }
        return;
    }
    let level = runtime.entity_level.get_level(&cfg, target);
    let attrs = runtime.level_stats.attrs.get(&target.id);
    let hp = attrs.map(|a| a.health as f64).unwrap_or(20.0);
    let max_hp = attrs.map(|a| a.max_health as f64).unwrap_or(20.0);
    let formatted = format_entity(
        target,
        level,
        hp,
        max_hp,
        &runtime.nameplate.display_overrides,
        &runtime.entity_model,
        &cfg,
    );
    if runtime.nameplate.last_names.get(&target.id).is_some_and(|s| s == &formatted.text) {
        push_meta(
            &formatted,
            &mut runtime.nameplate.last_meta,
            &target.id,
            actions,
        );
        return;
    }
    runtime.nameplate.last_names.insert(target.id.clone(), formatted.text.clone());
    // 通过 entity_model 统一入口写名字，自动保留 @cet_ 前缀。
    let render = runtime.entity_model.set_display(&cfg, &target.id, &formatted.text, raw);
    crate::entity_model::emit_render_for_auto(actions, &cfg, target, &render);
    push_meta(
        &formatted,
        &mut runtime.nameplate.last_meta,
        &target.id,
        actions,
    );
    log::debug!(
        "[nameplate] auto-name {} -> {} (viewer {})",
        target.id,
        formatted.text,
        viewer
    );
}

fn apply_head_ui(
    runtime: &mut Runtime,
    target: &Target,
    cet: &str,
    viewer: &str,
    actions: &mut Vec<ExternalAction>,
) {
    let cfg = runtime.config.clone();
    let level = runtime.entity_level.get_level(&cfg, target);
    let attrs = runtime.level_stats.attrs.get(&target.id);
    let hp = attrs.map(|a| a.health as f64).unwrap_or(20.0);
    let max_hp = attrs.map(|a| a.max_health as f64).unwrap_or(20.0);
    let formatted = format_entity(
        target,
        level,
        hp,
        max_hp,
        &runtime.nameplate.display_overrides,
        &runtime.entity_model,
        &cfg,
    );
    if runtime.nameplate.ui_pushed.get(&target.id).is_some_and(|s| s == &formatted.text) {
        return;
    }
    runtime.nameplate.ui_pushed.insert(target.id.clone(), formatted.text.clone());
    let render = runtime.entity_model.set_display(&cfg, &target.id, "", Some(cet));
    let visible = runtime.entity_model.set_display_visible(&cfg, &target.id, false);
    crate::entity_model::emit_render_for_auto(actions, &cfg, target, &render);
    let _ = visible;
    let state = runtime.nameplate.set_name(&target.id, &formatted.text);
    push_set(&cfg, &target.id, Some(viewer), &state, actions);
    if cfg.nameplate.cet_ui_show_health {
        let state = runtime.nameplate.set_combat(&target.id);
        push_set(&cfg, &target.id, Some(viewer), &state, actions);
    } else {
        let state = runtime.nameplate.set_name_only(&target.id);
        push_set(&cfg, &target.id, Some(viewer), &state, actions);
    }
}

fn boss_bar_tick(runtime: &mut Runtime, actions: &mut Vec<ExternalAction>) {
    let viewers: Vec<ExternalPlayer> = runtime.online.values().cloned().collect();
    for viewer in viewers {
        let mut nearest: Option<(f64, Target, BossStyle, f64, f64)> = None;
        for entity in runtime.known_entities.values() {
            if entity.is_player {
                continue;
            }
            let dx = entity.x - viewer.x;
            let dy = entity.y - viewer.y;
            let dz = entity.z - viewer.z;
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq > BOSS_RANGE * BOSS_RANGE || entity.dimension != viewer.dimension {
                continue;
            }
            let Some(style) = identify_boss(
                runtime.nameplate.boss_meta.get(&entity.id),
                entity,
                &viewer.uuid,
            ) else {
                continue;
            };
            let attrs = runtime.level_stats.attrs.get(&entity.id);
            let hp = attrs.map(|a| a.health as f64).unwrap_or(20.0);
            let max = attrs.map(|a| a.max_health as f64).unwrap_or(20.0);
            if nearest.as_ref().is_none_or(|(best, ..)| dist_sq < *best) {
                nearest = Some((dist_sq, entity.clone(), style, hp, max));
            }
        }
        let bar_id = format!("nameplate:{}", viewer.uuid);
        match nearest {
            Some((_, entity, style, hp, max)) => {
                let title = boss_bar_title(&style, hp, max);
                let signature = format!("{title}|{}|{}", style.color, entity.id);
                if runtime.nameplate.boss_bars.get(&viewer.uuid).is_some_and(|s| s == &signature) {
                    continue;
                }
                runtime.nameplate.boss_bars.insert(viewer.uuid.clone(), signature);
                actions.push(ExternalAction::BossBar {
                    id: bar_id,
                    title,
                    progress: boss_bar_progress(hp, max),
                    color: style.color.to_string(),
                    overlay: "SEGMENTED_10".into(),
                });
            }
            None => {
                if runtime.nameplate.boss_bars.remove(&viewer.uuid).is_some() {
                    actions.push(ExternalAction::RemoveBossBar { id: bar_id });
                }
            }
        }
    }
}

pub fn handle(runtime: &mut Runtime, event: &ExternalEvent, actions: &mut Vec<ExternalAction>) {
    // 等级变化 -> 名牌自动刷新（同批次）。
    let changes = runtime.pending_level_changes.clone();
    for change in &changes {
        if runtime.nameplate.states.contains_key(&change.id)
            && let Some(state) = runtime.nameplate.states.get(&change.id).cloned()
        {
            push_set(&runtime.config, &change.id, None, &state, actions);
        }
    }

    match event {
        ExternalEvent::Command { player, command } => {
            let (name, args) = parse_command(command);
            if !matches!(name.as_str(), "np" | "nameplate") {
                return;
            }
            handle_command(runtime, player, &args, actions);
        }
        ExternalEvent::PlayerLeave { player } => {
            runtime.nameplate.remove(&player.uuid);
            runtime.nameplate.boss_bars.remove(&player.uuid);
            push_remove(&runtime.config, &player.uuid, None, actions);
            actions.push(ExternalAction::RemoveBossBar {
                id: format!("nameplate:{}", player.uuid),
            });
        }
        ExternalEvent::PlayerTick { tick, player } => {
            runtime.online.insert(player.uuid.clone(), player.clone());
            // 施法计时结束（20 tick/s）。
            let expired: Vec<String> = runtime
                .nameplate
                .states
                .iter()
                .filter(|(_, s)| s.cast.as_ref().is_some_and(|c| c.deadline_tick <= *tick))
                .map(|(id, _)| id.clone())
                .collect();
            for eid in expired {
                if runtime.nameplate.end_cast(&eid) {
                    emit_event(
                        &runtime.config,
                        &cast_end_payload(&eid),
                        Some(&player.uuid),
                        actions,
                    );
                }
            }
            // BossBar 每 10 tick。
            if *tick % 10 == 0 {
                boss_bar_tick(runtime, actions);
            }
            // 自动改名每 interval-ticks（每个 tick 仅跑一次）。
            let interval = runtime.config.nameplate.auto_name_interval_ticks.max(5);
            let due = runtime
                .nameplate
                .last_auto_tick
                .is_none_or(|last| *tick >= last + interval);
            if due {
                runtime.nameplate.last_auto_tick = Some(*tick);
                if runtime.config.nameplate.auto_players {
                    let state = if runtime.config.nameplate.player_name_only {
                        runtime.nameplate.set_name_only(&player.uuid)
                    } else {
                        runtime.nameplate.set_combat(&player.uuid)
                    };
                    push_set(&runtime.config, &player.uuid, Some(&player.uuid), &state, actions);
                }
                let targets: Vec<Target> = runtime.known_entities.values().cloned().collect();
                for target in targets {
                    apply_auto_name(runtime, &target, &player.uuid, actions);
                }
            }
        }
        ExternalEvent::PluginMessage { player, channel, data } => {
            if channel == BOSS_META_CHANNEL
                && let Ok(value) = serde_json::from_slice::<Value>(data)
            {
                let eid = value
                    .get("eid")
                    .and_then(Value::as_str)
                    .unwrap_or(&player.uuid)
                    .to_string();
                let meta = BossMeta {
                    wraith: value.get("wraith").and_then(Value::as_str).map(str::to_string),
                    fsm: value.get("fsm").and_then(Value::as_str).map(str::to_string),
                    guard: value.get("guard").and_then(Value::as_str).map(str::to_string),
                    display: value.get("display").and_then(Value::as_str).map(str::to_string),
                    tags: value
                        .get("tags")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
                        .unwrap_or_default(),
                    owner: value.get("owner").and_then(Value::as_str).map(str::to_string),
                };
                runtime.nameplate.boss_meta.insert(eid.clone(), meta);
                if let Some(display) = value.get("qexed:display").and_then(Value::as_str) {
                    runtime.nameplate.display_overrides.insert(eid, display.to_string());
                }
            } else if channel == PYRPC_CHANNEL
                && let Ok((event, _)) = decode_mod_event(data)
                && event == "qexed_nameplate_req"
            {
                let state = runtime.nameplate.state(&player.uuid);
                push_set(&runtime.config, &player.uuid, Some(&player.uuid), state, actions);
            }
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
    let target = runtime.target_for_command(player, args.get(2).map(String::as_str));
    let eid = target.id.clone();
    let viewer = player.uuid.clone();
    let Some(sub) = args.first().map(|s| s.to_ascii_lowercase()) else {
        actions.push(ExternalAction::SystemMessage(
            "§6[NP] §f/np nameonly（仅名字）| combat（名字+血条）| name <文案> | cast <技能> <秒> [1/0] | stop | remove".into(),
        ));
        return;
    };
    match sub.as_str() {
        "nameonly" => {
            let state = runtime.nameplate.set_name_only(&eid);
            push_set(&runtime.config, &eid, Some(&viewer), &state, actions);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[NP] §f仅名字: {}",
                target.label()
            )));
        }
        "combat" => {
            let state = runtime.nameplate.set_combat(&eid);
            push_set(&runtime.config, &eid, Some(&viewer), &state, actions);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[NP] §f名字+血条: {}",
                target.label()
            )));
        }
        "name" => {
            if args.len() < 2 {
                actions.push(ExternalAction::SystemMessage(
                    "§c用法: /np name <文案...>   例: /np name [Lv.12]骷髅王".into(),
                ));
                return;
            }
            let text = args[1..].join(" ");
            let state = runtime.nameplate.set_name(&eid, &text);
            push_set(&runtime.config, &eid, Some(&viewer), &state, actions);
            actions.push(ExternalAction::SystemMessage(format!("§6[NP] §f已设置名字: {text}")));
        }
        "cast" => {
            if args.len() < 3 {
                actions.push(ExternalAction::SystemMessage(
                    "§c用法: /np cast <技能名> <秒> [打断:1/0]".into(),
                ));
                return;
            }
            let seconds = args[2].parse::<f64>().unwrap_or(3.0);
            let ms = (seconds * 1000.0) as i64;
            let interruptible = args.get(3).is_none_or(|v| v != "0");
            let cast = runtime
                .nameplate
                .start_cast(&eid, &args[1], ms, interruptible, runtime.tick);
            emit_event(&runtime.config, &cast_payload(&eid, &cast), Some(&viewer), actions);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[NP] §f开始施法: {} {}s 可打断={interruptible}",
                args[1], args[2]
            )));
        }
        "stop" => {
            if runtime.nameplate.end_cast(&eid) {
                emit_event(&runtime.config, &cast_end_payload(&eid), Some(&viewer), actions);
            }
            actions.push(ExternalAction::SystemMessage("§6[NP] §f已打断/结束施法".into()));
        }
        "remove" => {
            runtime.nameplate.remove(&eid);
            push_remove(&runtime.config, &eid, Some(&viewer), actions);
            actions.push(ExternalAction::SystemMessage("§6[NP] §f已移除头顶 UI".into()));
        }
        "hp" => {
            let attrs = runtime.level_stats.attrs.get(&eid);
            let hp = attrs.map(|a| a.health as f64).unwrap_or(20.0);
            let state = runtime.nameplate.set_health(&eid, hp, 100.0);
            push_set(&runtime.config, &eid, Some(&viewer), &state, actions);
            actions.push(ExternalAction::SystemMessage("§6[NP] §f血量已刷新".into()));
        }
        _ => actions.push(ExternalAction::SystemMessage(
            "§6[NP] §f/np nameonly（仅名字）| combat（名字+血条）| name <文案> | cast <技能> <秒> [1/0] | stop | remove".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::level_stats;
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
    fn wraith_style_and_boss_bar_title() {
        let p1 = wraith_style(Some("boss_p1"), Some("P1_TRANSITION:120")).unwrap();
        assert_eq!(p1.name, "灵魂收割者 · 第一阶段");
        assert_eq!(p1.color, "blue");
        for (kind, fsm) in [
            ("boss_p1", Some("ARRIVAL:184")),
            ("boss_p1", Some("P2_SUMMON:300")),
            ("boss_p2", None),
        ] {
            let style = wraith_style(Some(kind), fsm).unwrap();
            assert_eq!(style.name, "灵魂收割者 · 第二阶段");
            assert_eq!(style.color, "purple");
        }
        for kind in ["zombie", "dummy", "creeper"] {
            assert!(wraith_style(Some(kind), Some("P2_IDLE:4")).is_none());
        }
        assert!(wraith_style(None, Some("P2_IDLE:4")).is_none());
        assert_eq!(boss_bar_title(&p1, 375.0, 750.0), "灵魂收割者 · 第一阶段  375/750");
        assert_eq!(boss_bar_progress(375.0, 750.0), 0.5);
    }

    #[test]
    fn payloads_match_java_fields() {
        let state = PlateState {
            name: Some("[Lv.5]僵尸".into()),
            name_only: false,
            hp: Some(10.0),
            max: Some(20.0),
            cast: None,
        };
        assert_eq!(
            set_payload("uuid-1", &state),
            json!({"event":"qexed_nameplate","action":"set","eid":"uuid-1","mode":"combat","name":"[Lv.5]僵尸","hp":10.0,"max":20.0})
        );
        let mut name_only = state.clone();
        name_only.name_only = true;
        assert_eq!(set_payload("uuid-1", &name_only)["mode"], "name");
        assert!(set_payload("uuid-1", &name_only).get("hp").is_none());
        assert_eq!(remove_payload("uuid-1")["action"], "remove");
        let cast = Cast { skill: "火球".into(), duration_ms: 200, interruptible: false, deadline_tick: 4 };
        assert_eq!(cast_payload("uuid-1", &cast)["duration_ms"], 200);
        assert_eq!(cast_end_payload("uuid-1")["action"], "cast_end");
    }

    #[test]
    fn cet_prefix_and_formatted_entity() {
        let cfg = Config::default_rpg1();
        assert_eq!(cet_prefix_of(&cfg, "§a@cet_zombie@名字"), "@cet_zombie@");
        assert_eq!(cet_prefix_of(&cfg, "@cet_zombie"), "");
        let target = Target {
            id: "m1".into(),
            is_player: false,
            entity_type: "minecraft:zombie".into(),
            dimension: "minecraft:overworld".into(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            display_name: "@cet_zombie@骷髅王".into(),
        };
        let model_state = entity_model::EntityModelState::default();
        let formatted = format_entity(&target, 5, 10.0, 20.0, &BTreeMap::new(), &model_state, &cfg);
        assert_eq!(formatted.name, "骷髅王");
        assert_eq!(formatted.text, "[Lv.5]骷髅王 10/20");
        assert_eq!(formatted.meta_line, "m1|5|骷髅王|false");
    }

    #[test]
    fn commands_generate_set_and_cast_actions() {
        let mut runtime = Runtime::default();
        let mut actions = Vec::new();
        handle(
            &mut runtime,
            &ExternalEvent::Command { player: player(), command: "/np name [Lv.12]骷髅王".into() },
            &mut actions,
        );
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SendPluginMessage { channel, .. } if channel == NAMEPLATE_EVENT || channel == PYRPC_CHANNEL)));
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SystemMessage(s) if s.contains("已设置名字"))));
        actions.clear();
        handle(
            &mut runtime,
            &ExternalEvent::Command { player: player(), command: "/np cast 火球 2 0".into() },
            &mut actions,
        );
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SystemMessage(s) if s.contains("可打断=false"))));
    }

    #[test]
    fn level_stats_import_is_present() {
        // 确保饥饿池/血量公式模块与 nameplate 在同进程共享配置。
        assert_eq!(level_stats::max_health(1, &Config::default_rpg1()), 20.0);
    }
}
