//! 26.4.1（协议 779）刷怪蛋：物品→实体全量表、`SpawnEggItem.useOn/use` 生成与组件 NBT。
//!
//! 原版依据（`joined-26.4.1.jar`）：
//! - `SpawnEggItem.useOn`：`TypedEntityData.getType(itemStack)`（`ENTITY_DATA` 组件，缺省由
//!   物品默认组件提供；本实现以 registry 物品名映射等价还原）→ `canSpawn` →
//!   碰撞体为空则目标为点击方块，否则为 `clicked.relative(face)` →
//!   `EntityType.spawn(..., SPAWN_ITEM_USE, true, pos != clicked && face == UP)`。
//! - `SpawnEggItem.use`：`getPlayerPOVHitResult(SOURCE_ONLY)` 命中液体源方块时
//!   在 `blockPos` 生成（`alignPosition=false`）。
//! - `EntityType.spawn`：随机水平旋转 `Mth.wrapDegrees(random*360)`、pitch=0，
//!   生成后 `Mob.playAmbientSound()`；创造模式由 `ServerPlayerGameMode.useItemOn`
//!   暂存/恢复数量不消耗，生存/冒险 `ItemStack.consume(1)` 消耗 1 个。
//! - 实体存入 `NaturalMobStore`（可被现有 AI/攻击/区块追踪 `entity_spawn_frames_in`
//!   覆盖），同时立即发送 `add_entity` + `set_entity_data`（生命 + 可选自定义名称）。

use qexed_nbt::Tag;

use super::*;


/// 26.4.1 `BuiltInRegistries.ITEM` 中全部 89 个 `*_spawn_egg` 与实体类型、实体注册表 ID 的静态映射。
pub const SPAWN_EGG_ENTITIES: [(&str, &str, i32); 89] = [
    ("minecraft:chicken_spawn_egg", "minecraft:chicken", 26),
    ("minecraft:cow_spawn_egg", "minecraft:cow", 30),
    ("minecraft:pig_spawn_egg", "minecraft:pig", 103),
    ("minecraft:sheep_spawn_egg", "minecraft:sheep", 116),
    ("minecraft:camel_spawn_egg", "minecraft:camel", 19),
    ("minecraft:donkey_spawn_egg", "minecraft:donkey", 37),
    ("minecraft:horse_spawn_egg", "minecraft:horse", 68),
    ("minecraft:mule_spawn_egg", "minecraft:mule", 90),
    ("minecraft:cat_spawn_egg", "minecraft:cat", 21),
    ("minecraft:parrot_spawn_egg", "minecraft:parrot", 101),
    ("minecraft:wolf_spawn_egg", "minecraft:wolf", 154),
    ("minecraft:armadillo_spawn_egg", "minecraft:armadillo", 4),
    ("minecraft:bat_spawn_egg", "minecraft:bat", 10),
    ("minecraft:bee_spawn_egg", "minecraft:bee", 11),
    ("minecraft:fox_spawn_egg", "minecraft:fox", 55),
    ("minecraft:goat_spawn_egg", "minecraft:goat", 64),
    ("minecraft:llama_spawn_egg", "minecraft:llama", 81),
    ("minecraft:ocelot_spawn_egg", "minecraft:ocelot", 94),
    ("minecraft:panda_spawn_egg", "minecraft:panda", 99),
    ("minecraft:polar_bear_spawn_egg", "minecraft:polar_bear", 107),
    ("minecraft:rabbit_spawn_egg", "minecraft:rabbit", 113),
    ("minecraft:axolotl_spawn_egg", "minecraft:axolotl", 7),
    ("minecraft:cod_spawn_egg", "minecraft:cod", 27),
    ("minecraft:dolphin_spawn_egg", "minecraft:dolphin", 36),
    ("minecraft:frog_spawn_egg", "minecraft:frog", 56),
    ("minecraft:glow_squid_spawn_egg", "minecraft:glow_squid", 63),
    ("minecraft:nautilus_spawn_egg", "minecraft:nautilus", 91),
    ("minecraft:pufferfish_spawn_egg", "minecraft:pufferfish", 112),
    ("minecraft:salmon_spawn_egg", "minecraft:salmon", 115),
    ("minecraft:squid_spawn_egg", "minecraft:squid", 132),
    ("minecraft:tadpole_spawn_egg", "minecraft:tadpole", 136),
    ("minecraft:tropical_fish_spawn_egg", "minecraft:tropical_fish", 142),
    ("minecraft:turtle_spawn_egg", "minecraft:turtle", 143),
    ("minecraft:allay_spawn_egg", "minecraft:allay", 2),
    ("minecraft:mooshroom_spawn_egg", "minecraft:mooshroom", 89),
    ("minecraft:sniffer_spawn_egg", "minecraft:sniffer", 124),
    ("minecraft:sulfur_cube_spawn_egg", "minecraft:sulfur_cube", 135),
    ("minecraft:copper_golem_spawn_egg", "minecraft:copper_golem", 28),
    ("minecraft:iron_golem_spawn_egg", "minecraft:iron_golem", 73),
    ("minecraft:snow_golem_spawn_egg", "minecraft:snow_golem", 126),
    ("minecraft:trader_llama_spawn_egg", "minecraft:trader_llama", 140),
    ("minecraft:villager_spawn_egg", "minecraft:villager", 145),
    ("minecraft:wandering_trader_spawn_egg", "minecraft:wandering_trader", 147),
    ("minecraft:bogged_spawn_egg", "minecraft:bogged", 16),
    ("minecraft:camel_husk_spawn_egg", "minecraft:camel_husk", 20),
    ("minecraft:drowned_spawn_egg", "minecraft:drowned", 39),
    ("minecraft:frostbite_spawn_egg", "minecraft:frostbite", 57),
    ("minecraft:husk_spawn_egg", "minecraft:husk", 69),
    ("minecraft:parched_spawn_egg", "minecraft:parched", 100),
    ("minecraft:skeleton_spawn_egg", "minecraft:skeleton", 120),
    ("minecraft:skeleton_horse_spawn_egg", "minecraft:skeleton_horse", 121),
    ("minecraft:stray_spawn_egg", "minecraft:stray", 133),
    ("minecraft:wither_spawn_egg", "minecraft:wither", 151),
    ("minecraft:wither_skeleton_spawn_egg", "minecraft:wither_skeleton", 152),
    ("minecraft:zombie_spawn_egg", "minecraft:zombie", 156),
    ("minecraft:zombie_horse_spawn_egg", "minecraft:zombie_horse", 157),
    ("minecraft:zombie_nautilus_spawn_egg", "minecraft:zombie_nautilus", 158),
    ("minecraft:zombie_villager_spawn_egg", "minecraft:zombie_villager", 159),
    ("minecraft:cave_spider_spawn_egg", "minecraft:cave_spider", 22),
    ("minecraft:spider_spawn_egg", "minecraft:spider", 129),
    ("minecraft:breeze_spawn_egg", "minecraft:breeze", 17),
    ("minecraft:creaking_spawn_egg", "minecraft:creaking", 31),
    ("minecraft:creeper_spawn_egg", "minecraft:creeper", 32),
    ("minecraft:elder_guardian_spawn_egg", "minecraft:elder_guardian", 41),
    ("minecraft:guardian_spawn_egg", "minecraft:guardian", 65),
    ("minecraft:phantom_spawn_egg", "minecraft:phantom", 102),
    ("minecraft:silverfish_spawn_egg", "minecraft:silverfish", 119),
    ("minecraft:slime_spawn_egg", "minecraft:slime", 122),
    ("minecraft:warden_spawn_egg", "minecraft:warden", 148),
    ("minecraft:witch_spawn_egg", "minecraft:witch", 150),
    ("minecraft:evoker_spawn_egg", "minecraft:evoker", 47),
    ("minecraft:pillager_spawn_egg", "minecraft:pillager", 106),
    ("minecraft:ravager_spawn_egg", "minecraft:ravager", 114),
    ("minecraft:vindicator_spawn_egg", "minecraft:vindicator", 146),
    ("minecraft:vex_spawn_egg", "minecraft:vex", 144),
    ("minecraft:blaze_spawn_egg", "minecraft:blaze", 14),
    ("minecraft:ghast_spawn_egg", "minecraft:ghast", 59),
    ("minecraft:happy_ghast_spawn_egg", "minecraft:happy_ghast", 60),
    ("minecraft:hoglin_spawn_egg", "minecraft:hoglin", 66),
    ("minecraft:magma_cube_spawn_egg", "minecraft:magma_cube", 83),
    ("minecraft:piglin_spawn_egg", "minecraft:piglin", 104),
    ("minecraft:piglin_brute_spawn_egg", "minecraft:piglin_brute", 105),
    ("minecraft:strider_spawn_egg", "minecraft:strider", 134),
    ("minecraft:zoglin_spawn_egg", "minecraft:zoglin", 155),
    ("minecraft:zombified_piglin_spawn_egg", "minecraft:zombified_piglin", 160),
    ("minecraft:ender_dragon_spawn_egg", "minecraft:ender_dragon", 44),
    ("minecraft:enderman_spawn_egg", "minecraft:enderman", 42),
    ("minecraft:endermite_spawn_egg", "minecraft:endermite", 43),
    ("minecraft:shulker_spawn_egg", "minecraft:shulker", 117),
];

/// 由物品名（支持 `minecraft:` 前缀或短名）解析刷怪蛋对应的 `(实体注册表名, 实体类型 ID)`。
pub fn spawn_egg_entity(item_name: &str) -> Option<(&'static str, i32)> {
    let trimmed = item_name.trim();
    let short = trimmed.strip_prefix("minecraft:").unwrap_or(trimmed);
    SPAWN_EGG_ENTITIES.iter().find_map(|&(egg, entity, id)| {
        let egg_short = egg.strip_prefix("minecraft:").unwrap_or(egg);
        (egg_short == short).then_some((entity, id))
    })
}

/// 实体注册表 ID → 对应刷怪蛋物品 ID（无刷怪蛋实体如 giant/illusioner 返回 `None`）。
pub fn spawn_egg_item_for_entity_type(registry: &Registry, entity_type: i32) -> Option<u32> {
    SPAWN_EGG_ENTITIES
        .iter()
        .find_map(|&(egg, _, id)| (id == entity_type).then(|| registry.item_id(egg)).flatten())
}

/// 实体注册表名 → 对应刷怪蛋物品 ID。
pub fn spawn_egg_item_for_entity_name(registry: &Registry, entity_name: &str) -> Option<u32> {
    let normalized = if entity_name.contains(':') {
        entity_name.trim().to_string()
    } else {
        format!("minecraft:{}", entity_name.trim())
    };
    SPAWN_EGG_ENTITIES
        .iter()
        .find_map(|&(egg, entity, _)| (entity == normalized).then(|| registry.item_id(egg)).flatten())
}

/// 物品名是否为本表登记的刷怪蛋。
pub fn is_spawn_egg_item(item_name: &str) -> bool {
    spawn_egg_entity(item_name).is_some()
}

/// 刷怪蛋解析结果：实体类型 ID / 名称 / 可选实体 NBT（来自 `ENTITY_DATA` 组件）。
struct ResolvedEgg {
    item_id: u32,
    entity_type: i32,
    nbt: Tag,
}

fn resolve_spawn_egg(registry: &Registry, stack: &ItemStack) -> Option<ResolvedEgg> {
    if stack.is_empty() {
        return None;
    }
    let info = registry.item(stack.item)?;
    let item_name = info.name;
    let (_, mut entity_type) = spawn_egg_entity(item_name)?;
    let mut nbt = Tag::Compound(std::sync::Arc::new(std::collections::HashMap::new()));
    if let Some(entity_data) = &stack.entity_data
        && registry.entity_type_name(entity_data.type_id).is_some()
    {
        entity_type = entity_data.type_id;
        nbt = entity_data.nbt.clone();
    }
    Some(ResolvedEgg {
        item_id: stack.item,
        entity_type,
        nbt,
    })
}

fn extract_custom_name(nbt: &Tag) -> Option<String> {
    let Tag::Compound(map) = nbt else {
        return None;
    };
    match map.get("CustomName") {
        Some(Tag::String(text)) if !text.trim().is_empty() => Some(text.to_string()),
        Some(Tag::Compound(inner)) => match inner.get("text") {
            Some(Tag::String(text)) if !text.trim().is_empty() => Some(text.to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// 实体 NBT 是否含可应用的自定义名称（用于刷怪蛋 `entity_data` 组件与生成帧）。
pub fn entity_data_custom_name(nbt: &Tag) -> Option<String> {
    extract_custom_name(nbt)
}

fn direction_delta(direction: u8) -> Option<(i32, i32, i32)> {
    match direction {
        0 => Some((0, -1, 0)),
        1 => Some((0, 1, 0)),
        2 => Some((0, 0, -1)),
        3 => Some((0, 0, 1)),
        4 => Some((-1, 0, 0)),
        5 => Some((1, 0, 0)),
        _ => None,
    }
}

/// 原版 `BlockState.getCollisionShape(...).isEmpty()` 的近似：无碰撞体方块生成于点击方块本身。
fn state_has_empty_collision(state_name: &str) -> bool {
    let base = state_name.split('[').next().unwrap_or(state_name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    if matches!(
        short,
        "air"
            | "cave_air"
            | "void_air"
            | "water"
            | "lava"
            | "bubble_column"
            | "fire"
            | "soul_fire"
            | "light"
            | "structure_void"
            | "redstone_wire"
            | "tripwire"
            | "fern"
            | "large_fern"
            | "short_grass"
            | "tall_grass"
            | "dead_bush"
            | "seagrass"
            | "tall_seagrass"
            | "kelp"
            | "kelp_plant"
            | "vine"
            | "glow_lichen"
            | "sculk_vein"
            | "hanging_roots"
            | "sugar_cane"
            | "crimson_roots"
            | "warped_roots"
            | "nether_sprouts"
            | "crimson_fungus"
            | "warped_fungus"
            | "brown_mushroom"
            | "red_mushroom"
            | "wheat"
            | "carrots"
            | "potatoes"
            | "beetroots"
            | "sweet_berry_bush"
            | "cave_vines"
            | "cave_vines_plant"
            | "twisting_vines"
            | "twisting_vines_plant"
            | "weeping_vines"
            | "weeping_vines_plant"
            | "pink_petals"
            | "wildflowers"
            | "leaf_litter"
            | "frogspawn"
            | "turtle_egg"
            | "sniffer_egg"
            | "lily_pad"
            | "bamboo_sapling"
    ) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "potted_",
        "torch",
        "wall_torch",
        "soul_torch",
        "soul_wall_torch",
        "redstone_torch",
        "redstone_wall_torch",
        "copper_torch",
        "copper_wall_torch",
        "rail",
        "powered_rail",
        "detector_rail",
        "activator_rail",
        "coral",
        "wall_sign",
        "sign",
        "banner",
    ];
    const SUFFIXES: &[&str] = &[
        "_sapling",
        "_tulip",
        "_flower",
        "_torch",
        "_sign",
        "_banner",
        "_coral",
        "_coral_fan",
        "_wall_fan",
        "_rail",
        "_stem",
        "_crop",
        "_bud",
        "_cluster",
        "_petals",
        "_roots",
    ];
    PREFIXES.iter().any(|p| short.starts_with(p))
        || SUFFIXES.iter().any(|s| short.ends_with(s))
}

/// 创建自然生物实体并返回立即下发的生成帧（`add_entity` + `set_entity_data`）。
fn spawn_egg_mob(
    world: &PlayWorld,
    uuid: &Uuid,
    dimension: &str,
    resolved: &ResolvedEgg,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
) -> ReplyFrames {
    let entity_id = world.natural_mobs.allocate_id();
    let (hostile, max_health) = spawning::mob_kind(resolved.entity_type)
        .map(|(hostile, health, ..)| (hostile, health))
        .unwrap_or((spawning::is_hostile(resolved.entity_type), 20.0));
    let cx = (x.floor() as i32).div_euclid(16);
    let cz = (z.floor() as i32).div_euclid(16);
    let mob = spawning::NaturalMob {
        entity_id,
        uuid: spawning::NaturalMobStore::stable_uuid(entity_id),
        dimension: dimension.to_string(),
        entity_type: resolved.entity_type,
        hostile,
        x,
        y,
        z,
        yaw,
        pitch: 0.0,
        health: max_health,
        max_health,
        bucket: region_tick_bucket(dimension, cx, cz),
    };
    let mut frames = mob.spawn_frames();
    if let Some(name) = extract_custom_name(&resolved.nbt) {
        frames.push((
            PACKET_SET_ENTITY_DATA,
            entity_custom_name_payload(entity_id, &name),
        ));
    }
    world.natural_mobs.insert(mob);
    world.broadcast_except_in(uuid, Some(dimension), &frames);
    frames
}

impl PlayWorld {
    /// 测试/宿主只读快照：当前全部已生成生物（含刷怪蛋生成）。
    pub fn spawned_mobs_snapshot(&self) -> Vec<spawning::NaturalMob> {
        self.natural_mobs.alive_snapshot_all()
    }

    /// `ServerboundUseItemOnPacket` 的刷怪蛋分支；非刷怪蛋返回 `None` 交回默认流程。
    pub(super) fn handle_spawn_egg_use_on_for(
        &self,
        uuid: &Uuid,
        hand_id: i32,
        clicked: (i32, i32, i32),
        direction: u8,
        sequence: i32,
    ) -> Option<ReplyFrames> {
        if hand_id != 0 {
            return None;
        }
        let (dimension, stack, game_mode, dead, tick, seed) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let stack = session.inventory.selected_stack();
            let info = self.registry.item(stack.item)?;
            if !is_spawn_egg_item(info.name) {
                return None;
            }
            (
                session.dimension.clone(),
                stack,
                session.game_mode,
                session.survival.dead,
                self.world_tick.load(Ordering::Relaxed),
                self.seed,
            )
        };
        let resolved = resolve_spawn_egg(self.registry, &stack)?;
        if game_mode == GameMode::Spectator
            || dead
            || (self.rules_snapshot_fast().is_peaceful()
                && spawning::is_hostile(resolved.entity_type))
        {
            return Some(Vec::new());
        }
        let (dx, dy, dz) = direction_delta(direction)?;
        let clicked_state = self
            .get_block_in(&dimension, clicked.0, clicked.1, clicked.2)
            .and_then(|id| self.registry.block_state_name(id));
        let collision_empty = clicked_state.is_some_and(state_has_empty_collision);
        let spawn_pos = if collision_empty {
            clicked
        } else {
            (clicked.0 + dx, clicked.1 + dy, clicked.2 + dz)
        };
        let x = spawn_pos.0 as f64 + 0.5;
        let y = spawn_pos.1 as f64;
        let z = spawn_pos.2 as f64 + 0.5;
        let yaw = ((spawning::roll(tick, seed, 0x5350, 17) % 3600) as f32) / 10.0;
        let spawn_frames = spawn_egg_mob(
            self,
            uuid,
            &dimension,
            &resolved,
            x,
            y,
            z,
            yaw,
        );
        let mut out = spawn_frames;
        // 生存/冒险消耗 1 个；创造模式不消耗（对齐 ServerPlayerGameMode.useItemOn）。
        let consume = game_mode.is_survival_like();
        if consume {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                let slot_index = session.inventory.selected_index();
                let current = session.inventory.selected_stack();
                if current.item == resolved.item_id {
                    session.inventory.consume_selected(1);
                    out.push((
                        PACKET_CONTAINER_SET_SLOT,
                        container_set_slot_payload(
                            inventory_to_menu_slot(slot_index),
                            &session.inventory.selected_stack(),
                        ),
                    ));
                }
            }
        }
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        Some(out)
    }

    /// `ServerboundUseItemPacket` 的刷怪蛋分支：对眼中命中的液体源方块生成（原版
    /// `SpawnEggItem.use` + `getPlayerPOVHitResult(SOURCE_ONLY)`）；非刷怪蛋返回 `None`。
    pub(super) fn handle_spawn_egg_use_item_for(
        &self,
        uuid: &Uuid,
        hand: i32,
        sequence: i32,
        yaw: f32,
        pitch: f32,
    ) -> Option<ReplyFrames> {
        if hand != 0 {
            return None;
        }
        let (dimension, stack, game_mode, dead, position, session_yaw, session_pitch, tick, seed) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let stack = session.inventory.selected_stack();
            let info = self.registry.item(stack.item)?;
            if !is_spawn_egg_item(info.name) {
                return None;
            }
            (
                session.dimension.clone(),
                stack,
                session.game_mode,
                session.survival.dead,
                session.position,
                session.yaw,
                session.pitch,
                self.world_tick.load(Ordering::Relaxed),
                self.seed,
            )
        };
        let resolved = resolve_spawn_egg(self.registry, &stack)?;
        if game_mode == GameMode::Spectator
            || dead
            || (self.rules_snapshot_fast().is_peaceful()
                && spawning::is_hostile(resolved.entity_type))
        {
            return Some(Vec::new());
        }
        let yaw = if yaw.is_finite() { yaw } else { session_yaw };
        let pitch = if pitch.is_finite() { pitch } else { session_pitch };
        let Some(target) = self.pov_liquid_source(&dimension, position, yaw, pitch) else {
            return Some(Vec::new());
        };
        let x = target.0 as f64 + 0.5;
        let y = target.1 as f64;
        let z = target.2 as f64 + 0.5;
        let spawn_yaw = ((spawning::roll(tick, seed, 0x5351, 23) % 3600) as f32) / 10.0;
        let mut out = spawn_egg_mob(
            self,
            uuid,
            &dimension,
            &resolved,
            x,
            y,
            z,
            spawn_yaw,
        );
        if game_mode.is_survival_like() {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                let slot_index = session.inventory.selected_index();
                let current = session.inventory.selected_stack();
                if current.item == resolved.item_id {
                    session.inventory.consume_selected(1);
                    out.push((
                        PACKET_CONTAINER_SET_SLOT,
                        container_set_slot_payload(
                            inventory_to_menu_slot(slot_index),
                            &session.inventory.selected_stack(),
                        ),
                    ));
                }
            }
        }
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        Some(out)
    }

    /// 沿玩家视线（`getPlayerPOVHitResult(SOURCE_ONLY)`）寻找首个液体源方块；
    /// 先命中普通固体方块或超出交互距离返回 `None`。
    fn pov_liquid_source(
        &self,
        dimension: &str,
        position: (f64, f64, f64),
        yaw: f32,
        pitch: f32,
    ) -> Option<(i32, i32, i32)> {
        let yaw_rad = (yaw as f64).to_radians();
        let pitch_rad = (pitch as f64).to_radians();
        let dir = (
            -yaw_rad.sin() * pitch_rad.cos(),
            -pitch_rad.sin(),
            yaw_rad.cos() * pitch_rad.cos(),
        );
        let origin = (position.0, position.1 + 1.62, position.2);
        // 原版 Block/fluid 交互距离 4.5 格。
        let max_distance = 4.5;
        let mut traveled = 0.0;
        while traveled <= max_distance {
            let px = origin.0 + dir.0 * traveled;
            let py = origin.1 + dir.1 * traveled;
            let pz = origin.2 + dir.2 * traveled;
            let bx = px.floor() as i32;
            let by = py.floor() as i32;
            let bz = pz.floor() as i32;
            let Some(state) = self.get_block_in(dimension, bx, by, bz) else {
                traveled += 0.05;
                continue;
            };
            let name = self
                .registry
                .block_state_name(state)
                .unwrap_or("minecraft:air");
            let base = name.split('[').next().unwrap_or(name);
            let short = base.strip_prefix("minecraft:").unwrap_or(base);
            if matches!(short, "air" | "cave_air" | "void_air") {
                traveled += 0.05;
                continue;
            }
            if matches!(short, "water" | "lava") {
                if name.contains("level=0") {
                    return Some((bx, by, bz));
                }
                traveled += 0.05;
                continue;
            }
            // 非源流体（含水方块等）视为可穿过，普通方块阻挡。
            if crate::fluid::fluid_at(name).is_some() {
                traveled += 0.05;
                continue;
            }
            return None;
        }
        None
    }
}

