//! `--check` 等价性测试：编译期静态表 vs 入库资产逐字段对比；
//! 本地存在官方 jar 时额外与 jar 逐字段对比（CI 无 jar 时自动跳过）。

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use qexed_advancement::codec::{
    PositionedAdvancement, UpdateAdvancements, decode_update_advancements, encode_update_advancements,
};
use qexed_advancement::jar::Jar;
use qexed_advancement::model::VANILLA_ADVANCEMENT_COUNT;
use qexed_advancement::parse::{canonical_sha256, parse_advancement_json};
use qexed_advancement::registration::VanillaAdvancementProvider;
use qexed_advancement::static_table;
use qexed_advancement::triggers::{
    SUPPORTED_TRIGGERS, VANILLA_TRIGGERS, normalize_trigger, trigger_support,
};
use qexed_advancement::{AdvancementProvider, Frame, TriggerSupport, VANILLA_JAR_REL};

fn collect_assets(base: &PathBuf, dir: &PathBuf, out: &mut Vec<(String, Vec<u8>)>) {
    let entries = std::fs::read_dir(dir).expect("read committed advancement assets");
    for entry in entries {
        let path = entry.expect("valid dir entry").path();
        if path.is_dir() {
            collect_assets(base, &path, out);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            let rel = path
                .strip_prefix(base)
                .expect("asset under base")
                .to_string_lossy()
                .replace('\\', "/");
            let id = format!(
                "minecraft:{}",
                rel.strip_prefix("minecraft/advancement/")
                    .expect("advancement relative path")
                    .strip_suffix(".json")
                    .expect("advancement .json suffix")
            );
            out.push((id, std::fs::read(&path).expect("read asset JSON")));
        }
    }
}

fn asset_files() -> Vec<(String, Vec<u8>)> {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/vanilla");
    let mut files = Vec::new();
    collect_assets(&base, &base.join("minecraft/advancement"), &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

/// 仅本地存在官方 jar 时返回 `Some`；可由 `QEXED_ADVANCEMENT_JAR` 覆盖以模拟 CI 无 jar 环境。
fn optional_jar() -> Option<Jar> {
    let path = std::env::var_os("QEXED_ADVANCEMENT_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(VANILLA_JAR_REL));
    path.is_file().then(|| Jar::open(&path).expect("valid official jar"))
}

#[test]
fn check_static_table_equals_official_jar_field_by_field() {
    let files = asset_files();
    assert_eq!(files.len(), VANILLA_ADVANCEMENT_COUNT);
    assert_eq!(static_table::len(), VANILLA_ADVANCEMENT_COUNT);
    let manifest = static_table::manifest();
    assert_eq!(manifest.count, VANILLA_ADVANCEMENT_COUNT);
    let sha256 = canonical_sha256(&files);
    assert_eq!(manifest.sha256, sha256, "static table SHA-256 drift against committed assets");

    let asset_manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/vanilla/manifest.json"),
        )
        .expect("assets/vanilla/manifest.json"),
    )
    .expect("valid manifest.json");
    assert_eq!(asset_manifest["sha256"].as_str(), Some(sha256.as_str()));
    assert_eq!(asset_manifest["advancement_count"].as_u64(), Some(1919));

    // 本地存在官方 jar 时，逐字段验证入库资产与官方 jar 完全一致。
    if let Some(jar) = optional_jar() {
        let jar_files = jar.advancement_files().expect("advancement files in official jar");
        assert_eq!(jar_files.len(), files.len());
        for ((asset_id, asset_bytes), (jar_id, jar_bytes)) in files.iter().zip(jar_files.iter()) {
            assert_eq!(asset_id, jar_id);
            let a: serde_json::Value = serde_json::from_slice(asset_bytes).expect("valid asset JSON");
            let b: serde_json::Value = serde_json::from_slice(jar_bytes).expect("valid jar JSON");
            assert_eq!(a, b, "asset vs jar drift at {asset_id}");
        }
    }

    // 预先从所有 JSON 的 parent 字段派生 children，再逐字段与静态表比对。
    let mut expected_list = Vec::with_capacity(files.len());
    let mut children_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, bytes) in &files {
        let raw: serde_json::Value = serde_json::from_slice(bytes).expect("valid JSON");
        let expected = parse_advancement_json(id, &raw).expect("valid advancement");
        if let Some(parent) = &expected.parent {
            children_map.entry(parent.clone()).or_default().push(id.clone());
        }
        expected_list.push((raw, expected));
    }
    for names in children_map.values_mut() {
        names.sort();
    }

    let static_map = static_table::vanilla_advancements();
    assert_eq!(static_map.len(), VANILLA_ADVANCEMENT_COUNT);
    let mut display_count = 0usize;
    let mut criteria_count = 0usize;
    let mut triggers = BTreeSet::new();

    for (idx, (_raw, mut expected)) in expected_list.into_iter().enumerate() {
        let id = expected.id.clone();
        expected.children = children_map.get(&id).cloned().unwrap_or_default();
        let actual = static_table::advancement_at(idx);
        assert_eq!(actual.id, expected.id, "id mismatch at {idx}");
        assert_eq!(actual.parent, expected.parent, "parent mismatch at {id}");
        assert_eq!(actual.children, expected.children, "children mismatch at {id}");
        let mut actual_display = actual.display.clone();
        let mut expected_display = expected.display.clone();
        if let (Some(a), Some(e)) = (&mut actual_display, &mut expected_display) {
            // patch_hex 来自 icon_wire.json 的线格式映射，不属于原版成就 JSON 字段。
            a.icon.patch_hex = None;
            e.icon.patch_hex = None;
        }
        assert_eq!(actual_display, expected_display, "display mismatch at {id}");
        if let Some(display) = &actual.display
            && display.icon.components.is_some()
        {
            assert!(display.icon.patch_hex.is_some(), "missing official icon patch for {id}");
        }
        assert_eq!(actual.criteria, expected.criteria, "criteria mismatch at {id}");
        assert_eq!(actual.requirements, expected.requirements, "requirements mismatch at {id}");
        assert_eq!(actual.rewards, expected.rewards, "rewards mismatch at {id}");
        assert_eq!(actual.groups, expected.groups, "groups mismatch at {id}");
        assert_eq!(actual.sends_telemetry_event, expected.sends_telemetry_event, "telemetry mismatch at {id}");
        assert_eq!(static_map.get(&id).map(|a| a.id.as_str()), Some(expected.id.as_str()));
        if expected.display.is_some() {
            display_count += 1;
        }
        criteria_count += expected.criteria.len();
        for c in expected.criteria.values() {
            triggers.insert(c.trigger.clone());
        }
    }
    assert_eq!(manifest.display_count, display_count);
    assert_eq!(manifest.criteria_count, criteria_count);
    assert_eq!(manifest.trigger_count, triggers.len());
    assert_eq!(triggers.len(), VANILLA_TRIGGERS.len());
    assert_eq!(VANILLA_TRIGGERS.iter().copied().collect::<BTreeSet<_>>(), triggers.iter().map(String::as_str).collect());
}

#[test]
fn check_trigger_classification_and_frame_distribution() {
    let files = asset_files();
    let mut frames = [0usize; 3];
    let mut evaluated_criteria = 0usize;
    let mut data_only_criteria = 0usize;
    for (id, bytes) in &files {
        let raw: serde_json::Value = serde_json::from_slice(bytes).expect("valid JSON");
        let adv = parse_advancement_json(id, &raw).expect("valid advancement");
        if let Some(display) = &adv.display {
            frames[display.frame.id() as usize] += 1;
        }
        for c in adv.criteria.values() {
            match trigger_support(&c.trigger) {
                TriggerSupport::Evaluated => evaluated_criteria += 1,
                TriggerSupport::DataOnly => data_only_criteria += 1,
            }
        }
    }
    assert_eq!(frames, [92, 25, 10]); // task / challenge / goal
    assert_eq!(SUPPORTED_TRIGGERS.len(), 10);
    assert_eq!(VANILLA_TRIGGERS.len(), 54);
    assert!(evaluated_criteria > 0 && data_only_criteria > 0);
    assert_eq!(normalize_trigger("inventory_change"), "minecraft:inventory_changed");
    assert_eq!(normalize_trigger("enchant_item"), "minecraft:enchanted_item");
    assert_eq!(normalize_trigger("fish_caught"), "minecraft:fishing_rod_hooked");
    assert_eq!(Frame::from_id(2), Some(Frame::Goal));
    assert_eq!(Frame::Challenge.as_str(), "challenge");
}

#[test]
fn all_1919_vanilla_advancements_encode_decode_through_779_update_packet() {
    let provider = VanillaAdvancementProvider;
    let advs = provider.advancements();
    assert_eq!(advs.len(), VANILLA_ADVANCEMENT_COUNT);
    let positions = qexed_advancement::AdvancementRegistry::default().layout_positions();
    let added: Vec<PositionedAdvancement> = advs
        .iter()
        .map(|adv| {
            let (x, y) = positions.get(&adv.id).copied().unwrap_or((0.0, 0.0));
            PositionedAdvancement::from_advancement(adv, x, y).expect("vanilla icon wire data")
        })
        .collect();
    // 官方单帧上限 8 MiB；按 128 条分批发送全部 1919 条并逐帧往返。
    let mut seen = 0usize;
    for chunk in added.chunks(128) {
        let packet = UpdateAdvancements::full(chunk.to_vec(), Default::default());
        let bytes = encode_update_advancements(&packet).expect("encode vanilla chunk");
        let decoded = decode_update_advancements(&bytes).expect("decode vanilla chunk");
        assert_eq!(decoded, packet);
        assert_eq!(encode_update_advancements(&decoded).expect("re-encode"), bytes);
        seen += decoded.added.len();
    }
    assert_eq!(seen, VANILLA_ADVANCEMENT_COUNT);
}
