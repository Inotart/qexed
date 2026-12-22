//! 静态映射表与 MappingData 真实行为测试。

use std::collections::HashSet;

use qexed_translate::mappings_generated as mg;
use qexed_translate::{MappingData, MappingKind, TranslationContext};

#[test]
fn alias_779_matches_778_for_every_registry() {
    assert_eq!(mg::resolve_protocol(779), Some(778));
    assert_eq!(mg::resolve_protocol(778), Some(778));
    assert_eq!(mg::registries_for_protocol(779), mg::registries_for_protocol(778));

    for registry in mg::registries_for_protocol(778) {
        let len = mg::REGISTRY_TABLES
            .iter()
            .find(|t| t.protocol == 778 && t.registry == *registry)
            .map(|t| t.ids.len())
            .unwrap_or(0);
        for id in [0, 1, len / 2, len.saturating_sub(1)] {
            assert_eq!(
                mg::id_to_identifier(779, registry, id as i32),
                mg::id_to_identifier(778, registry, id as i32),
                "registry={registry} id={id}"
            );
        }
    }

    let data = MappingData::for_protocol(779);
    assert_eq!(
        data.identifier_for_id(779, "blockstates", 0),
        Some("air")
    );
    assert_eq!(
        data.id_for_identifier(779, "blockstates", "stone"),
        Some(1)
    );
    assert_eq!(data.lookup_id(778, "items", 1), Some(1));
    assert_eq!(data.lookup_id(779, "items", 1), Some(1));
}

#[test]
fn unsupported_4_and_5_return_none_without_panic() {
    for proto in [4, 5] {
        assert_eq!(mg::resolve_protocol(proto), None);
        assert_eq!(mg::id_to_identifier(proto, "blocks", 0), None);
        assert_eq!(mg::id_to_identifier(proto, "items", 1), None);
        assert_eq!(mg::identifier_to_id(proto, "blocks", "stone"), None);
        assert_eq!(mg::registries_for_protocol(proto), &[] as &[&str]);
        let data = MappingData::for_protocol(proto);
        assert_eq!(data.lookup_id(proto, "items", 1), None);
        assert_eq!(data.identifier_for_id(proto, "sounds", 0), None);
    }
    // 未收录的协议号同样安全返回 None
    assert_eq!(mg::id_to_identifier(9999, "items", 0), None);
    assert_eq!(mg::id_to_identifier(778, "items", -1), None);
    assert_eq!(mg::id_to_identifier(778, "items", i32::MAX), None);
    assert_eq!(mg::identifier_to_id(778, "items", "minecraft:__absent__"), None);
}

#[test]
fn representative_protocol_roundtrips() {
    // 47 / 1.8：仅 sounds 为数组注册表；blocks/items 为稀疏旧版数值表（EXTRA_ENTRIES）
    assert_eq!(mg::id_to_identifier(47, "sounds", 0), Some("ambient.cave.cave"));
    assert_eq!(
        mg::identifier_to_id(47, "sounds", "ambient.cave.cave"),
        Some(0)
    );
    assert_eq!(mg::id_to_identifier(47, "blocks", 0), None);
    assert_eq!(mg::extra_entry(47, "sounds", "0"), None);

    // 340 / 1.12.2 别名到 335 / 1.12
    assert_eq!(mg::resolve_protocol(340), Some(335));
    assert_eq!(
        mg::id_to_identifier(340, "sounds", 0),
        Some("ambient.cave")
    );
    assert_eq!(
        mg::identifier_to_id(340, "sounds", "ambient.cave"),
        Some(0)
    );
    assert_eq!(mg::extra_entry(340, "blocks", "16"), Some("stone"));
    assert_eq!(mg::extra_entry(340, "items", "0"), Some("air"));
    assert_eq!(mg::extra_entry(340, "items", "25100330"), Some("zombie_villager_spawn_egg"));
    assert!(mg::extra_registry_json(340, "block_tags").is_some());

    // 764 / 1.20.2
    for (registry, id, ident) in [
        ("blocks", 1, "stone"),
        ("items", 1, "stone"),
        ("entities", 0, "allay"),
        ("blockstates", 0, "air"),
        ("sounds", 0, "entity.allay.ambient_with_item"),
        ("menus", 0, "generic_9x1"),
    ] {
        assert_eq!(mg::id_to_identifier(764, registry, id), Some(ident));
        assert_eq!(mg::identifier_to_id(764, registry, ident), Some(id));
    }

    // 775 / 26.1
    for (registry, id, ident) in [
        ("blocks", 1, "stone"),
        ("items", 1, "stone"),
        ("data_component_type", 0, "custom_data"),
        ("blockstates", 0, "air"),
        ("slot_displays", 1, "any_fuel"),
    ] {
        assert_eq!(mg::id_to_identifier(775, registry, id), Some(ident));
        assert_eq!(mg::identifier_to_id(775, registry, ident), Some(id));
    }

    // 778 / 26.4 与 779 / 26.4.1（别名）
    for proto in [778, 779] {
        for (registry, id, ident) in [
            ("blocks", 1, "stone"),
            ("items", 1, "stone"),
            ("blockstates", 0, "air"),
            ("data_component_type", 0, "custom_data"),
            ("fluids", 1, "water"),
            ("mob_effects", 0, "speed"),
            ("potions", 0, "water"),
            ("game_rule", 0, mg::id_to_identifier(778, "game_rule", 0).unwrap()),
        ] {
            assert_eq!(
                mg::id_to_identifier(proto, registry, id),
                Some(ident),
                "protocol={proto} registry={registry} id={id}"
            );
            assert_eq!(
                mg::identifier_to_id(proto, registry, ident),
                Some(id),
                "protocol={proto} registry={registry} ident={ident}"
            );
        }
    }
}

#[test]
fn all_static_tables_roundtrip_unique_identifiers() {
    let mut checked = 0usize;
    for table in mg::REGISTRY_TABLES {
        let mut seen = HashSet::new();
        for (id, &pool_idx) in table.ids.iter().enumerate() {
            if pool_idx == u32::MAX {
                continue;
            }
            let ident = mg::IDENTIFIERS[pool_idx as usize];
            if !seen.insert(ident) {
                continue; // 重复标识符时反查返回首个 ID
            }
            assert_eq!(
                mg::id_to_identifier(table.protocol, table.registry, id as i32),
                Some(ident)
            );
            assert_eq!(
                mg::identifier_to_id(table.protocol, table.registry, ident),
                Some(id as i32),
                "protocol={} registry={} ident={ident}",
                table.protocol,
                table.registry
            );
            checked += 1;
        }
    }
    assert!(checked > 500_000, "checked={checked}");
}

#[test]
fn diff_entries_cover_all_60_pairs_and_known_semantics() {
    let pairs: HashSet<(i32, i32)> = mg::DIFF_ENTRIES
        .iter()
        .chain(mg::DIFF_STRUCTURED.iter())
        .map(|e| (e.from_protocol, e.to_protocol))
        .collect();
    // 60 对正式协议 diff 文件；其中 1.9.4->1.9 全为 ""（不可映射），故 59 对有有效条目
    assert_eq!(pairs.len(), 59);
    assert_eq!(mg::diff_entry(110, 107, "sounds", "ambient.cave"), None);

    // 逐条验证生成器落盘的 7425 条字符串 diff 均可被二分命中
    for entry in mg::DIFF_ENTRIES {
        assert_eq!(
            mg::diff_entry(
                entry.from_protocol,
                entry.to_protocol,
                entry.registry,
                entry.from_identifier
            ),
            Some(entry.to_value),
            "pair={}->{} registry={} from={}",
            entry.from_protocol,
            entry.to_protocol,
            entry.registry,
            entry.from_identifier
        );
    }
    // 逐条验证 1103 条结构化 diff
    for entry in mg::DIFF_STRUCTURED {
        assert_eq!(
            mg::diff_structured_json(
                entry.from_protocol,
                entry.to_protocol,
                entry.registry,
                entry.from_identifier
            ),
            Some(entry.to_value)
        );
    }

    // 26.3 -> 26.4 已知条目
    let data = MappingData::for_protocol(778);
    assert_eq!(
        data.diff(777, 778, "blockstates", "jukebox"),
        Some("jukebox[playlist_mode=false]")
    );
    assert_eq!(data.diff(777, 778, "particles", "item_snowball"), Some("snowflake"));
    assert_eq!(data.diff(777, 778, "argumenttypes", "brigadier:bool"), Some("bool"));
    assert_eq!(data.diff(777, 778, "fluids", "flowing_water"), Some("water"));
    assert_eq!(data.diff(777, 778, "sounds", "intentionally_empty"), None);
    assert!(data
        .diff_structured(777, 778, "tags", "fluid")
        .unwrap()
        .contains("swimmable"));

    // 26.2 -> 26.3：显式 "" 不可映射 + tags
    assert_eq!(data.diff(776, 777, "data_component_type", "swing_animation"), None);
    assert_eq!(data.diff(776, 777, "data_component_type", "map_color"), None);
    assert!(data.diff_structured(776, 777, "tags", "block").is_some());

    // 26.1 -> 26.2、1.8 -> 1.9、1.12 -> 1.13、1.20.2 -> 1.20.3
    assert_eq!(data.diff(775, 776, "argumenttypes", "color"), Some("team_color"));
    assert_eq!(data.diff(775, 776, "blockentities", "bed"), None);
    assert_eq!(data.diff(47, 107, "sounds", "ambient.cave.cave"), Some("ambient.cave"));
    assert_eq!(data.diff(47, 110, "sounds", "ambient.cave.cave"), Some("ambient.cave"));
    assert_eq!(
        data.diff(335, 393, "blocks", "purple_shulker_box"),
        Some("shulker_box[")
    );
    assert_eq!(
        data.diff(335, 393, "items", "purple_shulker_box"),
        Some("shulker_box")
    );
    assert_eq!(data.diff(764, 765, "items", "grass"), Some("short_grass"));
    assert_eq!(
        data.diff(764, 765, "blockstates", "grass"),
        Some("short_grass")
    );
    assert!(data
        .diff_structured(764, 765, "tags", "block")
        .unwrap()
        .contains("mineable/axe"));

    // map_by_identifier：26.3 -> 26.4 粒子 item_snowball -> snowflake
    let snowflake_id = mg::identifier_to_id(778, "particles", "snowflake").unwrap();
    let item_snowball_id = mg::identifier_to_id(777, "particles", "item_snowball").unwrap();
    assert_eq!(
        data.map_by_identifier(777, 778, "particles", item_snowball_id),
        Some(snowflake_id)
    );
}

#[test]
fn per_connection_override_takes_priority_over_static_table() {
    let mut data = MappingData::for_protocol(778);
    assert_eq!(data.lookup_id(778, "items", 1), Some(1));
    assert_eq!(data.get_item(1), None);
    assert!(data.is_empty());

    // 覆盖层优先于静态表
    assert_eq!(data.insert_item(1, 999), None);
    assert_eq!(data.lookup_id(778, "items", 1), Some(999));
    assert_eq!(data.get(MappingKind::Item, 1), Some(999));
    assert_eq!(data.insert_item(1, 888), Some(999));
    assert_eq!(data.lookup_id(778, "items", 1), Some(888));
    assert_eq!(data.len(), 1);

    // 静态表仍可用于其他 ID 与标识符查询
    assert_eq!(data.lookup_id(778, "items", 0), Some(0));
    assert_eq!(data.identifier_for_id(778, "items", 1), Some("stone"));
    assert_eq!(data.id_for_identifier(778, "items", "stone"), Some(1));

    // 覆盖层同样作用于跨协议 lookup_id
    let mut ctx = TranslationContext::new(778);
    assert_eq!(ctx.mappings.protocol(), 778);
    ctx.mappings.insert_block(1, 4242);
    assert_eq!(ctx.mappings.lookup_id(777, "blockstates", 1), Some(4242));
    ctx.mappings.set_protocol(777);
    assert_eq!(ctx.mappings.protocol(), 777);
    assert_eq!(ctx.mappings.lookup_id(777, "blockstates", 1), Some(4242));
    assert_eq!(ctx.mappings.registries().len(), mg::registries_for_protocol(777).len());
}
