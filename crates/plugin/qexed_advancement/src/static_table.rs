//! 编译期静态化原版成就表（`include!` `$OUT_DIR/vanilla_advancements.rs`，生成物不入库）。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::model::{Advancement, Criterion, DisplayInfo, Frame, IconTemplate, Rewards};

#[derive(Debug, Clone, Copy)]
pub struct VanillaManifest {
    pub count: usize,
    pub sha256: &'static str,
    pub display_count: usize,
    pub criteria_count: usize,
    pub trigger_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticAdvancement {
    pub(crate) id: u16,
    pub(crate) parent: u16,
    pub(crate) display: u16,
    pub(crate) criteria_start: u32,
    pub(crate) criteria_len: u16,
    pub(crate) requirements_start: u32,
    pub(crate) requirements_len: u16,
    pub(crate) requirements_span: u16,
    pub(crate) rewards_start: u32,
    pub(crate) rewards_len: u16,
    pub(crate) experience: u32,
    pub(crate) sends_telemetry_event: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticDisplay {
    pub(crate) icon: u16,
    pub(crate) icon_count: u16,
    pub(crate) icon_components: u16,
    pub(crate) icon_patch_hex: u16,
    pub(crate) title: u16,
    pub(crate) description: u16,
    pub(crate) frame: u8,
    pub(crate) background: u16,
    pub(crate) flags: u8,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticCriterion {
    pub(crate) name: u16,
    pub(crate) trigger: u16,
    pub(crate) conditions: u16,
}

include!(concat!(env!("OUT_DIR"), "/vanilla_advancements.rs"));

/// 编译期从官方 jar 导出的原版图标组件补丁（原始 hex，解码后字节）。
pub(crate) static KNOWN_PATCHES: std::sync::LazyLock<Vec<(Vec<u8>, Vec<u8>)>> =
    std::sync::LazyLock::new(|| {
        VANILLA_KNOWN_PATCHES
            .iter()
            .map(|hex| {
                let bytes = decode_hex_patch(hex).expect("valid known patch hex");
                (bytes.clone(), bytes)
            })
            .collect()
    });

/// 编译期清单（数量、规范化 SHA-256、显示/条件/触发器统计）。
#[must_use]
pub const fn manifest() -> VanillaManifest {
    VANILLA_MANIFEST
}

fn string(idx: u16) -> &'static str {
    VANILLA_STRINGS[idx as usize]
}

fn opt_string(idx: u16) -> Option<&'static str> {
    (idx != u16::MAX).then(|| string(idx))
}

fn json_value(idx: u16) -> Option<Value> {
    opt_string(idx).map(|raw| {
        serde_json::from_str(raw).unwrap_or_else(|err| panic!("invalid static JSON {raw}: {err}"))
    })
}

/// 查表获得 26.4.1 物品注册表的数字 ID。
#[must_use]
pub fn vanilla_item_id(item: &str) -> Option<u32> {
    VANILLA_ICON_WIRE
        .binary_search_by_key(&item, |(id, _, _)| *id)
        .ok()
        .map(|idx| VANILLA_ICON_WIRE[idx].1)
}

/// 反向查表：数字 ID → 物品资源 ID。
#[must_use]
pub fn vanilla_item_name(id: u32) -> Option<&'static str> {
    VANILLA_ICON_WIRE
        .iter()
        .find(|(_, numeric, _)| *numeric == id)
        .map(|(name, _, _)| *name)
}

/// 查表获得官方 `DataComponentPatch.STREAM_CODEC` 十六进制字节（仅含组件的图标有值）。
#[must_use]
pub fn vanilla_icon_patch_hex(item: &str) -> Option<&'static str> {
    let idx = VANILLA_ICON_WIRE
        .binary_search_by_key(&item, |(id, _, _)| *id)
        .ok()?;
    let patch = VANILLA_ICON_WIRE[idx].2;
    (!patch.is_empty()).then_some(patch)
}

/// 解码静态表中的十六进制组件补丁。
#[must_use]
pub fn decode_hex_patch(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect()
}

/// 还原第 `idx` 条编译期静态成就（含父子关系）。
#[must_use]
pub fn advancement_at(idx: usize) -> Advancement {
    let entry = VANILLA_ADVANCEMENTS[idx];
    let display = opt_string(entry.display).map(|_| {
        let d = VANILLA_DISPLAYS[entry.display as usize];
        let patch_hex = opt_string(d.icon_patch_hex).map(str::to_string);
        let icon = IconTemplate {
            id: string(d.icon).to_string(),
            count: u32::from(d.icon_count),
            components: json_value(d.icon_components),
            patch_hex,
        };
        DisplayInfo {
            icon,
            title: string(d.title).to_string(),
            description: string(d.description).to_string(),
            frame: Frame::from_id(d.frame).unwrap_or_default(),
            background: opt_string(d.background).map(str::to_string),
            show_toast: d.flags & 1 != 0,
            announce_to_chat: d.flags & 2 != 0,
            hidden: d.flags & 4 != 0,
        }
    });

    let mut criteria = BTreeMap::new();
    let start = entry.criteria_start as usize;
    for c in &VANILLA_CRITERIA[start..start + entry.criteria_len as usize] {
        criteria.insert(
            string(c.name).to_string(),
            Criterion { trigger: string(c.trigger).to_string(), conditions: json_value(c.conditions) },
        );
    }

    let rstart = entry.requirements_start as usize;
    let mut requirements = Vec::with_capacity(entry.requirements_len as usize);
    requirements.push(Vec::new());
    for &name in &VANILLA_REQUIREMENTS[rstart..rstart + entry.requirements_span as usize] {
        if name == u16::MAX {
            if requirements.len() == entry.requirements_len as usize {
                break;
            }
            requirements.push(Vec::new());
        } else {
            requirements
                .last_mut()
                .expect("requirement group")
                .push(string(name).to_string());
        }
    }

    let reward_start = entry.rewards_start as usize;
    let recipes = VANILLA_REWARD_RECIPES[reward_start..reward_start + entry.rewards_len as usize]
        .iter()
        .map(|&idx| string(idx).to_string())
        .collect();

    let cstart = children_offsets_start(idx);
    let cend = children_offsets_start(idx + 1);
    let children = VANILLA_CHILDREN[cstart..cend]
        .iter()
        .map(|&child| string(VANILLA_ADVANCEMENTS[child as usize].id).to_string())
        .collect();

    Advancement {
        id: string(entry.id).to_string(),
        parent: opt_string(entry.parent).map(str::to_string),
        children,
        display,
        criteria,
        requirements,
        rewards: Rewards { experience: entry.experience, recipes, loot: Vec::new(), function: None },
        groups: Vec::new(),
        sends_telemetry_event: entry.sends_telemetry_event,
    }
}

fn children_offsets_start(idx: usize) -> usize {
    VANILLA_CHILDREN_OFFSETS[idx] as usize
}

/// 构造全部 1919 条原版成就（`BTreeMap<ID, Advancement>`）。
#[must_use]
pub fn vanilla_advancements() -> BTreeMap<String, Advancement> {
    (0..VANILLA_ADVANCEMENTS.len())
        .map(|idx| {
            let adv = advancement_at(idx);
            (adv.id.clone(), adv)
        })
        .collect()
}

/// 静态表条目数。
#[must_use]
pub const fn len() -> usize {
    VANILLA_ADVANCEMENTS.len()
}
