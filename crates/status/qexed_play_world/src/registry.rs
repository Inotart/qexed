//! 779（26.4.1）Play 所需权威注册表 ID 表。
//!
//! 数据来源：官方映射 `joined-26.4.1.jar` 的 `Block.BLOCK_STATE_REGISTRY` /
//! `BuiltInRegistries.ITEM` / `Heightmap.Types`（由 `qexed.headless.DumpPlayData` 离线导出），
//! 生物群系 ID 取 `qexed_configuration/data/779/registries.json` 的
//! `minecraft:worldgen/biome` 注册表顺序。压缩快照 `data/779/registry_779.gz`
//! 在首次访问时解压并解析（约 3.5 MB 文本，一次性开销）。

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

const REGISTRY_GZ: &[u8] = include_bytes!("../data/779/registry_779.gz");

#[derive(Debug, Clone, Copy)]
pub struct ItemInfo {
    pub name: &'static str,
    /// 对应方块物品的默认方块状态 ID；非方块物品为 -1。
    pub block_state_id: i32,
}

#[derive(Debug)]
pub struct Registry {
    block_states: Vec<String>,
    block_state_ids: HashMap<String, u32>,
    items: Vec<ItemInfo>,
    item_ids: HashMap<String, u32>,
    biomes: Vec<String>,
    biome_ids: HashMap<String, u32>,
    fluid_states: Vec<bool>,
    heightmap_send_to_client: [bool; 6],
}

impl Registry {
    /// 全局唯一注册表（惰性解压）。
    pub fn get() -> &'static Self {
        static INSTANCE: OnceLock<Registry> = OnceLock::new();
        INSTANCE.get_or_init(Self::load)
    }

    fn load() -> Self {
        let mut decoder = flate2::read::GzDecoder::new(REGISTRY_GZ);
        let mut text = String::new();
        decoder
            .read_to_string(&mut text)
            .expect("embedded 779 registry gzip must be valid");
        let mut block_states = Vec::new();
        let mut items = Vec::new();
        let mut biomes = Vec::new();
        let mut heightmap_send_to_client = [false; 6];
        let mut section = String::new();
        for line in text.lines() {
            if let Some(name) = line.strip_prefix('#') {
                section = name.to_string();
                continue;
            }
            let mut cols = line.split('\t');
            let first = cols.next().unwrap_or("");
            match section.as_str() {
                "block_states" => {
                    let id: u32 = first.parse().expect("block state id");
                    let name = cols.next().unwrap_or("");
                    assert_eq!(id as usize, block_states.len(), "block state id must be dense");
                    block_states.push(name.to_string());
                }
                "items" => {
                    let id: u32 = first.parse().expect("item id");
                    let name = cols.next().unwrap_or("");
                    let state: i32 = cols.next().unwrap_or("-1").parse().expect("block state id");
                    assert_eq!(id as usize, items.len(), "item id must be dense");
                    items.push(ItemInfo {
                        name: Box::leak(name.to_string().into_boxed_str()),
                        block_state_id: state,
                    });
                }
                "biomes" => {
                    let id: u32 = first.parse().expect("biome id");
                    let name = cols.next().unwrap_or("");
                    assert_eq!(id as usize, biomes.len(), "biome id must be dense");
                    biomes.push(name.to_string());
                }
                "heightmap_types" => {
                    let id: usize = first.parse().expect("heightmap ordinal");
                    let send: i32 = cols.nth(1).unwrap_or("0").parse().unwrap_or(0);
                    if id < heightmap_send_to_client.len() {
                        heightmap_send_to_client[id] = send != 0;
                    }
                }
                _ => {}
            }
        }

        let fluid_states = block_states.iter().map(|raw| is_fluid_state(raw)).collect();
        let block_state_ids = block_states
            .iter()
            .enumerate()
            .map(|(id, name)| (name.clone(), id as u32))
            .collect();
        let item_ids = items
            .iter()
            .enumerate()
            .map(|(id, info)| (info.name.to_string(), id as u32))
            .collect();
        let biome_ids = biomes
            .iter()
            .enumerate()
            .map(|(id, name)| (name.clone(), id as u32))
            .collect();

        Self {
            block_states,
            block_state_ids,
            items,
            item_ids,
            biomes,
            biome_ids,
            fluid_states,
            heightmap_send_to_client,
        }
    }

    pub fn block_state_count(&self) -> usize {
        self.block_states.len()
    }

    pub fn block_state_id(&self, name: &str) -> Option<u32> {
        self.block_state_ids.get(name).copied()
    }

    pub fn block_state_name(&self, id: u32) -> Option<&str> {
        self.block_states.get(id as usize).map(String::as_str)
    }

    /// 该方块状态是否计入 `LevelChunkSection.fluidCount`（参考旧版 `has_fluid`）。
    pub fn is_fluid(&self, id: u32) -> bool {
        self.fluid_states.get(id as usize).copied().unwrap_or(false)
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    pub fn item_id(&self, name: &str) -> Option<u32> {
        self.item_ids.get(name).copied()
    }

    pub fn item(&self, id: u32) -> Option<ItemInfo> {
        self.items.get(id as usize).copied()
    }

    pub fn biome_count(&self) -> usize {
        self.biomes.len()
    }

    pub fn biome_id(&self, name: &str) -> Option<u32> {
        self.biome_ids.get(name).copied()
    }

    pub fn biome_name(&self, id: u32) -> Option<&str> {
        self.biomes.get(id as usize).map(String::as_str)
    }

    pub fn heightmap_send_to_client(&self, ordinal: usize) -> bool {
        self.heightmap_send_to_client
            .get(ordinal)
            .copied()
            .unwrap_or(false)
    }
}

/// 26.4.1 `minecraft:air` 的方块状态 ID。
pub const AIR_STATE_ID: u16 = 0;

fn is_fluid_state(raw: &str) -> bool {
    let (base, props) = raw.split_once('[').unwrap_or((raw, ""));
    matches!(
        base,
        "minecraft:water"
            | "minecraft:lava"
            | "minecraft:bubble_column"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
    ) || props.contains("waterlogged=true")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_loads_official_ids() {
        let r = Registry::get();
        assert_eq!(r.block_state_count(), 37_840);
        assert_eq!(r.block_state_id("minecraft:air"), Some(0));
        assert_eq!(r.block_state_id("minecraft:stone"), Some(1));
        assert_eq!(r.block_state_name(1), Some("minecraft:stone"));
        assert_eq!(r.item_id("minecraft:stone"), Some(1));
        assert_eq!(r.item(1).unwrap().block_state_id, 1);
        assert_eq!(r.biome_id("minecraft:plains"), Some(42));
        assert_eq!(r.biome_count(), 68);
        assert!(r.heightmap_send_to_client(1)); // WORLD_SURFACE
        assert!(!r.heightmap_send_to_client(2)); // OCEAN_FLOOR_WG
    }

    #[test]
    fn fluid_state_flags_match_old_servers_has_fluid() {
        let r = Registry::get();
        assert!(r.is_fluid(r.block_state_id("minecraft:water[level=0]").unwrap()));
        assert!(r.is_fluid(r.block_state_id("minecraft:lava[level=0]").unwrap()));
        assert!(!r.is_fluid(1)); // minecraft:stone
        assert!(!r.is_fluid(0)); // minecraft:air
        assert!(is_fluid_state("minecraft:oak_stairs[waterlogged=true]"));
        assert!(!is_fluid_state("minecraft:oak_stairs[waterlogged=false]"));
    }
}
