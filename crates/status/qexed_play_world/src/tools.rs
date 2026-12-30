//! 手持工具与方块交互判定（水桶/岩浆桶、打火石、朝向放置）。

use crate::fluid::FluidKind;

/// 按玩家朝向将 `facing` 属性应用到待放置的方块状态。
/// 原版坐标约定：yaw=0 面向 +Z(south)，90 面向 -X(west)，180 面向 -Z(north)，270 面向 +X(east)。
pub fn oriented_place_state(
    registry: &crate::registry::Registry,
    base_state_id: u32,
    yaw_degrees: f32,
    half_upper: bool,
) -> u32 {
    let Some(name) = registry.block_state_name(base_state_id) else {
        return base_state_id;
    };
    let (base, props) = crate::redstone::parse_state_name(name);
    if !props.contains_key("facing") {
        return base_state_id;
    }
    let yaw = ((yaw_degrees % 360.0) + 360.0) % 360.0;
    let player_facing = match yaw.round() as i32 {
        0..=44 | 315..=360 => "south",
        45..=134 => "west",
        135..=224 => "north",
        _ => "east",
    };
    // 门/熔炉/箱子/梯子等正面朝向玩家；中继器/比较器/活塞/楼梯朝向玩家视线方向。
    let toward_player = base.ends_with("_door")
        || matches!(
            base,
            "minecraft:furnace"
                | "minecraft:blast_furnace"
                | "minecraft:smoker"
                | "minecraft:ladder"
                | "minecraft:chest"
                | "minecraft:trapped_chest"
                | "minecraft:ender_chest"
        );
    let mut changes = vec![(
        "facing",
        if toward_player {
            match player_facing {
                "south" => "north",
                "north" => "south",
                "east" => "west",
                _ => "east",
            }
        } else {
            player_facing
        },
    )];
    if half_upper && props.contains_key("half") {
        changes.push(("half", "upper"));
    }
    if props.contains_key("hinge") {
        // 默认右铰链，与原版一致；双门时由门对侧自动补齐。
        changes.push(("hinge", "right"));
    }
    crate::redstone::state_id_with_props(registry, name, &changes).unwrap_or(base_state_id)
}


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
