//! 26.4.1（协议 779）创造模式中键拾取（Pick Block / Pick Item）。
//!
//! 原版依据（`joined-26.4.1.jar`）：
//! - 26.4.1 只有 `ServerboundPickItemFromBlockPacket`（BlockPos + includeData）与
//!   `ServerboundPickItemFromEntityPacket`（VarInt entityId + includeData），
//!   779 包 ID 分别为 36 / 37；旧 `pick_item`（仅 slot）在 26.4.1 不存在。
//! - `ServerGamePacketListenerImpl.handlePickItemFromBlock`：
//!   `hasInfiniteMaterials && includeData` 时才 `addBlockDataToItem` 复制方块实体 NBT；
//!   `BlockState.getCloneItemStack(...)` 得到物品栈后 `tryPickItem`。
//! - `tryPickItem`：`Inventory.findSlotMatchingItem`（`isSameItemSameComponents`）→
//!   快捷栏直接选中 / 主背包 `pickSlot` 与合适快捷栏槽交换；未找到时仅创造模式
//!   `Inventory.addAndPickItem`（`getSuitableHotbarSlot` 优先空槽→非附魔槽→当前槽，
//!   原槽非空时移到首个空槽）；最后发送 `set_held_slot` 与背包槽位同步。
//! - `handlePickItemFromEntity`：实体交互距离内取 `Entity.getPickResult()`；
//!   `Mob.getPickResult` 通过 `SpawnEggItem.byId(getType())` 返回刷怪蛋默认物品栈，
//!   `includeData` 在原版仅用于 Avatar 档案提示，不复制实体 NBT。
//! - 方块状态：26.4.1 原版基类 `BlockBehaviour.getCloneItemStack` 仅返回 `asItem()`；
//!   本实现按任务要求对带属性方块额外写入 `minecraft:block_state` 组件，使楼梯/原木/门
//!   等重新放置时保持属性（并在 `interact.rs` 放置路径应用该组件）。

use std::sync::Arc;

use qexed_nbt::Tag;

use super::*;
use crate::player::BlockEntityDataComponent;

/// 解析 `minecraft:oak_stairs[facing=east,half=bottom,...]` 的属性表。
pub fn block_state_props(state_name: &str) -> Vec<(String, String)> {
    let Some((_, rest)) = state_name.split_once('[') else {
        return Vec::new();
    };
    let props = rest.trim_end_matches(']');
    let mut out = Vec::new();
    for part in props.split(',') {
        if let Some((key, value)) = part.split_once('=') {
            out.push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    out
}

/// 方块状态名 → 可拾取物品 ID（按原版 `getCloneItemStack` 覆盖语义与物品注册表映射）。
pub fn pick_item_for_block_state(registry: &Registry, state_name: &str) -> Option<u32> {
    let base = state_name.split('[').next().unwrap_or(state_name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    let item_name: String = match short {
        // 无拾取物品 / getCloneItemStack 返回 EMPTY。
        "air" | "cave_air" | "void_air" | "water" | "lava" | "bubble_column" | "fire"
        | "soul_fire" | "end_gateway" | "end_portal" | "nether_portal" | "moving_piston"
        | "frosted_ice" => return None,
        // 原版特殊 getCloneItemStack 覆盖。
        "redstone_wire" => "minecraft:redstone".to_string(),
        "tripwire" => "minecraft:string".to_string(),
        "wall_torch" => "minecraft:torch".to_string(),
        "redstone_wall_torch" => "minecraft:redstone_torch".to_string(),
        "soul_wall_torch" => "minecraft:soul_torch".to_string(),
        "copper_wall_torch" => "minecraft:copper_torch".to_string(),
        "pumpkin_stem" | "attached_pumpkin_stem" => "minecraft:pumpkin_seeds".to_string(),
        "melon_stem" | "attached_melon_stem" => "minecraft:melon_seeds".to_string(),
        "wheat" => "minecraft:wheat_seeds".to_string(),
        "carrots" => "minecraft:carrot".to_string(),
        "potatoes" => "minecraft:potato".to_string(),
        "beetroots" => "minecraft:beetroot_seeds".to_string(),
        "nether_wart" => "minecraft:nether_wart".to_string(),
        "sweet_berry_bush" => "minecraft:sweet_berries".to_string(),
        "cave_vines" | "cave_vines_plant" => "minecraft:glow_berries".to_string(),
        "kelp_plant" => "minecraft:kelp".to_string(),
        "tall_seagrass" => "minecraft:seagrass".to_string(),
        "twisting_vines_plant" => "minecraft:twisting_vines".to_string(),
        "weeping_vines_plant" => "minecraft:weeping_vines".to_string(),
        "big_dripleaf_stem" => "minecraft:big_dripleaf".to_string(),
        "bamboo_sapling" => "minecraft:bamboo".to_string(),
        "piston_head" => {
            let props = block_state_props(state_name);
            let sticky = props
                .iter()
                .any(|(k, v)| k == "type" && v == "sticky");
            if sticky {
                "minecraft:sticky_piston".to_string()
            } else {
                "minecraft:piston".to_string()
            }
        }
        "lava_cauldron" | "water_cauldron" | "powder_snow_cauldron" => {
            "minecraft:cauldron".to_string()
        }
        "candle_cake" => "minecraft:candle".to_string(),
        _ if short.starts_with("potted_") => {
            format!("minecraft:{}", &short["potted_".len()..])
        }
        _ if short.ends_with("_wall_sign") => {
            format!(
                "minecraft:{}_sign",
                short.trim_end_matches("_wall_sign")
            )
        }
        _ if short.ends_with("_wall_hanging_sign") => {
            format!(
                "minecraft:{}_hanging_sign",
                short.trim_end_matches("_wall_hanging_sign")
            )
        }
        _ if short.ends_with("_wall_banner") => {
            format!("minecraft:{}_banner", short.trim_end_matches("_wall_banner"))
        }
        _ if short.ends_with("_wall_head") => {
            format!("minecraft:{}_head", short.trim_end_matches("_wall_head"))
        }
        _ if short.ends_with("_wall_skull") => {
            format!("minecraft:{}_skull", short.trim_end_matches("_wall_skull"))
        }
        _ if short.ends_with("_wall_fan") => {
            format!("minecraft:{}_fan", short.trim_end_matches("_wall_fan"))
        }
        _ if short.ends_with("_candle_cake") => format!(
            "minecraft:{}_candle",
            short.trim_end_matches("_candle_cake")
        ),
        _ => format!("minecraft:{short}"),
    };
    let id = registry.item_id(&item_name)?;
    (id != 0).then_some(id)
}

/// 将物品 `minecraft:block_state` 组件属性应用到待放置方块状态（未知属性忽略）。
pub(super) fn apply_block_state_props(
    registry: &Registry,
    state_id: u32,
    props: &[(String, String)],
) -> u32 {
    if props.is_empty() {
        return state_id;
    }
    let Some(name) = registry.block_state_name(state_id) else {
        return state_id;
    };
    let mut current = state_id;
    let mut current_name = name.to_string();
    for (key, value) in props {
        // 门的上/下半格由放置位置决定，不强制套用拾取时的 half，避免把下半格写成上半格。
        if key == "half" && current_name.split('[').next().unwrap_or(&current_name).ends_with("_door")
        {
            continue;
        }
        if let Some(next) = redstone::state_id_with_props(
            registry,
            &current_name,
            &[(key.as_str(), value.as_str())],
        ) && next != current
        {
            let Some(next_name) = registry.block_state_name(next) else {
                break;
            };
            current = next;
            current_name = next_name.to_string();
        }
    }
    current
}

/// 从方块实体提取原版 `block_entity_data` 组件 NBT（移除 `id`/坐标/内部标记）。
pub fn block_entity_data_from_entity(
    entity: &BlockEntity,
) -> Option<BlockEntityDataComponent> {
    let Tag::Compound(map) = entity.to_nbt() else {
        return None;
    };
    let mut map = map.as_ref().clone();
    for key in ["id", "x", "y", "z", "BlockEntityType"] {
        map.remove(key);
    }
    if map.is_empty() {
        return None;
    }
    Some(BlockEntityDataComponent {
        type_id: entity.entity_type,
        type_name: entity.id.to_string(),
        nbt: Tag::Compound(Arc::new(map)),
    })
}

/// 放置携带 `block_entity_data` 组件的方块后，把 NBT 合并进新方块实体并返回同步帧。
pub(super) fn apply_block_entity_data_on_place(
    world: &PlayWorld,
    dimension: &str,
    x: i32,
    y: i32,
    z: i32,
    stack: &ItemStack,
) -> ReplyFrames {
    let Some(data) = &stack.block_entity_data else {
        return Vec::new();
    };
    let Some(mut entity) = world.block_entity(dimension, x, y, z) else {
        return Vec::new();
    };
    if entity.entity_type != data.type_id {
        return Vec::new();
    }
    let Tag::Compound(existing) = &entity.nbt else {
        return Vec::new();
    };
    let Tag::Compound(incoming) = &data.nbt else {
        return Vec::new();
    };
    let mut map = existing.as_ref().clone();
    for (key, value) in incoming.iter() {
        if !matches!(key.as_str(), "id" | "x" | "y" | "z" | "BlockEntityType") {
            map.insert(key.clone(), value.clone());
        }
    }
    entity.nbt = Tag::Compound(Arc::new(map));
    world.set_block_entity(dimension, entity)
}

/// 实体类型名 → 拾取结果物品（`Mob.getPickResult` 刷怪蛋优先；无蛋实体按原版覆盖）。
pub fn pick_item_for_entity_name(registry: &Registry, entity_name: &str) -> Option<u32> {
    if let Some(egg) = super::spawn_egg::spawn_egg_item_for_entity_name(registry, entity_name) {
        return Some(egg);
    }
    let trimmed = entity_name.trim();
    let short = trimmed.strip_prefix("minecraft:").unwrap_or(trimmed);
    let item_short = match short {
        "leash_knot" => "lead",
        "minecart" | "chest_minecart" | "furnace_minecart" | "hopper_minecart"
        | "tnt_minecart" | "command_block_minecart" | "spawner_minecart" | "oak_boat"
        | "spruce_boat" | "birch_boat" | "jungle_boat" | "acacia_boat" | "dark_oak_boat"
        | "mangrove_boat" | "cherry_boat" | "pale_oak_boat" | "bamboo_raft" | "poplar_boat"
        | "oak_chest_boat" | "spruce_chest_boat" | "birch_chest_boat" | "jungle_chest_boat"
        | "acacia_chest_boat" | "dark_oak_chest_boat" | "mangrove_chest_boat"
        | "cherry_chest_boat" | "pale_oak_chest_boat" | "bamboo_chest_raft"
        | "poplar_chest_boat" | "item_frame" | "glow_item_frame" | "painting"
        | "armor_stand" | "end_crystal" | "cushion" => short,
        _ => return None,
    };
    registry.item_id(&format!("minecraft:{item_short}"))
}

/// 原版 `Inventory.getSuitableHotbarSlot`：从当前选中槽起环形查找空槽，再找非附魔槽，
/// 否则返回当前选中槽。
fn suitable_hotbar_slot(inventory: &Inventory) -> usize {
    let selected = inventory.selected_index();
    for offset in 0..crate::player::HOTBAR_SIZE {
        let index = (selected + offset) % crate::player::HOTBAR_SIZE;
        if inventory.slots[index].is_empty() {
            return index;
        }
    }
    for offset in 0..crate::player::HOTBAR_SIZE {
        let index = (selected + offset) % crate::player::HOTBAR_SIZE;
        if inventory.slots[index].enchantments.is_empty() {
            return index;
        }
    }
    selected
}

impl PlayWorld {
    /// `ServerboundPickItemFromBlockPacket`：`pos: i64 BE` + `includeData: bool`。
    pub(super) fn handle_pick_item_from_block_for(
        &self,
        uuid: &Uuid,
        payload: &[u8],
    ) -> ReplyFrames {
        let mut idx = 0;
        let Some(packed) = read_i64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(include_data) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let include_data = include_data != 0;
        let (x, y, z) = unpack_block_pos(packed);
        let Some((dimension, eye, creative)) = self.pick_player_view(uuid) else {
            return Vec::new();
        };
        let center = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
        if distance_sq(eye, center) > 6.0 * 6.0 {
            return Vec::new();
        }
        let Some(state) = self.get_block_in(&dimension, x, y, z) else {
            return Vec::new();
        };
        if state == u32::from(AIR_STATE_ID) {
            return Vec::new();
        }
        let Some(state_name) = self.registry.block_state_name(state) else {
            return Vec::new();
        };
        let Some(item_id) = pick_item_for_block_state(self.registry, state_name) else {
            return Vec::new();
        };
        let mut stack = ItemStack::new(item_id, 1);
        let props = block_state_props(state_name);
        if !props.is_empty() {
            stack.block_state = props;
        }
        // 原版仅在创造模式且 includeData 为 true 时复制方块实体数据。
        if include_data
            && creative
            && let Some(entity) = self.block_entity(&dimension, x, y, z)
        {
            stack.block_entity_data = block_entity_data_from_entity(&entity);
        }
        self.try_pick_item_for(uuid, stack)
    }

    /// `ServerboundPickItemFromEntityPacket`：`entityId: VarInt` + `includeData: bool`。
    pub(super) fn handle_pick_item_from_entity_for(
        &self,
        uuid: &Uuid,
        payload: &[u8],
    ) -> ReplyFrames {
        let mut idx = 0;
        let Some(entity_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(include_data) = read_u8(payload, &mut idx) else {
            return Vec::new();
        };
        let _include_data = include_data != 0;
        let Some((dimension, eye, _creative)) = self.pick_player_view(uuid) else {
            return Vec::new();
        };
        // 自然生物（含刷怪蛋生成实体）：`Mob.getPickResult` → 对应刷怪蛋默认物品栈。
        let item_id = if let Some(mob) = self.natural_mobs.get(&dimension, entity_id) {
            if distance_sq(eye, (mob.x, mob.y + 0.5, mob.z)) > 4.5 * 4.5 {
                return Vec::new();
            }
            let entity_name = self
                .registry
                .entity_type_name(mob.entity_type)
                .unwrap_or("");
            pick_item_for_entity_name(self.registry, entity_name)
        } else {
            // 受管插件实体按类型名查拾取结果（无刷怪蛋时回退船/矿车/展示实体等物品）。
            let record = {
                let entities = self.entities.lock().unwrap_or_else(|e| e.into_inner());
                entities
                    .values()
                    .find(|record| record.entity_id == entity_id && record.dimension == dimension)
                    .cloned()
            };
            let Some(record) = record else {
                return Vec::new();
            };
            if distance_sq(eye, (record.x, record.y + 0.5, record.z)) > 4.5 * 4.5 {
                return Vec::new();
            }
            pick_item_for_entity_name(self.registry, &record.entity_type)
        };
        let Some(item_id) = item_id else {
            return Vec::new();
        };
        self.try_pick_item_for(uuid, ItemStack::new(item_id, 1))
    }

    fn pick_player_view(&self, uuid: &Uuid) -> Option<(String, (f64, f64, f64), bool)> {
        let players = self.players.lock_shard(uuid);
        let session = players.get(uuid)?;
        let eye = (
            session.position.0,
            session.position.1 + 1.62,
            session.position.2,
        );
        Some((
            session.dimension.clone(),
            eye,
            session.game_mode.is_creative(),
        ))
    }

    /// 原版 `tryPickItem`：优先复用同物品同组件槽位；否则创造模式替换/加入选中槽。
    fn try_pick_item_for(&self, uuid: &Uuid, stack: ItemStack) -> ReplyFrames {
        if stack.is_empty() {
            return Vec::new();
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let creative = session.game_mode.is_creative();
        let inventory = &mut session.inventory;
        let old_selected = inventory.selected_index();
        let mut changed: Vec<usize> = Vec::new();

        let matched = inventory.slots.iter().position(|slot| {
            !slot.is_empty()
                && slot.item == stack.item
                && slot.same_item_and_components(&stack)
        });
        if let Some(slot) = matched {
            if slot < crate::player::HOTBAR_SIZE {
                inventory.selected = slot as u8;
            } else {
                // Inventory.pickSlot(slot)：选中合适快捷栏槽并与之交换。
                let suitable = suitable_hotbar_slot(inventory);
                inventory.slots.swap(suitable, slot);
                changed.push(suitable);
                changed.push(slot);
                inventory.selected = suitable as u8;
            }
        } else if creative {
            // Inventory.addAndPickItem(stack)。
            let suitable = suitable_hotbar_slot(inventory);
            inventory.selected = suitable as u8;
            if !inventory.slots[suitable].is_empty() {
                // Inventory.getFreeSlot：首个空槽（含主背包与快捷栏）。
                if let Some(free) = (0..inventory.slots.len())
                    .find(|&index| inventory.slots[index].is_empty())
                {
                    let moved = inventory.slots[suitable].clone();
                    inventory.slots[free] = moved;
                    changed.push(free);
                }
            }
            inventory.slots[suitable] = stack.with_count(1);
            changed.push(suitable);
        } else {
            // 非创造模式且背包无匹配项：不给予物品、不改变任何槽位。
            return Vec::new();
        }

        changed.sort_unstable();
        changed.dedup();
        if changed.is_empty() && inventory.selected_index() == old_selected {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(1 + changed.len());
        out.push((
            PACKET_SET_HELD_SLOT,
            set_held_slot_payload(inventory.selected),
        ));
        for index in changed {
            out.push((
                PACKET_CONTAINER_SET_SLOT,
                container_set_slot_payload(
                    inventory_to_menu_slot(index),
                    &inventory.slots[index],
                ),
            ));
        }
        out
    }
}

fn distance_sq(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    let dz = a.2 - b.2;
    dx * dx + dy * dy + dz * dz
}
