//! Golden-vector and contract tests for 26.4.1 pathfinding + Goal systems.

use std::process::Command;

use qexed_entity::{EntityKind, EntityTypeFacts, generated::attributes::AttributeKind};
use qexed_pathfinding::{
    ATTRIBUTE_DEFAULTS, FUDGING, GOAL_FLAG_ORDER, Goal, MOB_GOALS, MOB_PROFILES, PATH_TYPE_MALUS,
    PathFinder, PathNavigation, SearchConfig,
    data::{mob_goals, mob_profile, navigation_for},
    generated::tables::BLOCK_TAGS,
    goal::{GoalAction, GoalContext, GoalSelector, SimpleGoal, GoalSpec},
    node_evaluator::{SwimNodeEvaluator, WalkNodeEvaluator, path_type_from_state},
    types::{BlockPos, GoalCategory, GoalFlags, GoalSelectorKind, MobTraits, NavigationKind, PathType, Vec3},
    world::GridWorld,
};

fn stone() -> u32 {
    qexed_pathfinding::world::state_by_name("stone").unwrap()
}

fn water() -> u32 {
    qexed_pathfinding::world::state_by_name("water").unwrap()
}

fn ladder() -> u32 {
    qexed_pathfinding::world::state_by_name("ladder").unwrap()
}

fn traits() -> MobTraits {
    MobTraits {
        width: 0.6,
        height: 1.8,
        step_height: 0.6,
        can_open_doors: false,
        can_pass_doors: true,
        can_float: false,
        can_walk_over_fences: false,
        allow_breaching: false,
        movement_speed: 0.23,
        follow_range: 16.0,
        navigation: NavigationKind::Ground,
    }
}

fn flat_world(x0: i32, x1: i32, z0: i32, z1: i32) -> GridWorld {
    let mut w = GridWorld::new();
    w.fill(BlockPos::new(x0, 0, z0), BlockPos::new(x1, 0, z1), stone());
    w
}

fn find(world: &GridWorld, start: BlockPos, target: BlockPos) -> Option<qexed_pathfinding::Path> {
    let mut eval = WalkNodeEvaluator::new(world, traits());
    let mut finder = PathFinder::new(SearchConfig::for_mob(16.0));
    finder.find_path(&mut eval, start, &[target])
}

fn find_wide(world: &GridWorld, start: BlockPos, target: BlockPos) -> Option<qexed_pathfinding::Path> {
    let mut eval = WalkNodeEvaluator::new(world, traits());
    let mut finder = PathFinder::new(SearchConfig {
        max_distance: 64.0,
        max_visited_nodes: 512,
        ..SearchConfig::vanilla_defaults()
    });
    finder.find_path(&mut eval, start, &[target])
}

#[test]
fn generator_check_passes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap().parent().unwrap().parent().unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/gen_pathfinding.py");
    let out = Command::new("python")
        .arg(&script)
        .arg("--check")
        .current_dir(root)
        .output()
        .expect("python available");
    assert!(
        out.status.success(),
        "gen_pathfinding.py --check failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn generated_tables_match_json() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/779");
    let ne: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("node_evaluator_rules.json")).unwrap())
            .unwrap();
    let at: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("attributes.json")).unwrap())
            .unwrap();
    let mg: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("mob_goals.json")).unwrap())
            .unwrap();

    assert_eq!(ne["path_types"].as_array().unwrap().len(), 27);
    assert_eq!(ne["constants"]["path_finder_fudging"].as_f64().unwrap(), FUDGING as f64);
    assert_eq!(ne["goal_flags"].as_array().unwrap().len(), GOAL_FLAG_ORDER.len());
    assert!(!BLOCK_TAGS.is_empty());
    for (i, p) in ne["path_types"].as_array().unwrap().iter().enumerate() {
        assert_eq!(p["malus"].as_f64().unwrap(), PATH_TYPE_MALUS[i] as f64);
    }
    assert_eq!(at["attributes"].as_array().unwrap().len(), ATTRIBUTE_DEFAULTS.len());
    for (i, a) in at["attributes"].as_array().unwrap().iter().enumerate() {
        assert_eq!(a["name"].as_str().unwrap(), ATTRIBUTE_DEFAULTS[i].0);
        assert_eq!(a["default"].as_f64().unwrap(), ATTRIBUTE_DEFAULTS[i].1);
    }
    assert_eq!(mg["mobs"].as_array().unwrap().len(), MOB_PROFILES.len());
    assert_eq!(
        mg["mobs"].as_array().unwrap().iter().map(|m| m["goals"].as_array().unwrap().len()).sum::<usize>(),
        MOB_GOALS.len()
    );
}

#[test]
fn flat_ground_golden_vector() {
    let w = flat_world(-4, 8, -4, 8);
    let path = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(3, 1, 0)).expect("flat path");
    let nodes: Vec<(i32, i32, i32)> = (0..path.node_count())
        .map(|i| {
            let p = path.node(i).unwrap().pos;
            (p.x, p.y, p.z)
        })
        .collect();
    assert_eq!(nodes, vec![(0, 1, 0), (1, 1, 0), (2, 1, 0)]);
    assert!(path.can_reach());
    assert_eq!(path.dist_to_target(), 1.0);
    let end = path.end_node().unwrap();
    assert_eq!(end.g, 2.0);
    assert_eq!(end.cost_malus, 0.0);
    assert_eq!(end.path_type, PathType::Walkable);
}

#[test]
fn diagonal_golden_vector() {
    let w = flat_world(-4, 8, -4, 8);
    let path = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(2, 1, 2)).expect("diagonal path");
    let nodes: Vec<(i32, i32, i32)> = (0..path.node_count())
        .map(|i| {
            let p = path.node(i).unwrap().pos;
            (p.x, p.y, p.z)
        })
        .collect();
    assert_eq!(nodes, vec![(0, 1, 0), (1, 1, 1), (2, 1, 2)]);
    assert!(path.can_reach());
    assert_eq!(path.dist_to_target(), 0.0);
    assert!((path.end_node().unwrap().g - 2.0 * 2.0_f32.sqrt()).abs() < 1e-5);
}

#[test]
fn wall_obstacle_detour() {
    let mut w = flat_world(-2, 8, -4, 6);
    w.fill(BlockPos::new(3, 1, -2), BlockPos::new(3, 3, 2), stone());
    let path = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(6, 1, 0)).expect("detour path");
    assert!(path.can_reach());
    for i in 0..path.node_count() {
        let p = path.node(i).unwrap().pos;
        assert!(!(p.x == 3 && (1..=3).contains(&p.y) && (-2..=2).contains(&p.z)), "path crossed wall at {p:?}");
    }
    assert!(path.node_count() >= 7);
}

#[test]
fn unreachable_returns_none() {
    let mut w = flat_world(-3, 3, -3, 3);
    // Solid 3-high enclosure around (0,1,0).
    for x in -1..=1 {
        for z in -1..=1 {
            if x == 0 && z == 0 {
                continue;
            }
            w.fill(BlockPos::new(x, 1, z), BlockPos::new(x, 4, z), stone());
        }
    }
    let mut eval = WalkNodeEvaluator::new(&w, traits());
    let mut finder = PathFinder::new(SearchConfig::for_mob(16.0));
    let partial = finder.find_path(&mut eval, BlockPos::new(0, 1, 0), &[BlockPos::new(5, 1, 5)]);
    assert!(partial.as_ref().is_some_and(|p| !p.can_reach()));
    assert_eq!(finder.find_reachable_path(&mut eval, BlockPos::new(0, 1, 0), &[BlockPos::new(5, 1, 5)]), None);
    assert!(finder.stats().expanded > 0);
}

#[test]
fn step_up_and_two_block_step_golden() {
    let mut w = GridWorld::new();
    w.fill(BlockPos::new(-2, 0, -2), BlockPos::new(1, 0, 2), stone());
    w.fill(BlockPos::new(2, 0, -2), BlockPos::new(6, 0, 2), stone());
    w.fill(BlockPos::new(2, 1, -2), BlockPos::new(6, 1, 2), stone());
    // One-block step (floor y=2 at x>=2), jump height 1.125 allows it.
    let path = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(4, 2, 0)).expect("step up");
    assert!(path.can_reach());
    assert!(path.node_count() >= 3);
    assert!(path.end_node().unwrap().pos.y == 2 || path.end_node().unwrap().pos.y == 1);

    // Two-block step (floor y=3) exceeds max(1.125, step_height).
    w.fill(BlockPos::new(2, 2, -2), BlockPos::new(6, 2, 2), stone());
    let blocked = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(4, 3, 0));
    assert!(blocked.is_none() || blocked.unwrap().end_node().unwrap().pos.x < 2);
}

#[test]
fn ladder_is_open_and_climbable() {
    let mut w = GridWorld::new();
    w.fill(BlockPos::new(-2, 0, -2), BlockPos::new(5, 0, 2), stone());
    w.set_state(BlockPos::new(2, 1, 0), ladder());
    w.set_state(BlockPos::new(2, 2, 0), ladder());
    // Vanilla NodeEvaluator has no ladder-specific cost: ladder is non-collidable -> OPEN.
    assert_eq!(path_type_from_state(&w, BlockPos::new(2, 1, 0)), PathType::Open);
    assert_eq!(path_type_from_state(&w, BlockPos::new(2, 2, 0)), PathType::Open);
    let path = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(4, 1, 0)).expect("ladder column path");
    assert!(path.node_count() > 0);
    assert!(path.can_reach());
}

#[test]
fn water_penalty_detour_golden_vector() {
    let mut w = flat_world(-2, 8, -4, 6);
    w.fill(BlockPos::new(2, 1, -4), BlockPos::new(2, 3, 0), stone());
    w.fill(BlockPos::new(2, 1, 2), BlockPos::new(2, 3, 6), stone());
    w.set_state(BlockPos::new(2, 1, 1), water());
    let path = find_wide(&w, BlockPos::new(0, 1, 1), BlockPos::new(4, 1, 1)).expect("water detour path");
    let nodes: Vec<(i32, i32, i32)> = (0..path.node_count())
        .map(|i| {
            let p = path.node(i).unwrap().pos;
            (p.x, p.y, p.z)
        })
        .collect();
    // WATER malus 8.0 makes the straight crossing (cost 27) more expensive than
    // the detour around the wall (11 + 2*sqrt(2) ≈ 13.828).
    assert_eq!(
        nodes,
        vec![(0, 1, 1), (0, 1, 2), (1, 1, 3), (1, 1, 4), (1, 1, 5), (1, 1, 6), (1, 1, 7),
             (2, 1, 7), (3, 1, 7), (3, 1, 6), (3, 1, 5), (3, 1, 4), (3, 1, 3), (4, 1, 2)]
    );
    assert!((path.end_node().unwrap().g - (11.0 + 2.0 * 2.0_f32.sqrt())).abs() < 1e-5);
}

#[test]
fn water_penalty_forced_crossing_golden_vector() {
    let mut w = flat_world(-2, 8, -100, 100);
    w.fill(BlockPos::new(2, 1, -100), BlockPos::new(2, 4, 0), stone());
    w.fill(BlockPos::new(2, 1, 2), BlockPos::new(2, 4, 100), stone());
    w.set_state(BlockPos::new(2, 1, 1), water());
    let path = find_wide(&w, BlockPos::new(0, 1, 1), BlockPos::new(4, 1, 1)).expect("forced water crossing");
    let nodes: Vec<(i32, i32, i32)> = (0..path.node_count())
        .map(|i| {
            let p = path.node(i).unwrap().pos;
            (p.x, p.y, p.z)
        })
        .collect();
    assert_eq!(nodes, vec![(0, 1, 1), (1, 1, 1), (2, 1, 1), (3, 1, 1)]);
    // WATER node + WATER_BORDER on both orthogonal neighbors: 3 + 8*3 = 27.
    assert_eq!(path.node(1).unwrap().path_type, PathType::WaterBorder);
    assert_eq!(path.node(2).unwrap().path_type, PathType::Water);
    assert_eq!(path.node(3).unwrap().path_type, PathType::WaterBorder);
    assert_eq!(path.node(1).unwrap().cost_malus, 8.0);
    assert_eq!(path.node(2).unwrap().cost_malus, 8.0);
    assert_eq!(path.node(3).unwrap().cost_malus, 8.0);
    assert_eq!(path.end_node().unwrap().g, 27.0);
}

#[test]
fn swim_navigation_water_path() {
    let mut w = GridWorld::new();
    w.fill(BlockPos::new(-1, 0, -1), BlockPos::new(7, 0, 3), stone());
    w.fill(BlockPos::new(0, 1, 0), BlockPos::new(6, 2, 2), water());
    let traits = MobTraits {
        movement_speed: 0.7,
        navigation: NavigationKind::WaterBound,
        ..traits()
    };
    let mut eval = SwimNodeEvaluator::new(&w, traits, false);
    eval.state.malus_overrides.insert(PathType::Water, 0.0);
    let mut finder = PathFinder::new(SearchConfig::vanilla_defaults());
    let path = finder
        .find_path(&mut eval, BlockPos::new(1, 1, 1), &[BlockPos::new(4, 1, 1)])
        .expect("swim path");
    assert!(path.can_reach());
    assert!(path.dist_to_target() <= 1.0);
    for i in 0..path.node_count() {
        assert_eq!(path.node(i).unwrap().path_type, PathType::Water);
        assert_eq!(path.node(i).unwrap().cost_malus, 0.0);
    }
    assert!(path.end_node().unwrap().g <= 3.01);
}

#[test]
fn path_interpolation_and_advance() {
    let w = flat_world(-2, 8, -2, 2);
    let mut path = find(&w, BlockPos::new(0, 1, 0), BlockPos::new(3, 1, 0)).unwrap();
    assert!(path.not_started());
    let pos = Vec3::new(0.5, 1.0, 0.5);
    let step = path.traverse(pos, 0.6, 0.5, 0.45, 1.0).expect("step");
    assert!((step.x - 1.0).abs() < 1e-6);
    assert!((step.y - 1.0).abs() < 1e-6);
    assert_eq!(path.next_node_index(), 1);
    let copy = path.copy();
    assert!(path.same_as(&copy));
    path.truncate_nodes(2);
    assert_eq!(path.node_count(), 2);
    path.advance();
    assert!(path.is_done());
}

#[test]
fn navigation_speed_and_surface_position() {
    let facts = EntityTypeFacts::new(EntityKind::Zombie);
    let w = flat_world(-2, 8, -2, 2);
    let mut nav = PathNavigation::from_facts(&w, facts);
    assert_eq!(nav.kind(), NavigationKind::Ground);
    assert_eq!(nav.traits().movement_speed, facts.attribute(AttributeKind::MovementSpeed).unwrap());
    assert_eq!(nav.effective_speed(), nav.traits().movement_speed);
    assert_eq!(nav.surface_position(BlockPos::new(3, 4, 0)), BlockPos::new(3, 1, 0));
    assert!(nav.is_stable_destination(BlockPos::new(3, 1, 0)));
    let started = nav.move_to_pos(BlockPos::new(0, 1, 0), BlockPos::new(3, 1, 0), 1.0);
    assert!(started);
    let wanted = nav.tick(Vec3::new(0.5, 1.0, 0.5), 1.0).expect("wanted position");
    assert!(wanted.x > 0.5);
    assert_eq!(nav.active_flags(), GoalFlags::MOVE);
}

#[test]
fn goal_selector_priority_and_flag_mutex() {
    struct DummyGoal {
        flags: GoalFlags,
    }
    impl qexed_pathfinding::Goal for DummyGoal {
        fn flags(&self) -> GoalFlags {
            self.flags
        }
        fn can_use(&self, _ctx: &GoalContext) -> bool {
            true
        }
    }
    let mut selector = GoalSelector::new();
    // Insert lower-priority (larger number) first to prove priority wins, not insertion order.
    selector.add_goal(8, Box::new(DummyGoal { flags: GoalFlags::MOVE | GoalFlags::LOOK }));
    selector.add_goal(2, Box::new(DummyGoal { flags: GoalFlags::MOVE }));
    selector.add_goal(4, Box::new(DummyGoal { flags: GoalFlags::LOOK }));
    selector.tick(&GoalContext::default());
    let running: Vec<u8> = selector.running_goals().map(|(p, _)| p).collect();
    assert_eq!(running, vec![2, 4]);
    // Disabling MOVE stops priority-2 but leaves LOOK priority-4 running.
    selector.disable_control_flag(GoalFlags::MOVE);
    selector.tick(&GoalContext::default());
    let running: Vec<u8> = selector.running_goals().map(|(p, _)| p).collect();
    assert_eq!(running, vec![4]);
}

#[test]
fn goal_selector_non_interruptable_blocks_preemption() {
    struct FixedGoal {
        flags: GoalFlags,
        interruptable: bool,
    }
    impl qexed_pathfinding::Goal for FixedGoal {
        fn flags(&self) -> GoalFlags {
            self.flags
        }
        fn is_interruptable(&self) -> bool {
            self.interruptable
        }
        fn can_use(&self, _ctx: &GoalContext) -> bool {
            true
        }
    }
    let mut selector = GoalSelector::new();
    selector.add_goal(5, Box::new(FixedGoal { flags: GoalFlags::MOVE, interruptable: false }));
    selector.add_goal(1, Box::new(FixedGoal { flags: GoalFlags::MOVE, interruptable: true }));
    selector.tick(&GoalContext::default());
    assert_eq!(selector.running_goals().map(|(p, _)| p).collect::<Vec<_>>(), vec![5]);
}

#[test]
fn common_goal_predicates() {
    let mut wander = SimpleGoal::new("RandomStrollGoal", 7, GoalFlags::MOVE, GoalSpec::Wander {
        speed: 1.0,
        interval_ticks: 120,
        avoid_water: true,
    });
    let mut ctx = GoalContext {
        pos: Vec3::new(0.0, 1.0, 0.0),
        move_target: Some(Vec3::new(4.0, 1.0, 0.0)),
        in_water: false,
        tick: 1,
        ..GoalContext::default()
    };
    assert!(wander.can_use(&ctx));
    wander.start(&ctx);
    assert_eq!(wander.tick(&ctx), Some(GoalAction::MoveTo(BlockPos::new(4, 1, 0), 1.0)));
    ctx.in_water = true;
    assert!(!wander.can_use(&ctx));

    let mut melee = SimpleGoal::new("MeleeAttackGoal", 2, GoalFlags::MOVE | GoalFlags::LOOK, GoalSpec::MeleeAttack {
        speed: 1.0,
        attack_range: 2.0,
        attack_interval: 20,
    });
    ctx.attack_target = Some(Vec3::new(1.0, 1.0, 0.0));
    assert!(melee.can_use(&ctx));
    assert_eq!(melee.tick(&ctx), Some(GoalAction::Attack));

    let mut avoid = SimpleGoal::new("AvoidEntityGoal", 3, GoalFlags::MOVE, GoalSpec::AvoidTarget {
        speed: 1.2,
        max_dist: 16.0,
    });
    ctx.avoid_target = Some(Vec3::new(-2.0, 1.0, 0.0));
    assert!(avoid.can_use(&ctx));
    assert!(matches!(avoid.tick(&ctx), Some(GoalAction::MoveTo(..))));

    let mut follow = SimpleGoal::new("FollowOwnerGoal", 4, GoalFlags::MOVE | GoalFlags::LOOK, GoalSpec::FollowOwner {
        speed: 1.0,
        min_dist: 6.0,
        max_dist: 12.0,
    });
    ctx.owner_pos = Some(Vec3::new(9.0, 1.0, 0.0));
    assert!(follow.can_use(&ctx));
    assert!(matches!(follow.tick(&ctx), Some(GoalAction::MoveTo(..))));

    let mut water = SimpleGoal::new("FloatGoal", 0, GoalFlags::JUMP, GoalSpec::Water { breath_air: false });
    ctx.on_ground = false;
    assert!(water.can_use(&ctx));
    assert_eq!(water.tick(&ctx), Some(GoalAction::Jump));
}

#[test]
fn typical_mobs_navigation_and_speed_match_entity_facts() {
    let cases = [
        (EntityKind::Zombie, NavigationKind::Ground, 0.23),
        (EntityKind::Skeleton, NavigationKind::Ground, 0.25),
        (EntityKind::Cow, NavigationKind::Ground, 0.20),
        (EntityKind::Cod, NavigationKind::WaterBound, 0.70),
        (EntityKind::Villager, NavigationKind::Ground, 0.50),
        (EntityKind::Drowned, NavigationKind::Amphibious, 0.23),
        (EntityKind::Dolphin, NavigationKind::WaterBound, 1.20),
    ];
    for (kind, nav, expected_speed) in cases {
        let facts = EntityTypeFacts::new(kind);
        let speed = facts.attribute(AttributeKind::MovementSpeed).unwrap();
        assert!((speed - expected_speed).abs() < 0.005, "{kind:?} speed {speed}");
        assert_eq!(navigation_for(kind), nav, "{kind:?} navigation");
        let profile = mob_profile(kind).expect("mob profile");
        assert!((profile.movement_speed - speed).abs() < 1e-6, "{kind:?} generated speed");
        assert_eq!(profile.navigation, nav);
        assert_eq!(profile.step_height, facts.attribute(AttributeKind::StepHeight).unwrap());
        assert_eq!(profile.jump_strength, facts.attribute(AttributeKind::JumpStrength).unwrap());
    }
    // Villager uses Brain rather than GoalSelector in 26.4.1 (data confirms 0 Goal rows).
    assert!(mob_goals(EntityKind::Villager).is_empty());
    assert!(!mob_goals(EntityKind::Zombie).is_empty());
    assert!(mob_goals(EntityKind::Zombie)
        .iter()
        .any(|g| g.selector == GoalSelectorKind::Target && g.category == GoalCategory::TargetHurtBy));
}
