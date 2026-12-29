//! 手持工具与方块交互判定（水桶/岩浆桶、打火石）。

use crate::fluid::FluidKind;

/// `minecraft:fire[age=0,...]`（全部朝向为 false 的初始状态）。
pub const FIRE_STATE: &str =
    "minecraft:fire[age=0,east=false,north=false,south=false,up=false,west=false]";

/// 手持装满流体的桶名 → 可放置的源流体类型。
pub fn bucket_place_fluid(item_name: &str) -> Option<FluidKind> {
    match item_name {
        "minecraft:water_bucket" => Some(FluidKind::Water),
        "minecraft:lava_bucket" => Some(FluidKind::Lava),
        _ => None,
    }
}

/// 是否为空桶（可收集流体源）。
pub fn is_empty_bucket(item_name: &str) -> bool {
    item_name == "minecraft:bucket"
}

/// 打火石能否在下方方块上点火（可燃固体支撑面）。
pub fn is_ignitable_support(block_name: &str) -> bool {
    let base = block_name.split('[').next().unwrap_or(block_name);
    matches!(
        base,
        "minecraft:oak_planks"
            | "minecraft:spruce_planks"
            | "minecraft:birch_planks"
            | "minecraft:jungle_planks"
            | "minecraft:acacia_planks"
            | "minecraft:dark_oak_planks"
            | "minecraft:mangrove_planks"
            | "minecraft:cherry_planks"
            | "minecraft:bamboo_planks"
            | "minecraft:oak_log"
            | "minecraft:spruce_log"
            | "minecraft:birch_log"
            | "minecraft:jungle_log"
            | "minecraft:acacia_log"
            | "minecraft:dark_oak_log"
            | "minecraft:mangrove_log"
            | "minecraft:cherry_log"
            | "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:podzol"
            | "minecraft:mycelium"
            | "minecraft:farmland"
            | "minecraft:wool"
            | "minecraft:white_wool"
            | "minecraft:orange_wool"
            | "minecraft:magenta_wool"
            | "minecraft:light_blue_wool"
            | "minecraft:yellow_wool"
            | "minecraft:lime_wool"
            | "minecraft:pink_wool"
            | "minecraft:gray_wool"
            | "minecraft:light_gray_wool"
            | "minecraft:cyan_wool"
            | "minecraft:purple_wool"
            | "minecraft:blue_wool"
            | "minecraft:brown_wool"
            | "minecraft:green_wool"
            | "minecraft:red_wool"
            | "minecraft:black_wool"
            | "minecraft:hay_block"
            | "minecraft:bookshelf"
            | "minecraft:crafting_table"
            | "minecraft:chest"
            | "minecraft:leaves"
            | "minecraft:oak_leaves"
            | "minecraft:spruce_leaves"
            | "minecraft:birch_leaves"
            | "minecraft:jungle_leaves"
            | "minecraft:acacia_leaves"
            | "minecraft:dark_oak_leaves"
            | "minecraft:campfire"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_and_flint_interaction_predicates() {
        assert_eq!(bucket_place_fluid("minecraft:water_bucket"), Some(FluidKind::Water));
        assert_eq!(bucket_place_fluid("minecraft:lava_bucket"), Some(FluidKind::Lava));
        assert_eq!(bucket_place_fluid("minecraft:bucket"), None);
        assert!(is_empty_bucket("minecraft:bucket"));
        assert!(!is_empty_bucket("minecraft:water_bucket"));
        assert!(is_ignitable_support("minecraft:oak_planks"));
        assert!(is_ignitable_support("minecraft:grass_block[snowy=false]"));
        assert!(!is_ignitable_support("minecraft:stone"));
        assert!(!is_ignitable_support("minecraft:water[level=0]"));
    }
}
