//! 26.4.1 `BucketItem` 空桶收集/满桶放置回归测试（经 779 `use_item`/`use_item_on` 入站）。
//!
//! 对齐字节码：
//! - `BucketItem.use`：空桶 `ClipContext.Fluid.SOURCE_ONLY` + `BucketPickup.pickupBlock`
//!   （`level==0` 源方块或 `waterlogged=true`）；满桶 `Fluid.NONE` 射线，`emptyContents`
//!   在命中面相邻可替换位置放置源方块；下界水蒸发并播放 `block.fire.extinguish`。
//! - `Player.blockInteractionRange()` = 4.5；`BucketItem.getEmptySuccessItem` /
//!   `ItemUtils.createFilledResult` 生存消耗 1、创造不消耗。
//! - 音效：`item.bucket.fill[_lava]` / `item.bucket.empty[_lava]`。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::BytesMut;
use qexed_play_world::codec::{
    PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE, PACKET_CONTAINER_SET_SLOT, PACKET_SOUND,
    SERVERBOUND_CHAT_COMMAND, SERVERBOUND_SET_CARRIED_ITEM, SERVERBOUND_USE_ITEM,
    SERVERBOUND_USE_ITEM_ON, block_changed_ack_payload, pack_block_pos, read_string, read_varint,
    write_string, write_varint,
};
use qexed_play_world::{GameMode, PlayWorld, Registry, THE_NETHER, OVERWORLD};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

fn test_root(name: &str) -> PathBuf {
    let id = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qexed_bucket_{}_{}_{}",
        name,
        std::process::id(),
        id
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test root");
    dir
}

fn manager_with_vanilla() -> PluginManager {
    let root = test_root("manager");
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(root.clone());
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    manager
}

fn clear_region(world: &PlayWorld, dim: &str) {
    let air = Registry::get().block_state_id("minecraft:air").unwrap();
    for x in 7..=12 {
        for z in 4..=15 {
            for y in 60..=68 {
                let _ = world.set_block_in(dim, x, y, z, air);
            }
        }
    }
}

fn setup(_name: &str) -> (PluginManager, std::sync::Arc<PlayWorld>, Uuid) {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let uuid = Uuid::from_u128(0xB0C_0000 + NEXT_ROOT.load(Ordering::Relaxed) as u128);
    world.spawn_frames_for(&uuid, "BucketTester");
    assert!(world.set_operator_for(Some(uuid), "BucketTester", true));
    clear_region(&world, OVERWORLD);
    (manager, world, uuid)
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn command_frame(cmd: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    frame(SERVERBOUND_CHAT_COMMAND, &body)
}

fn use_item_frame(sequence: i32, yaw: f32, pitch: f32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // MAIN_HAND
    write_varint(&mut body, sequence);
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&pitch.to_bits().to_be_bytes());
    frame(SERVERBOUND_USE_ITEM, &body)
}

fn use_item_on_frame(pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // MAIN_HAND
    body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    body.push(direction);
    for _ in 0..3 {
        body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    frame(SERVERBOUND_USE_ITEM_ON, &body)
}

fn select_slot_frame(slot: i16) -> BytesMut {
    frame(SERVERBOUND_SET_CARRIED_ITEM, &slot.to_be_bytes())
}

fn run_cmd(world: &PlayWorld, uuid: &Uuid, cmd: &str) {
    let _ = world.handle_inbound_for(uuid, &command_frame(cmd));
}

fn give_in_mode(world: &PlayWorld, uuid: &Uuid, mode: &str, item: &str, count: i32) {
    run_cmd(world, uuid, &format!("/gamemode {mode}"));
    run_cmd(world, uuid, "/clear");
    run_cmd(world, uuid, &format!("/give {item} {count}"));
    let _ = world.handle_inbound_for(uuid, &select_slot_frame(0));
    let snapshot = world.session_snapshot(uuid).expect("player session");
    assert_eq!(snapshot.inventory.selected_index(), 0);
    assert_eq!(snapshot.inventory.slots[0].count, count.min(64));
}

fn tp(world: &PlayWorld, uuid: &Uuid, x: f64, y: f64, z: f64) {
    run_cmd(world, uuid, &format!("/tp {x} {y} {z}"));
    let snapshot = world.session_snapshot(uuid).expect("player session");
    assert_eq!(snapshot.position, (x, y, z));
}

fn set_air(world: &PlayWorld, dim: &str, positions: &[(i32, i32, i32)]) {
    let air = Registry::get().block_state_id("minecraft:air").unwrap();
    for &(x, y, z) in positions {
        let _ = world.set_block_in(dim, x, y, z, air);
        assert_eq!(
            world.get_block_in(dim, x, y, z),
            Some(air),
            "failed to set air at {:?}",
            (x, y, z)
        );
    }
}

fn set_state(world: &PlayWorld, dim: &str, pos: (i32, i32, i32), state_id: u32) {
    let _ = world.set_block_in(dim, pos.0, pos.1, pos.2, state_id);
    assert_eq!(
        world.get_block_in(dim, pos.0, pos.1, pos.2),
        Some(state_id),
        "failed to set state at {pos:?}"
    );
}

fn state(world: &PlayWorld, dim: &str, pos: (i32, i32, i32)) -> u32 {
    world
        .get_block_in(dim, pos.0, pos.1, pos.2)
        .expect("loaded chunk block")
}

fn block_update_state_at(frames: &[(&'static str, Vec<u8>)], pos: (i32, i32, i32)) -> Option<u32> {
    let packed = pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes();
    frames.iter().find_map(|(name, payload)| {
        if *name != PACKET_BLOCK_UPDATE || payload.len() < 9 || payload[..8] != packed {
            return None;
        }
        let mut cursor = 8;
        read_varint(payload, &mut cursor).map(|id| id as u32)
    })
}

fn has_ack(frames: &[(&'static str, Vec<u8>)], sequence: i32) -> bool {
    frames.iter().any(|(name, payload)| {
        *name == PACKET_BLOCK_CHANGED_ACK && payload == &block_changed_ack_payload(sequence)
    })
}

fn container_set_slot_count(frames: &[(&'static str, Vec<u8>)]) -> usize {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_CONTAINER_SET_SLOT)
        .count()
}

fn sound_names(frames: &[(&'static str, Vec<u8>)]) -> Vec<String> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_SOUND)
        .filter_map(|(_, payload)| {
            let mut cursor = 0;
            read_varint(payload, &mut cursor)?;
            read_string(payload, &mut cursor)
        })
        .collect()
}

fn inventory_items(world: &PlayWorld, uuid: &Uuid) -> Vec<(u32, i32)> {
    world
        .session_snapshot(uuid)
        .expect("player session")
        .inventory
        .slots
        .iter()
        .filter(|slot| slot.count > 0)
        .map(|slot| (slot.item, slot.count))
        .collect()
}

#[test]
fn empty_bucket_use_item_collects_sources_and_rejects_flowing() {
    let (_manager, world, uuid) = setup("collect");
    let registry = Registry::get();
    let empty_bucket = registry.item_id("minecraft:bucket").unwrap();
    let water_bucket = registry.item_id("minecraft:water_bucket").unwrap();
    let lava_bucket = registry.item_id("minecraft:lava_bucket").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let water_source = registry.block_state_id("minecraft:water[level=0]").unwrap();
    let water_flowing = registry.block_state_id("minecraft:water[level=1]").unwrap();
    let lava_source = registry.block_state_id("minecraft:lava[level=0]").unwrap();
    let pos = (8, 64, 8);

    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    tp(&world, &uuid, 8.5, 64.0, 8.5);
    set_state(&world, OVERWORLD, pos, water_source);

    // UseItem yaw=0 pitch=90（正下方水源）-> 源变 air、选中槽变水桶、音效 fill。
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(1, 0.0, 90.0));
    assert_eq!(state(&world, OVERWORLD, pos), air);
    assert_eq!(block_update_state_at(&reply, pos), Some(air));
    assert!(has_ack(&reply, 1));
    assert!(container_set_slot_count(&reply) >= 1);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.fill".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 岩浆源 -> 岩浆桶 + fill_lava 音效。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, pos, lava_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(2, 0.0, 90.0));
    assert_eq!(state(&world, OVERWORLD, pos), air);
    assert_eq!(block_update_state_at(&reply, pos), Some(air));
    assert!(has_ack(&reply, 2));
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.fill_lava".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(lava_bucket, 1)]);

    // 流动水（level>0）不可拾取：空帧/不消耗。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, pos, water_flowing);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(3, 0.0, 90.0));
    assert!(
        reply.is_empty(),
        "flowing fluid must not be collected: {:?}",
        reply.iter().map(|(n, _)| *n).collect::<Vec<_>>()
    );
    assert_eq!(state(&world, OVERWORLD, pos), water_flowing);
    assert_eq!(inventory_items(&world, &uuid), vec![(empty_bucket, 1)]);
}

#[test]
fn empty_bucket_use_item_raycast_direction_and_reach() {
    let (_manager, world, uuid) = setup("ray");
    let registry = Registry::get();
    let empty_bucket = registry.item_id("minecraft:bucket").unwrap();
    let water_bucket = registry.item_id("minecraft:water_bucket").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let water_source = registry.block_state_id("minecraft:water[level=0]").unwrap();

    tp(&world, &uuid, 8.5, 64.0, 8.5); // 眼高 y=65.62
    let clear_lane: Vec<(i32, i32, i32)> = (5..=15).map(|z| (8, 65, z)).collect();
    set_air(&world, OVERWORLD, &clear_lane);

    // yaw=0 面向 +Z：命中 (8,65,10)，不命中 (8,65,6) 的水。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, (8, 65, 10), water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(10, 0.0, 0.0));
    assert_eq!(state(&world, OVERWORLD, (8, 65, 10)), air);
    assert_eq!(block_update_state_at(&reply, (8, 65, 10)), Some(air));
    assert!(has_ack(&reply, 10));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // yaw=180 面向 -Z：命中 (8,65,6)。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, (8, 65, 6), water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(11, 180.0, 0.0));
    assert_eq!(state(&world, OVERWORLD, (8, 65, 6)), air);
    assert_eq!(block_update_state_at(&reply, (8, 65, 6)), Some(air));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 反方向看不到时不能拾取。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, (8, 65, 6), water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(12, 0.0, 0.0));
    assert!(reply.is_empty());
    assert_eq!(state(&world, OVERWORLD, (8, 65, 6)), water_source);
    assert_eq!(inventory_items(&world, &uuid), vec![(empty_bucket, 1)]);

    // 超出 4.5 格 reach：水源在 z=14（最近距离 5.5）不可拾取。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_air(&world, OVERWORLD, &[(8, 65, 6)]);
    set_state(&world, OVERWORLD, (8, 65, 14), water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(13, 0.0, 0.0));
    assert!(reply.is_empty(), "source outside block reach must not be picked");
    assert_eq!(state(&world, OVERWORLD, (8, 65, 14)), water_source);
    assert_eq!(inventory_items(&world, &uuid), vec![(empty_bucket, 1)]);

    // reach 内（z=12，最近距离 3.5）可拾取。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_air(&world, OVERWORLD, &[(8, 65, 14)]);
    set_state(&world, OVERWORLD, (8, 65, 12), water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(14, 0.0, 0.0));
    assert_eq!(state(&world, OVERWORLD, (8, 65, 12)), air);
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);
    assert!(has_ack(&reply, 14));
}

#[test]
fn empty_bucket_use_item_on_handles_clicked_target_and_waterlogged() {
    let (_manager, world, uuid) = setup("useon_collect");
    let registry = Registry::get();
    let empty_bucket = registry.item_id("minecraft:bucket").unwrap();
    let water_bucket = registry.item_id("minecraft:water_bucket").unwrap();
    let lava_bucket = registry.item_id("minecraft:lava_bucket").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let water_source = registry.block_state_id("minecraft:water[level=0]").unwrap();
    let water_flowing = registry.block_state_id("minecraft:water[level=1]").unwrap();
    let lava_source = registry.block_state_id("minecraft:lava[level=0]").unwrap();
    let slab_full = registry
        .block_state_id("minecraft:oak_slab[type=bottom,waterlogged=true]")
        .expect("waterlogged slab state");
    let slab_drained = registry
        .block_state_id("minecraft:oak_slab[type=bottom,waterlogged=false]")
        .expect("drained slab state");
    let clicked = (8, 64, 8);
    let target = (8, 65, 8);

    // 直接点击真实水源方块。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, clicked, water_source);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(clicked, 1, 20));
    assert_eq!(state(&world, OVERWORLD, clicked), air);
    assert_eq!(block_update_state_at(&reply, clicked), Some(air));
    assert!(has_ack(&reply, 20));
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.fill".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // clicked=河床固体、target=水源（透过水点击下方固体）。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, clicked, stone);
    set_state(&world, OVERWORLD, target, water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(clicked, 1, 21));
    assert_eq!(state(&world, OVERWORLD, target), air);
    assert_eq!(state(&world, OVERWORLD, clicked), stone);
    assert_eq!(block_update_state_at(&reply, target), Some(air));
    assert!(has_ack(&reply, 21));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 直接点击岩浆源。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, clicked, lava_source);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(clicked, 1, 22));
    assert_eq!(state(&world, OVERWORLD, clicked), air);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.fill_lava".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(lava_bucket, 1)]);

    // 流动水不可拾取（即使 target 为空气）。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, clicked, water_flowing);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(clicked, 1, 23));
    assert!(!sound_names(&reply).iter().any(|n| n.contains("bucket.fill")));
    assert_eq!(state(&world, OVERWORLD, clicked), water_flowing);
    assert_eq!(inventory_items(&world, &uuid), vec![(empty_bucket, 1)]);

    // waterlogged 方块：拾取后 waterlogged=false 并返还水桶（UseItemOn）。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    set_state(&world, OVERWORLD, clicked, slab_full);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(clicked, 1, 24));
    assert_eq!(state(&world, OVERWORLD, clicked), slab_drained);
    assert_eq!(block_update_state_at(&reply, clicked), Some(slab_drained));
    assert!(has_ack(&reply, 24));
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.fill".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 空桶 UseItem 射线同样可拾取 waterlogged 方块。
    give_in_mode(&world, &uuid, "survival", "bucket", 1);
    tp(&world, &uuid, 8.5, 64.0, 8.5);
    set_state(&world, OVERWORLD, clicked, slab_full);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(25, 0.0, 90.0));
    assert_eq!(state(&world, OVERWORLD, clicked), slab_drained);
    assert_eq!(block_update_state_at(&reply, clicked), Some(slab_drained));
    assert!(has_ack(&reply, 25));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);
}

#[test]
fn full_bucket_place_collect_semantics_use_item_and_use_item_on() {
    let (_manager, world, uuid) = setup("place");
    let registry = Registry::get();
    let bucket = registry.item_id("minecraft:bucket").unwrap();
    let water_bucket = registry.item_id("minecraft:water_bucket").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let short_grass = registry.block_state_id("minecraft:short_grass").unwrap();
    let water_source = registry.block_state_id("minecraft:water[level=0]").unwrap();
    let water_flowing = registry.block_state_id("minecraft:water[level=1]").unwrap();
    let lava_source = registry.block_state_id("minecraft:lava[level=0]").unwrap();
    let floor = (8, 63, 8);
    let target = (8, 64, 8);

    // UseItemOn 放置水：目标空气，音效 bucket.empty。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    set_state(&world, OVERWORLD, floor, stone);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 30));
    assert_eq!(state(&world, OVERWORLD, target), water_source);
    assert_eq!(block_update_state_at(&reply, target), Some(water_source));
    assert!(has_ack(&reply, 30));
    assert!(container_set_slot_count(&reply) >= 1);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.empty".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    // UseItemOn 放置岩浆。
    give_in_mode(&world, &uuid, "survival", "lava_bucket", 1);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 31));
    assert_eq!(state(&world, OVERWORLD, target), lava_source);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.empty_lava".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    // 替换草丛（is_replaceable）与同类流动流体。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    set_state(&world, OVERWORLD, target, short_grass);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 32));
    assert_eq!(state(&world, OVERWORLD, target), water_source);
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    set_state(&world, OVERWORLD, target, water_flowing);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 33));
    assert_eq!(state(&world, OVERWORLD, target), water_source);

    // 不可替换目标（石头）失败且不消耗。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    set_state(&world, OVERWORLD, target, stone);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 34));
    assert_eq!(state(&world, OVERWORLD, target), stone);
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // UseItem 路径（yaw=0 pitch=90 向下看地板）：放置水/岩浆并返还空桶。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    tp(&world, &uuid, 8.5, 64.0, 8.5);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(35, 0.0, 90.0));
    assert_eq!(state(&world, OVERWORLD, target), water_source);
    assert_eq!(block_update_state_at(&reply, target), Some(water_source));
    assert!(has_ack(&reply, 35));
    assert!(container_set_slot_count(&reply) >= 1);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.empty".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    give_in_mode(&world, &uuid, "survival", "lava_bucket", 1);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(36, 0.0, 90.0));
    assert_eq!(state(&world, OVERWORLD, target), lava_source);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.empty_lava".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    // UseItem 失败（射线穿过不可替换水源后命中石头地板，相邻目标为水源不可替换）不消耗。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    set_state(&world, OVERWORLD, target, water_source);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(37, 0.0, 90.0));
    assert!(
        reply.is_empty(),
        "failed placement frames: {:?}",
        reply.iter().map(|(n, _)| *n).collect::<Vec<_>>()
    );
    assert_eq!(state(&world, OVERWORLD, target), water_source);
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 生存堆叠：放置 2 个水桶消耗 1 个 -> 选中槽剩 1 水桶 + 背包新增空桶。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 2);
    set_state(&world, OVERWORLD, target, air);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 38));
    assert_eq!(state(&world, OVERWORLD, target), water_source);
    let mut items = inventory_items(&world, &uuid);
    items.sort_unstable();
    let mut expected = vec![(bucket, 1), (water_bucket, 1)];
    expected.sort_unstable();
    assert_eq!(items, expected);

    // 生存堆叠：收集 2 个空桶消耗 1 个 -> 选中槽剩 1 空桶 + 背包新增水桶。
    give_in_mode(&world, &uuid, "survival", "bucket", 2);
    let collect_pos = (9, 64, 8);
    set_state(&world, OVERWORLD, collect_pos, water_source);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(collect_pos, 1, 39));
    assert_eq!(state(&world, OVERWORLD, collect_pos), air);
    let mut items = inventory_items(&world, &uuid);
    items.sort_unstable();
    let mut expected = vec![(bucket, 1), (water_bucket, 1)];
    expected.sort_unstable();
    assert_eq!(items, expected);

    // 创造放置：水桶不消耗也不新增空桶。
    give_in_mode(&world, &uuid, "creative", "water_bucket", 1);
    assert_eq!(world.session_snapshot(&uuid).unwrap().game_mode, GameMode::Creative);
    set_state(&world, OVERWORLD, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 40));
    assert_eq!(state(&world, OVERWORLD, target), water_source);
    assert!(has_ack(&reply, 40));
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 创造收集：空桶保留，若背包不含水桶则新增 1 个水桶。
    give_in_mode(&world, &uuid, "creative", "bucket", 1);
    let collect_pos = (10, 64, 8);
    set_state(&world, OVERWORLD, collect_pos, water_source);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(collect_pos, 1, 41));
    assert_eq!(state(&world, OVERWORLD, collect_pos), air);
    let mut items = inventory_items(&world, &uuid);
    items.sort_unstable();
    let mut expected = vec![(bucket, 1), (water_bucket, 1)];
    expected.sort_unstable();
    assert_eq!(items, expected);

    // 创造收集且背包已含满桶：不重复添加。
    give_in_mode(&world, &uuid, "creative", "bucket", 1);
    run_cmd(&world, &uuid, "/give water_bucket 1");
    let collect_pos = (11, 64, 8);
    set_state(&world, OVERWORLD, collect_pos, water_source);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(collect_pos, 1, 42));
    assert_eq!(state(&world, OVERWORLD, collect_pos), air);
    let mut items = inventory_items(&world, &uuid);
    items.sort_unstable();
    let mut expected = vec![(bucket, 1), (water_bucket, 1)];
    expected.sort_unstable();
    assert_eq!(items, expected);
}

#[test]
fn nether_water_bucket_evaporates_without_placing_and_lava_places() {
    let (_manager, world, uuid) = setup("nether");
    let registry = Registry::get();
    let bucket = registry.item_id("minecraft:bucket").unwrap();
    let water_bucket = registry.item_id("minecraft:water_bucket").unwrap();
    let air = registry.block_state_id("minecraft:air").unwrap();
    let stone = registry.block_state_id("minecraft:stone").unwrap();
    let water_source = registry.block_state_id("minecraft:water[level=0]").unwrap();
    let lava_source = registry.block_state_id("minecraft:lava[level=0]").unwrap();
    let floor = (8, 63, 8);
    let target = (8, 64, 8);

    let _ = world.switch_dimension_at_for(&uuid, THE_NETHER, 8.5, 64.0, 8.5, None, None);
    clear_region(&world, THE_NETHER);
    set_state(&world, THE_NETHER, floor, stone);
    set_state(&world, THE_NETHER, target, air);

    // 生存 UseItemOn：水蒸发不放置，水桶消耗为空气桶，播放 fire.extinguish。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 50));
    assert_eq!(state(&world, THE_NETHER, target), air);
    assert!(!sound_names(&reply)
        .iter()
        .any(|name| name.contains("bucket.empty")));
    assert!(sound_names(&reply).contains(&"minecraft:block.fire.extinguish".to_string()));
    assert!(has_ack(&reply, 50));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    // 生存 UseItem：同样蒸发不放置。
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    tp(&world, &uuid, 8.5, 64.0, 8.5);
    set_state(&world, THE_NETHER, target, air);
    let reply = world.handle_inbound_for(&uuid, &use_item_frame(51, 0.0, 90.0));
    assert_eq!(state(&world, THE_NETHER, target), air);
    assert!(sound_names(&reply).contains(&"minecraft:block.fire.extinguish".to_string()));
    assert!(has_ack(&reply, 51));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    // 创造：水蒸发仍不放置，水桶保持原样（不新增空桶）。
    give_in_mode(&world, &uuid, "creative", "water_bucket", 1);
    set_state(&world, THE_NETHER, target, air);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 52));
    assert_eq!(state(&world, THE_NETHER, target), air);
    assert_eq!(inventory_items(&world, &uuid), vec![(water_bucket, 1)]);

    // 下界岩浆正常放置。
    give_in_mode(&world, &uuid, "survival", "lava_bucket", 1);
    let reply = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 53));
    assert_eq!(state(&world, THE_NETHER, target), lava_source);
    assert!(sound_names(&reply).contains(&"minecraft:item.bucket.empty_lava".to_string()));
    assert_eq!(inventory_items(&world, &uuid), vec![(bucket, 1)]);

    // 对照：主世界 UseItemOn 水正常放置。
    let _ = world.switch_dimension_at_for(&uuid, OVERWORLD, 8.5, 64.0, 8.5, None, None);
    set_state(&world, OVERWORLD, floor, stone);
    set_state(&world, OVERWORLD, target, air);
    give_in_mode(&world, &uuid, "survival", "water_bucket", 1);
    let _ = world.handle_inbound_for(&uuid, &use_item_on_frame(floor, 1, 54));
    assert_eq!(state(&world, OVERWORLD, target), water_source);
}
