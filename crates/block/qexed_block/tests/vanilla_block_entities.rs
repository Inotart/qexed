//! Vanilla 26.4.1 block-entity coverage and behaviour tests.
//!
//! The registry snapshot under `crates/status/qexed_play_world/data/779/` is
//! used to build state ids for representative blocks; expected constants and
//! comparator formulas come from `joined-26.4.1.jar` bytecode and the Wiki ZIM
//! archives (see the module documentation in `behavior/block_entities.rs`).

use qexed_block::behavior::block_entities::{
    ALL_BLOCK_ENTITY_KINDS, BeaconState, BeeOccupant, BeehiveState, BellState, BlockEntityData,
    BlockEntityEvent, BrewingFuel, BrewingRules, BrewingStandState, BrushResult, BrushableState,
    CampfireState, ChiseledBookshelfState, CommandBlockState, ComparatorState, ConduitState,
    CrafterState, CreakingHeartState, DecoratedPotState, EnchantingTableState, EndGatewayState,
    FurnaceRecipe, FurnaceState, FurnaceTickInput, HopperState, HopperTickAction,
    ItemStack, JigsawState, JukeboxState, LecternState, MobSpawnerState, MovingPistonState,
    PotentSulfurPhase, PotentSulfurState, SculkSensorState, SculkShriekerEvent, SculkShriekerState,
    ShelfState, SignState, SkullState, StructureBlockState, TestBlockState, TrialSpawnerGuiState,
    TrialSpawnerState, VanillaBlockEntity, VaultGuiState, VaultState, WobbleStyle,
    behavior_for_kind, block_entity_for_state, calibrated_accepts_from,
    container_comparator_signal, is_valid_block_entity, move_one_item, spec_for_kind,
};
use qexed_block::{
    BlockEntityBehavior, BlockEntityKind, BlockState, BlockWorldView, Facing, UpdateFlags,
};
use std::collections::{HashMap, HashSet};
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

fn find_state(states: &HashMap<String, u32>, block: &str, contains: &str) -> u32 {
    let exact = format!("minecraft:{block}");
    if let Some(id) = states.get(&exact)
        && contains.is_empty()
    {
        return *id;
    }
    let prefix = format!("minecraft:{block}[");
    let mut found = None;
    for (name, id) in states {
        if name.starts_with(&prefix) && name.contains(contains) {
            found = Some(*id);
            break;
        }
    }
    found.unwrap_or_else(|| panic!("state not found: {block} containing {contains}"))
}

/// Representative block for every one of the 48 generated `BlockEntityKind`s.
fn representative_blocks() -> Vec<(BlockEntityKind, &'static str, &'static str)> {
    vec![
        (BlockEntityKind::Barrel, "barrel", ""),
        (BlockEntityKind::Beacon, "beacon", ""),
        (BlockEntityKind::Beehive, "bee_nest", ""),
        (BlockEntityKind::Bell, "bell", ""),
        (BlockEntityKind::BlastFurnace, "blast_furnace", ""),
        (BlockEntityKind::BrewingStand, "brewing_stand", ""),
        (BlockEntityKind::BrushableBlock, "suspicious_sand", ""),
        (BlockEntityKind::CalibratedSculkSensor, "calibrated_sculk_sensor", ""),
        (BlockEntityKind::Campfire, "campfire", ""),
        (BlockEntityKind::Chest, "chest", ""),
        (BlockEntityKind::ChiseledBookshelf, "chiseled_bookshelf", ""),
        (BlockEntityKind::CommandBlock, "command_block", ""),
        (BlockEntityKind::Comparator, "comparator", ""),
        (BlockEntityKind::Conduit, "conduit", ""),
        (BlockEntityKind::CopperGolemStatue, "copper_golem_statue", ""),
        (BlockEntityKind::Crafter, "crafter", ""),
        (BlockEntityKind::CreakingHeart, "creaking_heart", ""),
        (BlockEntityKind::DaylightDetector, "daylight_detector", ""),
        (BlockEntityKind::DecoratedPot, "decorated_pot", ""),
        (BlockEntityKind::Dispenser, "dispenser", ""),
        (BlockEntityKind::Dropper, "dropper", ""),
        (BlockEntityKind::EnchantingTable, "enchanting_table", ""),
        (BlockEntityKind::EndGateway, "end_gateway", ""),
        (BlockEntityKind::EndPortal, "end_portal", ""),
        (BlockEntityKind::EnderChest, "ender_chest", ""),
        (BlockEntityKind::Furnace, "furnace", ""),
        (BlockEntityKind::HangingSign, "oak_hanging_sign", ""),
        (BlockEntityKind::Hopper, "hopper", ""),
        (BlockEntityKind::Jigsaw, "jigsaw", ""),
        (BlockEntityKind::Jukebox, "jukebox", ""),
        (BlockEntityKind::Lectern, "lectern", ""),
        (BlockEntityKind::MobSpawner, "spawner", ""),
        (BlockEntityKind::Piston, "moving_piston", ""),
        (BlockEntityKind::PotentSulfur, "potent_sulfur", ""),
        (BlockEntityKind::SculkCatalyst, "sculk_catalyst", ""),
        (BlockEntityKind::SculkSensor, "sculk_sensor", ""),
        (BlockEntityKind::SculkShrieker, "sculk_shrieker", ""),
        (BlockEntityKind::Shelf, "oak_shelf", ""),
        (BlockEntityKind::ShulkerBox, "shulker_box", ""),
        (BlockEntityKind::Sign, "oak_sign", ""),
        (BlockEntityKind::Skull, "skeleton_skull", ""),
        (BlockEntityKind::Smoker, "smoker", ""),
        (BlockEntityKind::StructureBlock, "structure_block", ""),
        (BlockEntityKind::TestBlock, "test_block", ""),
        (BlockEntityKind::TestInstanceBlock, "test_instance_block", ""),
        (BlockEntityKind::TrappedChest, "trapped_chest", ""),
        (BlockEntityKind::TrialSpawner, "trial_spawner", ""),
        (BlockEntityKind::Vault, "vault", ""),
    ]
}

#[derive(Default)]
struct DummyWorld {
    states: HashMap<(i32, i32, i32), u32>,
    scheduled: Vec<((i32, i32, i32), u32)>,
}

impl BlockWorldView for DummyWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        self.states.get(&pos).copied().unwrap_or(0)
    }

    fn set_state(&mut self, pos: (i32, i32, i32), state: u32, _flags: UpdateFlags) -> bool {
        self.states.insert(pos, state);
        true
    }

    fn schedule_tick(&mut self, pos: (i32, i32, i32), delay: u32) {
        self.scheduled.push((pos, delay));
    }
}

#[test]
fn every_generated_kind_has_spec_state_and_behavior() {
    assert_eq!(ALL_BLOCK_ENTITY_KINDS.len(), 48);
    let unique: HashSet<u8> = ALL_BLOCK_ENTITY_KINDS.iter().map(|kind| *kind as u8).collect();
    assert_eq!(unique.len(), 48, "ALL_BLOCK_ENTITY_KINDS has duplicates");

    for &kind in &ALL_BLOCK_ENTITY_KINDS {
        let spec = spec_for_kind(kind);
        assert_eq!(spec.kind, kind);
        assert!(spec.type_id.starts_with("minecraft:"), "{kind:?}");
        assert_eq!(spec.slots as usize, spec.slot_roles.len(), "{kind:?}");
        assert!(!spec.drop_note.is_empty(), "{kind:?}");

        let data = BlockEntityData::from_kind(kind);
        assert_eq!(data.kind(), kind);
        assert_eq!(data.spec(), spec);

        let entity = VanillaBlockEntity::from_kind(kind);
        assert_eq!(entity.kind(), kind);
        assert_eq!(entity.spec(), spec);

        let behavior = behavior_for_kind(kind);
        assert_eq!(behavior.block_entity_kind(), Some(kind));
        assert_eq!(behavior.spec(), spec);
    }

    // The generated enum omits vanilla's 49th type (minecraft:banner), which
    // is documented and modelled separately by `BannerState`.
    assert_eq!(
        qexed_block::behavior::block_entities::BANNER_VANILLA_TYPE_ID,
        "minecraft:banner"
    );
    assert_eq!(
        qexed_block::behavior::block_entities::BannerState::NBT_FIELDS,
        &["CustomName", "patterns"]
    );
}

#[test]
fn representative_blocks_map_to_expected_kinds() {
    let states = state_by_name();
    let air = find_state(&states, "air", "");
    for (kind, block, contains) in representative_blocks() {
        let id = find_state(&states, block, contains);
        let state = BlockState(id);
        assert_eq!(block_entity_for_state(state), Some(kind), "{block}");
        assert!(is_valid_block_entity(state, kind), "{block}");
        assert!(!is_valid_block_entity(BlockState(air), kind), "{block}");
        let wrong = if kind == BlockEntityKind::Chest {
            BlockEntityKind::Barrel
        } else {
            BlockEntityKind::Chest
        };
        // Some blocks share kind behavior only via `block_entity_for_state`;
        // wrong-kind assertion holds for every block except when the wrong
        // kind is the same actual kind (impossible for a single block).
        if block_entity_for_state(state) != Some(wrong) {
            assert!(!is_valid_block_entity(state, wrong), "{block}");
        }
    }

    // Trap chest and copper chest map to Chest/TrappedChest respectively.
    let copper_chest = find_state(&states, "copper_chest", "");
    assert_eq!(
        block_entity_for_state(BlockState(copper_chest)),
        Some(BlockEntityKind::Chest)
    );

    // 26.4.1 has no block entities for barrier/light/bed/candle cake/nether portal.
    for (block, contains) in [
        ("barrier", ""),
        ("light", ""),
        ("white_bed", ""),
        ("candle_cake", ""),
        ("nether_portal", ""),
    ] {
        let id = find_state(&states, block, contains);
        assert_eq!(block_entity_for_state(BlockState(id)), None, "{block}");
    }
    // Vanilla 49th type (banner) is missing from the generated table; note it
    // explicitly so future generator fixes flip this assertion.
    let banner = find_state(&states, "white_banner", "");
    assert_eq!(block_entity_for_state(BlockState(banner)), None);
}

#[test]
fn all_kinds_tick_without_panicking_on_valid_and_invalid_worlds() {
    let states = state_by_name();
    let mut world = DummyWorld::default();
    for (kind, block, contains) in representative_blocks() {
        let id = find_state(&states, block, contains);
        let pos = (1, 2, 3);
        world.states.insert(pos, id);
        let mut entity = VanillaBlockEntity::from_kind(kind);
        // A tick on the owning block must not panic and must preserve kind id.
        let events = entity.tick(&mut world, pos, 20);
        assert_eq!(entity.kind(), kind);
        for event in &events {
            if let BlockEntityEvent::SetBlockState { pos: event_pos, .. } = event {
                assert_eq!(*event_pos, pos);
            }
        }
        // Air/wrong block states are rejected by the trait marker.
        let behavior = behavior_for_kind(kind);
        let in_air = (9, 9, 9);
        behavior.on_entity_tick(&mut world, in_air);
        world.states.remove(&pos);
    }
}

#[test]
fn container_comparator_formula_matches_vanilla() {
    assert_eq!(container_comparator_signal(&[], 64), 0);
    assert_eq!(container_comparator_signal(&[ItemStack::EMPTY; 27], 64), 0);
    let mut chest = vec![ItemStack::EMPTY; 27];
    chest[0] = ItemStack::new("minecraft:stone", 1);
    assert_eq!(container_comparator_signal(&chest, 64), 1);
    // Full single slot in a 27-slot chest: 64/64/27*14+1 = 1.518 -> 1.
    chest[0] = ItemStack::new("minecraft:stone", 64);
    assert_eq!(container_comparator_signal(&chest, 64), 1);
    // Full chest: f = 1.0 -> 14 + 1 = 15.
    let full = vec![ItemStack::new("minecraft:stone", 64); 27];
    assert_eq!(container_comparator_signal(&full, 64), 15);
    // Decorated pot single non-stackable item: f = 1.0 -> 15.
    assert_eq!(
        container_comparator_signal(&[ItemStack::single("minecraft:diamond")], 1),
        15
    );
}

#[test]
fn furnace_server_tick_smelts_and_consumes_fuel() {
    let mut furnace = FurnaceState::default();
    furnace.items[0] = ItemStack::new("minecraft:raw_iron", 1);
    furnace.items[1] = ItemStack::new("minecraft:coal", 2);
    let recipe = FurnaceRecipe {
        id: "minecraft:iron_ingot",
        result: ItemStack::new("minecraft:iron_ingot", 1),
        cooking_time: 4,
    };
    let input = FurnaceTickInput {
        recipe: Some(recipe),
        fuel_burn_time: Some(10),
        fuel_remainder: None,
    };

    let first = furnace.server_tick(input);
    assert!(first.consumed_fuel);
    assert_eq!(first.lit_changed, Some(true));
    assert_eq!(furnace.lit_time_remaining, 10);
    assert_eq!(furnace.lit_total_time, 10);
    assert_eq!(furnace.items[1].count, 1);

    let mut cooked = None;
    for _ in 0..3 {
        let result = furnace.server_tick(input);
        if let Some(stack) = result.cooked {
            cooked = Some(stack);
        }
    }
    assert_eq!(cooked, Some(recipe.result));
    assert!(furnace.items[0].is_empty());
    assert_eq!(furnace.items[2], recipe.result);
    assert_eq!(furnace.recipes_used, vec![("minecraft:iron_ingot", 1)]);
    assert!(furnace.is_lit());
    assert!(furnace.comparator_signal() > 0);

    // Burn-out: no recipe/input, fuel burns down and LIT flips to false.
    let mut burning = FurnaceState { lit_time_remaining: 2, ..Default::default() };
    let a = burning.server_tick(FurnaceTickInput::default());
    assert_eq!(a.lit_changed, None);
    assert!(burning.is_lit());
    let b = burning.server_tick(FurnaceTickInput::default());
    assert_eq!(b.lit_changed, Some(false));
    assert!(!burning.is_lit());
}

struct TestBrewingRules;

impl BrewingRules for TestBrewingRules {
    fn fuel_for(&self, stack: &ItemStack) -> Option<BrewingFuel> {
        stack
            .is("minecraft:blaze_powder")
            .then_some(BrewingFuel { uses: 2, speed_multiplier: 1.0, remainder: None })
    }

    fn is_ingredient(&self, stack: &ItemStack) -> bool {
        stack.is("minecraft:nether_wart")
    }

    fn brew(&self, potion: &ItemStack, ingredient: &ItemStack) -> Option<ItemStack> {
        (potion.is("minecraft:potion") && ingredient.is("minecraft:nether_wart"))
            .then(|| ItemStack::single("minecraft:awkward_potion"))
    }
}

#[test]
fn brewing_stand_server_tick_refills_fuel_and_brews() {
    let mut stand = BrewingStandState::default();
    stand.items[0] = ItemStack::single("minecraft:potion");
    stand.items[3] = ItemStack::new("minecraft:nether_wart", 1);
    stand.items[4] = ItemStack::new("minecraft:blaze_powder", 1);
    let rules = TestBrewingRules;

    let start = stand.server_tick(&rules);
    assert!(start.fuel_consumed);
    assert!(start.started);
    assert_eq!(stand.fuel, 1, "2 uses loaded then one consumed to start");
    assert_eq!(start.brew_time, 400);
    assert_eq!(start.potion_bits, [true, false, false]);
    assert_eq!(
        stand.comparator_signal(),
        3,
        "potion (max 1) + ingredient (1/64) of 5 slots -> floor(0.203*14)+1 = 3"
    );

    let mut brewed = false;
    let mut ticks = 1;
    while ticks < 500 && !brewed {
        let result = stand.server_tick(&rules);
        brewed = result.brewed;
        ticks += 1;
    }
    assert!(brewed);
    assert_eq!(ticks, 401);
    assert_eq!(stand.items[0], ItemStack::single("minecraft:awkward_potion"));
    assert!(stand.items[3].is_empty());
    assert_eq!(stand.items[4], ItemStack::EMPTY);
}

#[test]
fn hopper_cooldown_and_transfer_semantics() {
    let mut hopper = HopperState::default();
    assert_eq!(hopper.server_tick(1, true), HopperTickAction::TryMove);
    hopper.finish_transfer(true);
    assert_eq!(hopper.cooldown_time, 8);
    assert_eq!(hopper.ticked_game_time, 1);
    for tick in 0..7 {
        assert_eq!(hopper.server_tick(2 + tick, true), HopperTickAction::Idle);
    }
    assert_eq!(hopper.cooldown_time, 1);
    assert_eq!(hopper.server_tick(9, true), HopperTickAction::TryMove);
    assert_eq!(hopper.cooldown_time, 0);
    // Disabled hopper never asks for a transfer.
    assert_eq!(hopper.server_tick(10, false), HopperTickAction::Idle);

    let mut from = [
        ItemStack::new("minecraft:iron_ingot", 2),
        ItemStack::EMPTY,
        ItemStack::EMPTY,
        ItemStack::EMPTY,
        ItemStack::EMPTY,
    ];
    let mut to = [ItemStack::EMPTY; 5];
    assert!(move_one_item(&mut from, &mut to));
    assert_eq!(from[0].count, 1);
    assert_eq!(to[0], ItemStack::new("minecraft:iron_ingot", 1));
    assert!(hopper.comparator_signal() == 0);
    hopper.container.items[0] = ItemStack::new("minecraft:stone", 64);
    assert_eq!(hopper.comparator_signal(), 3, "64/64/5*14+1 = 3");
}

#[test]
fn campfire_cook_and_cooldown_ticks() {
    let mut campfire = CampfireState::default();
    assert!(campfire.place_food(0, ItemStack::new("minecraft:beef", 1), 5));
    assert!(!campfire.place_food(0, ItemStack::new("minecraft:beef", 1), 5));
    let mut cooked = Vec::new();
    for _ in 0..5 {
        cooked = campfire.cook_tick(|stack| {
            stack
                .is("minecraft:beef")
                .then(|| ItemStack::new("minecraft:cooked_beef", 1))
        });
    }
    assert_eq!(cooked.len(), 1);
    assert_eq!(cooked[0].slot, 0);
    assert_eq!(cooked[0].result, ItemStack::new("minecraft:cooked_beef", 1));
    assert!(campfire.items[0].is_empty());

    campfire.cooking_progress[1] = 7;
    campfire.cooking_times[1] = 10;
    assert!(campfire.cooldown_tick());
    assert_eq!(campfire.cooking_progress[1], 5);
    for _ in 0..5 {
        campfire.cooldown_tick();
    }
    assert_eq!(campfire.cooking_progress[1], 0);
}

#[test]
fn beehive_occupancy_and_tick_release() {
    let mut hive = BeehiveState::default();
    assert!(hive.add_bee(BeeOccupant::new("minecraft:bee", true)));
    assert!(hive.add_bee(BeeOccupant::new("minecraft:bee", false)));
    assert!(hive.add_bee(BeeOccupant::new("minecraft:bee", false)));
    assert!(!hive.add_bee(BeeOccupant::new("minecraft:bee", true)));
    assert!(hive.is_full());
    assert_eq!(hive.occupant_count(), 3);
    assert_eq!(BeehiveState::MIN_OCCUPATION_TICKS_NECTAR, 2400);
    assert_eq!(BeehiveState::MIN_OCCUPATION_TICKS_NECTARLESS, 600);
    assert_eq!(BeehiveState::MIN_TICKS_BEFORE_REENTERING_HIVE, 400);
    assert_eq!(BeehiveState::comparator_signal(5), 5);

    // Nectarless bees release after 600 ticks; nectar bee needs 2400.
    let mut released_total = 0;
    for tick in 0..600_u64 {
        let result = hive.server_tick(true, tick);
        released_total += result.released.len();
    }
    assert_eq!(released_total, 2);
    assert_eq!(hive.occupant_count(), 1);
    assert!(hive.bees[0].has_nectar);
    for tick in 600..2400_u64 {
        let result = hive.server_tick(true, tick);
        released_total += result.released.len();
    }
    assert_eq!(released_total, 3);
    assert!(hive.bees.is_empty());
}

#[test]
fn crafter_shelf_bookshelf_and_pot_comparators() {
    let mut crafter = CrafterState::default();
    crafter.container.items[0] = ItemStack::new("minecraft:stone", 1);
    assert_eq!(crafter.comparator_signal(), 1);
    assert!(!crafter.set_slot_state(0, true), "occupied slot cannot be disabled");
    assert!(crafter.set_slot_state(8, true));
    assert_eq!(crafter.disabled_slot_indices(), vec![8]);
    assert_eq!(crafter.comparator_signal(), 2);
    crafter.crafting_ticks_remaining = 2;
    assert!(!crafter.server_tick().crafting_finished);
    let finished = crafter.server_tick();
    assert!(finished.crafting_finished);
    assert_eq!(finished.crafting_ticks_remaining, 0);
    assert!(!crafter.server_tick().crafting_finished);

    let mut shelf = ShelfState::default();
    shelf.set_item(0, ItemStack::new("minecraft:book", 1));
    shelf.set_item(2, ItemStack::new("minecraft:book", 1));
    assert_eq!(shelf.comparator_signal(Facing::North, Facing::South), 0b101);
    assert_eq!(shelf.comparator_signal(Facing::North, Facing::North), 0);
    assert_eq!(shelf.comparator_signal(Facing::East, Facing::West), 0b101);

    let mut bookshelf = ChiseledBookshelfState::default();
    assert_eq!(bookshelf.comparator_signal(), 0);
    assert!(bookshelf.set_book(2, ItemStack::single("minecraft:book")));
    assert_eq!(bookshelf.comparator_signal(), 3);
    assert_eq!(bookshelf.occupied_mask(), 0b000100);
    assert_eq!(bookshelf.occupied_flags().iter().filter(|f| **f).count(), 1);
    assert!(!bookshelf.set_book(2, ItemStack::single("minecraft:book")));
    assert_eq!(bookshelf.remove_book(2), ItemStack::single("minecraft:book"));
    assert_eq!(bookshelf.occupied_mask(), 0);

    let mut pot = DecoratedPotState::default();
    assert_eq!(pot.comparator_signal(), 0);
    pot.set_item(ItemStack::single("minecraft:diamond"));
    assert_eq!(pot.comparator_signal(), 15);
    pot.wobble(WobbleStyle::Positive, 40);
    assert_eq!(pot.wobble_started_at_tick, 40);
    assert_eq!(pot.take_item(), ItemStack::single("minecraft:diamond"));
    assert_eq!(pot.comparator_signal(), 0);
}

#[test]
fn jukebox_and_lectern_behaviour() {
    let mut jukebox = JukeboxState::default();
    assert_eq!(jukebox.comparator_signal(), 0);
    assert!(jukebox.set_record(
        ItemStack::single("minecraft:music_disc_cat"),
        Some(3),
        7
    ));
    assert_eq!(jukebox.comparator_signal(), 7);
    assert!(!jukebox.tick_with_record().song_finished);
    assert!(!jukebox.tick_with_record().song_finished);
    assert!(jukebox.tick_with_record().song_finished);
    assert_eq!(jukebox.ticks_since_song_started, 3);
    assert_eq!(
        jukebox.clear_record(),
        ItemStack::single("minecraft:music_disc_cat")
    );
    assert_eq!(jukebox.comparator_signal(), 0);

    let mut lectern = LecternState::default();
    assert_eq!(lectern.comparator_signal(), 0);
    lectern.set_book(ItemStack::single("minecraft:written_book"), 5);
    lectern.set_page(0);
    assert_eq!(lectern.comparator_signal(), 1);
    lectern.set_page(2);
    assert_eq!(lectern.comparator_signal(), 8);
    lectern.set_page(4);
    assert_eq!(lectern.comparator_signal(), 15);
    lectern.set_book(ItemStack::single("minecraft:written_book"), 1);
    assert_eq!(lectern.comparator_signal(), 15);
    lectern.clear_book();
    assert_eq!(lectern.comparator_signal(), 0);
}

#[test]
fn state_based_comparators_match_vanilla_rules() {
    let states = state_by_name();

    // Copper golem pose ordinal + 1.
    let standing = find_state(&states, "copper_golem_statue", "copper_golem_pose=standing");
    let sitting = find_state(&states, "copper_golem_statue", "copper_golem_pose=sitting");
    let running = find_state(&states, "copper_golem_statue", "copper_golem_pose=running");
    let star = find_state(&states, "copper_golem_statue", "copper_golem_pose=star");
    let golem = VanillaBlockEntity::from_kind(BlockEntityKind::CopperGolemStatue);
    assert_eq!(golem.comparator_signal(BlockState(standing), None), 1);
    assert_eq!(golem.comparator_signal(BlockState(sitting), None), 2);
    assert_eq!(golem.comparator_signal(BlockState(running), None), 3);
    assert_eq!(golem.comparator_signal(BlockState(star), None), 4);

    // Sculk sensor comparator only outputs while phase == active.
    let active = find_state(&states, "sculk_sensor", "sculk_sensor_phase=active");
    let inactive = find_state(&states, "sculk_sensor", "sculk_sensor_phase=inactive");
    let mut sensor = SculkSensorState::default();
    sensor.receive_vibration(9, (0, 0, 0), 100, 2, None);
    assert_eq!(sensor.server_tick(), None);
    assert_eq!(sensor.server_tick(), Some(9));
    let sensor_entity =
        VanillaBlockEntity { data: BlockEntityData::SculkSensor(sensor) };
    assert_eq!(sensor_entity.comparator_signal(BlockState(active), None), 9);
    assert_eq!(sensor_entity.comparator_signal(BlockState(inactive), None), 0);
    assert!(calibrated_accepts_from(Facing::North, Facing::North));
    assert!(!calibrated_accepts_from(Facing::North, Facing::South));

    // Beehive honey level property.
    let hive_state = find_state(&states, "bee_nest", "honey_level=3");
    let hive = VanillaBlockEntity::from_kind(BlockEntityKind::Beehive);
    assert_eq!(hive.comparator_signal(BlockState(hive_state), None), 3);

    // Comparator block entity stores OutputSignal 0..15.
    let mut comparator = ComparatorState::default();
    comparator.set_output(17);
    assert_eq!(comparator.comparator_signal(), 15);
    comparator.set_output(-1);
    assert_eq!(comparator.comparator_signal(), 0);

    // Command block outputs SuccessCount clamped to 0..15.
    let mut command = CommandBlockState::default();
    command.set_execution_result(7, Some("ok".to_string()), 10);
    assert_eq!(command.comparator_signal(), 7);
    command.set_execution_result(99, None, 11);
    assert_eq!(command.comparator_signal(), 15);
}

#[test]
fn creaking_heart_beacon_gateway_piston_vault_and_trial_spawner() {
    assert_eq!(
        CreakingHeartState::comparator_signal_for_distance(0.0, true),
        15
    );
    assert_eq!(
        CreakingHeartState::comparator_signal_for_distance(32.0, true),
        0
    );
    assert_eq!(
        CreakingHeartState::comparator_signal_for_distance(16.0, true),
        8
    );
    assert_eq!(
        CreakingHeartState::comparator_signal_for_distance(16.0, false),
        0
    );
    let mut heart = CreakingHeartState::default();
    assert!(heart.refresh_output_signal(Some(16.0)));
    assert_eq!(heart.comparator_signal(), 8);
    heart.start_hurt_call(Some((1, 2, 3)));
    let tick = heart.server_tick();
    assert!(tick.particles);
    assert_eq!(heart.ticks_existed, 1);

    let mut beacon = BeaconState::default();
    beacon.set_effects(Some("minecraft:speed"), Some("minecraft:regeneration"));
    let low = beacon.server_tick(3);
    assert!(low.active);
    assert_eq!(low.range, 40);
    assert_eq!(low.effects.len(), 1);
    assert!(low.effects.iter().all(|effect| effect.duration_ticks == 260));
    let high = beacon.server_tick(4);
    assert!(high.levels_changed);
    assert_eq!(high.range, 50);
    assert_eq!(high.effects.len(), 2);
    let off = beacon.server_tick(0);
    assert!(!off.active);
    assert!(off.effects.is_empty());

    let mut gateway = EndGatewayState::default();
    assert!(gateway.is_spawning());
    assert_eq!(gateway.spawn_percent(0.0), 0.0);
    for _ in 0..199 {
        gateway.server_tick();
    }
    assert_eq!(gateway.age, 199);
    assert!(gateway.is_spawning());
    gateway.server_tick();
    assert!(!gateway.is_spawning());
    gateway.trigger_cooldown();
    assert!(gateway.is_cooling_down());
    assert_eq!(gateway.teleport_cooldown, 40);
    gateway.set_exit_portal((10, 64, 10), true);
    assert_eq!(gateway.exit_portal, Some((10, 64, 10)));
    assert!(gateway.exact_teleport);

    let mut piston = MovingPistonState { moved_state: 42, ..Default::default() };
    let t1 = piston.tick(1);
    assert_eq!(t1.progress, 0.5);
    assert_eq!(t1.finalize_state, None);
    let t2 = piston.tick(2);
    assert_eq!(t2.progress, 1.0);
    assert_eq!(t2.finalize_state, None);
    let t3 = piston.tick(3);
    assert_eq!(t3.finalize_state, Some(42));
    assert!(t3.remove_entity);

    let mut vault = VaultState::default();
    assert_eq!(vault.gui_state, VaultGuiState::Inactive);
    let r = vault.server_tick(0, &[1], false);
    assert_eq!(r.state, Some(VaultGuiState::Active));
    vault.queue_ejections(vec![
        ItemStack::new("minecraft:emerald", 1),
        ItemStack::new("minecraft:diamond", 1),
    ]);
    let r = vault.server_tick(1, &[1], true);
    assert_eq!(r.state, Some(VaultGuiState::Unlocking));
    let r = vault.server_tick(21, &[1], false);
    assert_eq!(r.state, Some(VaultGuiState::Ejecting));
    let r = vault.server_tick(21, &[1], false);
    assert_eq!(r.ejected.len(), 1);
    let r = vault.server_tick(41, &[1], false);
    assert_eq!(r.ejected.len(), 1);
    let r = vault.server_tick(61, &[1], false);
    assert_eq!(r.state, Some(VaultGuiState::Active));
    assert!(vault.add_rewarded_player(5));
    assert!(vault.is_rewarded(5));
    assert!(!vault.add_rewarded_player(5));

    let mut spawner = TrialSpawnerState::default();
    assert_eq!(spawner.gui_state, TrialSpawnerGuiState::Inactive);
    spawner.detect_players(&[7]);
    let r = spawner.server_tick(0);
    assert_eq!(r.state, Some(TrialSpawnerGuiState::WaitingForPlayers));
    let r = spawner.server_tick(1);
    assert_eq!(r.state, Some(TrialSpawnerGuiState::Active));
    assert_eq!(spawner.target_total_mobs(), 6);
    assert_eq!(spawner.target_simultaneous_mobs(), 2);
    spawner.detect_players(&[7, 8]);
    assert_eq!(spawner.target_total_mobs(), 8);
    assert_eq!(spawner.target_simultaneous_mobs(), 3);
    spawner.on_mob_spawned(100, 10);
    assert_eq!(spawner.total_mobs_spawned, 1);
    assert_eq!(spawner.current_mobs, vec![100]);
    assert_eq!(spawner.next_mob_spawns_at, 50);
    assert!(spawner.can_spawn_next(50));
    assert!(!spawner.can_spawn_next(49));
    assert!(spawner.prune_dead_mobs(&[]));
    assert!(spawner.current_mobs.is_empty());
}

#[test]
fn brushable_sign_skull_and_misc_state_models() {
    let mut brushable = BrushableState {
        item: ItemStack::new("minecraft:emerald", 1),
        ..Default::default()
    };
    assert_eq!(brushable.brush(0), BrushResult::Progress { brush_count: 1 });
    assert!(matches!(
        brushable.brush(5),
        BrushResult::Cooldown { remaining_ticks: 5 }
    ));
    let mut completed = None;
    for time in (10..=90).step_by(10) {
        if let BrushResult::Completed { item } = brushable.brush(time) {
            completed = Some(item);
        }
    }
    assert_eq!(completed, Some(ItemStack::new("minecraft:emerald", 1)));
    assert_eq!(brushable.hit_direction, None);

    let mut sign = SignState::default();
    sign.set_editor(123);
    sign.front_text.set_message(0, "hello");
    assert_eq!(sign.front_text.messages[0], "hello");
    assert!(sign.front_text.messages[1].is_empty());
    assert!(sign.tick_editor(true));
    assert_eq!(sign.player_who_may_edit, None);
    assert!(!sign.tick_editor(true));

    let mut skull = SkullState::default();
    skull.animation_tick(true);
    skull.animation_tick(true);
    assert!(skull.is_animating);
    assert_eq!(skull.animation_tick_count, 2);
    assert_eq!(skull.animation(0.5), 2.5);
    skull.animation_tick(false);
    assert!(!skull.is_animating);
    assert_eq!(skull.animation(0.5), 2.0);

    let mut bell = BellState::default();
    bell.ring(100, Facing::North);
    assert!(bell.shaking);
    assert!(bell.is_glowing(120));
    for _ in 0..5 {
        bell.server_tick();
    }
    assert!(bell.resonating);
    for _ in 0..45 {
        bell.server_tick();
    }
    assert!(!bell.shaking);

    let mut conduit = ConduitState::default();
    let result = conduit.server_tick(16, 0);
    assert!(!result.refresh_frame);
    let result = conduit.server_tick(16, 1);
    assert!(result.refresh_frame);
    assert!(result.active);
    assert_eq!(result.effect_duration_ticks, 260);
    let result = conduit.server_tick(42, 2);
    assert!(!result.refresh_frame);
    let result = conduit.server_tick(42, 3);
    assert!(result.refresh_frame);
    assert!(result.hunting);
    assert_eq!(result.hunting_range, 8);

    let mut enchanting = EnchantingTableState::default();
    let frame = enchanting.animation_tick();
    assert_eq!(frame.time, 1);
    assert!(enchanting.open > 0.0);

    let mut spawner = MobSpawnerState::default();
    assert_eq!(spawner.min_spawn_delay, 200);
    assert_eq!(spawner.max_spawn_delay, 800);
    assert_eq!(spawner.spawn_count, 4);
    assert_eq!(spawner.max_nearby_entities, 6);
    assert_eq!(spawner.required_player_range, 16);
    assert_eq!(spawner.spawn_range, 4);
    let result = spawner.server_tick(true, true, 300);
    assert_eq!(result.delay, 19);
    spawner.spawn_delay = 0;
    spawner.next_entity = Some("minecraft:zombie");
    let result = spawner.server_tick(true, true, 999);
    assert!(result.broadcast_spawn);
    assert_eq!(result.spawn_count, 4);
    assert_eq!(result.entity, Some("minecraft:zombie"));
    assert_eq!(result.delay, 800);

    let mut sulfur = PotentSulfurState { waiting_countdown: 1, ..Default::default() };
    let result = sulfur.server_tick(20, PotentSulfurPhase::Erupting);
    assert!(result.erupted);
    assert!(result.effect_tick);
    assert!(result.particle_tick);
    assert!(result.launch_entities);
    assert_eq!(sulfur.eruption_tick, 20);

    let mut shrieker = SculkShriekerState::default();
    assert_eq!(shrieker.on_shriek_request(), SculkShriekerEvent::Warning { level: 1 });
    for _ in 0..3 {
        shrieker.on_shriek_request();
    }
    assert_eq!(shrieker.on_shriek_request(), SculkShriekerEvent::SummonWarden);
    assert_eq!(shrieker.warning_level, 0);

    let command = CommandBlockState::default();
    assert_eq!(command.last_execution, -1);
    let jigsaw = JigsawState::default();
    assert_eq!(jigsaw.name, "minecraft:empty");
    let structure = StructureBlockState::default();
    assert_eq!(structure.structure_size, (1, 1, 1));
    assert!((structure.integrity - 1.0).abs() < f32::EPSILON);
    let mut test_block = TestBlockState::default();
    assert!(test_block.trigger());
    assert!(!test_block.trigger());
    test_block.reset();
    assert!(!test_block.triggered);
}

#[test]
fn furnace_generic_tick_syncs_lit_block_state() {
    let states = state_by_name();
    let (lit_name, lit) = states
        .iter()
        .find(|(name, _)| name.starts_with("minecraft:furnace[") && name.contains("lit=true"))
        .map(|(name, id)| (name.clone(), *id))
        .expect("lit furnace state");
    let unlit = states[&lit_name.replace("lit=true", "lit=false")];
    let mut world = DummyWorld::default();
    let pos = (4, 5, 6);
    world.states.insert(pos, lit);
    let mut entity = VanillaBlockEntity::from_kind(BlockEntityKind::Furnace);
    if let BlockEntityData::Furnace(furnace) = &mut entity.data {
        furnace.lit_time_remaining = 1;
    }
    let events = entity.tick(&mut world, pos, 100);
    assert_eq!(world.get_state(pos), unlit);
    assert!(events.iter().any(|event| matches!(
        event,
        BlockEntityEvent::SetBlockState { pos: event_pos, state, .. }
            if *event_pos == pos && *state == unlit
    )));
}
