//! `qexed_world` <-> `qexed_item` / `qexed_entity` 权威事实接入与零漂移验收。
//!
//! 覆盖：
//! - 结构件中的宝箱/刷怪箱方块 -> 方块掉落物品（`ItemFacts`）、方块实体类型；
//! - 生物群系刷怪条目引用（`EntityTypeFacts`：网络 ID、MobCategory、尺寸、默认属性）；
//! - 结构模板可承载实体（画/展示框/物品堆/展示体）的权威事实；
//! - 世界生成黄金向量（生物群系 + 完整装饰管线 canonical NBT SHA-256）逐字节零漂移。

use std::collections::BTreeSet;

use qexed_entity::{BLOCK_STATE_CARRIERS, EntityKind, EntityTypeFacts, MobCategory};
use qexed_item::{DataComponentType, ItemFacts, ItemKind, Rarity};
use qexed_world::chunk::{Chunk, nbt::chunk_to_nbt};
use qexed_world::data::VanillaData;
use qexed_world::data::facts_bridge;
use qexed_world::data::qexed_bridge;
use qexed_world::density::{ParsedDensityFunctions, SamplerContext};
use qexed_world::generator::WorldGenerator;
use qexed_world::generator::biome::biome_zoom_seed;
use qexed_world::{World};

/// `tests/decorated_throughput_gate.rs` 固定的 seed=12345 单块 canonical NBT SHA-256。
const PINNED_FAR_SINGLE_HASH: &str =
    "fc34e616f717f62b3bef26f5713e1b5a151374684a568ef75630642332ab9db6";
const PINNED_NEAR_SINGLE_HASH: &str =
    "bd5a79db2f8e7bcac563f3bcf5254b54ffd251b1c139c345c7f57b0ecf16f222";

fn canonical_nbt(data: &VanillaData, chunk: &Chunk) -> Vec<u8> {
    qexed_nbt::to_vec_canonical("", &chunk_to_nbt(data, chunk)).expect("canonical chunk NBT")
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn mob_category(key: &str) -> Option<MobCategory> {
    let upper = key.to_ascii_uppercase();
    MobCategory::ALL.into_iter().find(|c| c.name() == upper)
}

fn category_matches(cat: MobCategory, key: &str) -> bool {
    cat.name().to_ascii_lowercase().replace('_', "") == key.replace('_', "")
}

#[test]
fn facts_bridge_aligns_with_bundled_datapack() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let diffs = facts_bridge::verify_alignment(&data);
    assert!(diffs.is_empty(), "facts drift: {diffs:#?}");

    let spawn_keys = facts_bridge::biome_spawn_entity_keys(&data);
    assert_eq!(spawn_keys.len(), 53, "unique biome spawn entity types");
    assert!(spawn_keys.contains("minecraft:zombie"));
    assert!(spawn_keys.contains("minecraft:bat"));
    assert!(spawn_keys.contains("minecraft:glow_squid"));
    assert_eq!(data.count("biome"), 68);
}

#[test]
fn structure_chest_and_spawner_items_match_item_facts() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let facts: ItemFacts = facts_bridge::item_facts();

    // `src/structure/pieces.rs` 用 `minecraft:chest` 与 `minecraft:spawner` 方块状态
    // 构造宝箱 / 刷怪箱；其物品形式与默认组件由 qexed_item 权威提供。
    let chest_state = data.blocks.require_default("minecraft:chest");
    let spawner_state = data.blocks.require_default("minecraft:spawner");

    let chest_item = facts_bridge::block_item_kind(chest_state)
        .expect("chest block has an item form");
    assert_eq!(chest_item, ItemKind::Chest);
    assert_eq!(facts_bridge::item_kind("minecraft:chest"), Some(ItemKind::Chest));
    assert_eq!(facts.block_state_id(chest_item), Some(chest_state));
    assert_eq!(facts.max_stack_size(chest_item), 64);
    assert_eq!(facts.rarity(chest_item), Rarity::Common);
    assert!(facts.is_stackable(chest_item));
    assert!(facts.max_damage(chest_item).is_none());
    assert_eq!(
        facts.default_component(chest_item, DataComponentType::MaxStackSize),
        facts_bridge::item_facts().default_component(chest_item, DataComponentType::MaxStackSize)
    );
    assert_eq!(
        qexed_bridge::block_entity_kind(chest_state),
        Some(qexed_block::BlockEntityKind::Chest)
    );

    let spawner_item = facts_bridge::block_item_kind(spawner_state)
        .expect("spawner block has an item form");
    assert_eq!(spawner_item, ItemKind::Spawner);
    assert_eq!(facts.block_state_id(spawner_item), Some(spawner_state));
    assert_eq!(facts.max_stack_size(spawner_item), 64);
    assert_eq!(qexed_bridge::block_entity_kind(spawner_state), Some(qexed_block::BlockEntityKind::MobSpawner));

    // 全部方块默认状态的物品映射均与 ItemKind 注册表一致。
    for block_id in 0..qexed_block::BLOCK_COUNT {
        let first_state = qexed_block::generated::BLOCK_FIRST_STATE[block_id];
        let kind = qexed_block::generated::registry::kind_of(first_state);
        let expected = qexed_block::behavior::interactions::item_id_for_block_kind(kind);
        assert_eq!(
            facts_bridge::block_item_kind(first_state).map(|i| u32::from(i.to_id())),
            expected,
            "block item mismatch at block {block_id}"
        );
    }
}

#[test]
fn biome_spawn_entities_match_entity_type_facts() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let mut entries = 0usize;
    let mut category_exceptions: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut resolved: BTreeSet<(u16, &'static str)> = BTreeSet::new();

    for biome in data.ids("biome") {
        let raw = data.raw("biome", biome).expect("biome raw");
        let Some(spawns) = raw.pointer(
            "/attributes/minecraft:gameplay~1natural_mob_spawns/argument/spawns_by_category",
        ) else {
            continue;
        };
        for (category, list) in spawns.as_object().expect("spawns_by_category object") {
            assert!(mob_category(category).is_some(), "known MobCategory key");
            for entry in list.as_array().expect("spawn entry list") {
                let key = entry["type"].as_str().expect("spawn type string");
                let f = facts_bridge::entity_facts(key)
                    .unwrap_or_else(|| panic!("unknown entity `{key}` in biome `{biome}`"));
                entries += 1;
                assert_eq!(f.key(), key);
                assert!(f.is_summonable(), "natural spawn `{key}` must be summonable");
                assert!(f.width() > 0.0 && f.height() > 0.0, "`{key}` dimensions");
                assert!(f.id() < qexed_entity::ENTITY_COUNT as u16);
                resolved.insert((f.id(), f.key()));
                if !category_matches(f.category(), category) {
                    category_exceptions.insert((
                        biome.trim_start_matches("minecraft:").to_string(),
                        category.clone(),
                        key.to_string(),
                    ));
                }
            }
        }
    }

    assert_eq!(entries, 837, "total biome spawn entries");
    assert_eq!(resolved.len(), 53, "distinct spawn entity types");
    // 原版 26.4.1 数据包中仅有的两处历史分类例外：jungle / bamboo_jungle 的
    // monster 列表包含 Creature 分类的 ocelot；这是数据包事实，不是事实库漂移。
    let expected_exceptions: BTreeSet<(String, String, String)> = [
        ("bamboo_jungle".to_string(), "monster".to_string(), "minecraft:ocelot".to_string()),
        ("jungle".to_string(), "monster".to_string(), "minecraft:ocelot".to_string()),
    ]
    .into_iter()
    .collect();
    assert_eq!(category_exceptions, expected_exceptions);
}

#[test]
fn structure_entities_match_entity_type_facts() {
    let expected: &[(&str, EntityKind, MobCategory)] = &[
        ("minecraft:painting", EntityKind::Painting, MobCategory::Misc),
        ("minecraft:item_frame", EntityKind::ItemFrame, MobCategory::Misc),
        ("minecraft:glow_item_frame", EntityKind::GlowItemFrame, MobCategory::Misc),
        ("minecraft:item_display", EntityKind::ItemDisplay, MobCategory::Misc),
        ("minecraft:block_display", EntityKind::BlockDisplay, MobCategory::Misc),
        ("minecraft:text_display", EntityKind::TextDisplay, MobCategory::Misc),
        ("minecraft:item", EntityKind::Item, MobCategory::Misc),
    ];
    assert_eq!(facts_bridge::STRUCTURE_ENTITY_KEYS.len(), expected.len());
    for (&(key, kind, category), &bridge_key) in expected.iter().zip(facts_bridge::STRUCTURE_ENTITY_KEYS) {
        assert_eq!(bridge_key, key);
        let f = EntityTypeFacts::new(kind);
        assert_eq!(facts_bridge::entity_facts(key), Some(f));
        assert_eq!(f.key(), key);
        assert_eq!(f.category(), category);
        assert_eq!(f.id(), kind.id());
        let is_zero_size_display = matches!(
            kind,
            EntityKind::BlockDisplay | EntityKind::ItemDisplay | EntityKind::TextDisplay
        );
        if is_zero_size_display {
            assert_eq!((f.width(), f.height()), (0.0, 0.0), "vanilla zero-size display entity");
        } else {
            assert!(f.width() > 0.0 && f.height() > 0.0, "`{key}` dimensions");
        }
        assert!(f.is_serializable());
        assert_eq!(f.carries_block_state(), kind == EntityKind::BlockDisplay);
    }
    assert_eq!(BLOCK_STATE_CARRIERS, [EntityKind::BlockDisplay, EntityKind::FallingBlock, EntityKind::Tnt]);
    // 刷怪箱实体类型的权威事实（非方块实体）同样可查。
    let skeleton = facts_bridge::entity_facts("minecraft:skeleton").expect("skeleton facts");
    assert_eq!(skeleton.category(), MobCategory::Monster);
    assert_eq!(skeleton.dimensions().width, 0.6);
    assert_eq!(skeleton.dimensions().height, 1.99);
    assert!(skeleton.max_health() > 0.0);
    assert!(skeleton.is_hostile());
}

#[test]
fn world_generation_golden_vectors_zero_drift() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parse density functions");

    // biome / NBT 黄金向量（与 tests/worldgen_vectors.rs 一致）。
    let generator = WorldGenerator::new(
        &data,
        &parsed,
        12345,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .expect("overworld generator");
    assert_eq!(biome_zoom_seed(12345), 293_737_985_876_514_017);
    let mut ctx = SamplerContext::new();
    assert_eq!(
        generator.biome_source.get_noise_biome(3, 15, -48, &generator.climate, &mut ctx),
        "minecraft:stony_shore"
    );
    assert_eq!(
        generator.biome_source.get_biome_at_block(
            15,
            61,
            -192,
            biome_zoom_seed(12345),
            &generator.climate,
            &mut ctx,
        ),
        "minecraft:dark_forest"
    );

    // 完整装饰管线 canonical NBT 逐字节哈希（与 tests/decorated_throughput_gate.rs 一致）。
    let mut far = World::new(&data, &parsed, 12345, "normal", "overworld").expect("world");
    let far_chunk = far.generate_chunks(&[(1964, -2160)]).expect("far chunk").remove(0);
    assert_eq!(sha256_hex(&canonical_nbt(&data, &far_chunk)), PINNED_FAR_SINGLE_HASH);

    let mut near = World::new(&data, &parsed, 12345, "normal", "overworld").expect("world");
    let near_chunks = near.generate_chunks(&[(100, 200)]).expect("near chunk");
    assert_eq!(sha256_hex(&canonical_nbt(&data, &near_chunks[0])), PINNED_NEAR_SINGLE_HASH);
}
