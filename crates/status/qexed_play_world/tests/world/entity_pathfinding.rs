//! `qexed_pathfinding` 接入 `qexed_play_world` 生产实体 tick 的真实世界集成测试。
//!
//! 覆盖：真实 `PlayWorld` 平坦/障碍/水场景的 zombie / cod 寻路与移动帧、
//! 不可达安全、`GoalSelector` 优先级与 4 位标志互斥、默认关闭时的既有实体零回归。

use std::sync::Arc;

use qexed_entity::generated::attributes::AttributeKind;
use qexed_entity::{EntityKind, EntityTypeFacts};
use qexed_pathfinding::{
    GoalContext, GoalFlags, data,
    types::NavigationKind,
};
use qexed_play_world::codec::{PACKET_TELEPORT_ENTITY, read_varint};
use qexed_play_world::micro_world::MicroWorld;
use qexed_play_world::{OVERWORLD, PlayWorld, ReplyFrames, spawning};
use uuid::Uuid;

fn micro() -> MicroWorld {
    MicroWorld::with_void_chunks(0)
}

fn fill(world: &PlayWorld, y: i32, x0: i32, z0: i32, x1: i32, z1: i32, name: &str) {
    let state = world
        .registry()
        .block_state_id(name)
        .unwrap_or_else(|| panic!("missing 26.4.1 block state {name}"));
    for x in x0..=x1 {
        for z in z0..=z1 {
            world
                .set_block_in(OVERWORLD, x, y, z, state)
                .unwrap_or_else(|| panic!("set_block_in failed at ({x}, {y}, {z})"));
        }
    }
}

fn teleport_frames(frames: &ReplyFrames) -> Vec<(i32, f64, f64, f64, f32)> {
    frames
        .iter()
        .filter(|(name, _)| *name == PACKET_TELEPORT_ENTITY)
        .filter_map(|(_, payload)| {
            let mut pos = 0;
            let entity_id = read_varint(payload, &mut pos)?;
            let be_f64 = |offset: usize| -> Option<f64> {
                let bytes: [u8; 8] = payload.get(pos + offset..pos + offset + 8)?.try_into().ok()?;
                Some(f64::from_be_bytes(bytes))
            };
            let yaw_bytes: [u8; 4] = payload.get(pos + 48..pos + 52)?.try_into().ok()?;
            Some((
                entity_id,
                be_f64(0)?,
                be_f64(8)?,
                be_f64(16)?,
                f32::from_be_bytes(yaw_bytes),
            ))
        })
        .collect()
}

fn mob_speed(kind: EntityKind) -> f64 {
    EntityTypeFacts::new(kind)
        .attribute(AttributeKind::MovementSpeed)
        .expect("living entity must have MovementSpeed")
}

/// 通过逐桶推进找出 mob 所属区域桶，并返回可触发原版 `ai_step` 的 tick。
fn find_mob_bucket(world: &PlayWorld, player: &Uuid, entity_id: i32, seed: i64) -> (usize, u64) {
    for bucket in 0..16 {
        let Some(tick) = (1..=200).find(|&t| spawning::roll(t, seed, bucket, entity_id as u32) < 300) else {
            continue;
        };
        let before = world.natural_mob_pose_for_tests(entity_id).unwrap();
        world.tick_natural_mob_ai_for(player, tick, Some(vec![bucket]));
        let after = world.natural_mob_pose_for_tests(entity_id).unwrap();
        if (after.0 - before.0).abs() > 1.0e-6 || (after.2 - before.2).abs() > 1.0e-6 {
            return (bucket, tick);
        }
    }
    panic!("mob {entity_id} did not advance in any bucket");
}

#[test]
fn flat_world_zombie_follows_path_with_speed_and_teleport_frames() {
    let micro = micro();
    let world = micro.world();
    fill(world, 63, 0, 0, 15, 15, "minecraft:stone");
    let stone = world.registry().block_state_id("minecraft:stone").unwrap();
    assert_eq!(world.pathfinding_state_probe_for_tests((2, 63, 2), false), stone);
    assert_eq!(world.pathfinding_state_probe_for_tests((2, 64, 2), true), 0);
    assert_eq!(world.pathfinding_state_probe_for_tests((-5, 63, -5), false), 0);
    let id = world
        .spawn_pathfinding_mob_for_tests(EntityKind::Zombie, 2.5, 64.0, 2.5)
        .expect("spawn zombie");
    assert!(!world.pathfinding_ai_enabled(), "pathfinding must be opt-in");
    world.set_pathfinding_ai_enabled(true);

    let speed = mob_speed(EntityKind::Zombie);
    let mut prev = world.natural_mob_pose_for_tests(id).unwrap();
    let mut moved = 0.0;
    let mut teleports = 0;
    for tick in 1..=24 {
        let frames = world.tick_natural_mob_ai_for(micro.player(), tick, None);
        let pose = world.natural_mob_pose_for_tests(id).unwrap();
        let step = (pose.0 - prev.0).hypot(pose.2 - prev.2);
        assert!(
            step <= speed + 1.0e-6,
            "tick {tick} step {step} exceeds MovementSpeed {speed}"
        );
        moved += step;
        let tps: Vec<_> = teleport_frames(&frames)
            .into_iter()
            .filter(|(eid, ..)| *eid == id)
            .collect();
        if let Some((_, tx, ty, tz, tyaw)) = tps.last() {
            assert!((tx - pose.0).abs() < 1.0e-6);
            assert!((ty - pose.1).abs() < 1.0e-6);
            assert!((tz - pose.2).abs() < 1.0e-6);
            assert!((tyaw - pose.3).abs() < 1.0e-6);
        }
        teleports += tps.len();
        prev = pose;
    }
    assert!(moved > 0.5, "zombie should walk along a path; moved={moved}");
    assert!((prev.1 - 64.0).abs() < 1.0e-6, "zombie must stay on ground");
    assert!(teleports > 0, "pathfinding movement must emit teleport frames");
    assert!(
        world.pathfinding_ai_path_len_for_tests(id).is_some(),
        "active path should be cached"
    );
}

#[test]
fn obstacle_wall_zombie_routes_around_and_never_enters_wall() {
    let micro = micro();
    let world = micro.world();
    fill(world, 63, 0, 0, 15, 15, "minecraft:stone");
    // x=8 的 3 格高石墙，z=2..13；两端 z=0..1、z=14..15 留通道。
    for y in 64..=66 {
        fill(world, y, 8, 2, 8, 13, "minecraft:stone");
    }
    let id = world
        .spawn_pathfinding_mob_for_tests(EntityKind::Zombie, 4.5, 64.0, 7.5)
        .expect("spawn zombie");
    world.set_pathfinding_ai_enabled(true);

    let (nodes, reachable) = world
        .pathfinding_probe_for_tests(EntityKind::Zombie, (4.5, 64.0, 7.5), (11, 64, 7))
        .expect("ground path");
    assert!(reachable, "wall with gaps must be navigable");
    assert!(nodes > 7, "route around wall must be longer than straight line");

    for tick in 1..=60 {
        world.tick_natural_mob_ai_for(micro.player(), tick, None);
        let (x, y, z, _) = world.natural_mob_pose_for_tests(id).unwrap();
        assert!(
            !(x > 7.5 && x < 8.9 && z > 2.0 && z < 14.0),
            "zombie entered solid wall at ({x}, {z})"
        );
        assert!((y - 64.0).abs() < 1.0e-6, "zombie fell or floated");
    }
    let (x, _, z, _) = world.natural_mob_pose_for_tests(id).unwrap();
    assert!(
        (x - 4.5).abs() > 0.15 || (z - 7.5).abs() > 0.15,
        "zombie should move while routing around wall; final=({x},{z})"
    );
}

#[test]
fn water_cod_uses_water_bound_navigation_and_swims() {
    let micro = micro();
    let world = micro.world();
    fill(world, 63, 0, 0, 15, 15, "minecraft:stone");
    fill(world, 64, 0, 0, 15, 15, "minecraft:water[level=0]");
    fill(world, 65, 0, 0, 15, 15, "minecraft:water[level=0]");
    let id = world
        .spawn_pathfinding_mob_for_tests(EntityKind::Cod, 2.5, 64.0, 2.5)
        .expect("spawn cod");
    world.set_pathfinding_ai_enabled(true);

    let (_, reachable) = world
        .pathfinding_probe_for_tests(EntityKind::Cod, (2.5, 64.0, 2.5), (8, 64, 4))
        .expect("swim path");
    assert!(reachable, "open water must be navigable by WaterBound cod");

    let speed = mob_speed(EntityKind::Cod);
    let mut prev = world.natural_mob_pose_for_tests(id).unwrap();
    let mut moved = 0.0;
    let mut teleports = 0;
    for tick in 1..=20 {
        let frames = world.tick_natural_mob_ai_for(micro.player(), tick, None);
        let pose = world.natural_mob_pose_for_tests(id).unwrap();
        let step = (pose.0 - prev.0).hypot(pose.2 - prev.2);
        assert!(
            step <= speed + 1.0e-6,
            "tick {tick} swim step {step} exceeds MovementSpeed {speed}"
        );
        moved += step;
        teleports += teleport_frames(&frames)
            .iter()
            .filter(|(eid, ..)| *eid == id)
            .count();
        prev = pose;
    }
    assert!(moved > 0.5, "cod should swim in water; moved={moved}");
    assert!(teleports > 0, "cod movement must emit teleport frames");
    assert!((prev.1 - 64.0).abs() < 1.0e-6, "cod stays at water node Y");
}

#[test]
fn unreachable_goal_keeps_mob_static_and_emits_no_teleport_frames() {
    let micro = micro();
    let world = micro.world();
    fill(world, 63, 0, 0, 15, 15, "minecraft:stone");
    // 将僵尸封在 3×3 石盒内（中心留空）。
    for y in 64..=66 {
        for x in 2..=4 {
            for z in 2..=4 {
                if !(x == 3 && z == 3 && y == 64) {
                    world
                        .set_block_in(OVERWORLD, x, y, z, world.registry().block_state_id("minecraft:stone").unwrap())
                        .unwrap();
                }
            }
        }
    }
    let id = world
        .spawn_pathfinding_mob_for_tests(EntityKind::Zombie, 3.5, 64.0, 3.5)
        .expect("spawn enclosed zombie");
    world.set_pathfinding_ai_enabled(true);

    let (_, reachable) = world
        .pathfinding_probe_for_tests(EntityKind::Zombie, (3.5, 64.0, 3.5), (11, 64, 11))
        .expect("partial path");
    assert!(!reachable, "sealed target must be unreachable");

    for tick in 1..=20 {
        let frames = world.tick_natural_mob_ai_for(micro.player(), tick, None);
        assert!(
            !teleport_frames(&frames).iter().any(|(eid, ..)| *eid == id),
            "unreachable path must not emit movement frames"
        );
        let (x, y, z, yaw) = world.natural_mob_pose_for_tests(id).unwrap();
        assert!(
            (x - 3.5).abs() < 1.0e-9
                && (y - 64.0).abs() < 1.0e-9
                && (z - 3.5).abs() < 1.0e-9
                && (yaw - 0.0).abs() < 1.0e-6,
            "unreachable mob stayed static"
        );
    }
}

#[test]
fn navigation_kinds_goal_table_priority_and_flag_mutex() {
    assert_eq!(data::navigation_for(EntityKind::Zombie), NavigationKind::Ground);
    assert_eq!(data::navigation_for(EntityKind::Cod), NavigationKind::WaterBound);
    assert_eq!(data::navigation_for(EntityKind::Drowned), NavigationKind::Amphibious);
    assert_eq!(
        mob_speed(EntityKind::Zombie),
        EntityTypeFacts::new(EntityKind::Zombie)
            .attribute(AttributeKind::MovementSpeed)
            .unwrap()
    );

    // 仅 Wander / LookAt 类（以及鱼类 FishSwimGoal 水域漫游）有行为，其余 DataOnly。
    let zombie_implemented = PlayWorld::pathfinding_ai_implemented_goals_for_tests(EntityKind::Zombie);
    assert_eq!(
        zombie_implemented,
        vec![
            (6, GoalFlags::MOVE.bits(), "MoveThroughVillageGoal"),
            (8, GoalFlags::LOOK.bits(), "LookAtPlayerGoal"),
            (8, (GoalFlags::MOVE | GoalFlags::LOOK).bits(), "RandomLookAroundGoal"),
        ]
    );
    let cod_implemented = PlayWorld::pathfinding_ai_implemented_goals_for_tests(EntityKind::Cod);
    assert_eq!(
        cod_implemented,
        vec![(4, GoalFlags::MOVE.bits(), "AbstractFish$FishSwimGoal")]
    );
    assert!(
        data::mob_goals(EntityKind::Zombie).len() > zombie_implemented.len(),
        "non-wander/look_at rows must be preserved as DataOnly"
    );

    let base = GoalContext {
        pos: qexed_pathfinding::Vec3::new(0.0, 64.0, 0.0),
        move_target: Some(qexed_pathfinding::Vec3::new(4.5, 64.0, 0.0)),
        owner_pos: Some(qexed_pathfinding::Vec3::new(3.0, 64.0, 0.0)),
        ..GoalContext::default()
    };
    // MOVE 被高优先级(6)锁定，低优先级(8, MOVE|LOOK)不能抢占；LOOK 由(8, LOOK)获得。
    assert_eq!(
        PlayWorld::pathfinding_ai_selector_tick_for_tests(EntityKind::Zombie, &base),
        vec![(6, GoalFlags::MOVE.bits())]
    );
    let with_target = GoalContext {
        attack_target: Some(qexed_pathfinding::Vec3::new(3.0, 64.0, 0.0)),
        ..base
    };
    assert_eq!(
        PlayWorld::pathfinding_ai_selector_tick_for_tests(EntityKind::Zombie, &with_target),
        vec![
            (6, GoalFlags::MOVE.bits()),
            (8, GoalFlags::LOOK.bits()),
        ]
    );
    // 无 move_target 时 RandomLookAroundGoal 可占用 MOVE|LOOK。
    let look_only = GoalContext {
        move_target: None,
        attack_target: None,
        ..base
    };
    assert_eq!(
        PlayWorld::pathfinding_ai_selector_tick_for_tests(EntityKind::Zombie, &look_only),
        vec![(8, (GoalFlags::MOVE | GoalFlags::LOOK).bits())]
    );
}

#[test]
fn pathfinding_disabled_by_default_keeps_legacy_entity_motion() {
    let micro = micro();
    let world: &Arc<PlayWorld> = micro.world();
    fill(world, 63, 0, 0, 15, 15, "minecraft:stone");
    let id = world
        .spawn_pathfinding_mob_for_tests(EntityKind::Cow, 3.5, 64.0, 3.5)
        .expect("spawn cow");
    assert!(!world.pathfinding_ai_enabled());

    let (bucket, found_tick) = find_mob_bucket(world, micro.player(), id, world.seed_for_tests());
    // 先用该桶定位后，实体已前进一小步；再计算接下来若干 tick 的原版 ai_step 参考轨迹。
    let mut mob = spawning::NaturalMob {
        entity_id: id,
        uuid: spawning::NaturalMobStore::stable_uuid(id),
        dimension: OVERWORLD.to_string(),
        entity_type: EntityKind::Cow.id() as i32,
        hostile: false,
        x: 0.0,
        y: 64.0,
        z: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        health: 10.0,
        max_health: 10.0,
        bucket,
    };
    let mut prev = world.natural_mob_pose_for_tests(id).unwrap();
    mob.x = prev.0;
    mob.z = prev.2;
    mob.yaw = prev.3;
    for tick in (found_tick + 1)..=(found_tick + 6) {
        let (nx, nz, yaw, _) = spawning::ai_step(&mob, tick, world.seed_for_tests(), None);
        mob.x = nx;
        mob.z = nz;
        mob.yaw = yaw;
        world.tick_natural_mob_ai_for(micro.player(), tick, Some(vec![bucket]));
        let pose = world.natural_mob_pose_for_tests(id).unwrap();
        assert!(
            (pose.0 - mob.x).abs() < 1.0e-9
                && (pose.2 - mob.z).abs() < 1.0e-9
                && (pose.3 - mob.yaw).abs() < 1.0e-6,
            "legacy ai_step motion regressed at tick {tick}"
        );
        prev = pose;
    }
    assert!(
        (prev.0 - 3.5).abs() < 0.5,
        "legacy passive wander stays near origin"
    );
    // 启用开关可回到寻路路径，关闭后恢复原行为。
    world.set_pathfinding_ai_enabled(true);
    assert!(world.pathfinding_ai_enabled());
    world.set_pathfinding_ai_enabled(false);
    assert!(!world.pathfinding_ai_enabled());
}
