//! Shared value types, per-kind specifications and vanilla metadata tables.
//!
//! Everything in this module is derived from Minecraft 26.4.1 (protocol 779)
//! `net/minecraft/world/level/block/entity/*` and the matching `*Block`
//! `hasAnalogOutputSignal` / `getAnalogOutputSignal` / `getTicker` methods in
//! `joined-26.4.1.jar`, cross-checked against the English and Chinese Wiki ZIM
//! archives.  No network / NBT codec is referenced here: the host maps these
//! structured models to its own storage format.

use crate::generated::BlockEntityKind;

/// World position tuple used by the block-entity behaviour API.
pub type Pos = (i32, i32, i32);

/// Lightweight item stack used by pure block-entity state machines.
///
/// `item` is a namespaced item id such as `"minecraft:coal"`.  An empty stack
/// has `count == 0` and/or `item == ""`.  `max_stack` mirrors
/// `ItemStack.getMaxStackSize()` (64 for most items, 1 for tools/potions/music
/// discs/etc.) and is needed for the exact vanilla container comparator formula.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ItemStack {
    pub item: &'static str,
    pub count: u8,
    pub max_stack: u8,
}

impl ItemStack {
    pub const EMPTY: Self = Self { item: "", count: 0, max_stack: 0 };

    /// Standard stack (max stack size 64).
    pub const fn new(item: &'static str, count: u8) -> Self {
        Self { item, count, max_stack: 64 }
    }

    /// Single non-stackable item (max stack size 1): potions, books, discs, ...
    pub const fn single(item: &'static str) -> Self {
        Self { item, count: 1, max_stack: 1 }
    }

    /// Explicit stack with a custom maximum stack size.
    pub const fn with_max_stack(item: &'static str, count: u8, max_stack: u8) -> Self {
        Self { item, count, max_stack }
    }

    pub const fn is_empty(self) -> bool {
        self.count == 0 || self.item.is_empty()
    }

    pub fn is(self, item: &str) -> bool {
        !self.is_empty() && self.item == item
    }

    pub const fn get_count(self) -> u8 {
        if self.is_empty() { 0 } else { self.count }
    }

    /// `ItemStack.shrink(n)`; empties the stack when the count reaches zero.
    pub fn shrink(&mut self, n: u8) {
        if self.is_empty() {
            return;
        }
        if n >= self.count {
            *self = Self::EMPTY;
        } else {
            self.count -= n;
        }
    }

    /// `ItemStack.grow(n)`, clamped at the stack maximum.
    pub fn grow(&mut self, n: u8) {
        if self.is_empty() {
            return;
        }
        let max = if self.max_stack == 0 { 64 } else { self.max_stack };
        let next = self.count.saturating_add(n).min(max);
        self.count = next;
    }

    /// Whether two non-empty stacks can merge (`ItemStack.isSameItemSameComponents`
    /// in the simplified model: same item id and same maximum stack size).
    pub fn same_item(self, other: Self) -> bool {
        !self.is_empty() && !other.is_empty() && self.item == other.item
            && self.max_stack == other.max_stack
    }
}

impl Default for ItemStack {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Per-kind comparator rule, mirroring `*Block.getAnalogOutputSignal`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ComparatorRule {
    /// Block does not override `hasAnalogOutputSignal` / returns 0.
    None,
    /// `AbstractContainerMenu.getRedstoneSignalFromContainer`.
    Container,
    /// `BeehiveBlock`: `HONEY_LEVEL` block-state property (0..=5).
    BeehiveHoneyLevel,
    /// `ChiseledBookShelfBlock`: `last_interacted_slot + 1` (0 when none).
    ChiseledBookshelfLastSlot,
    /// `ShelfBlock`: 3-bit occupied mask, only from `facing.getOpposite()`.
    ShelfBitmask,
    /// `JukeboxBlock`: active `JukeboxSong.comparatorOutput`.
    JukeboxSong,
    /// `LecternBlock`: page ratio formula, guarded by `HAS_BOOK`.
    LecternPage,
    /// `CrafterBlock`: slots that are occupied or disabled (0..=9).
    CrafterSlotMask,
    /// `CommandBlock`: `BaseCommandBlock.getSuccessCount` (0..=15).
    CommandBlockSuccess,
    /// `ComparatorBlock`: stored `OutputSignal` (0..=15).
    ComparatorSignal,
    /// `CreakingHeartBlock`: 15 - floor(clamp(distance, 0, 32) / 32 * 15).
    CreakingHeartDistance,
    /// `SculkSensorBlock` / calibrated: active phase ? frequency : 0.
    SculkSensorFrequency,
    /// `CopperGolemStatueBlock`: `pose.ordinal() + 1` (1..=4).
    CopperGolemPose,
}

/// Ticker class mirrored from `Block.getTicker` and `*BlockEntity.serverTick`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TickerKind {
    /// No `BlockEntityTicker` registered by the block.
    None,
    /// `AbstractFurnaceBlockEntity.serverTick`.
    Furnace,
    /// `BrewingStandBlockEntity.serverTick`.
    BrewingStand,
    /// `HopperBlockEntity.pushItemsTick`.
    Hopper,
    /// `BeehiveBlockEntity.serverTick`.
    Beehive,
    /// `BellBlockEntity.serverTick`.
    Bell,
    /// `CampfireBlockEntity.cookTick` / `cooldownTick`.
    Campfire,
    /// `ConduitBlockEntity.serverTick`.
    Conduit,
    /// `CreakingHeartBlockEntity.serverTick`.
    CreakingHeart,
    /// `BaseSpawner.serverTick`.
    MobSpawner,
    /// `TrialSpawner.tickServer`.
    TrialSpawner,
    /// `VaultBlockEntity.serverTick`.
    Vault,
    /// `JukeboxBlockEntity.tickWithRecord` / `tickWithoutRecord`.
    Jukebox,
    /// `CrafterBlockEntity.serverTick`.
    Crafter,
    /// `PotentSulfurBlockEntity` ticker family.
    PotentSulfur,
    /// `SculkSensorBlockEntity` server tick.
    SculkSensor,
    /// `CalibratedSculkSensorBlockEntity` server tick.
    CalibratedSculkSensor,
    /// `SculkShriekerBlockEntity` server tick.
    SculkShrieker,
    /// `SculkCatalystBlockEntity` listener tick.
    SculkCatalyst,
    /// `ChestBlockEntity.lidAnimateTick` (chest / trapped chest / copper chest).
    ChestLid,
    /// `EnderChestBlockEntity.lidAnimateTick`.
    EnderChestLid,
    /// `ShulkerBoxBlockEntity.tick` lid animation.
    ShulkerBoxLid,
    /// `EnchantingTableBlockEntity` client animation.
    EnchantingTable,
    /// `DaylightDetectorBlock` power refresh ticker.
    DaylightDetector,
    /// `TheEndGatewayBlockEntity.beamAnimationTick` / `portalTick`.
    EndGateway,
    /// `SkullBlockEntity.animation`.
    SkullAnimation,
    /// `SignBlockEntity.tick` invalid editor cleanup.
    SignEditor,
    /// `PistonMovingBlockEntity.tick`.
    MovingPiston,
    /// `BeaconBlockEntity.serverTick`.
    Beacon,
}

/// Item / block drop behaviour when the owning block is broken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DropKind {
    /// Block does not drop itself or its contents (unbreakable / creative-only).
    None,
    /// Drops the block only (or the block's loot table result).
    SelfOnly,
    /// Drops the block plus every container / processing slot item.
    SelfAndContents,
    /// Drops the block item with BE data attached (sign text, skull profile,
    /// shulker box contents, decorated-pot sherds, banner patterns).
    SelfWithData,
    /// Only an internal item can be obtained (brushable blocks).
    ContentsOnly,
}

/// Static 26.4.1 specification for one `BlockEntityKind`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockEntitySpec {
    pub kind: BlockEntityKind,
    /// Vanilla `BlockEntityType` resource id (`minecraft:...`).
    pub type_id: &'static str,
    /// Number of container/processing slots (`Container.getContainerSize`).
    pub slots: u8,
    /// Role of each slot; always `len == slots as usize`.
    pub slot_roles: &'static [&'static str],
    /// Ticker class registered by the block.
    pub ticker: TickerKind,
    /// Comparator output rule.
    pub comparator: ComparatorRule,
    /// Drop rule.
    pub drop_kind: DropKind,
    /// Vanilla behaviour details / caveats for breaking the block.
    pub drop_note: &'static str,
    /// NBT keys read/written by `saveAdditional` / `loadAdditional`
    /// (nested keys are folded into the parent model where noted).
    pub nbt_fields: &'static [&'static str],
}

/// All 48 variants present in the generated 26.4.1 `BlockEntityKind` enum.
///
/// Note: vanilla `BlockEntityTypes` registers 49 types; the generated layer
/// lacks `BANNER` (see `BANNER_VANILLA_TYPE_ID` and [`super::BannerState`]).
pub static ALL_BLOCK_ENTITY_KINDS: [BlockEntityKind; 48] = [
    BlockEntityKind::Barrel,
    BlockEntityKind::Beacon,
    BlockEntityKind::Beehive,
    BlockEntityKind::Bell,
    BlockEntityKind::BlastFurnace,
    BlockEntityKind::BrewingStand,
    BlockEntityKind::BrushableBlock,
    BlockEntityKind::CalibratedSculkSensor,
    BlockEntityKind::Campfire,
    BlockEntityKind::Chest,
    BlockEntityKind::ChiseledBookshelf,
    BlockEntityKind::CommandBlock,
    BlockEntityKind::Comparator,
    BlockEntityKind::Conduit,
    BlockEntityKind::CopperGolemStatue,
    BlockEntityKind::Crafter,
    BlockEntityKind::CreakingHeart,
    BlockEntityKind::DaylightDetector,
    BlockEntityKind::DecoratedPot,
    BlockEntityKind::Dispenser,
    BlockEntityKind::Dropper,
    BlockEntityKind::EnchantingTable,
    BlockEntityKind::EndGateway,
    BlockEntityKind::EndPortal,
    BlockEntityKind::EnderChest,
    BlockEntityKind::Furnace,
    BlockEntityKind::HangingSign,
    BlockEntityKind::Hopper,
    BlockEntityKind::Jigsaw,
    BlockEntityKind::Jukebox,
    BlockEntityKind::Lectern,
    BlockEntityKind::MobSpawner,
    BlockEntityKind::Piston,
    BlockEntityKind::PotentSulfur,
    BlockEntityKind::SculkCatalyst,
    BlockEntityKind::SculkSensor,
    BlockEntityKind::SculkShrieker,
    BlockEntityKind::Shelf,
    BlockEntityKind::ShulkerBox,
    BlockEntityKind::Sign,
    BlockEntityKind::Skull,
    BlockEntityKind::Smoker,
    BlockEntityKind::StructureBlock,
    BlockEntityKind::TestBlock,
    BlockEntityKind::TestInstanceBlock,
    BlockEntityKind::TrappedChest,
    BlockEntityKind::TrialSpawner,
    BlockEntityKind::Vault,
];

/// Vanilla 49th `BlockEntityType` absent from the generated enum:
/// `minecraft:banner` (`BannerBlockEntity`, `BannerBlock` / `WallBannerBlock`).
pub const BANNER_VANILLA_TYPE_ID: &str = "minecraft:banner";

static STORAGE_27: [&str; 27] = ["storage"; 27];
static STORAGE_9: [&str; 9] = ["storage"; 9];
static STORAGE_6: [&str; 6] = ["book"; 6];
static STORAGE_5: [&str; 5] = ["storage"; 5];
static CAMPFIRE_SLOTS: [&str; 4] = ["food_0", "food_1", "food_2", "food_3"];
static FURNACE_SLOTS: [&str; 3] = ["input", "fuel", "result"];
static BREWING_SLOTS: [&str; 5] = [
    "potion_0", "potion_1", "potion_2", "ingredient", "fuel",
];
static CRAFTER_SLOTS: [&str; 9] = [
    "craft_0", "craft_1", "craft_2", "craft_3", "craft_4", "craft_5", "craft_6", "craft_7", "craft_8",
];
static SHELF_SLOTS: [&str; 3] = ["item_0", "item_1", "item_2"];
static SINGLE_SLOT: [&str; 1] = ["item"];

/// Complete static specification for `kind`.
pub const fn spec_for_kind(kind: BlockEntityKind) -> BlockEntitySpec {
    match kind {
        BlockEntityKind::Barrel => BlockEntitySpec {
            kind,
            type_id: "minecraft:barrel",
            slots: 27,
            slot_roles: &STORAGE_27,
            ticker: TickerKind::None,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops barrel + 27 slots; open state not saved",
            nbt_fields: &["Items", "CustomName", "Lock", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::Beacon => BlockEntitySpec {
            kind,
            type_id: "minecraft:beacon",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::Beacon,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops beacon block; primary/secondary effects are not persisted",
            nbt_fields: &[
                "primary_effect", "secondary_effect", "Levels", "CustomName", "Lock",
            ],
        },
        BlockEntityKind::Beehive => BlockEntitySpec {
            kind,
            type_id: "minecraft:beehive",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::Beehive,
            comparator: ComparatorRule::BeehiveHoneyLevel,
            drop_kind: DropKind::SelfOnly,
            drop_note: "normal break releases bees; silk touch keeps occupants in item data",
            nbt_fields: &["bees", "flower_pos"],
        },
        BlockEntityKind::Bell => BlockEntitySpec {
            kind,
            type_id: "minecraft:bell",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::Bell,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops bell; ringing state is transient",
            nbt_fields: &[],
        },
        BlockEntityKind::BlastFurnace => BlockEntitySpec {
            kind,
            type_id: "minecraft:blast_furnace",
            slots: 3,
            slot_roles: &FURNACE_SLOTS,
            ticker: TickerKind::Furnace,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops blast furnace + input/fuel/result slots; recipesUsed not kept",
            nbt_fields: &[
                "Items", "lit_time_remaining", "lit_total_time", "cooking_time_spent",
                "cooking_total_time", "RecipesUsed", "speed_multiplier", "CustomName", "Lock",
            ],
        },
        BlockEntityKind::BrewingStand => BlockEntitySpec {
            kind,
            type_id: "minecraft:brewing_stand",
            slots: 5,
            slot_roles: &BREWING_SLOTS,
            ticker: TickerKind::BrewingStand,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops brewing stand + 3 potion, ingredient and fuel slots",
            nbt_fields: &[
                "Items", "BrewTime", "Fuel", "total_brew_time", "total_fuel",
                "speed_multiplier", "CustomName", "Lock",
            ],
        },
        BlockEntityKind::BrushableBlock => BlockEntitySpec {
            kind,
            type_id: "minecraft:brushable_block",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::ContentsOnly,
            drop_note: "suspicious sand/gravel drops nothing unless brushed to completion (or silk touch keeps block); brushed item drops separately",
            nbt_fields: &["item", "hit_direction", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::CalibratedSculkSensor => BlockEntitySpec {
            kind,
            type_id: "minecraft:calibrated_sculk_sensor",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::CalibratedSculkSensor,
            comparator: ComparatorRule::SculkSensorFrequency,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops calibrated sculk sensor; listener state transient",
            nbt_fields: &["last_vibration_frequency", "listener"],
        },
        BlockEntityKind::Campfire => BlockEntitySpec {
            kind,
            type_id: "minecraft:campfire",
            slots: 4,
            slot_roles: &CAMPFIRE_SLOTS,
            ticker: TickerKind::Campfire,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops campfire/soul campfire + up to 4 cooking slots (26.4.1 has no comparator output)",
            nbt_fields: &["Items", "CookingTimes", "CookingTotalTimes"],
        },
        BlockEntityKind::Chest => BlockEntitySpec {
            kind,
            type_id: "minecraft:chest",
            slots: 27,
            slot_roles: &STORAGE_27,
            ticker: TickerKind::ChestLid,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops chest/copper chest + contents; double chest splits into two inventories",
            nbt_fields: &["Items", "CustomName", "Lock", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::ChiseledBookshelf => BlockEntitySpec {
            kind,
            type_id: "minecraft:chiseled_bookshelf",
            slots: 6,
            slot_roles: &STORAGE_6,
            ticker: TickerKind::None,
            comparator: ComparatorRule::ChiseledBookshelfLastSlot,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops bookshelf + up to 6 books; slot_0..5_occupied block state mirrors slots",
            nbt_fields: &["Items", "last_interacted_slot"],
        },
        BlockEntityKind::CommandBlock => BlockEntitySpec {
            kind,
            type_id: "minecraft:command_block",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::CommandBlockSuccess,
            drop_kind: DropKind::None,
            drop_note: "no survival loot table (creative-only block); comparator reads SuccessCount",
            nbt_fields: &[
                "Command", "SuccessCount", "TrackOutput", "LastOutput", "powered", "auto",
                "conditionMet", "CustomName", "UpdateLastExecution", "LastExecution",
            ],
        },
        BlockEntityKind::Comparator => BlockEntitySpec {
            kind,
            type_id: "minecraft:comparator",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::ComparatorSignal,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops comparator item; OutputSignal is transient",
            nbt_fields: &["OutputSignal"],
        },
        BlockEntityKind::Conduit => BlockEntitySpec {
            kind,
            type_id: "minecraft:conduit",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::Conduit,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops conduit; frame/hunting state recomputed each tick",
            nbt_fields: &[],
        },
        BlockEntityKind::CopperGolemStatue => BlockEntitySpec {
            kind,
            type_id: "minecraft:copper_golem_statue",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::CopperGolemPose,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops statue with pose preserved via block-state item component, not BE data",
            nbt_fields: &[],
        },
        BlockEntityKind::Crafter => BlockEntitySpec {
            kind,
            type_id: "minecraft:crafter",
            slots: 9,
            slot_roles: &CRAFTER_SLOTS,
            ticker: TickerKind::Crafter,
            comparator: ComparatorRule::CrafterSlotMask,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops crafter + 9 crafting slots; disabled slot list/triggered saved",
            nbt_fields: &[
                "Items", "crafting_ticks_remaining", "disabled_slots", "triggered",
                "CustomName", "Lock", "LootTable", "LootTableSeed",
            ],
        },
        BlockEntityKind::CreakingHeart => BlockEntitySpec {
            kind,
            type_id: "minecraft:creaking_heart",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::CreakingHeart,
            comparator: ComparatorRule::CreakingHeartDistance,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops creaking heart (axe preferred); creaking UUID is transient/resolvable",
            nbt_fields: &["creaking"],
        },
        BlockEntityKind::DaylightDetector => BlockEntitySpec {
            kind,
            type_id: "minecraft:daylight_detector",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::DaylightDetector,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops daylight detector; no saved BE payload",
            nbt_fields: &[],
        },
        BlockEntityKind::DecoratedPot => BlockEntitySpec {
            kind,
            type_id: "minecraft:decorated_pot",
            slots: 1,
            slot_roles: &SINGLE_SLOT,
            ticker: TickerKind::None,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfWithData,
            drop_note: "pot item keeps 4 sherds; stored item pops out as item entity; wobble not saved",
            nbt_fields: &["sherds", "item", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::Dispenser => BlockEntitySpec {
            kind,
            type_id: "minecraft:dispenser",
            slots: 9,
            slot_roles: &STORAGE_9,
            ticker: TickerKind::None,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops dispenser + 9 slots; scheduleTick drives dispensing, not BE ticker",
            nbt_fields: &["Items", "CustomName", "Lock", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::Dropper => BlockEntitySpec {
            kind,
            type_id: "minecraft:dropper",
            slots: 9,
            slot_roles: &STORAGE_9,
            ticker: TickerKind::None,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops dropper + 9 slots; scheduleTick drives dropping",
            nbt_fields: &["Items", "CustomName", "Lock", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::EnchantingTable => BlockEntitySpec {
            kind,
            type_id: "minecraft:enchanting_table",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::EnchantingTable,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops enchanting table; custom name not retained by normal drop",
            nbt_fields: &["CustomName"],
        },
        BlockEntityKind::EndGateway => BlockEntitySpec {
            kind,
            type_id: "minecraft:end_gateway",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::EndGateway,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "unbreakable dimension block; no drop",
            nbt_fields: &["Age", "ExactTeleport", "exit_portal"],
        },
        BlockEntityKind::EndPortal => BlockEntitySpec {
            kind,
            type_id: "minecraft:end_portal",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "unbreakable portal block; no NBT fields",
            nbt_fields: &[],
        },
        BlockEntityKind::EnderChest => BlockEntitySpec {
            kind,
            type_id: "minecraft:ender_chest",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::EnderChestLid,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "drops 8 obsidian; player's ender inventory is separate and never stored in BE",
            nbt_fields: &[],
        },
        BlockEntityKind::Furnace => BlockEntitySpec {
            kind,
            type_id: "minecraft:furnace",
            slots: 3,
            slot_roles: &FURNACE_SLOTS,
            ticker: TickerKind::Furnace,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops furnace + input/fuel/result; recipesUsed map not kept",
            nbt_fields: &[
                "Items", "lit_time_remaining", "lit_total_time", "cooking_time_spent",
                "cooking_total_time", "RecipesUsed", "speed_multiplier", "CustomName", "Lock",
            ],
        },
        BlockEntityKind::HangingSign => BlockEntitySpec {
            kind,
            type_id: "minecraft:hanging_sign",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::SignEditor,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfWithData,
            drop_note: "drops hanging sign item with front/back text and waxed flag",
            nbt_fields: &["front_text", "back_text", "is_waxed", "allow_op_features"],
        },
        BlockEntityKind::Hopper => BlockEntitySpec {
            kind,
            type_id: "minecraft:hopper",
            slots: 5,
            slot_roles: &STORAGE_5,
            ticker: TickerKind::Hopper,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops hopper + 5 slots; TransferCooldown not persisted meaningfully",
            nbt_fields: &[
                "Items", "TransferCooldown", "CustomName", "Lock", "LootTable", "LootTableSeed",
            ],
        },
        BlockEntityKind::Jigsaw => BlockEntitySpec {
            kind,
            type_id: "minecraft:jigsaw",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "structure/jigsaw block has no survival drop",
            nbt_fields: &[
                "name", "target", "pool", "final_state", "joint", "placement_priority",
                "selection_priority",
            ],
        },
        BlockEntityKind::Jukebox => BlockEntitySpec {
            kind,
            type_id: "minecraft:jukebox",
            slots: 1,
            slot_roles: &["record"],
            ticker: TickerKind::Jukebox,
            comparator: ComparatorRule::JukeboxSong,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops jukebox + stored music disc",
            nbt_fields: &["RecordItem", "ticks_since_song_started", "playlist_position"],
        },
        BlockEntityKind::Lectern => BlockEntitySpec {
            kind,
            type_id: "minecraft:lectern",
            slots: 1,
            slot_roles: &["book"],
            ticker: TickerKind::None,
            comparator: ComparatorRule::LecternPage,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops lectern + stored book; page not retained on block item",
            nbt_fields: &["Book", "Page"],
        },
        BlockEntityKind::MobSpawner => BlockEntitySpec {
            kind,
            type_id: "minecraft:mob_spawner",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::MobSpawner,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "spawner block drops only with Silk Touch; spawned entity is not stored in BE",
            nbt_fields: &[
                "SpawnData", "SpawnPotentials", "Delay", "MinSpawnDelay", "MaxSpawnDelay",
                "SpawnCount", "MaxNearbyEntities", "RequiredPlayerRange", "SpawnRange",
            ],
        },
        BlockEntityKind::Piston => BlockEntitySpec {
            kind,
            type_id: "minecraft:moving_piston",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::MovingPiston,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "moving piston finalizes into moved block state; never drops itself",
            nbt_fields: &["blockState", "facing", "progress", "extending", "source"],
        },
        BlockEntityKind::PotentSulfur => BlockEntitySpec {
            kind,
            type_id: "minecraft:potent_sulfur",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::PotentSulfur,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops potent sulfur block; countdown/eruption state is transient",
            nbt_fields: &["countdown"],
        },
        BlockEntityKind::SculkCatalyst => BlockEntitySpec {
            kind,
            type_id: "minecraft:sculk_catalyst",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::SculkCatalyst,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops sculk catalyst; listener state is not persisted",
            nbt_fields: &[],
        },
        BlockEntityKind::SculkSensor => BlockEntitySpec {
            kind,
            type_id: "minecraft:sculk_sensor",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::SculkSensor,
            comparator: ComparatorRule::SculkSensorFrequency,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops sculk sensor; vibration listener saved",
            nbt_fields: &["last_vibration_frequency", "listener"],
        },
        BlockEntityKind::SculkShrieker => BlockEntitySpec {
            kind,
            type_id: "minecraft:sculk_shrieker",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::SculkShrieker,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops sculk shrieker; warning level/listener saved",
            nbt_fields: &["warning_level", "listener"],
        },
        BlockEntityKind::Shelf => BlockEntitySpec {
            kind,
            type_id: "minecraft:shelf",
            slots: 3,
            slot_roles: &SHELF_SLOTS,
            ticker: TickerKind::None,
            comparator: ComparatorRule::ShelfBitmask,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops shelf + 3 items; align_items_to_bottom saved",
            nbt_fields: &["Items", "align_items_to_bottom"],
        },
        BlockEntityKind::ShulkerBox => BlockEntitySpec {
            kind,
            type_id: "minecraft:shulker_box",
            slots: 27,
            slot_roles: &STORAGE_27,
            ticker: TickerKind::ShulkerBoxLid,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfWithData,
            drop_note: "drops shulker box item containing all 27 stacks (destroyed by piston/explosion drops contents)",
            nbt_fields: &["Items", "CustomName", "Lock", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::Sign => BlockEntitySpec {
            kind,
            type_id: "minecraft:sign",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::SignEditor,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfWithData,
            drop_note: "drops sign item with front/back text and waxed flag",
            nbt_fields: &["front_text", "back_text", "is_waxed", "allow_op_features"],
        },
        BlockEntityKind::Skull => BlockEntitySpec {
            kind,
            type_id: "minecraft:skull",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::SkullAnimation,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfWithData,
            drop_note: "drops skull item with profile, note block sound and custom name components",
            nbt_fields: &["profile", "note_block_sound", "custom_name"],
        },
        BlockEntityKind::Smoker => BlockEntitySpec {
            kind,
            type_id: "minecraft:smoker",
            slots: 3,
            slot_roles: &FURNACE_SLOTS,
            ticker: TickerKind::Furnace,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops smoker + input/fuel/result slots",
            nbt_fields: &[
                "Items", "lit_time_remaining", "lit_total_time", "cooking_time_spent",
                "cooking_total_time", "RecipesUsed", "speed_multiplier", "CustomName", "Lock",
            ],
        },
        BlockEntityKind::StructureBlock => BlockEntitySpec {
            kind,
            type_id: "minecraft:structure_block",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "structure block is creative/op-only and drops nothing",
            nbt_fields: &[
                "name", "author", "metadata", "posX", "posY", "posZ", "sizeX", "sizeY",
                "sizeZ", "mirror", "rotation", "mode", "ignoreEntities", "strict", "powered",
                "showair", "showboundingbox", "integrity", "seed",
            ],
        },
        BlockEntityKind::TestBlock => BlockEntitySpec {
            kind,
            type_id: "minecraft:test_block",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "game-test block has no survival drop",
            nbt_fields: &["mode", "message", "powered"],
        },
        BlockEntityKind::TestInstanceBlock => BlockEntitySpec {
            kind,
            type_id: "minecraft:test_instance_block",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::None,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::None,
            drop_note: "game-test instance block has no survival drop",
            nbt_fields: &["data", "errors"],
        },
        BlockEntityKind::TrappedChest => BlockEntitySpec {
            kind,
            type_id: "minecraft:trapped_chest",
            slots: 27,
            slot_roles: &STORAGE_27,
            ticker: TickerKind::ChestLid,
            comparator: ComparatorRule::Container,
            drop_kind: DropKind::SelfAndContents,
            drop_note: "drops trapped chest + contents; emits redstone while open",
            nbt_fields: &["Items", "CustomName", "Lock", "LootTable", "LootTableSeed"],
        },
        BlockEntityKind::TrialSpawner => BlockEntitySpec {
            kind,
            type_id: "minecraft:trial_spawner",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::TrialSpawner,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops trial spawner block; state data saved for cooldown/reward continuity",
            nbt_fields: &[
                "registered_players", "current_mobs", "cooldown_ends_at", "next_mob_spawns_at",
                "total_mobs_spawned", "spawn_data", "ejecting_loot_table",
            ],
        },
        BlockEntityKind::Vault => BlockEntitySpec {
            kind,
            type_id: "minecraft:vault",
            slots: 0,
            slot_roles: &[],
            ticker: TickerKind::Vault,
            comparator: ComparatorRule::None,
            drop_kind: DropKind::SelfOnly,
            drop_note: "drops vault block; config/server_data/shared_data saved",
            nbt_fields: &["config", "server_data", "shared_data"],
        },
    }
}
