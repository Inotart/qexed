//! Exact regression tests for vanilla 26.4.1 / protocol 779 block interactions.
//!
//! Bytecode ground truth: `joined-26.4.1.jar`, `net/minecraft/world/level/block/*Block.class`.
//! Wiki ground truth: `minecraft.wiki_en_all_full_2026-11.zim` and
//! `zh.minecraft.wiki_zh_all_2026-03.zim`.

use qexed_block::behavior::block_entities::{
    BlockEntityKind, BlockEntityStore, block_entity_for_kind,
};
use qexed_block::behavior::interactions::{
    ALL_FAMILIES, CloneOutcome, ContainerAction, DamageSource, DestroyContext,
    DestroyOutcome, Effect, EntityEffects, ExplosionOutcome, FAMILY_COUNT, FluidKind, FluidState,
    HeldItem, InteractionFamily, Menu, MovementKind, ProjectileOutcome, Sound, StateChange,
    UseResult, all_kinds_classified, block_kind_by_item, bucket_for_fluid, can_place_liquid,
    cauldron_liquid, clone_item_stack, entity_inside, fall_on, family, family_histogram,
    fluid_state, item_id_for_block_kind,
    has_menu, item_by_name, menu_for_block_entity, menu_provider, menu_provider_for_state,
    on_explosion_hit, on_projectile_hit, place_liquid, player_will_destroy,
    player_will_destroy_with_store, step_on, use_item_on, use_without_item,
    validate_all_kinds,
};
use qexed_block::{
    BLOCK_COUNT, BlockKind, BlockState, BlockWorldView, Facing, Prop, STATE_NAMES,
    UpdateFlags, UseContext, Value,
};
use std::collections::HashMap;

const POS: (i32, i32, i32) = (3, 64, -7);
const CTX: UseContext = UseContext { hand: 0, hit_face: Facing::North, sneaking: false };

#[derive(Default)]
struct TestWorld {
    states: HashMap<(i32, i32, i32), u32>,
    ticks: Vec<(i32, i32, i32, u32)>,
}

impl BlockWorldView for TestWorld {
    fn get_state(&self, pos: (i32, i32, i32)) -> u32 {
        *self.states.get(&pos).unwrap_or(&0)
    }
    fn set_state(&mut self, pos: (i32, i32, i32), state: u32, _flags: UpdateFlags) -> bool {
        self.states.insert(pos, state);
        true
    }
    fn schedule_tick(&mut self, pos: (i32, i32, i32), delay: u32) {
        self.ticks.push((pos.0, pos.1, pos.2, delay));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TestEntity {
    kind: BlockEntityKind,
    items: u32,
}

#[derive(Default)]
struct TestStore {
    entities: HashMap<(i32, i32, i32), TestEntity>,
}

impl TestStore {
    fn with(kind: BlockEntityKind, pos: (i32, i32, i32)) -> Self {
        let mut out = Self::default();
        out.entities.insert(pos, TestEntity { kind, items: 27 });
        out
    }
}

impl BlockEntityStore for TestStore {
    type Entity = TestEntity;
    fn get(&self, pos: (i32, i32, i32)) -> Option<&Self::Entity> {
        self.entities.get(&pos)
    }
    fn get_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut Self::Entity> {
        self.entities.get_mut(&pos)
    }
    fn insert(&mut self, pos: (i32, i32, i32), kind: BlockEntityKind, entity: Self::Entity) {
        debug_assert_eq!(entity.kind, kind);
        self.entities.insert(pos, entity);
    }
    fn remove(&mut self, pos: (i32, i32, i32)) -> Option<Self::Entity> {
        self.entities.remove(&pos)
    }
}

fn state(name: &str) -> BlockState {
    let full = format!("minecraft:{name}");
    let id = STATE_NAMES.iter().position(|s| *s == full)
        .unwrap_or_else(|| panic!("unknown vanilla state: {full}"));
    BlockState(id as u32)
}

fn item(name: &str) -> HeldItem {
    HeldItem {
        item: item_by_name(name),
        count: 1,
        durability: None,
    }
}

fn held_of_block(kind: BlockKind) -> HeldItem {
    HeldItem { item: item_id_for_block_kind(kind), count: 1, durability: None }
}

fn every_kind() -> impl Iterator<Item = BlockKind> {
    (0..BLOCK_COUNT as u16).map(|raw| {
        qexed_block::generated::kind_of(qexed_block::generated::BLOCK_FIRST_STATE[raw as usize])
    })
}

#[test]
fn all_1311_kinds_have_explicit_family() {
    assert_eq!(BLOCK_COUNT, 1311);
    assert_eq!(ALL_FAMILIES.len(), FAMILY_COUNT - 1);
    assert_eq!(ALL_FAMILIES[0], InteractionFamily::Air);
    let mut total = 0u32;
    let mut used = 0usize;
    for (idx, count) in family_histogram().iter().enumerate() {
        if idx == InteractionFamily::Unclassified as usize {
            assert_eq!(*count, 0, "unclassified kinds remain");
        }
        total += count;
        if *count > 0 {
            used += 1;
        }
    }
    assert_eq!(total, 1311);
    assert_eq!(used, 124, "expected all 124 named families to be represented");
    assert!(all_kinds_classified());
    // Representative tag / template / explicit assignments.
    assert_eq!(family(BlockKind::OakDoor), InteractionFamily::Door);
    assert_eq!(family(BlockKind::CopperDoor), InteractionFamily::Door);
    assert_eq!(family(BlockKind::OakTrapdoor), InteractionFamily::Trapdoor);
    assert_eq!(family(BlockKind::OakFenceGate), InteractionFamily::FenceGate);
    assert_eq!(family(BlockKind::StoneButton), InteractionFamily::Button);
    assert_eq!(family(BlockKind::Lever), InteractionFamily::Lever);
    assert_eq!(family(BlockKind::WhiteBed), InteractionFamily::Bed);
    assert_eq!(family(BlockKind::WhiteShulkerBox), InteractionFamily::ShulkerBox);
    assert_eq!(family(BlockKind::ExposedCopperChest), InteractionFamily::CopperChest);
    assert_eq!(family(BlockKind::OakSlab), InteractionFamily::Slab);
    assert_eq!(family(BlockKind::GrassBlock), InteractionFamily::Plain);
    assert_eq!(family(BlockKind::Stone), InteractionFamily::Plain);
    assert_eq!(family(BlockKind::Air), InteractionFamily::Air);
    // 26.4.1 contains no copper horn / shell block kinds.
    assert!(every_kind().all(|k| {
        !k.as_str().contains("horn") || k.as_str().contains("coral")
    }));
}

#[test]
fn tag_families_are_consistent() {
    use qexed_block::generated::tags as t;
    for kind in every_kind() {
        if t::is_doors(kind) { assert_eq!(family(kind), InteractionFamily::Door, "{kind:?}"); }
        if t::is_trapdoors(kind) { assert_eq!(family(kind), InteractionFamily::Trapdoor, "{kind:?}"); }
        if t::is_fence_gates(kind) { assert_eq!(family(kind), InteractionFamily::FenceGate, "{kind:?}"); }
        if t::is_buttons(kind) { assert_eq!(family(kind), InteractionFamily::Button, "{kind:?}"); }
        if t::is_pressure_plates(kind) {
            assert!(matches!(family(kind), InteractionFamily::PressurePlate | InteractionFamily::WeightedPressurePlate), "{kind:?}");
        }
        if t::is_beds(kind) { assert_eq!(family(kind), InteractionFamily::Bed, "{kind:?}"); }
        if t::is_all_hanging_signs(kind) { assert_eq!(family(kind), InteractionFamily::HangingSign, "{kind:?}"); }
        else if t::is_all_signs(kind) { assert_eq!(family(kind), InteractionFamily::Sign, "{kind:?}"); }
        if t::is_banners(kind) { assert_eq!(family(kind), InteractionFamily::Banner, "{kind:?}"); }
        if t::is_skulls(kind) { assert_eq!(family(kind), InteractionFamily::Skull, "{kind:?}"); }
        if t::is_candle_cakes(kind) { assert_eq!(family(kind), InteractionFamily::CandleCake, "{kind:?}"); }
        if t::is_candles(kind) { assert_eq!(family(kind), InteractionFamily::Candle, "{kind:?}"); }
        if t::is_rails(kind) && kind != BlockKind::DetectorRail {
            assert_eq!(family(kind), InteractionFamily::Rail, "{kind:?}");
        }
        if t::is_slabs(kind) { assert_eq!(family(kind), InteractionFamily::Slab, "{kind:?}"); }
        if t::is_stairs(kind) { assert_eq!(family(kind), InteractionFamily::Stair, "{kind:?}"); }
        if t::is_walls(kind) { assert_eq!(family(kind), InteractionFamily::Wall, "{kind:?}"); }
        if t::is_fences(kind) { assert_eq!(family(kind), InteractionFamily::Fence, "{kind:?}"); }
        if t::is_waterloggable(kind) {
            assert_ne!(family(kind), InteractionFamily::Plain, "waterloggable {kind:?} lost its family");
        }
    }
}

#[test]
fn additional_family_regressions() {
    let world = TestWorld::default();

    // Chiseled bookshelf: empty hand takes a book from the occupied slot.
    let shelf_full = state("chiseled_bookshelf[facing=north,slot_0_occupied=true,slot_1_occupied=false,slot_2_occupied=false,slot_3_occupied=false,slot_4_occupied=false,slot_5_occupied=false]");
    let out = use_without_item(shelf_full, &world, POS, &CTX).unwrap();
    assert_eq!(out.container, Some(ContainerAction::TakeBook { slot: 0 }));
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Slot0Occupied, Value::False));
    assert_eq!(out.sound, Some(Sound::ChiseledBookshelfPickBook));

    // Shelf: placing and taking items.
    let oak_shelf = state("oak_shelf[facing=north,powered=false,side_chain=right,waterlogged=false]");
    let out = use_item_on(oak_shelf, &world, POS, &CTX, item("book")).unwrap();
    assert_eq!(out.container, Some(ContainerAction::InsertShelfItem));
    assert_eq!(out.sound, Some(Sound::ShelfPlaceItem));
    assert_eq!(out.block_entity, Some(BlockEntityKind::Shelf));

    // Copper golem statue: axe updates pose / releases golem; honeycomb waxes.
    let statue = state("copper_golem_statue[copper_golem_pose=standing,facing=north,waterlogged=false]");
    let out = use_item_on(statue, &world, POS, &CTX, item("iron_axe")).unwrap();
    assert_eq!(out.container, Some(ContainerAction::RemoveCopperGolemStatue));
    assert_eq!(out.effect, Some(Effect::ReleaseCopperGolem));
    assert_eq!(out.consumed.durability, 1);

    // Sign dye, suspicious sand brush, cauldron water bucket & dye.
    let sign = state("oak_sign[rotation=0,waterlogged=false]");
    assert_eq!(use_item_on(sign, &world, POS, &CTX, item("red_dye")).unwrap().container,
        Some(ContainerAction::DyeBlock));
    let suspicious = state("suspicious_sand[dusted=0]");
    let out = use_item_on(suspicious, &world, POS, &CTX, item("brush")).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Dusted, Value::V1));
    assert_eq!(out.sound, Some(Sound::BrushBrush));
    let cauldron = state("cauldron");
    let out = use_item_on(cauldron, &world, POS, &CTX, item("water_bucket")).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Level, Value::V3));
    assert_eq!(out.consumed.replacement, item_by_name("bucket"));
    let water_cauldron = state("water_cauldron[level=2]");
    let out = use_item_on(water_cauldron, &world, POS, &CTX, item("red_dye")).unwrap();
    assert_eq!(out.container, Some(ContainerAction::DyeCauldron));

    // Piston head clone maps sticky/normal;nether portal drops nothing.
    let piston_head = state("piston_head[facing=north,short=false,type=normal]");
    assert_eq!(clone_item_stack(piston_head, &world, POS).item, item_id_for_block_kind(BlockKind::Piston));
    let sticky_head = state("piston_head[facing=north,short=false,type=sticky]");
    assert_eq!(clone_item_stack(sticky_head, &world, POS).item, item_id_for_block_kind(BlockKind::StickyPiston));

    // Tall grass / large fern drop short grass / fern when harvested with shears.
    let shears = DestroyContext { main_hand: item_by_name("shears"), has_correct_tool: true, ..DestroyContext::default() };
    assert_eq!(player_will_destroy(state("tall_grass[half=lower]"), &world, POS, &shears).drop,
        item_by_name("short_grass"));
    assert_eq!(player_will_destroy(state("large_fern[half=lower]"), &world, POS, &shears).drop,
        item_by_name("fern"));

    // Bell / TNT projectile hits.
    let bell_hit = on_projectile_hit(state("bell[attachment=ceiling,facing=north,powered=false]"),
        &world, POS, Facing::North, false);
    assert_eq!(bell_hit.sound, Some(Sound::BellHit));
    let tnt_hit = on_projectile_hit(state("tnt[unstable=false]"), &world, POS, Facing::North, true);
    assert_eq!(tnt_hit.effects.as_slice()[0], Effect::IgniteTnt);
}

#[test]
fn all_1311_kinds_dispatch_without_panic() {
    let world = TestWorld::default();
    validate_all_kinds(&world, POS);

    let items = [
        item("water_bucket"), item("lava_bucket"), item("glass_bottle"),
        item("shears"), item("flint_and_steel"), item("fire_charge"),
        item("iron_axe"), item("bone_meal"), item("brush"), item("glowstone"),
        item("honeycomb"), item("book"), item("music_disc_cat"),
        item("white_dye"), item("candle"), item("brick"), item("bucket"),
        held_of_block(BlockKind::Dandelion), held_of_block(BlockKind::WhiteCandle),
    ];
    for kind in every_kind() {
        let st = BlockState(kind.first_state_id());
        for held in items {
            let _ = use_item_on(st, &world, POS, &CTX, held);
        }
        let _ = menu_provider_for_state(st);
        let _ = cauldron_liquid(st);
        let _ = bucket_for_fluid(FluidKind::Water);
        let _ = block_kind_by_item(held_of_block(BlockKind::Dandelion).item.unwrap());
        let sneaking = UseContext { sneaking: true, ..CTX };
        let _ = step_on(st, &world, POS, true);
        let _ = use_item_on(st, &world, POS, &sneaking, HeldItem::EMPTY);
    }
}

#[test]
fn menu_provider_aligns_with_block_entity_kind() {
    assert_eq!(menu_provider(BlockKind::Chest), Some(Menu::Generic9x3));
    assert_eq!(menu_provider(BlockKind::TrappedChest), Some(Menu::Generic9x3));
    assert_eq!(menu_provider(BlockKind::Barrel), Some(Menu::Generic9x3));
    assert_eq!(menu_provider(BlockKind::EnderChest), Some(Menu::Generic9x3));
    assert_eq!(menu_provider(BlockKind::CopperChest), Some(Menu::Generic9x3));
    assert_eq!(menu_provider(BlockKind::ShulkerBox), Some(Menu::ShulkerBox));
    assert_eq!(menu_provider(BlockKind::Hopper), Some(Menu::Hopper));
    assert_eq!(menu_provider(BlockKind::Crafter), Some(Menu::Crafter3x3));
    assert_eq!(menu_provider(BlockKind::Furnace), Some(Menu::Furnace));
    assert_eq!(menu_provider(BlockKind::BlastFurnace), Some(Menu::BlastFurnace));
    assert_eq!(menu_provider(BlockKind::Smoker), Some(Menu::Smoker));
    assert_eq!(menu_provider(BlockKind::BrewingStand), Some(Menu::BrewingStand));
    assert_eq!(menu_provider(BlockKind::Beacon), Some(Menu::Beacon));
    assert_eq!(menu_provider(BlockKind::Anvil), Some(Menu::Anvil));
    assert_eq!(menu_provider(BlockKind::Grindstone), Some(Menu::Grindstone));
    assert_eq!(menu_provider(BlockKind::Loom), Some(Menu::Loom));
    assert_eq!(menu_provider(BlockKind::CartographyTable), Some(Menu::CartographyTable));
    assert_eq!(menu_provider(BlockKind::Stonecutter), Some(Menu::Stonecutter));
    assert_eq!(menu_provider(BlockKind::SmithingTable), Some(Menu::Smithing));
    assert_eq!(menu_provider(BlockKind::CraftingTable), Some(Menu::Crafting));
    assert_eq!(menu_provider(BlockKind::EnchantingTable), Some(Menu::Enchantment));
    assert_eq!(menu_provider(BlockKind::Lectern), Some(Menu::Lectern));
    assert_eq!(menu_provider(BlockKind::FlowerPot), None);
    assert_eq!(menu_provider(BlockKind::ChiseledBookshelf), None);
    assert_eq!(menu_provider(BlockKind::OakShelf), None);
    assert_eq!(menu_provider(BlockKind::Jukebox), None);
    assert_eq!(menu_provider(BlockKind::NoteBlock), None);
    assert_eq!(menu_provider(BlockKind::Beehive), None);

    // Alignment check across all 1311 kinds.
    for kind in every_kind() {
        if let Some(menu) = menu_provider(kind) {
            assert!(has_menu(kind));
            if let Some(be) = block_entity_for_kind(kind) {
                assert_eq!(menu_for_block_entity(be), Some(menu), "{kind:?} be={be:?}");
                assert_eq!(menu_provider(kind), menu_for_block_entity(be), "{kind:?} be={be:?}");
            }
        }
    }
    assert_eq!(menu_provider_for_state(state("lectern[facing=north,has_book=false,powered=false]")), None);
    assert_eq!(menu_provider_for_state(state("lectern[facing=north,has_book=true,powered=false]")), Some(Menu::Lectern));
}

#[test]
fn door_trapdoor_and_fence_gate_use() {
    let world = TestWorld::default();
    let door = state("oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]");
    let out = use_without_item(door, &world, POS, &CTX).unwrap();
    assert_eq!(out.result, UseResult::Success);
    assert_eq!(out.change_count, 2);
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Open, Value::True));
    assert_eq!(out.state_changes_slice()[1], StateChange::at((0, 1, 0), Prop::Open, Value::True));
    assert_eq!(out.sound, Some(Sound::WoodenDoorOpen));
    assert_eq!(out.flags, UpdateFlags::CLIENTS.with(UpdateFlags::INTERNALS));
    // Iron/copper doors cannot be opened by hand (BlockSetType.canOpenByHand).
    assert!(use_without_item(
        state("iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]"),
        &world, POS, &CTX
    ).is_none());

    let trap = state("oak_trapdoor[facing=north,half=top,open=false,powered=false,waterlogged=false]");
    let out = use_without_item(trap, &world, POS, &CTX).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Open, Value::True));
    assert_eq!(out.sound, Some(Sound::WoodenTrapdoorOpen));

    let gate = state("oak_fence_gate[facing=north,in_wall=false,open=false,powered=false]");
    let ctx_east = UseContext { hit_face: Facing::East, ..CTX };
    let out = use_without_item(gate, &world, POS, &ctx_east).unwrap();
    assert_eq!(out.change_count, 2);
    assert_eq!(out.state_changes_slice()[1], StateChange::here(Prop::Open, Value::True));
    assert_eq!(out.sound, Some(Sound::FenceGateOpen));
    let open_gate = state("oak_fence_gate[facing=north,in_wall=false,open=true,powered=false]");
    let out = use_without_item(open_gate, &world, POS, &CTX).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Open, Value::False));
    assert_eq!(out.sound, Some(Sound::FenceGateClose));
}

#[test]
fn redstone_interactive_blocks() {
    let world = TestWorld::default();
    let stone_button = state("stone_button[face=floor,facing=north,powered=false]");
    let out = use_without_item(stone_button, &world, POS, &CTX).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Powered, Value::True));
    assert_eq!(out.schedule_tick, Some(10));
    assert_eq!(out.sound, Some(Sound::StoneButtonPress));
    let powered_button = state("stone_button[face=floor,facing=north,powered=true]");
    assert_eq!(use_without_item(powered_button, &world, POS, &CTX).unwrap().result, UseResult::Consume);

    let wood_button = state("oak_button[face=wall,facing=north,powered=false]");
    assert_eq!(use_without_item(wood_button, &world, POS, &CTX).unwrap().schedule_tick, Some(20));

    let lever = state("lever[face=floor,facing=north,powered=false]");
    let out = use_without_item(lever, &world, POS, &CTX).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Powered, Value::True));
    assert_eq!(out.sound, Some(Sound::LeverClick));

    let repeater = state("repeater[delay=1,facing=north,locked=false,powered=false]");
    assert_eq!(
        use_without_item(repeater, &world, POS, &CTX).unwrap().state_changes_slice()[0],
        StateChange::here(Prop::Delay, Value::V2),
    );
    let comparator = state("comparator[facing=north,mode=compare,powered=false]");
    assert_eq!(
        use_without_item(comparator, &world, POS, &CTX).unwrap().state_changes_slice()[0],
        StateChange::here(Prop::Mode, Value::Subtract),
    );
    let detector = state("daylight_detector[inverted=false,power=0]");
    assert_eq!(
        use_without_item(detector, &world, POS, &CTX).unwrap().state_changes_slice()[0],
        StateChange::here(Prop::Inverted, Value::True),
    );
}

#[test]
fn menu_containers_and_item_interactions() {
    let world = TestWorld::default();
    let chest = state("chest[facing=north,type=single,waterlogged=false]");
    let out = use_without_item(chest, &world, POS, &CTX).unwrap();
    assert_eq!(out.menu, Some(Menu::Generic9x3));
    assert_eq!(out.block_entity, Some(BlockEntityKind::Chest));
    assert_eq!(out.container, Some(ContainerAction::OpenMenu(Menu::Generic9x3)));
    assert_eq!(out.sound, Some(Sound::ChestOpen));

    // Cake: eat, then add candle.
    let cake = state("cake[bites=0]");
    let out = use_without_item(cake, &world, POS, &CTX).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Bites, Value::V1));
    assert_eq!(out.container, Some(ContainerAction::EatCake));
    assert_eq!(block_kind_by_item(item_by_name("white_candle").unwrap()), Some(BlockKind::WhiteCandle));
    let out = use_item_on(cake, &world, POS, &CTX, held_of_block(BlockKind::WhiteCandle)).unwrap();
    assert_eq!(out.sound, Some(Sound::CakeAddCandle));
    assert_eq!(out.replacement_kind, Some(BlockKind::WhiteCandleCake));
    assert_eq!(out.consumed.count, 1);
    assert_eq!(
        use_without_item(state("cake[bites=6]"), &world, POS, &CTX).unwrap().replacement_kind,
        Some(BlockKind::Air),
    );

    // Lectern book placement, jukebox record insertion/ejection.
    let lectern = state("lectern[facing=north,has_book=false,powered=false]");
    let out = use_item_on(lectern, &world, POS, &CTX, item("written_book")).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::HasBook, Value::True));
    assert_eq!(out.container, Some(ContainerAction::InsertItemIntoBlockEntity));
    let jukebox = state("jukebox[has_record=false,playlist_mode=false]");
    let out = use_item_on(jukebox, &world, POS, &CTX, item("music_disc_cat")).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::HasRecord, Value::True));
    assert_eq!(out.container, Some(ContainerAction::InsertRecord));
    let jukebox_full = state("jukebox[has_record=true,playlist_mode=false]");
    assert_eq!(
        use_without_item(jukebox_full, &world, POS, &CTX).unwrap().container,
        Some(ContainerAction::EjectRecord),
    );

    // Flower pot: insert dandelion / take flower.
    let pot = state("flower_pot");
    let out = use_item_on(pot, &world, POS, &CTX, held_of_block(BlockKind::Dandelion)).unwrap();
    assert_eq!(out.replacement_kind, Some(BlockKind::PottedDandelion));
    assert_eq!(out.container, Some(ContainerAction::InsertFlower));
    let out = use_without_item(state("potted_dandelion"), &world, POS, &CTX).unwrap();
    assert_eq!(out.replacement_kind, Some(BlockKind::FlowerPot));
    assert_eq!(out.container, Some(ContainerAction::TakeFlower));

    // Composter fill / extract produce.
    let composter = state("composter[level=0]");
    let out = use_item_on(composter, &world, POS, &CTX, held_of_block(BlockKind::Wheat)).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Level, Value::V1));
    assert_eq!(out.sound, Some(Sound::ComposterFill));
    let full = state("composter[level=8]");
    let out = use_without_item(full, &world, POS, &CTX).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Level, Value::V0));
    assert_eq!(out.sound, Some(Sound::ComposterEmpty));

    // Beehive shears and glass bottle (honey level >= 5).
    let beehive = state("beehive[facing=north,honey_level=5]");
    let out = use_item_on(beehive, &world, POS, &CTX, item("shears")).unwrap();
    assert_eq!(out.sound, Some(Sound::BeehiveShear));
    assert_eq!(out.consumed.durability, 1);
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::HoneyLevel, Value::V0));
    let out = use_item_on(beehive, &world, POS, &CTX, item("glass_bottle")).unwrap();
    assert_eq!(out.consumed.replacement, item_by_name("honey_bottle"));
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::HoneyLevel, Value::V2));

    // Campfire douse, respawn anchor charge, bell ring, note block tune.
    let campfire = state("campfire[facing=north,lit=true,signal_fire=false,waterlogged=false]");
    let out = use_item_on(campfire, &world, POS, &CTX, item("water_bucket")).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Lit, Value::False));
    assert_eq!(out.state_changes_slice()[1], StateChange::here(Prop::Waterlogged, Value::True));
    assert_eq!(out.consumed.replacement, item_by_name("bucket"));
    let anchor = state("respawn_anchor[charges=0]");
    let out = use_item_on(anchor, &world, POS, &CTX, item("glowstone")).unwrap();
    assert_eq!(out.state_changes_slice()[0], StateChange::here(Prop::Charges, Value::V1));
    assert_eq!(out.sound, Some(Sound::RespawnAnchorCharge));
    assert_eq!(use_without_item(state("bell[attachment=ceiling,facing=north,powered=false]"), &world, POS, &CTX)
        .unwrap().effect, Some(Effect::RingBell));
    assert_eq!(
        use_without_item(state("note_block[instrument=harp,note=0,powered=false]"), &world, POS, &CTX)
            .unwrap().state_changes_slice()[0],
        StateChange::here(Prop::Note, Value::V1),
    );

    // Chiseled bookshelf / shelf / decorated pot / copper wax & scrape.
    let bookshelf = state("chiseled_bookshelf[facing=north,slot_0_occupied=false,slot_1_occupied=false,slot_2_occupied=false,slot_3_occupied=false,slot_4_occupied=false,slot_5_occupied=false]");
    let out = use_item_on(bookshelf, &world, POS, &CTX, item("book")).unwrap();
    assert_eq!(out.container, Some(ContainerAction::InsertBook { slot: 0 }));
    assert_eq!(out.sound, Some(Sound::ChiseledBookshelfPlaceBook));
    let pot = state("decorated_pot[cracked=false,facing=north,waterlogged=false]");
    let out = use_item_on(pot, &world, POS, &CTX, item("angler_pottery_sherd")).unwrap();
    assert_eq!(out.sound, Some(Sound::DecoratedPotInsert));
    assert_eq!(out.block_entity, Some(BlockEntityKind::DecoratedPot));
    let copper = state("copper_block");
    let out = use_item_on(copper, &world, POS, &CTX, item("honeycomb")).unwrap();
    assert_eq!(out.container, Some(ContainerAction::WaxCopper));
    assert_eq!(out.replacement_kind, Some(BlockKind::WaxedCopperBlock));
    let out = use_item_on(state("waxed_exposed_copper"), &world, POS, &CTX, item("iron_axe")).unwrap();
    assert_eq!(out.container, Some(ContainerAction::UnwaxCopper));
    assert_eq!(out.replacement_kind, Some(BlockKind::ExposedCopper));
}

#[test]
fn destroy_two_part_and_clone_item_stack() {
    let world = TestWorld::default();
    let ctx = DestroyContext { has_correct_tool: true, ..DestroyContext::default() };

    let door_lower = state("oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]");
    let out = player_will_destroy(door_lower, &world, POS, &ctx);
    assert_eq!(out.companion, Some((0, 1, 0)));
    assert_eq!(out.drop, item_id_for_block_kind(BlockKind::OakDoor));
    assert_eq!(out.companion_drop, None);

    let bed_foot = state("white_bed[facing=north,occupied=false,part=foot]");
    let out = player_will_destroy(bed_foot, &world, POS, &ctx);
    assert_eq!(out.companion, Some((0, 0, -1))); // facing north = (0,0,-1)
    assert_eq!(out.drop, item_id_for_block_kind(BlockKind::WhiteBed));
    assert!(!out.suppress_drop);
    let bed_head = state("white_bed[facing=north,occupied=false,part=head]");
    assert!(player_will_destroy(bed_head, &world, POS, &ctx).suppress_drop);

    let sunflower = state("sunflower[half=lower]");
    let out = player_will_destroy(sunflower, &world, POS, &ctx);
    assert_eq!(out.companion, Some((0, 1, 0)));
    assert!(out.suppress_drop);
    let shears_ctx = DestroyContext { main_hand: item_by_name("shears"), ..ctx };
    let out = player_will_destroy(sunflower, &world, POS, &shears_ctx);
    assert_eq!(out.drop, item_id_for_block_kind(BlockKind::Sunflower));

    // Double plant drop mapping for tall grass / large fern / tall seagrass.
    assert_eq!(clone_item_stack(state("tall_grass[half=lower]"), &world, POS).item, item_by_name("short_grass"));
    assert_eq!(clone_item_stack(state("large_fern[half=lower]"), &world, POS).item, item_by_name("fern"));
    assert_eq!(clone_item_stack(state("tall_seagrass[half=lower]"), &world, POS).item, item_by_name("seagrass"));
    assert_eq!(clone_item_stack(state("sweet_berry_bush[age=3]"), &world, POS).item, item_by_name("sweet_berries"));
    assert_eq!(clone_item_stack(state("cave_vines[age=1,berries=true]"), &world, POS).item, item_by_name("glow_berries"));
    assert_eq!(clone_item_stack(state("wheat[age=7]"), &world, POS).item, item_by_name("wheat_seeds"));
    assert_eq!(clone_item_stack(state("potatoes[age=7]"), &world, POS).item, item_by_name("potato"));
    assert_eq!(clone_item_stack(state("candle_cake[lit=false]"), &world, POS).item, item_by_name("cake"));
    assert_eq!(clone_item_stack(state("potted_dandelion"), &world, POS).item, item_by_name("dandelion"));
    assert!(player_will_destroy(state("wheat[age=7]"), &world, POS, &ctx).companion.is_none());
    assert_eq!(clone_item_stack(state("frosted_ice[age=3]"), &world, POS).item, None);
    assert_eq!(clone_item_stack(state("nether_portal[axis=x]"), &world, POS).item, None);
    let hive_clone = clone_item_stack(state("beehive[facing=north,honey_level=4]"), &world, POS);
    assert_eq!(hive_clone.honey_level, Some(4));
    let light_clone = clone_item_stack(state("light[level=11,waterlogged=false]"), &world, POS);
    assert_eq!(light_clone.light_level, Some(11));
    let _: CloneOutcome = hive_clone;
}

#[test]
fn block_entity_store_preserves_items_and_bye_semantics() {
    let world = TestWorld::default();
    let shulker = state("shulker_box[facing=north]");
    let mut store = TestStore::with(BlockEntityKind::ShulkerBox, POS);
    let out: DestroyOutcome = player_will_destroy_with_store(
        shulker, &world, POS, &DestroyContext::default(), &mut store,
    );
    assert!(out.preserve_block_entity);
    assert!(out.drop_contents);
    assert_eq!(out.drop, item_id_for_block_kind(BlockKind::ShulkerBox));
    assert!(store.get(POS).is_none(), "vanilla shulker removes block entity on break");

    let mut bee_store = TestStore::with(BlockEntityKind::Beehive, POS);
    let out = player_will_destroy_with_store(
        state("beehive[facing=north,honey_level=5]"),
        &world, POS, &DestroyContext::default(), &mut bee_store,
    );
    assert!(out.anger_bees);
    assert_eq!(out.drop, item_id_for_block_kind(BlockKind::Beehive));
    assert!(bee_store.get(POS).is_some());

    let mut pot_store = TestStore::with(BlockEntityKind::DecoratedPot, POS);
    let out = player_will_destroy_with_store(
        state("decorated_pot[cracked=false,facing=north,waterlogged=false]"),
        &world, POS, &DestroyContext { main_hand: item_by_name("brush"), ..DestroyContext::default() },
        &mut pot_store,
    );
    assert!(out.crack_decorated_pot);
    assert!(out.preserve_block_entity);

    let tripwire = state("tripwire[attached=false,disarmed=false,east=false,north=false,powered=false,south=false,west=false]");
    let out = player_will_destroy(tripwire, &world, POS, &DestroyContext::default());
    assert!(out.disarm_tripwire);
    assert!(out.suppress_drop);
    let tnt_creative = player_will_destroy(state("tnt[unstable=false]"), &world, POS,
        &DestroyContext { creative: true, ..DestroyContext::default() });
    assert!(tnt_creative.prime_tnt);
    assert!(tnt_creative.suppress_drop);
}

#[test]
fn entity_effects_match_vanilla_bytecode() {
    let world = TestWorld::default();
    let cactus = entity_inside(state("cactus[age=0]"), &world, POS);
    assert_eq!(cactus.as_slice()[0], Effect::Damage { source: DamageSource::Cactus, amount: 1.0, interval_ticks: 1 });
    assert_eq!(cactus.as_slice()[1], Effect::DestroyDroppedItem);

    let berries = entity_inside(state("sweet_berry_bush[age=3]"), &world, POS);
    assert_eq!(berries.as_slice()[0], Effect::Slow { speed_factor: 0.8, jump_factor: 0.8 });
    assert_eq!(berries.as_slice()[1], Effect::Damage { source: DamageSource::SweetBerryBush, amount: 1.0, interval_ticks: 1 });
    assert_eq!(entity_inside(state("sweet_berry_bush[age=1]"), &world, POS).len, 1);

    assert_eq!(step_on(state("magma_block"), &world, POS, false).as_slice()[0],
        Effect::Damage { source: DamageSource::HotFloor, amount: 1.0, interval_ticks: 20 });
    assert!(step_on(state("magma_block"), &world, POS, true).is_empty());

    assert_eq!(step_on(state("slime_block"), &world, POS, false).as_slice()[0],
        Effect::StepBounce { horizontal_factor: 0.4, vertical_factor: 0.2 });
    assert_eq!(fall_on(state("slime_block"), &world, POS, 10.0).as_slice()[0],
        Effect::Bounce { restitution: 1.0 });
    assert_eq!(fall_on(state("honey_block"), &world, POS, 10.0).as_slice()[0],
        Effect::FallDamageMultiplier(0.2));
    assert_eq!(fall_on(state("hay_block[axis=y]"), &world, POS, 10.0).as_slice()[0],
        Effect::FallDamageMultiplier(0.2));
    let honey = entity_inside(state("honey_block"), &world, POS);
    assert_eq!(honey.as_slice()[0], Effect::Slow { speed_factor: 0.4, jump_factor: 0.5 });
    assert_eq!(entity_inside(state("cobweb"), &world, POS).as_slice()[0],
        Effect::Slow { speed_factor: 0.25, jump_factor: 0.05 });
    let powder = entity_inside(state("powder_snow"), &world, POS);
    assert_eq!(powder.as_slice()[1], Effect::Extinguish);
    assert_eq!(powder.as_slice()[2], Effect::Freeze { ticks: 140 });

    assert_eq!(entity_inside(state("bubble_column[drag=false]"), &world, POS).as_slice()[0],
        Effect::Movement { kind: MovementKind::BubbleUp, strength: 0.02 });
    assert_eq!(entity_inside(state("bubble_column[drag=true]"), &world, POS).as_slice()[0],
        Effect::Movement { kind: MovementKind::BubbleDown, strength: 0.02 });
    assert_eq!(entity_inside(
        state("campfire[facing=north,lit=true,signal_fire=false,waterlogged=false]"), &world, POS
    ).as_slice()[0], Effect::Damage { source: DamageSource::Campfire, amount: 1.0, interval_ticks: 20 });
    assert!(entity_inside(
        state("campfire[facing=north,lit=false,signal_fire=false,waterlogged=true]"), &world, POS
    ).is_empty());
    assert_eq!(entity_inside(state("lava[level=0]"), &world, POS).as_slice()[1],
        Effect::Damage { source: DamageSource::Lava, amount: 4.0, interval_ticks: 20 });
    assert_eq!(entity_inside(state("wither_rose"), &world, POS).as_slice()[0],
        Effect::Damage { source: DamageSource::Wither, amount: 2.0, interval_ticks: 20 });

    assert_eq!(entity_inside(state("stone_pressure_plate[powered=true]"), &world, POS).as_slice()[0],
        Effect::TriggerRedstone { power: 15 });
    assert_eq!(entity_inside(state("tripwire[attached=true,disarmed=false,east=true,north=true,powered=true,south=true,west=true]"), &world, POS).as_slice()[0],
        Effect::TriggerRedstone { power: 15 });
    assert_eq!(step_on(state("sculk_sensor[power=0,sculk_sensor_phase=inactive,waterlogged=false]"), &world, POS, false).as_slice()[0],
        Effect::Vibrate { event: qexed_block::behavior::interactions::GameEvent::Step });
    assert_eq!(step_on(state("sculk_shrieker[can_summon=false,shrieking=false,waterlogged=false]"), &world, POS, false).as_slice()[0],
        Effect::SculkShriek);
    assert_eq!(fall_on(state("pointed_dripstone[thickness=tip,vertical_direction=up,waterlogged=false]"), &world, POS, 5.0).as_slice()[0],
        Effect::Damage { source: DamageSource::Fall, amount: 2.0, interval_ticks: 0 });
    assert!(fall_on(state("farmland[moisture=0]"), &world, POS, 0.3).is_empty());
    assert_eq!(fall_on(state("farmland[moisture=0]"), &world, POS, 2.0).as_slice()[0], Effect::TrampleCrop);
    assert_eq!(entity_inside(state("nether_portal[axis=x]"), &world, POS).as_slice()[0],
        Effect::PortalTeleport { portal: qexed_block::behavior::interactions::PortalKind::Nether });
    assert!(EntityEffects::EMPTY.is_empty());
}

#[test]
fn projectile_and_explosion_outcomes() {
    let world = TestWorld::default();
    let bell: ProjectileOutcome = on_projectile_hit(
        state("bell[attachment=ceiling,facing=north,powered=false]"), &world, POS, Facing::North, false
    );
    assert_eq!(bell.sound, Some(Sound::BellHit));
    assert_eq!(bell.effects.as_slice()[0], Effect::RingBell);

    let target = on_projectile_hit(state("target[power=0]"), &world, POS, Facing::North, false);
    assert_eq!(target.effects.as_slice()[0], Effect::TriggerRedstone { power: 15 });

    let candle = on_projectile_hit(state("white_candle[candles=1,lit=false,waterlogged=false]"),
        &world, POS, Facing::Up, true);
    assert_eq!(candle.state_changes_slice()[0], StateChange::here(Prop::Lit, Value::True));

    let drip = on_projectile_hit(state("pointed_dripstone[thickness=tip,vertical_direction=up,waterlogged=false]"),
        &world, POS, Facing::North, false);
    assert!(drip.break_block);

    let door = state("oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]");
    let boom: Option<ExplosionOutcome> = on_explosion_hit(door, &world, POS, true);
    assert_eq!(boom.unwrap().state_changes_slice()[0], StateChange::here(Prop::Open, Value::True));
    assert!(on_explosion_hit(door, &world, POS, false).is_none());
    let iron = state("iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]");
    assert!(on_explosion_hit(iron, &world, POS, true).is_none());
    let gate = state("oak_fence_gate[facing=north,in_wall=false,open=false,powered=false]");
    assert_eq!(
        on_explosion_hit(gate, &world, POS, true).unwrap().state_changes_slice()[0],
        StateChange::here(Prop::Open, Value::True),
    );
    assert!(on_explosion_hit(state("beehive[facing=north,honey_level=3]"), &world, POS, true)
        .unwrap().anger_bees);
}

#[test]
fn fluid_states_and_liquid_placement() {
    let world = TestWorld::default();
    assert_eq!(fluid_state(state("water[level=0]")), FluidState::WATER_SOURCE);
    assert_eq!(fluid_state(state("water[level=3]")), FluidState { amount: 5, ..FluidState::WATER_SOURCE });
    assert_eq!(fluid_state(state("water[level=8]")), FluidState { amount: 8, falling: true, ..FluidState::WATER_SOURCE });
    assert_eq!(fluid_state(state("lava[level=0]")), FluidState::LAVA_SOURCE);
    assert_eq!(fluid_state(state("oak_slab[type=bottom,waterlogged=true]")), FluidState::WATER_SOURCE);
    assert_eq!(fluid_state(state("oak_slab[type=bottom,waterlogged=false]")), FluidState::EMPTY);
    assert!(fluid_state(state("bubble_column[drag=true]")).drag_down);
    assert_eq!(fluid_state(state("kelp[age=0]")), FluidState::WATER_SOURCE);
    assert_eq!(fluid_state(state("seagrass")), FluidState::WATER_SOURCE);
    assert_eq!(fluid_state(state("water_cauldron[level=2]")), FluidState::EMPTY);
    assert_eq!(cauldron_liquid(state("water_cauldron[level=2]")),
        FluidState { kind: FluidKind::Water, amount: 2, falling: false, drag_down: false });

    let dry_slab = state("oak_slab[type=bottom,waterlogged=false]");
    let wet_slab = state("oak_slab[type=bottom,waterlogged=true]");
    let double_slab = state("oak_slab[type=double,waterlogged=false]");
    assert!(can_place_liquid(dry_slab, FluidKind::Water));
    assert!(!can_place_liquid(wet_slab, FluidKind::Water));
    assert!(!can_place_liquid(double_slab, FluidKind::Water));
    assert!(!can_place_liquid(state("kelp[age=0]"), FluidKind::Water));
    assert!(!can_place_liquid(state("lava[level=0]"), FluidKind::Water));
    assert!(can_place_liquid(state("cauldron"), FluidKind::Water));
    assert_eq!(place_liquid(dry_slab, &world, POS, FluidKind::Water, true, UpdateFlags::ALL),
        Some(wet_slab));
    let campfire_off = state("campfire[facing=north,lit=false,signal_fire=false,waterlogged=false]");
    let placed = place_liquid(campfire_off, &world, POS, FluidKind::Water, true, UpdateFlags::ALL).unwrap();
    assert!(placed.is_waterlogged());
    assert!(!matches!(placed.get(Prop::Lit), Some(Value::True)));
    let cauldron = state("cauldron");
    let filled = place_liquid(cauldron, &world, POS, FluidKind::Water, true, UpdateFlags::ALL).unwrap();
    assert_eq!(filled.kind(), BlockKind::WaterCauldron);
    assert_eq!(filled.get(Prop::Level), Some(Value::V3));
}
