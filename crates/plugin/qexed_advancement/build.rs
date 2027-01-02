#![allow(dead_code)]
//! 编译期从**入库**的 `assets/vanilla/minecraft/advancement/*.json`（1919 条）与
//! `assets/vanilla/manifest.json` 生成强类型静态表到 `$OUT_DIR/vanilla_advancements.rs`，
//! 并由 `src/static_table.rs` `include!`。
//!
//! 数据源链路与 `qexed_recipe` 一致：
//! `joined-26.4.1.jar` --(tools/export_advancements.py)--> 入库 `assets/vanilla/`
//! --(本 build.rs + 共享 src/parse.rs)--> `$OUT_DIR/vanilla_advancements.rs`。
//! 生成物与官方 jar 均不入库；CI 只读入库资产即可完成编译。
//! `assets/vanilla/icon_wire.json` 保存由 `tools/AdvancementOracle.java` 从 26.4.1
//! 官方注册表导出的图标线格式映射（1686 物品 ID + 2 组件补丁）。
//! `cargo:rerun-if-changed` 指向入库资产、导出器与共享解析模块。

#[path = "src/model.rs"]
mod model;
#[path = "src/parse.rs"]
mod parse;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use model::VANILLA_ADVANCEMENT_COUNT;
use serde_json::Value;

fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|err| panic!("bad dir entry in {}: {err}", dir.display()))
            .path();
        if path.is_dir() {
            collect_json_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            out.push(path);
        }
    }
}

fn rerun_if_changed(path: impl std::fmt::Display) {
    use std::io::stdout;
    let mut out = stdout().lock();
    let _ = writeln!(out, "cargo:rerun-if-changed={path}");
}

#[derive(Default)]
struct Pool {
    strings: Vec<String>,
    index: BTreeMap<String, u16>,
}

impl Pool {
    fn string(&mut self, value: &str) -> u16 {
        if let Some(&idx) = self.index.get(value) {
            return idx;
        }
        let idx = u16::try_from(self.strings.len()).expect("string pool exceeds u16");
        self.strings.push(value.to_string());
        self.index.insert(value.to_string(), idx);
        idx
    }

    fn optional(&mut self, value: Option<&str>) -> u16 {
        value.map_or(u16::MAX, |v| self.string(v))
    }
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "odd hex length");
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

fn canonical_icon_key(icon: &model::IconTemplate) -> String {
    let mut map = serde_json::Map::new();
    if let Some(components) = &icon.components {
        map.insert("components".to_string(), components.clone());
    }
    map.insert("id".to_string(), Value::String(icon.id.clone()));
    serde_json::to_string(&Value::Object(map)).expect("canonical icon JSON")
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let assets = manifest_dir.join("assets/vanilla");
    let advancement_dir = assets.join("minecraft/advancement");
    let asset_manifest_path = assets.join("manifest.json");
    let icon_wire_path = assets.join("icon_wire.json");
    let oracle_vectors_path = assets.join("oracle_vectors.tsv");

    for path in [
        Path::new("build.rs"),
        Path::new("plugin.toml"),
        Path::new("src/model.rs"),
        Path::new("src/parse.rs"),
        Path::new("tools/export_advancements.py"),
        Path::new("tools/AdvancementOracle.java"),
        &asset_manifest_path,
        &advancement_dir,
        &icon_wire_path,
        &oracle_vectors_path,
    ] {
        rerun_if_changed(path.display());
    }

    let asset_manifest_text = fs::read_to_string(&asset_manifest_path)
        .expect("assets/vanilla/manifest.json missing; run tools/export_advancements.py");
    let asset_manifest: Value = serde_json::from_str(&asset_manifest_text)
        .expect("invalid assets/vanilla/manifest.json");
    let expected_sha256 = asset_manifest
        .get("sha256")
        .and_then(Value::as_str)
        .expect("manifest missing sha256");

    let mut paths: Vec<PathBuf> = Vec::new();
    collect_json_files(&advancement_dir, &mut paths);
    paths.sort();
    let mut files = Vec::with_capacity(paths.len());
    for path in &paths {
        let rel = path
            .strip_prefix(&assets)
            .expect("advancement path under assets")
            .to_string_lossy()
            .replace('\\', "/");
        let id = format!(
            "minecraft:{}",
            rel.strip_prefix("minecraft/advancement/")
                .expect("advancement relative path")
                .strip_suffix(".json")
                .expect("advancement .json suffix")
        );
        let bytes = fs::read(path)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        files.push((id, bytes));
    }
    assert_eq!(
        files.len(),
        VANILLA_ADVANCEMENT_COUNT,
        "expected {} vanilla advancements, got {}",
        VANILLA_ADVANCEMENT_COUNT,
        files.len()
    );
    let sha256 = parse::canonical_sha256(&files);
    assert_eq!(sha256, expected_sha256, "assets/vanilla drift against manifest.json");

    let wire: Value = serde_json::from_str(
        &fs::read_to_string(&icon_wire_path).expect("assets/vanilla/icon_wire.json missing"),
    )
    .expect("invalid icon_wire.json");
    let item_ids: BTreeMap<String, u32> = wire
        .get("items")
        .and_then(Value::as_object)
        .expect("icon_wire.json missing items")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_u64().expect("numeric item id") as u32))
        .collect();
    let patches: BTreeMap<String, String> = wire
        .get("patches")
        .and_then(Value::as_object)
        .expect("icon_wire.json missing patches")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().expect("hex patch").to_string()))
        .collect();

    let mut pool = Pool::default();
    let mut parsed = Vec::with_capacity(files.len());
    for (id, bytes) in &files {
        let value: Value = serde_json::from_slice(bytes)
            .unwrap_or_else(|err| panic!("invalid JSON {id}: {err}"));
        let advancement = parse::parse_advancement_json(id, &value)
            .unwrap_or_else(|err| panic!("invalid advancement {id}: {err}"));
        assert!(advancement.rewards.loot.is_empty() && advancement.rewards.function.is_none(),
            "unexpected loot/function reward in vanilla {id}");
        assert!(advancement.groups.is_empty(), "unexpected groups in vanilla {id}");
        // 校验图标线格式映射齐全。
        if let Some(display) = &advancement.display {
            assert!(
                item_ids.contains_key(&display.icon.id),
                "missing 26.4.1 item id for icon {} in {id}",
                display.icon.id
            );
            if display.icon.components.is_some() {
                let key = canonical_icon_key(&display.icon);
                assert!(
                    patches.contains_key(&key),
                    "missing official DataComponentPatch for icon components in {id}: {key}"
                );
            }
        }
        parsed.push(advancement);
    }

    let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, adv) in parsed.iter().enumerate() {
        assert!(by_id.insert(adv.id.clone(), idx).is_none(), "duplicate id {}", adv.id);
    }
    // 校验 parent 引用存在且无环。
    for (idx, adv) in parsed.iter().enumerate() {
        if let Some(parent) = &adv.parent {
            assert!(by_id.contains_key(parent), "missing parent {parent} for {}", adv.id);
            let mut cur = Some(parent.as_str());
            let mut seen = BTreeSet::new();
            seen.insert(idx);
            while let Some(pid) = cur {
                let pidx = by_id[pid];
                assert!(seen.insert(pidx), "parent cycle at {}", adv.id);
                cur = parsed[pidx].parent.as_deref();
            }
        }
    }

    let mut children: Vec<Vec<u16>> = vec![Vec::new(); parsed.len()];
    for (idx, adv) in parsed.iter().enumerate() {
        if let Some(parent) = &adv.parent {
            let pidx = by_id[parent];
            children[pidx].push(u16::try_from(idx).expect("advancement index exceeds u16"));
        }
    }
    let mut children_offsets = Vec::with_capacity(parsed.len() + 1);
    let mut children_flat = Vec::new();
    for list in &children {
        children_offsets.push(u32::try_from(children_flat.len()).expect("children offset exceeds u32"));
        children_flat.extend_from_slice(list);
    }
    children_offsets.push(u32::try_from(children_flat.len()).expect("children offset exceeds u32"));

    let mut displays = Vec::new();
    let mut criteria = Vec::new();
    let mut requirements = Vec::new();
    let mut reward_recipes = Vec::new();
    let mut static_advancements = Vec::with_capacity(parsed.len());
    let mut display_count = 0usize;
    let mut criteria_count = 0usize;
    let mut trigger_set = BTreeSet::new();

    for (idx, adv) in parsed.iter().enumerate() {
        let id_idx = pool.string(&adv.id);
        let parent_idx = adv.parent.as_deref().map_or(u16::MAX, |p| pool.string(p));
        let display_idx = match &adv.display {
            None => u16::MAX,
            Some(d) => {
                display_count += 1;
                let key = canonical_icon_key(&d.icon);
                let icon_patch_hex = d.icon.components.as_ref().map(|_| patches[&key].as_str());
                let icon_components = d.icon.components.as_ref().map(|c| {
                    pool.string(&serde_json::to_string(c).expect("canonical components JSON"))
                });
                let disp = display_idx(&mut pool, d, icon_components, icon_patch_hex);
                let assigned = u16::try_from(displays.len()).expect("display pool exceeds u16");
                displays.push(disp);
                assigned
            }
        };

        let criteria_start = u32::try_from(criteria.len()).expect("criteria offset exceeds u32");
        let criteria_len = u16::try_from(adv.criteria.len()).expect("criteria length exceeds u16");
        for (name, c) in &adv.criteria {
            trigger_set.insert(c.trigger.clone());
            criteria_count += 1;
            let conditions = c.conditions.as_ref().map(|v| {
                pool.string(&serde_json::to_string(v).expect("canonical conditions JSON"))
            });
            criteria.push(StaticCriterion {
                name: pool.string(name),
                trigger: pool.string(&c.trigger),
                conditions: conditions.unwrap_or(u16::MAX),
            });
        }

        let requirements_start = u32::try_from(requirements.len()).expect("requirements offset exceeds u32");
        let requirements_len = u16::try_from(adv.requirements.len()).expect("requirements length exceeds u16");
        for (gi, group) in adv.requirements.iter().enumerate() {
            if gi > 0 {
                requirements.push(u16::MAX);
            }
            for name in group {
                requirements.push(pool.string(name));
            }
        }
        let requirements_span = u16::try_from(requirements.len() - requirements_start as usize)
            .expect("requirements span exceeds u16");

        let rewards_start = u32::try_from(reward_recipes.len()).expect("rewards offset exceeds u32");
        let rewards_len = u16::try_from(adv.rewards.recipes.len()).expect("rewards length exceeds u16");
        for recipe in &adv.rewards.recipes {
            reward_recipes.push(pool.string(recipe));
        }

        let _ = idx;
        static_advancements.push(format!(
            "    StaticAdvancement {{ id: {id_idx}, parent: {parent_idx}, display: {display_idx}, \
             criteria_start: {criteria_start}, criteria_len: {criteria_len}, \
             requirements_start: {requirements_start}, requirements_len: {requirements_len}, \
             requirements_span: {requirements_span}, \
             rewards_start: {rewards_start}, rewards_len: {rewards_len}, \
             experience: {}, sends_telemetry_event: {} }},",
            adv.rewards.experience, adv.sends_telemetry_event
        ));
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let out_path = out_dir.join("vanilla_advancements.rs");
    let mut out = BufWriter::new(fs::File::create(&out_path).expect("create vanilla_advancements.rs"));
    writeln!(out, "// @generated by qexed_advancement/build.rs; do not edit.").expect("write");
    writeln!(out, "// source: {sha256}").expect("write");
    writeln!(
        out,
        "pub(crate) const VANILLA_MANIFEST: VanillaManifest = VanillaManifest {{ \
         count: {}, sha256: {sha256:?}, display_count: {display_count}, \
         criteria_count: {criteria_count}, trigger_count: {} }};",
        parsed.len(),
        trigger_set.len()
    )
    .expect("write");

    writeln!(out, "pub(crate) const VANILLA_STRINGS: &[&str] = &[").expect("write");
    for value in &pool.strings {
        writeln!(out, "    {value:?},").expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_DISPLAYS: &[StaticDisplay] = &[").expect("write");
    for d in &displays {
        writeln!(out, "    {d},").expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_CRITERIA: &[StaticCriterion] = &[").expect("write");
    for c in &criteria {
        writeln!(out, "    StaticCriterion {{ name: {}, trigger: {}, conditions: {} }},", c.name, c.trigger, c.conditions)
            .expect("write");
    }
    writeln!(out, "];").expect("write");

    write_u16_array(&mut out, "VANILLA_REQUIREMENTS", &requirements);
    write_u16_array(&mut out, "VANILLA_REWARD_RECIPES", &reward_recipes);
    write_u32_array(&mut out, "VANILLA_CHILDREN_OFFSETS", &children_offsets);
    write_u16_array(&mut out, "VANILLA_CHILDREN", &children_flat);
    writeln!(out, "pub(crate) const VANILLA_ADVANCEMENTS: &[StaticAdvancement] = &[").expect("write");
    for line in &static_advancements {
        writeln!(out, "{line}").expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_ICON_WIRE: &[(&str, u32, &str)] = &[").expect("write");
    for (item, id) in &item_ids {
        let patch = patches
            .iter()
            .find(|(key, _)| {
                let v: Value = serde_json::from_str(key).expect("valid icon components JSON");
                v.get("id").and_then(Value::as_str) == Some(item.as_str())
            })
            .map_or("", |(_, hex)| hex.as_str());
        hex_to_bytes(patch); // 编译期校验十六进制有效性
        writeln!(out, "    ({item:?}, {id}, {patch:?}),").expect("write");
    }
    writeln!(out, "];").expect("write");
    writeln!(out, "pub(crate) const VANILLA_KNOWN_PATCHES: &[&str] = &[").expect("write");
    for patch in patches.values() {
        hex_to_bytes(patch);
        writeln!(out, "    {patch:?},").expect("write");
    }
    writeln!(out, "];").expect("write");
    out.flush().expect("flush vanilla_advancements.rs");
}

#[derive(Clone, Copy)]
struct StaticDisplay {
    icon: u16,
    icon_count: u16,
    icon_components: u16,
    icon_patch_hex: u16,
    title: u16,
    description: u16,
    frame: u8,
    background: u16,
    flags: u8,
}

impl std::fmt::Display for StaticDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "StaticDisplay {{ icon: {}, icon_count: {}, icon_components: {}, icon_patch_hex: {}, \
             title: {}, description: {}, frame: {}, background: {}, flags: {} }}",
            self.icon, self.icon_count, self.icon_components, self.icon_patch_hex,
            self.title, self.description, self.frame, self.background, self.flags
        )
    }
}

#[derive(Clone, Copy)]
struct StaticCriterion {
    name: u16,
    trigger: u16,
    conditions: u16,
}

fn display_idx(
    pool: &mut Pool,
    d: &model::DisplayInfo,
    icon_components: Option<u16>,
    icon_patch_hex: Option<&str>,
) -> StaticDisplay {
    let flags = u8::from(d.show_toast)
        | (u8::from(d.announce_to_chat) << 1)
        | (u8::from(d.hidden) << 2);
    StaticDisplay {
        icon: pool.string(&d.icon.id),
        icon_count: u16::try_from(d.icon.count.clamp(1, 99)).expect("icon count fits u16"),
        icon_components: icon_components.unwrap_or(u16::MAX),
        icon_patch_hex: pool.optional(icon_patch_hex),
        title: pool.string(&d.title),
        description: pool.string(&d.description),
        frame: d.frame.id(),
        background: pool.optional(d.background.as_deref()),
        flags,
    }
}

fn write_u16_array(out: &mut impl Write, name: &str, values: &[u16]) {
    write!(out, "pub(crate) const {name}: &[u16] = &[").expect("write");
    for (i, value) in values.iter().enumerate() {
        if i % 24 == 0 {
            write!(out, "\n    ").expect("write");
        }
        write!(out, "{value}, ").expect("write");
    }
    writeln!(out, "\n];").expect("write");
}

fn write_u32_array(out: &mut impl Write, name: &str, values: &[u32]) {
    write!(out, "pub(crate) const {name}: &[u32] = &[").expect("write");
    for (i, value) in values.iter().enumerate() {
        if i % 24 == 0 {
            write!(out, "\n    ").expect("write");
        }
        write!(out, "{value}, ").expect("write");
    }
    writeln!(out, "\n];").expect("write");
}
