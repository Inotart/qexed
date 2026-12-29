//! Minecraft 26.4.1 数据注册表文档（物品/方块/方块状态/实体/群系/效果/药水等）。
//!
//! `data/779/minecraft_docs.json` 由 [`tools/gen_minecraft_docs.py`] 从官方
//! 26.4.1 报告与 `data/779/*.tsv` 生成，供 `qexed_doc::minecraft::MinecraftCatalog`
//! 与文档生成器消费；`--check` 模式用于漂移校验。

/// 26.4.1 数据注册表文档 JSON 原文（schema v1，UTF-8）。
pub const MINECRAFT_DOCS_JSON: &str = include_str!("../data/779/minecraft_docs.json");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brewing;
    use crate::effects;
    use crate::enchantment;
    use crate::registry::Registry;
    use serde_json::Value;

    fn catalog() -> Value {
        serde_json::from_str(MINECRAFT_DOCS_JSON).expect("minecraft_docs.json must be valid JSON")
    }

    fn category<'a>(root: &'a Value, id: &str) -> &'a Value {
        root["categories"]
            .as_array()
            .expect("categories array")
            .iter()
            .find(|category| category["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing category {id}"))
    }

    fn entries<'a>(root: &'a Value, id: &str) -> &'a Vec<Value> {
        category(root, id)["entries"]
            .as_array()
            .expect("entries array")
    }

    #[test]
    fn catalog_header_and_category_ids_are_unique() {
        let root = catalog();
        assert_eq!(root["schema_version"], 1);
        assert_eq!(root["game_version"], "26.4.1");
        assert_eq!(root["protocol"], 779);
        let categories = root["categories"].as_array().unwrap();
        assert!(categories.len() >= 90);
        let mut ids = std::collections::BTreeSet::new();
        for category in categories {
            let id = category["id"].as_str().unwrap();
            assert!(ids.insert(id), "duplicate category id {id}");
            let columns = category["columns"].as_array().unwrap().len();
            for row in category["entries"].as_array().unwrap() {
                assert_eq!(row.as_array().unwrap().len(), columns, "category {id}");
            }
        }
    }

    #[test]
    fn catalog_items_blocks_states_entities_biomes_match_registry() {
        let root = catalog();
        let registry = Registry::get();

        let items = entries(&root, "items");
        assert_eq!(items.len(), registry.item_count());
        for row in items.iter().take(64).chain(items.iter().skip(items.len().saturating_sub(16))) {
            let id: u32 = row[0].as_str().unwrap().parse().unwrap();
            let name = row[1].as_str().unwrap();
            let info = registry.item(id).expect("item id");
            assert_eq!(info.name, name);
            assert_eq!(row[2].as_str().unwrap(), info.block_state_id.to_string());
            if info.block_state_id >= 0 {
                let state = registry
                    .block_state_name(info.block_state_id as u32)
                    .expect("block state");
                assert_eq!(row[3].as_str().unwrap(), state);
            } else {
                assert_eq!(row[3].as_str().unwrap(), "—");
            }
        }

        let states = entries(&root, "block_states");
        assert_eq!(states.len(), registry.block_state_count());
        for row in states.iter().step_by(97) {
            let id: u32 = row[0].as_str().unwrap().parse().unwrap();
            assert_eq!(
                row[1].as_str().unwrap(),
                registry.block_state_name(id).unwrap()
            );
            assert_eq!(
                row[2].as_str().unwrap(),
                row[1].as_str().unwrap().split('[').next().unwrap()
            );
        }

        let blocks = entries(&root, "blocks");
        assert_eq!(blocks.len(), 1311);
        assert_eq!(blocks[0][1], "minecraft:air");
        let total_states: usize = blocks
            .iter()
            .map(|row| row[2].as_str().unwrap().parse::<usize>().unwrap())
            .sum();
        assert_eq!(total_states, registry.block_state_count());

        let entities = entries(&root, "entities");
        assert_eq!(entities.len(), registry.entity_type_count());
        for row in entities {
            let id: i32 = row[0].as_str().unwrap().parse().unwrap();
            assert_eq!(
                row[1].as_str().unwrap(),
                registry.entity_type_name(id).unwrap()
            );
        }

        let biomes = entries(&root, "biomes");
        assert_eq!(biomes.len(), registry.biome_count());
        for row in biomes {
            let id: u32 = row[0].as_str().unwrap().parse().unwrap();
            assert_eq!(row[1].as_str().unwrap(), registry.biome_name(id).unwrap());
        }
    }

    #[test]
    fn catalog_effects_potions_and_enchantments_match_code_tables() {
        let root = catalog();

        let effect_rows = entries(&root, "mob_effects");
        assert_eq!(effect_rows.len(), effects::EFFECT_NAMES.len());
        for (index, row) in effect_rows.iter().enumerate() {
            assert_eq!(row[0].as_str().unwrap(), index.to_string());
            assert_eq!(
                row[1].as_str().unwrap(),
                format!("minecraft:{}", effects::EFFECT_NAMES[index])
            );
        }

        let potions = entries(&root, "potions");
        assert_eq!(potions.len(), brewing::POTION_NAMES.len());
        for (index, row) in potions.iter().enumerate() {
            assert_eq!(row[0].as_str().unwrap(), index.to_string());
            assert_eq!(
                row[1].as_str().unwrap(),
                format!("minecraft:{}", brewing::POTION_NAMES[index])
            );
        }

        let enchantments = entries(&root, "enchantments");
        assert_eq!(enchantments.len(), enchantment::ENCHANTMENTS.len());
        for (row, def) in enchantments.iter().zip(enchantment::ENCHANTMENTS.iter()) {
            assert_eq!(row[0].as_str().unwrap(), def.id);
            assert_eq!(row[1].as_str().unwrap(), def.max_level.to_string());
            assert_eq!(
                row[2].as_str().unwrap().split('/').count(),
                def.categories.len()
            );
            assert_eq!(
                row[3].as_str().unwrap(),
                def.treasure.to_string()
            );
        }
    }
}
