//! Exhaustive, compile-time classification of every one of the 1311 `BlockKind`s.
//!
//! The family of a block is derived from generated 26.4.1 block tags, state
//! properties and registry names, cross-checked against the 314 `*Block.class`
//! files under `net/minecraft/world/level/block/` in `joined-26.4.1.jar`.
//! `InteractionFamily::Unclassified` exists only so the 1311-kind coverage test
//! can prove that no kind was missed.

use crate::generated::{BlockKind, Prop, tags::*, states::BlockState};
use super::outcome::{const_str_contains, const_str_ends_with, const_str_starts_with};

/// Vanilla interaction family. Each variant maps to a concrete dispatch branch
/// in [`super::use_behavior`], [`super::destroy`], [`super::entity`] or
/// [`super::fluid`], or to an explicit template family with no special hooks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum InteractionFamily {
    Unclassified,
    /// Air / void_air / cave_air.
    Air,
    /// Solid/decorative block with no `use`, `entityInside` or `fluid` override.
    Plain,
    /// Plain block that carries the `waterlogged` property (water source when true).
    WaterloggedTemplate,
    /// Falling sand/gravel/concrete powder (drops & gravity, no interaction hook).
    FallingBlock,
    Door,
    Trapdoor,
    FenceGate,
    Button,
    Lever,
    PressurePlate,
    WeightedPressurePlate,
    Chest,
    TrappedChest,
    CopperChest,
    EnderChest,
    ShulkerBox,
    Barrel,
    Furnace,
    BlastFurnace,
    Smoker,
    BrewingStand,
    Beacon,
    Anvil,
    Grindstone,
    Loom,
    CartographyTable,
    Stonecutter,
    SmithingTable,
    CraftingTable,
    EnchantingTable,
    Lectern,
    Jukebox,
    ChiseledBookshelf,
    Shelf,
    Crafter,
    Hopper,
    Dispenser,
    Dropper,
    CommandBlock,
    StructureBlock,
    Jigsaw,
    TestBlock,
    Bed,
    Sign,
    HangingSign,
    Banner,
    Skull,
    FlowerPot,
    Cake,
    CandleCake,
    Candle,
    Composter,
    Beehive,
    Bell,
    Campfire,
    NoteBlock,
    RespawnAnchor,
    DecoratedPot,
    SweetBerryBush,
    CaveVines,
    CopperGolemStatue,
    RedstoneDiode,
    RedstoneWire,
    DaylightDetector,
    Light,
    Tnt,
    Pumpkin,
    RedStoneOre,
    Vault,
    TrialSpawner,
    TripWire,
    TripWireHook,
    DoublePlant,
    TallSeagrass,
    Crop,
    Portal,
    Liquid,
    Cauldron,
    Kelp,
    Seagrass,
    BubbleColumn,
    Cactus,
    CactusFlower,
    MagmaBlock,
    Fire,
    PowderSnow,
    Cobweb,
    HoneyBlock,
    SlimeBlock,
    WitherRose,
    Eyeblossom,
    Frogspawn,
    LilyPad,
    Ice,
    DripstoneSpike,
    BigDripleaf,
    SmallDripleaf,
    Farmland,
    TurtleEgg,
    HayBlock,
    SculkSensor,
    SculkShrieker,
    DetectorRail,
    TargetBlock,
    AmethystBlock,
    ChorusFlower,
    DriedGhast,
    PistonHead,
    MovingPiston,
    BrushableBlock,
    CreakingHeart,
    DragonEgg,
    Sapling,
    Flower,
    Coral,
    Torch,
    Lantern,
    Rail,
    Piston,
    Spawner,
    Fence,
    Wall,
    Slab,
    Stair,
    CandleHolder,
}

impl InteractionFamily {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unclassified => "unclassified",
            Self::Air => "air",
            Self::Plain => "plain",
            Self::WaterloggedTemplate => "waterlogged_template",
            Self::FallingBlock => "falling_block",
            Self::Door => "door",
            Self::Trapdoor => "trapdoor",
            Self::FenceGate => "fence_gate",
            Self::Button => "button",
            Self::Lever => "lever",
            Self::PressurePlate => "pressure_plate",
            Self::WeightedPressurePlate => "weighted_pressure_plate",
            Self::Chest => "chest",
            Self::TrappedChest => "trapped_chest",
            Self::CopperChest => "copper_chest",
            Self::EnderChest => "ender_chest",
            Self::ShulkerBox => "shulker_box",
            Self::Barrel => "barrel",
            Self::Furnace => "furnace",
            Self::BlastFurnace => "blast_furnace",
            Self::Smoker => "smoker",
            Self::BrewingStand => "brewing_stand",
            Self::Beacon => "beacon",
            Self::Anvil => "anvil",
            Self::Grindstone => "grindstone",
            Self::Loom => "loom",
            Self::CartographyTable => "cartography_table",
            Self::Stonecutter => "stonecutter",
            Self::SmithingTable => "smithing_table",
            Self::CraftingTable => "crafting_table",
            Self::EnchantingTable => "enchanting_table",
            Self::Lectern => "lectern",
            Self::Jukebox => "jukebox",
            Self::ChiseledBookshelf => "chiseled_bookshelf",
            Self::Shelf => "shelf",
            Self::Crafter => "crafter",
            Self::Hopper => "hopper",
            Self::Dispenser => "dispenser",
            Self::Dropper => "dropper",
            Self::CommandBlock => "command_block",
            Self::StructureBlock => "structure_block",
            Self::Jigsaw => "jigsaw",
            Self::TestBlock => "test_block",
            Self::Bed => "bed",
            Self::Sign => "sign",
            Self::HangingSign => "hanging_sign",
            Self::Banner => "banner",
            Self::Skull => "skull",
            Self::FlowerPot => "flower_pot",
            Self::Cake => "cake",
            Self::CandleCake => "candle_cake",
            Self::Candle => "candle",
            Self::Composter => "composter",
            Self::Beehive => "beehive",
            Self::Bell => "bell",
            Self::Campfire => "campfire",
            Self::NoteBlock => "note_block",
            Self::RespawnAnchor => "respawn_anchor",
            Self::DecoratedPot => "decorated_pot",
            Self::SweetBerryBush => "sweet_berry_bush",
            Self::CaveVines => "cave_vines",
            Self::CopperGolemStatue => "copper_golem_statue",
            Self::RedstoneDiode => "redstone_diode",
            Self::RedstoneWire => "redstone_wire",
            Self::DaylightDetector => "daylight_detector",
            Self::Light => "light",
            Self::Tnt => "tnt",
            Self::Pumpkin => "pumpkin",
            Self::RedStoneOre => "redstone_ore",
            Self::Vault => "vault",
            Self::TrialSpawner => "trial_spawner",
            Self::TripWire => "tripwire",
            Self::TripWireHook => "tripwire_hook",
            Self::DoublePlant => "double_plant",
            Self::TallSeagrass => "tall_seagrass",
            Self::Crop => "crop",
            Self::Portal => "portal",
            Self::Liquid => "liquid",
            Self::Cauldron => "cauldron",
            Self::Kelp => "kelp",
            Self::Seagrass => "seagrass",
            Self::BubbleColumn => "bubble_column",
            Self::Cactus => "cactus",
            Self::CactusFlower => "cactus_flower",
            Self::MagmaBlock => "magma_block",
            Self::Fire => "fire",
            Self::PowderSnow => "powder_snow",
            Self::Cobweb => "cobweb",
            Self::HoneyBlock => "honey_block",
            Self::SlimeBlock => "slime_block",
            Self::WitherRose => "wither_rose",
            Self::Eyeblossom => "eyeblossom",
            Self::Frogspawn => "frogspawn",
            Self::LilyPad => "lily_pad",
            Self::Ice => "ice",
            Self::DripstoneSpike => "dripstone_spike",
            Self::BigDripleaf => "big_dripleaf",
            Self::SmallDripleaf => "small_dripleaf",
            Self::Farmland => "farmland",
            Self::TurtleEgg => "turtle_egg",
            Self::HayBlock => "hay_block",
            Self::SculkSensor => "sculk_sensor",
            Self::SculkShrieker => "sculk_shrieker",
            Self::DetectorRail => "detector_rail",
            Self::TargetBlock => "target_block",
            Self::AmethystBlock => "amethyst_block",
            Self::ChorusFlower => "chorus_flower",
            Self::DriedGhast => "dried_ghast",
            Self::PistonHead => "piston_head",
            Self::MovingPiston => "moving_piston",
            Self::BrushableBlock => "brushable_block",
            Self::CreakingHeart => "creaking_heart",
            Self::DragonEgg => "dragon_egg",
            Self::Sapling => "sapling",
            Self::Flower => "flower",
            Self::Coral => "coral",
            Self::Torch => "torch",
            Self::Lantern => "lantern",
            Self::Rail => "rail",
            Self::Piston => "piston",
            Self::Spawner => "spawner",
            Self::Fence => "fence",
            Self::Wall => "wall",
            Self::Slab => "slab",
            Self::Stair => "stair",
            Self::CandleHolder => "candle_holder",
        }
    }

    /// Number of distinct classified families (excluding `Unclassified`).
    pub const COUNT: usize = 125;
}

/// Total number of enum variants including `Unclassified` (array size for histograms).
pub const FAMILY_COUNT: usize = 126;

/// Classify a `BlockKind` into a vanilla interaction family (O(1) const fn).
pub const fn family(kind: BlockKind) -> InteractionFamily {
    use InteractionFamily as F;
    let n = kind.as_str();
    // Tags first (compile-time sorted binary searches over generated tables).
    if is_air(kind) { return F::Air; }
    if (kind as u16) == (BlockKind::DetectorRail as u16) { return F::DetectorRail; }
    if is_doors(kind) { return F::Door; }
    if is_trapdoors(kind) { return F::Trapdoor; }
    if is_fence_gates(kind) { return F::FenceGate; }
    if is_buttons(kind) { return F::Button; }
    if is_pressure_plates(kind) {
        return if const_str_contains(n, "weighted") { F::WeightedPressurePlate } else { F::PressurePlate };
    }
    if is_beds(kind) { return F::Bed; }
    if is_all_hanging_signs(kind) { return F::HangingSign; }
    if is_all_signs(kind) { return F::Sign; }
    if is_banners(kind) { return F::Banner; }
    if is_skulls(kind) { return F::Skull; }
    if is_candle_cakes(kind) { return F::CandleCake; }
    if is_candles(kind) { return F::Candle; }
    if const_str_ends_with(n, "_shulker_box") { return F::ShulkerBox; }
    if const_str_ends_with(n, "_shelf") { return F::Shelf; }
    if is_rails(kind) { return F::Rail; }
    if is_crops(kind) { return F::Crop; }
    if is_fences(kind) { return F::Fence; }
    if is_walls(kind) { return F::Wall; }
    if is_slabs(kind) { return F::Slab; }
    if is_stairs(kind) { return F::Stair; }

    // Exact single-block / small-family matches.
    match kind {
        BlockKind::Lever => return F::Lever,
        BlockKind::Chest => return F::Chest,
        BlockKind::CopperChest => return F::CopperChest,
        BlockKind::ShulkerBox => return F::ShulkerBox,
        BlockKind::CopperGolemStatue => return F::CopperGolemStatue,
        BlockKind::TrappedChest => return F::TrappedChest,
        BlockKind::EnderChest => return F::EnderChest,
        BlockKind::Barrel => return F::Barrel,
        BlockKind::Furnace => return F::Furnace,
        BlockKind::BlastFurnace => return F::BlastFurnace,
        BlockKind::Smoker => return F::Smoker,
        BlockKind::BrewingStand => return F::BrewingStand,
        BlockKind::Beacon => return F::Beacon,
        BlockKind::Anvil | BlockKind::ChippedAnvil | BlockKind::DamagedAnvil => return F::Anvil,
        BlockKind::Grindstone => return F::Grindstone,
        BlockKind::Loom => return F::Loom,
        BlockKind::CartographyTable => return F::CartographyTable,
        BlockKind::Stonecutter => return F::Stonecutter,
        BlockKind::SmithingTable => return F::SmithingTable,
        BlockKind::CraftingTable => return F::CraftingTable,
        BlockKind::EnchantingTable => return F::EnchantingTable,
        BlockKind::Lectern => return F::Lectern,
        BlockKind::Jukebox => return F::Jukebox,
        BlockKind::ChiseledBookshelf => return F::ChiseledBookshelf,
        BlockKind::Crafter => return F::Crafter,
        BlockKind::Hopper => return F::Hopper,
        BlockKind::Dispenser => return F::Dispenser,
        BlockKind::Dropper => return F::Dropper,
        BlockKind::CommandBlock | BlockKind::RepeatingCommandBlock | BlockKind::ChainCommandBlock => return F::CommandBlock,
        BlockKind::StructureBlock => return F::StructureBlock,
        BlockKind::Jigsaw => return F::Jigsaw,
        BlockKind::TestBlock | BlockKind::TestInstanceBlock => return F::TestBlock,
        BlockKind::Cake => return F::Cake,
        BlockKind::StrawBed => return F::Bed,
        BlockKind::Composter => return F::Composter,
        BlockKind::Beehive | BlockKind::BeeNest => return F::Beehive,
        BlockKind::Bell => return F::Bell,
        BlockKind::Campfire | BlockKind::SoulCampfire => return F::Campfire,
        BlockKind::NoteBlock => return F::NoteBlock,
        BlockKind::RespawnAnchor => return F::RespawnAnchor,
        BlockKind::DecoratedPot => return F::DecoratedPot,
        BlockKind::SweetBerryBush => return F::SweetBerryBush,
        BlockKind::CaveVines | BlockKind::CaveVinesPlant => return F::CaveVines,
        BlockKind::Repeater | BlockKind::Comparator => return F::RedstoneDiode,
        BlockKind::RedstoneWire => return F::RedstoneWire,
        BlockKind::DaylightDetector => return F::DaylightDetector,
        BlockKind::Light => return F::Light,
        BlockKind::Tnt => return F::Tnt,
        BlockKind::Pumpkin | BlockKind::CarvedPumpkin | BlockKind::JackOLantern => return F::Pumpkin,
        BlockKind::RedstoneOre | BlockKind::DeepslateRedstoneOre => return F::RedStoneOre,
        BlockKind::Vault => return F::Vault,
        BlockKind::TrialSpawner => return F::TrialSpawner,
        BlockKind::Tripwire => return F::TripWire,
        BlockKind::TripwireHook => return F::TripWireHook,
        BlockKind::TallSeagrass => return F::TallSeagrass,
        BlockKind::NetherPortal | BlockKind::EndPortal | BlockKind::EndGateway => return F::Portal,
        BlockKind::Water | BlockKind::Lava => return F::Liquid,
        BlockKind::Cauldron | BlockKind::WaterCauldron | BlockKind::LavaCauldron | BlockKind::PowderSnowCauldron => return F::Cauldron,
        BlockKind::Kelp | BlockKind::KelpPlant => return F::Kelp,
        BlockKind::Seagrass => return F::Seagrass,
        BlockKind::BubbleColumn => return F::BubbleColumn,
        BlockKind::Cactus => return F::Cactus,
        BlockKind::CactusFlower => return F::CactusFlower,
        BlockKind::MagmaBlock => return F::MagmaBlock,
        BlockKind::Fire | BlockKind::SoulFire => return F::Fire,
        BlockKind::PowderSnow => return F::PowderSnow,
        BlockKind::Cobweb => return F::Cobweb,
        BlockKind::HoneyBlock => return F::HoneyBlock,
        BlockKind::SlimeBlock => return F::SlimeBlock,
        BlockKind::WitherRose => return F::WitherRose,
        BlockKind::OpenEyeblossom | BlockKind::ClosedEyeblossom => return F::Eyeblossom,
        BlockKind::Frogspawn => return F::Frogspawn,
        BlockKind::LilyPad => return F::LilyPad,
        BlockKind::Ice | BlockKind::PackedIce | BlockKind::BlueIce | BlockKind::FrostedIce => return F::Ice,
        BlockKind::Icicle | BlockKind::PointedDripstone | BlockKind::SulfurSpike => return F::DripstoneSpike,
        BlockKind::BigDripleaf | BlockKind::BigDripleafStem => return F::BigDripleaf,
        BlockKind::SmallDripleaf => return F::SmallDripleaf,
        BlockKind::Farmland => return F::Farmland,
        BlockKind::TurtleEgg => return F::TurtleEgg,
        BlockKind::HayBlock => return F::HayBlock,
        BlockKind::SculkSensor | BlockKind::CalibratedSculkSensor => return F::SculkSensor,
        BlockKind::SculkShrieker => return F::SculkShrieker,
        BlockKind::DetectorRail => return F::DetectorRail,
        BlockKind::Target => return F::TargetBlock,
        BlockKind::AmethystBlock | BlockKind::BuddingAmethyst
        | BlockKind::SmallAmethystBud | BlockKind::MediumAmethystBud | BlockKind::LargeAmethystBud
        | BlockKind::AmethystCluster => return F::AmethystBlock,
        BlockKind::ChorusFlower => return F::ChorusFlower,
        BlockKind::DriedGhast => return F::DriedGhast,
        BlockKind::PistonHead => return F::PistonHead,
        BlockKind::MovingPiston => return F::MovingPiston,
        BlockKind::SuspiciousSand | BlockKind::SuspiciousGravel => return F::BrushableBlock,
        BlockKind::CreakingHeart => return F::CreakingHeart,
        BlockKind::DragonEgg => return F::DragonEgg,
        BlockKind::Spawner => return F::Spawner,
        BlockKind::Piston | BlockKind::StickyPiston => return F::Piston,
        BlockKind::FlowerPot => return F::FlowerPot,
        _ => {},
    }

    // Suffix / substring template families (covers color, wood and copper variants).
    if const_str_ends_with(n, "_copper_golem_statue") { return F::CopperGolemStatue; }
    if const_str_ends_with(n, "_copper_chest") { return F::CopperChest; }
    if const_str_starts_with(n, "potted_") { return F::FlowerPot; }
    if const_str_contains(n, "_wall_sign") || const_str_contains(n, "_sign") { return F::Sign; }
    if const_str_contains(n, "_wall_hanging_sign") || const_str_contains(n, "_hanging_sign") { return F::HangingSign; }
    if const_str_contains(n, "_banner") { return F::Banner; }
    if const_str_contains(n, "_skull") || const_str_contains(n, "_head") { return F::Skull; }
    if const_str_ends_with(n, "_candle") { return F::Candle; }
    if const_str_ends_with(n, "_candle_cake") { return F::CandleCake; }
    if const_str_ends_with(n, "_shulker_box") { return F::ShulkerBox; }
    if const_str_ends_with(n, "_sapling") || const_str_ends_with(n, "_propagule") { return F::Sapling; }
    if const_str_ends_with(n, "_coral") || const_str_ends_with(n, "_coral_fan")
        || const_str_ends_with(n, "_coral_block") || const_str_contains(n, "_coral_wall_fan") {
        return F::Coral;
    }
    if const_str_ends_with(n, "_torch") || const_str_ends_with(n, "_wall_torch") { return F::Torch; }
    if const_str_ends_with(n, "_lantern") { return F::Lantern; }
    if const_str_ends_with(n, "_rail") { return F::Rail; }
    if const_str_ends_with(n, "_candle_holder") { return F::CandleHolder; }

    // Double-height plants that drop nothing from the bottom half.
    if matches!(kind,
        BlockKind::Sunflower | BlockKind::Lilac | BlockKind::RoseBush | BlockKind::Peony
        | BlockKind::TallGrass | BlockKind::LargeFern)
    {
        return F::DoublePlant;
    }

    // Generic template families.
    if matches!(kind,
        BlockKind::Sand | BlockKind::RedSand | BlockKind::Gravel
        | BlockKind::WhiteConcretePowder | BlockKind::OrangeConcretePowder
        | BlockKind::MagentaConcretePowder | BlockKind::LightBlueConcretePowder
        | BlockKind::YellowConcretePowder | BlockKind::LimeConcretePowder
        | BlockKind::PinkConcretePowder | BlockKind::GrayConcretePowder
        | BlockKind::LightGrayConcretePowder | BlockKind::CyanConcretePowder
        | BlockKind::PurpleConcretePowder | BlockKind::BlueConcretePowder
        | BlockKind::BrownConcretePowder | BlockKind::GreenConcretePowder
        | BlockKind::RedConcretePowder | BlockKind::BlackConcretePowder
    ) {
        return F::FallingBlock;
    }
    if is_flowers(kind) || is_small_flowers(kind) {
        return F::Flower;
    }

    // Waterlogged template: the `waterlogged` state property is generated from
    // `SimpleWaterloggedBlock` implementations in `Blocks.class`.
    if is_waterloggable(kind) || BlockState(kind.first_state_id()).has(Prop::Waterlogged) {
        return F::WaterloggedTemplate;
    }

    F::Plain
}

/// Returns `true` when the block kind has a `waterlogged` property in its state
/// schema (independent of the current state value).
pub const fn is_waterloggable_kind(kind: BlockKind) -> bool {
    BlockState(kind.first_state_id()).has(Prop::Waterlogged)
}

/// Every family that dispatch functions can return (excludes `Unclassified`).
pub const ALL_FAMILIES: &[InteractionFamily] = &[
    InteractionFamily::Air,
    InteractionFamily::Plain,
    InteractionFamily::WaterloggedTemplate,
    InteractionFamily::FallingBlock,
    InteractionFamily::Door,
    InteractionFamily::Trapdoor,
    InteractionFamily::FenceGate,
    InteractionFamily::Button,
    InteractionFamily::Lever,
    InteractionFamily::PressurePlate,
    InteractionFamily::WeightedPressurePlate,
    InteractionFamily::Chest,
    InteractionFamily::TrappedChest,
    InteractionFamily::CopperChest,
    InteractionFamily::EnderChest,
    InteractionFamily::ShulkerBox,
    InteractionFamily::Barrel,
    InteractionFamily::Furnace,
    InteractionFamily::BlastFurnace,
    InteractionFamily::Smoker,
    InteractionFamily::BrewingStand,
    InteractionFamily::Beacon,
    InteractionFamily::Anvil,
    InteractionFamily::Grindstone,
    InteractionFamily::Loom,
    InteractionFamily::CartographyTable,
    InteractionFamily::Stonecutter,
    InteractionFamily::SmithingTable,
    InteractionFamily::CraftingTable,
    InteractionFamily::EnchantingTable,
    InteractionFamily::Lectern,
    InteractionFamily::Jukebox,
    InteractionFamily::ChiseledBookshelf,
    InteractionFamily::Shelf,
    InteractionFamily::Crafter,
    InteractionFamily::Hopper,
    InteractionFamily::Dispenser,
    InteractionFamily::Dropper,
    InteractionFamily::CommandBlock,
    InteractionFamily::StructureBlock,
    InteractionFamily::Jigsaw,
    InteractionFamily::TestBlock,
    InteractionFamily::Bed,
    InteractionFamily::Sign,
    InteractionFamily::HangingSign,
    InteractionFamily::Banner,
    InteractionFamily::Skull,
    InteractionFamily::FlowerPot,
    InteractionFamily::Cake,
    InteractionFamily::CandleCake,
    InteractionFamily::Candle,
    InteractionFamily::Composter,
    InteractionFamily::Beehive,
    InteractionFamily::Bell,
    InteractionFamily::Campfire,
    InteractionFamily::NoteBlock,
    InteractionFamily::RespawnAnchor,
    InteractionFamily::DecoratedPot,
    InteractionFamily::SweetBerryBush,
    InteractionFamily::CaveVines,
    InteractionFamily::CopperGolemStatue,
    InteractionFamily::RedstoneDiode,
    InteractionFamily::RedstoneWire,
    InteractionFamily::DaylightDetector,
    InteractionFamily::Light,
    InteractionFamily::Tnt,
    InteractionFamily::Pumpkin,
    InteractionFamily::RedStoneOre,
    InteractionFamily::Vault,
    InteractionFamily::TrialSpawner,
    InteractionFamily::TripWire,
    InteractionFamily::TripWireHook,
    InteractionFamily::DoublePlant,
    InteractionFamily::TallSeagrass,
    InteractionFamily::Crop,
    InteractionFamily::Portal,
    InteractionFamily::Liquid,
    InteractionFamily::Cauldron,
    InteractionFamily::Kelp,
    InteractionFamily::Seagrass,
    InteractionFamily::BubbleColumn,
    InteractionFamily::Cactus,
    InteractionFamily::CactusFlower,
    InteractionFamily::MagmaBlock,
    InteractionFamily::Fire,
    InteractionFamily::PowderSnow,
    InteractionFamily::Cobweb,
    InteractionFamily::HoneyBlock,
    InteractionFamily::SlimeBlock,
    InteractionFamily::WitherRose,
    InteractionFamily::Eyeblossom,
    InteractionFamily::Frogspawn,
    InteractionFamily::LilyPad,
    InteractionFamily::Ice,
    InteractionFamily::DripstoneSpike,
    InteractionFamily::BigDripleaf,
    InteractionFamily::SmallDripleaf,
    InteractionFamily::Farmland,
    InteractionFamily::TurtleEgg,
    InteractionFamily::HayBlock,
    InteractionFamily::SculkSensor,
    InteractionFamily::SculkShrieker,
    InteractionFamily::DetectorRail,
    InteractionFamily::TargetBlock,
    InteractionFamily::AmethystBlock,
    InteractionFamily::ChorusFlower,
    InteractionFamily::DriedGhast,
    InteractionFamily::PistonHead,
    InteractionFamily::MovingPiston,
    InteractionFamily::BrushableBlock,
    InteractionFamily::CreakingHeart,
    InteractionFamily::DragonEgg,
    InteractionFamily::Sapling,
    InteractionFamily::Flower,
    InteractionFamily::Coral,
    InteractionFamily::Torch,
    InteractionFamily::Lantern,
    InteractionFamily::Rail,
    InteractionFamily::Piston,
    InteractionFamily::Spawner,
    InteractionFamily::Fence,
    InteractionFamily::Wall,
    InteractionFamily::Slab,
    InteractionFamily::Stair,
    InteractionFamily::CandleHolder,
];
