use qexed_block::{
    BlockKind, BlockState, OffsetType, PostProcess, PredicateRule, Prop, PushReaction, shape_boxes,
};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;

fn workspace_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap()
        .parent().unwrap()
        .parent().unwrap()
        .to_path_buf()
}

fn state_by_name() -> HashMap<String, u32> {
    let path = workspace_root().join("crates/status/qexed_play_world/data/779/registry_779.gz");
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).expect("registry_779.gz"))
        .read_to_string(&mut text)
        .expect("read registry_779.gz");
    let mut out = HashMap::new();
    let mut section = "";
    for line in text.lines() {
        if let Some(s) = line.strip_prefix('#') {
            section = s;
            continue;
        }
        if section == "block_states" {
            let mut it = line.split('\t');
            let id: u32 = it.next().unwrap().parse().unwrap();
            let name = it.next().unwrap();
            out.insert(name.to_string(), id);
        }
    }
    out
}

fn id(states: &HashMap<String, u32>, name: &str) -> u32 {
    states[name]
}

#[test]
fn properties_match_26_4_1_bytecode_samples() {
    let s = state_by_name();

    // stone: Properties.of().mapColor(STONE).instrument(BASEDRUM)
    //   .requiresCorrectToolForDrops().strength(1.5F, 6.0F)
    let m = qexed_block::meta(id(&s, "minecraft:stone"));
    assert_eq!((m.hardness, m.blast_resistance), (1.5, 6.0));
    assert_eq!(m.friction, 0.6);
    assert_eq!(m.speed_factor, 1.0);
    assert_eq!(m.jump_factor, 1.0);
    assert_eq!(m.bounce_restitution, 0.0);
    assert_eq!(m.fall_distance_reduction, 0.0);
    assert_eq!(m.push_reaction, PushReaction::PushPull);
    assert_eq!(m.offset_type, OffsetType::None);
    assert_eq!(m.post_process, PostProcess::None);
    assert_eq!(m.required_features, "vanilla");
    assert_eq!(m.is_suffocating, PredicateRule::Default);
    assert_eq!(m.is_valid_spawn, PredicateRule::Default);
    assert_eq!(m.is_view_blocking, PredicateRule::Default);
    assert!(!m.emissive_rendering && !m.ignited_by_lava && !m.dynamic_shape);
    assert!(m.spawn_terrain_particles);

    // glass: .isValidSpawn(never).isSuffocating(never).isViewBlocking(never)
    //        .isRedstoneConductor(never).strength(0.3F).noOcclusion()
    let m = qexed_block::meta(id(&s, "minecraft:glass"));
    assert_eq!((m.hardness, m.blast_resistance), (0.3, 0.3));
    assert_eq!(m.is_valid_spawn, PredicateRule::Never);
    assert_eq!(m.is_suffocating, PredicateRule::Never);
    assert!(!m.redstone_conductor);

    // ice: .friction(0.98F).isRedstoneConductor(never)
    let m = qexed_block::meta(id(&s, "minecraft:ice"));
    assert_eq!((m.hardness, m.blast_resistance), (0.5, 0.5));
    assert!((m.friction - 0.98).abs() < 1e-6);
    assert!(!m.redstone_conductor);
    assert_eq!(m.is_valid_spawn, PredicateRule::Custom);

    // honey_block: .speedFactor(0.4F).jumpFactor(0.5F).isValidSpawn(never)
    let m = qexed_block::meta(id(&s, "minecraft:honey_block"));
    assert_eq!((m.speed_factor, m.jump_factor), (0.4, 0.5));
    assert_eq!(m.is_valid_spawn, PredicateRule::Never);
    assert_eq!(m.friction, 0.6);

    // slime_block: .friction(0.8F).bounceRestitution(1.0F)
    let m = qexed_block::meta(id(&s, "minecraft:slime_block"));
    assert_eq!(m.friction, 0.8);
    assert_eq!(m.bounce_restitution, 1.0);

    // oak_stairs: registerStair(ofFullCopy(OAK_PLANKS)) -> ignitedByLava via logs?
    // 26.4.1 Blocks.class sets `.ignitedByLava()` on stair family properties.
    let m = qexed_block::meta(id(
        &s,
        "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]",
    ));
    assert_eq!((m.hardness, m.blast_resistance), (2.0, 3.0));
    assert!(m.ignited_by_lava);

    // ladder: .pushReaction(PushReaction.POPPED).forceSolidOff().strength(0.4F)
    let m = qexed_block::meta(id(&s, "minecraft:ladder[facing=north,waterlogged=false]"));
    assert_eq!(m.push_reaction, PushReaction::Pop);
    assert!(m.force_solid_off && !m.solid);
    assert_eq!((m.hardness, m.blast_resistance), (0.4, 0.4));

    // sand: .strength(0.5F).sound(SAND)
    let m = qexed_block::meta(id(&s, "minecraft:sand"));
    assert_eq!((m.hardness, m.blast_resistance), (0.5, 0.5));
    assert_eq!(m.friction, 0.6);

    // soul_sand: .speedFactor(0.4F).isValidSpawn(always).isSuffocating(always)
    //            .isRedstoneConductor(always).postProcess(postProcessAbove)
    let m = qexed_block::meta(id(&s, "minecraft:soul_sand"));
    assert_eq!(m.speed_factor, 0.4);
    assert_eq!(m.is_valid_spawn, PredicateRule::Always);
    assert_eq!(m.is_suffocating, PredicateRule::Always);
    assert_eq!(m.post_process, PostProcess::Above);
    assert!(m.redstone_conductor);

    // bedrock: .strength(-1.0F, 3600000.0F).isValidSpawn(never)
    let m = qexed_block::meta(id(&s, "minecraft:bedrock"));
    assert!(m.hardness.is_infinite());
    assert_eq!(m.blast_resistance, 3_600_000.0);
    assert_eq!(m.is_valid_spawn, PredicateRule::Never);

    // nether_portal: .strength(-1.0F).pushReaction(IMMOVEABLE).noCollision().noOcclusion()
    let m = qexed_block::meta(id(&s, "minecraft:nether_portal[axis=x]"));
    assert!(m.hardness.is_infinite());
    assert_eq!(m.push_reaction, PushReaction::Block);
    assert!(!m.has_collision && !m.can_occlude);
}

#[test]
fn is_signal_source_matches_vanilla_overrides() {
    let s = state_by_name();
    let signal = |name: &str| qexed_block::meta(id(&s, name)).is_signal_source;

    assert!(signal("minecraft:lever[face=wall,facing=north,powered=false]"));
    assert!(signal("minecraft:stone_button[face=floor,facing=north,powered=false]"));
    assert!(signal("minecraft:redstone_torch[lit=true]"));
    assert!(signal("minecraft:redstone_block"));
    assert!(signal("minecraft:daylight_detector[inverted=true,power=0]"));
    assert!(signal("minecraft:trapped_chest[facing=north,type=single,waterlogged=false]"));
    assert!(!signal("minecraft:stone"));
    assert!(!signal("minecraft:glass"));
    assert!(!signal("minecraft:oak_planks"));

    // Macro form matches BlockMeta::is_signal_source for all 1311 block kinds.
    for raw in 0..qexed_block::BLOCK_COUNT as u16 {
        let kind = BlockKind::from_state_id(qexed_block::generated::BLOCK_FIRST_STATE[raw as usize]);
        let m = qexed_block::meta(kind.first_state_id());
        assert_eq!(m.is_signal_source, qexed_block::is_signal_source_kind!(kind), "{kind:?}");
    }
}

#[test]
fn voxel_shape_aabbs_match_vanilla_families() {
    let s = state_by_name();

    // stone: unit cube
    let stone = shape_boxes(id(&s, "minecraft:stone"));
    assert_eq!(stone.len(), 1);
    assert_eq!((stone[0].min_x, stone[0].min_y, stone[0].min_z,
                stone[0].max_x, stone[0].max_y, stone[0].max_z),
               (0.0, 0.0, 0.0, 1.0, 1.0, 1.0));

    // slab: bottom half / top half / double
    let bottom = shape_boxes(id(&s, "minecraft:oak_slab[type=bottom,waterlogged=false]"));
    assert_eq!(bottom.len(), 1);
    assert_eq!((bottom[0].min_y, bottom[0].max_y), (0.0, 0.5));
    let top = shape_boxes(id(&s, "minecraft:oak_slab[type=top,waterlogged=false]"));
    assert_eq!((top[0].min_y, top[0].max_y), (0.5, 1.0));
    let double = shape_boxes(id(&s, "minecraft:oak_slab[type=double,waterlogged=false]"));
    assert_eq!((double[0].min_y, double[0].max_y), (0.0, 1.0));

    // stairs: straight bottom north = full lower slab + tall north half
    let stair = shape_boxes(id(
        &s,
        "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]",
    ));
    assert!(stair.len() >= 2);
    assert!(stair.iter().any(|b| (b.min_y, b.max_y) == (0.0, 0.5)
        && (b.min_x, b.max_x, b.min_z, b.max_z) == (0.0, 1.0, 0.0, 1.0)));
    assert!(stair.iter().filter(|b| b.min_y >= 0.5).all(|b| b.max_z <= 0.5 + 1e-9));

    // wall: center post + tall north connection + up post
    let wall = shape_boxes(id(
        &s,
        "minecraft:cobblestone_wall[east=none,north=tall,south=none,up=true,waterlogged=false,west=none]",
    ));
    assert!(wall.iter().any(|b| (b.min_x, b.max_x, b.min_z, b.max_z) == (0.4375, 0.5625, 0.4375, 0.5625)));
    assert!(wall.iter().any(|b| (b.min_x, b.max_x, b.min_z, b.max_z) == (0.4375, 0.5625, 0.0, 0.5625)));

    // door: closed north lower = thin south slab
    let door = shape_boxes(id(
        &s,
        "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
    ));
    assert_eq!(door.len(), 1);
    assert_eq!((door[0].min_z, door[0].max_z), (0.8125, 1.0));

    // torch: BaseTorchBlock.SHAPE
    let torch = shape_boxes(id(&s, "minecraft:torch"));
    assert_eq!(torch.len(), 1);
    assert_eq!((torch[0].min_x, torch[0].min_y, torch[0].min_z,
                torch[0].max_x, torch[0].max_y, torch[0].max_z),
               (0.375, 0.0, 0.375, 0.625, 0.625, 0.625));

    // button: floor button = 6x2x4 px protrusion
    let button = shape_boxes(id(&s, "minecraft:stone_button[face=floor,facing=north,powered=false]"));
    assert_eq!(button.len(), 1);
    assert_eq!((button[0].min_x, button[0].min_y, button[0].min_z,
                button[0].max_x, button[0].max_y, button[0].max_z),
               (0.3125, 0.0, 0.375, 0.6875, 0.125, 0.625));

    // O(1) shape coverage for all states
    assert_eq!(qexed_block::generated::STATE_SHAPE_INDEX.len(), qexed_block::STATE_COUNT);
    assert_eq!(BlockState(id(&s, "minecraft:air")).meta().collision, qexed_block::CollisionKind::Empty);
    assert!(qexed_block::generated::shape_is_empty(id(&s, "minecraft:air")));
    assert_eq!(BlockState(id(&s, "minecraft:stone")).get(Prop::Facing), None);
}
