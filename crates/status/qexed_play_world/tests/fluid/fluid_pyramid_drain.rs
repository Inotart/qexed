//! 流动水回收（排水）回归测试：超平坦 + 5 层石砖金字塔，顶部放置 1 份水源，
//! 流动若干 tick 后收回（空桶拾取协议路径 / set_block_in air 两条路径），
//! 继续推进流体 tick 直至队列清空，断言金字塔及周边没有任何 `minecraft:water`
//! 残留（含 falling level=8、各 level 1..7），且稳定后不再把流动水 spread 回来。
//!
//! 原版依据（26.4.1 字节码）：`FlowingFluid.getNewLiquid` 在无有效上游
//! （水平相邻更高/相等 amount 流体、上方同类流体）时返回 `Fluids.EMPTY`，
//! `LiquidBlock.updateShape` 移除流动方块；下落水失去上方流体时同样消退。
//!
//! 场景放在主世界一个大石台（y=59）上：水从金字塔边流下后落在石台上，
//! 水平流动 ≤7 格即耗尽 level，因此所有水活动都被限制在断言扫描范围内。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use qexed_play_world::codec::{
    block_changed_ack_payload, block_update_payload, read_varint, write_string, write_varint,
    PACKET_BLOCK_CHANGED_ACK, PACKET_BLOCK_UPDATE, SERVERBOUND_CHAT_COMMAND,
    SERVERBOUND_SET_CARRIED_ITEM, SERVERBOUND_USE_ITEM,
};
use qexed_play_world::{PlayWorld, Registry, ReplyFrames};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;
use uuid::Uuid;

const DIM: &str = "minecraft:overworld";
const APEX_Y: i32 = 64;
/// 密封石桶内部扫描范围：金字塔占 4..12，水平扩散 ≤7 格，围墙在 -4/20，内部 -3..19。
const MIN_XZ: i32 = -3;
const MAX_XZ: i32 = 19;

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

fn test_root(name: &str) -> PathBuf {
    let id = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qexed_pyramid_drain_{}_{}_{}",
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
    assert!(
        !report.has_errors(),
        "unexpected failures: {:?}",
        report.failures
    );
    manager
}

fn setup(_name: &str) -> (Arc<PlayWorld>, Uuid, &'static Registry) {
    let manager = manager_with_vanilla();
    let world = PlayWorld::with_save_dir(manager.core(), 0, None);
    let uuid = Uuid::from_u128(0xF2_0000 + NEXT_ROOT.load(Ordering::Relaxed) as u128);
    world.spawn_frames_for(&uuid, "PyramidDrain");
    assert!(world.set_operator_for(Some(uuid), "PyramidDrain", true));
    (world, uuid, Registry::get())
}

fn state(r: &Registry, name: &str) -> u32 {
    r.block_state_id(name)
        .unwrap_or_else(|| panic!("missing block state {name}"))
}

fn frame(id: i32, body: &[u8]) -> bytes::BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    bytes::BytesMut::from(&out[..])
}

fn command_frame(cmd: &str) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    frame(SERVERBOUND_CHAT_COMMAND, &body)
}

fn select_slot_frame(slot: i16) -> bytes::BytesMut {
    frame(SERVERBOUND_SET_CARRIED_ITEM, &slot.to_be_bytes())
}

/// 清空并建造密封石桶（默认出生点是海洋：围墙挡住外部海水回流），
/// 桶内为干净空气场地。
fn build_tub(world: &PlayWorld, r: &Registry) {
    let stone = state(r, "minecraft:stone");
    let air = state(r, "minecraft:air");
    let (lo, hi) = (MIN_XZ - 1, MAX_XZ + 1);
    for x in lo..=hi {
        for z in lo..=hi {
            for y in (APEX_Y - 6)..=(APEX_Y + 3) {
                world.set_block_in(DIM, x, y, z, air);
            }
        }
    }
    // 底板。
    for x in lo..=hi {
        for z in lo..=hi {
            world.set_block_in(DIM, x, APEX_Y - 6, z, stone);
        }
    }
    // 四面围墙（含底板边缘）。
    for y in (APEX_Y - 6)..=(APEX_Y + 3) {
        for t in lo..=hi {
            for (x, z) in [(lo, t), (hi, t), (t, lo), (t, hi)] {
                world.set_block_in(DIM, x, y, z, stone);
            }
        }
    }
}

/// 5 层石砖金字塔：顶点 (8, APEX_Y, 8)，向下每层边长 +2，底板 y=APEX_Y-6。
fn build_pyramid(world: &PlayWorld, r: &Registry) {
    let brick = state(r, "minecraft:stone_bricks");
    for layer in 0..5_i32 {
        let y = APEX_Y - layer;
        let half = layer;
        for x in (8 - half)..=(8 + half) {
            for z in (8 - half)..=(8 + half) {
                world.set_block_in(DIM, x, y, z, brick);
            }
        }
    }
}

fn water_state_ids(r: &Registry) -> Vec<u32> {
    (0..=8_u8)
        .map(|level| state(r, &format!("minecraft:water[level={level}]")))
        .collect()
}

/// 统计测试区域内所有 `minecraft:water` 残留（含源/流动/下落）。
fn count_water(world: &PlayWorld, r: &Registry) -> Vec<(i32, i32, i32, String)> {
    let mut found = Vec::new();
    for x in MIN_XZ..=MAX_XZ {
        for y in (APEX_Y - 5)..=(APEX_Y + 2) {
            for z in MIN_XZ..=MAX_XZ {
                if let Some(id) = world.get_block_in(DIM, x, y, z)
                    && let Some(name) = r.block_state_name(id)
                    && name.starts_with("minecraft:water")
                {
                    found.push((x, y, z, name.to_string()));
                }
            }
        }
    }
    found
}

/// 推进流体 tick 直至队列清空后再跑 `stable_ticks` 个稳定 tick（上限 `end`）。
/// 原版流体是队列驱动：fluid_queue 清空后不会再产生状态变化；
/// 早停避免每个场景固定 1400 tick 的无用空转，语义等价。
fn settle(world: &PlayWorld, alice: &Uuid, start: u64, end: u64) -> ReplyFrames {
    let mut all = ReplyFrames::new();
    let mut idle = 0_u64;
    for tick in start..=end {
        all.extend(world.tick_fluids_for(alice, tick));
        if world.fluid_pending_count() == 0 {
            idle += 1;
            if idle >= 16 {
                break;
            }
        } else {
            idle = 0;
        }
    }
    all
}

/// 统计帧序列中的 water `block_update`（坐标 + 状态）。
fn water_block_updates(frames: &ReplyFrames, r: &Registry) -> Vec<(i32, i32, i32, u32)> {
    let waters = water_state_ids(r);
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        .filter_map(|(_, payload)| {
            if payload.len() < 9 {
                return None;
            }
            let mut cursor = 8;
            let id = read_varint(payload, &mut cursor)? as u32;
            if !waters.contains(&id) {
                return None;
            }
            let raw = i64::from_be_bytes(payload[..8].try_into().ok()?);
            let x = (raw >> 38) as i32;
            let y = (raw << 26 >> 52) as i32;
            let z = (raw << 38 >> 38) as i32;
            Some((x, y, z, id))
        })
        .collect()
}

fn give_in_mode(world: &PlayWorld, uuid: &Uuid, mode: &str, item: &str, count: i32) {
    let _ = world.handle_inbound_for(uuid, &command_frame(&format!("/gamemode {mode}")));
    let _ = world.handle_inbound_for(uuid, &command_frame("/clear"));
    let _ = world.handle_inbound_for(uuid, &command_frame(&format!("/give {item} {count}")));
    let _ = world.handle_inbound_for(uuid, &select_slot_frame(0));
    let snapshot = world.session_snapshot(uuid).expect("player session");
    assert_eq!(snapshot.inventory.selected_index(), 0);
    assert_eq!(snapshot.inventory.slots[0].count, count.min(64));
}

fn use_item_frame(sequence: i32, yaw: f32, pitch: f32) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // MAIN_HAND
    write_varint(&mut body, sequence);
    body.extend_from_slice(&yaw.to_bits().to_be_bytes());
    body.extend_from_slice(&pitch.to_bits().to_be_bytes());
    frame(SERVERBOUND_USE_ITEM, &body)
}

fn tp(world: &PlayWorld, uuid: &Uuid, x: f64, y: f64, z: f64) {
    let _ = world.handle_inbound_for(uuid, &command_frame(&format!("/tp {x} {y} {z}")));
    let snapshot = world.session_snapshot(uuid).expect("player session");
    assert_eq!(snapshot.position, (x, y, z));
}

#[test]
fn pyramid_top_water_spreads_then_drains_completely_after_source_removed() {
    let (world, alice, r) = setup("setblock");
    build_tub(&world, r);
    build_pyramid(&world, r);
    let water0 = state(r, "minecraft:water[level=0]");
    let air = state(r, "minecraft:air");
    let top = (8, APEX_Y + 1, 8);
    world.set_block_in(DIM, top.0, top.1, top.2, water0);

    // 让水充分流动到稳定。
    let spread = settle(&world, &alice, 1, 400);
    let flowed = count_water(&world, r);
    assert!(
        flowed.len() >= 4,
        "水放置后应先在金字塔上形成流动水：{flowed:?}"
    );
    assert_eq!(
        world.get_block_in(DIM, top.0, top.1, top.2),
        Some(water0),
        "顶部水源在收回前应保持"
    );
    assert!(
        water_block_updates(&spread, r).len() >= 4,
        "流动阶段应广播 block_update"
    );

    // 收回顶部水源（等价空桶拾取后的世界状态）。
    world.set_block_in(DIM, top.0, top.1, top.2, air);
    let drain = settle(&world, &alice, 401, 1200);
    let residual = count_water(&world, r);
    assert!(
        residual.is_empty(),
        "水源收回后金字塔及周边不得残留任何水（含流动/下落）：{residual:?}"
    );

    // 排水阶段确实发生了 water 移除/衰减的 block_update。
    assert!(
        !water_block_updates(&drain, r).is_empty(),
        "排水阶段应广播 water block_update"
    );

    // 稳定后不再出现 water block_update（禁止退化流动水被重新 spread 回来）。
    let late = settle(&world, &alice, 1201, 1400);
    let re_added = water_block_updates(&late, r);
    assert!(
        re_added.is_empty(),
        "排水稳定后不得再广播 water block_update（重生成）：{re_added:?}"
    );
    assert!(count_water(&world, r).is_empty());
}

#[test]
fn pyramid_top_water_drains_via_empty_bucket_pickup() {
    let (world, alice, r) = setup("bucket");
    build_tub(&world, r);
    build_pyramid(&world, r);
    let water0 = state(r, "minecraft:water[level=0]");
    let air = state(r, "minecraft:air");
    let top = (8, APEX_Y + 1, 8);
    world.set_block_in(DIM, top.0, top.1, top.2, water0);
    let _ = settle(&world, &alice, 1, 400);
    assert!(!count_water(&world, r).is_empty());

    // 空桶（生存）站到顶水源正上方、直视下方 → `BucketItem.use` SOURCE_ONLY 拾取。
    give_in_mode(&world, &alice, "survival", "bucket", 1);
    tp(&world, &alice, 8.5, APEX_Y as f64 + 2.0, 8.5);
    let reply = world.handle_inbound_for(&alice, &use_item_frame(7, 0.0, 90.0));

    assert_eq!(
        world
            .get_block_in(DIM, top.0, top.1, top.2)
            .and_then(|id| r.block_state_name(id))
            .map(str::to_string),
        Some("minecraft:air".to_string()),
        "空桶应拾取顶部水源（reply: {:?}）",
        reply.iter().map(|(n, _)| *n).collect::<Vec<_>>()
    );
    assert!(
        reply.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE && *payload == block_update_payload(top, air)
        }),
        "拾取水源应广播 block_update"
    );
    assert!(
        reply
            .iter()
            .any(|(name, payload)| *name == PACKET_BLOCK_CHANGED_ACK
                && payload == &block_changed_ack_payload(7)),
        "拾取应回 block_changed_ack"
    );

    let drain = settle(&world, &alice, 401, 1200);
    let residual = count_water(&world, r);
    assert!(
        residual.is_empty(),
        "桶路径收回水源后整片流动水必须清空：{residual:?}（drain 帧数 {}）",
        drain.len()
    );
    let late = settle(&world, &alice, 1201, 1400);
    assert!(water_block_updates(&late, r).is_empty());
}

#[test]
fn step_edge_water_drains_when_upstream_removed() {
    // 阶梯边缘变体：两级台阶，水源在上层台阶，收回后台阶表面、边缘与
    // 落水柱全部清空（is_water_hole_at / new_fluid_level 判定回归）。
    let (world, alice, r) = setup("step");
    build_tub(&world, r);
    let brick = state(r, "minecraft:stone_bricks");
    for x in MIN_XZ..=MAX_XZ {
        for z in MIN_XZ..=MAX_XZ {
            world.set_block_in(DIM, x, APEX_Y - 1, z, brick);
        }
    }
    for x in 5..=8 {
        for z in 5..=11 {
            world.set_block_in(DIM, x, APEX_Y, z, brick);
        }
    }
    let water0 = state(r, "minecraft:water[level=0]");
    let air = state(r, "minecraft:air");
    let source = (7, APEX_Y + 1, 8);
    world.set_block_in(DIM, source.0, source.1, source.2, water0);
    let _ = settle(&world, &alice, 1, 400);
    assert!(!count_water(&world, r).is_empty());

    world.set_block_in(DIM, source.0, source.1, source.2, air);
    let _ = settle(&world, &alice, 401, 1200);
    let residual = count_water(&world, r);
    assert!(
        residual.is_empty(),
        "台阶边缘水源收回后不得残留流动水：{residual:?}"
    );
    let late = settle(&world, &alice, 1201, 1400);
    assert!(water_block_updates(&late, r).is_empty());
}
