//! Structured results for block interactions, entity effects, destruction and fluids.
//!
//! All identifiers are vanilla 26.4.1 / protocol 779 values: `Menu` mirrors the
//! 26 `MenuType` registrations in `net/minecraft/world/inventory/MenuType.class`,
//! `Sound` mirrors `net/minecraft/sounds/SoundEvents`, and item IDs are protocol
//! item registry IDs from `ITEM_NAMES`.

use crate::generated::BlockEntityKind;
use crate::generated::{Facing, Prop, Value};
use crate::traits::UpdateFlags;

/// Vanilla `MenuType` identifiers (26.4.1 `MenuType.<clinit>`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Menu {
    Generic9x1,
    Generic9x2,
    Generic9x3,
    Generic9x4,
    Generic9x5,
    Generic9x6,
    Generic3x3,
    Crafter3x3,
    Jukebox,
    Anvil,
    Beacon,
    BlastFurnace,
    BrewingStand,
    Crafting,
    Enchantment,
    Furnace,
    Grindstone,
    Hopper,
    Lectern,
    Loom,
    Merchant,
    ShulkerBox,
    Smithing,
    Smoker,
    CartographyTable,
    Stonecutter,
}

impl Menu {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Generic9x1 => "generic_9x1",
            Self::Generic9x2 => "generic_9x2",
            Self::Generic9x3 => "generic_9x3",
            Self::Generic9x4 => "generic_9x4",
            Self::Generic9x5 => "generic_9x5",
            Self::Generic9x6 => "generic_9x6",
            Self::Generic3x3 => "generic_3x3",
            Self::Crafter3x3 => "crafter_3x3",
            Self::Jukebox => "jukebox",
            Self::Anvil => "anvil",
            Self::Beacon => "beacon",
            Self::BlastFurnace => "blast_furnace",
            Self::BrewingStand => "brewing_stand",
            Self::Crafting => "crafting",
            Self::Enchantment => "enchantment",
            Self::Furnace => "furnace",
            Self::Grindstone => "grindstone",
            Self::Hopper => "hopper",
            Self::Lectern => "lectern",
            Self::Loom => "loom",
            Self::Merchant => "merchant",
            Self::ShulkerBox => "shulker_box",
            Self::Smithing => "smithing",
            Self::Smoker => "smoker",
            Self::CartographyTable => "cartography_table",
            Self::Stonecutter => "stonecutter",
        }
    }
}

/// Vanilla sound event identifiers emitted by interaction hooks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    WoodenDoorOpen,
    WoodenDoorClose,
    IronDoorOpen,
    IronDoorClose,
    CopperDoorOpen,
    CopperDoorClose,
    WoodenTrapdoorOpen,
    WoodenTrapdoorClose,
    IronTrapdoorOpen,
    IronTrapdoorClose,
    FenceGateOpen,
    FenceGateClose,
    WoodenButtonPress,
    StoneButtonPress,
    LeverClick,
    ChestOpen,
    ChestClose,
    EnderChestOpen,
    EnderChestClose,
    BarrelOpen,
    BarrelClose,
    ShulkerBoxOpen,
    ShulkerBoxClose,
    CopperChestOpen,
    CopperChestClose,
    BellHit,
    NoteBass,
    CakeAddCandle,
    CandleExtinguish,
    ComposterFill,
    ComposterEmpty,
    ComposterReady,
    BeehiveShear,
    BottleFill,
    GenericExtinguishFire,
    GenericSplash,
    BucketFill,
    BucketEmpty,
    PumpkinCarve,
    RespawnAnchorCharge,
    RespawnAnchorSetSpawn,
    RespawnAnchorExplode,
    SweetBerryBushPick,
    ChiseledBookshelfPlaceBook,
    ChiseledBookshelfPickBook,
    ShelfPlaceItem,
    ShelfTakeItem,
    ShelfSingleSwap,
    ShelfMultiSwap,
    DecoratedPotInsert,
    DecoratedPotInsertFail,
    DecoratedPotBreak,
    BigDripleafTiltDown,
    AmethystChime,
    CopperWaxApply,
    CopperWaxRemove,
    CopperScrape,
    BrushBrush,
    FlintAndSteelFire,
    FireCharge,
    TntPrime,
    SculkShriek,
    DriedGhastPlaceInWater,
    VillagerTrade,
}

impl Sound {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WoodenDoorOpen => "minecraft:block.wooden_door.open",
            Self::WoodenDoorClose => "minecraft:block.wooden_door.close",
            Self::IronDoorOpen => "minecraft:block.iron_door.open",
            Self::IronDoorClose => "minecraft:block.iron_door.close",
            Self::CopperDoorOpen => "minecraft:block.copper_door.open",
            Self::CopperDoorClose => "minecraft:block.copper_door.close",
            Self::WoodenTrapdoorOpen => "minecraft:block.wooden_trapdoor.open",
            Self::WoodenTrapdoorClose => "minecraft:block.wooden_trapdoor.close",
            Self::IronTrapdoorOpen => "minecraft:block.iron_trapdoor.open",
            Self::IronTrapdoorClose => "minecraft:block.iron_trapdoor.close",
            Self::FenceGateOpen => "minecraft:block.fence_gate.open",
            Self::FenceGateClose => "minecraft:block.fence_gate.close",
            Self::WoodenButtonPress => "minecraft:block.wooden_button.press_on",
            Self::StoneButtonPress => "minecraft:block.stone_button.press_on",
            Self::LeverClick => "minecraft:block.lever.click",
            Self::ChestOpen => "minecraft:block.chest.open",
            Self::ChestClose => "minecraft:block.chest.close",
            Self::EnderChestOpen => "minecraft:block.ender_chest.open",
            Self::EnderChestClose => "minecraft:block.ender_chest.close",
            Self::BarrelOpen => "minecraft:block.barrel.open",
            Self::BarrelClose => "minecraft:block.barrel.close",
            Self::ShulkerBoxOpen => "minecraft:block.shulker_box.open",
            Self::ShulkerBoxClose => "minecraft:block.shulker_box.close",
            Self::CopperChestOpen => "minecraft:block.copper_chest.open",
            Self::CopperChestClose => "minecraft:block.copper_chest.close",
            Self::BellHit => "minecraft:block.bell.hit",
            Self::NoteBass => "minecraft:block.note_block.bass",
            Self::CakeAddCandle => "minecraft:block.cake.add_candle",
            Self::CandleExtinguish => "minecraft:block.candle.extinguish",
            Self::ComposterFill => "minecraft:block.composter.fill",
            Self::ComposterEmpty => "minecraft:block.composter.empty",
            Self::ComposterReady => "minecraft:block.composter.ready",
            Self::BeehiveShear => "minecraft:block.beehive.shear",
            Self::BottleFill => "minecraft:item.bottle.fill",
            Self::GenericExtinguishFire => "minecraft:block.generic.extinguish_fire",
            Self::GenericSplash => "minecraft:item.generic.splash",
            Self::BucketFill => "minecraft:item.bucket.fill",
            Self::BucketEmpty => "minecraft:item.bucket.empty",
            Self::PumpkinCarve => "minecraft:block.pumpkin.carve",
            Self::RespawnAnchorCharge => "minecraft:block.respawn_anchor.charge",
            Self::RespawnAnchorSetSpawn => "minecraft:block.respawn_anchor.set_spawn",
            Self::RespawnAnchorExplode => "minecraft:block.respawn_anchor.deplete",
            Self::SweetBerryBushPick => "minecraft:block.sweet_berry_bush.pick_berries",
            Self::ChiseledBookshelfPlaceBook => "minecraft:block.chiseled_bookshelf.insert",
            Self::ChiseledBookshelfPickBook => "minecraft:block.chiseled_bookshelf.pickup",
            Self::ShelfPlaceItem => "minecraft:block.shelf.place_item",
            Self::ShelfTakeItem => "minecraft:block.shelf.take_item",
            Self::ShelfSingleSwap => "minecraft:block.shelf.single_swap",
            Self::ShelfMultiSwap => "minecraft:block.shelf.multi_swap",
            Self::DecoratedPotInsert => "minecraft:block.decorated_pot.insert",
            Self::DecoratedPotInsertFail => "minecraft:block.decorated_pot.insert_fail",
            Self::DecoratedPotBreak => "minecraft:block.decorated_pot.break",
            Self::BigDripleafTiltDown => "minecraft:block.big_dripleaf.tilt_down",
            Self::AmethystChime => "minecraft:block.amethyst_block.chime",
            Self::CopperWaxApply => "minecraft:item.honeycomb.wax_on",
            Self::CopperWaxRemove => "minecraft:item.axe.wax_off",
            Self::CopperScrape => "minecraft:item.axe.scrape",
            Self::BrushBrush => "minecraft:item.brush.brush",
            Self::FlintAndSteelFire => "minecraft:item.flintandsteel.use",
            Self::FireCharge => "minecraft:item.firecharge.use",
            Self::TntPrime => "minecraft:entity.tnt.primed",
            Self::SculkShriek => "minecraft:block.sculk_shrieker.shriek",
            Self::DriedGhastPlaceInWater => "minecraft:block.dried_ghast.place_in_water",
            Self::VillagerTrade => "minecraft:entity.villager.trade",
        }
    }
}

/// A deterministic state mutation emitted by an interaction, relative to the
/// interacted block position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StateChange {
    pub pos_offset: (i32, i32, i32),
    pub prop: Prop,
    pub value: Value,
}

impl Default for StateChange {
    fn default() -> Self {
        Self::here(Prop::Power, Value::False)
    }
}

impl StateChange {
    pub const fn here(prop: Prop, value: Value) -> Self {
        Self { pos_offset: (0, 0, 0), prop, value }
    }
    pub const fn at(pos_offset: (i32, i32, i32), prop: Prop, value: Value) -> Self {
        Self { pos_offset, prop, value }
    }
}

/// Vanilla `InteractionResult` levels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum UseResult {
    #[default]
    Pass,
    Success,
    Consume,
    TryEmptyHand,
}

/// Held item snapshot passed to [`super::use_item_on`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HeldItem {
    /// Protocol item ID from `ITEM_NAMES`; `None` is an empty hand.
    pub item: Option<u32>,
    pub count: u8,
    pub durability: Option<u16>,
}

impl HeldItem {
    pub const EMPTY: Self = Self { item: None, count: 0, durability: None };

    pub const fn is_empty(self) -> bool { self.item.is_none() }
    pub const fn is(self, name: &str) -> bool {
        match self.item {
            Some(id) => const_str_eq(crate::generated::ITEM_NAMES[id as usize], name),
            None => false,
        }
    }
    pub const fn has_tag(self, tag: &'static [&'static str]) -> bool {
        match self.item {
            Some(id) => {
                let name = crate::generated::ITEM_NAMES[id as usize];
                let mut i = 0;
                while i < tag.len() {
                    if const_str_ends_with(name, tag[i]) {
                        return true;
                    }
                    i += 1;
                }
                false
            }
            None => false,
        }
    }
}

/// Const byte-level `str` equality (usable in `const fn` without alloc).
pub const fn const_str_eq(a: &str, b: &str) -> bool {
    let x = a.as_bytes();
    let y = b.as_bytes();
    if x.len() != y.len() {
        return false;
    }
    let mut i = 0;
    while i < x.len() {
        if x[i] != y[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Const byte-level `str::ends_with` (usable in `const fn` without alloc).
pub const fn const_str_ends_with(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    let start = h.len() - n.len();
    let mut i = 0;
    while i < n.len() {
        if h[start + i] != n[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Const byte-level `str::starts_with`.
pub const fn const_str_starts_with(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    let mut i = 0;
    while i < n.len() {
        if h[i] != n[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Const byte-level `str::contains`.
pub const fn const_str_contains(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() {
        return true;
    }
    if n.len() > h.len() {
        return false;
    }
    let mut i = 0;
    while i + n.len() <= h.len() {
        let mut j = 0;
        while j < n.len() {
            if h[i + j] != n[j] {
                break;
            }
            j += 1;
        }
        if j == n.len() {
            return true;
        }
        i += 1;
    }
    false
}

/// Const lookup of a protocol item ID by its registry name (e.g. `"water_bucket"`).
pub const fn item_by_name(name: &str) -> Option<u32> {
    let items = crate::generated::ITEM_NAMES;
    let mut i = 0;
    while i < items.len() {
        let cur = items[i];
        let a = cur.as_bytes();
        let b = name.as_bytes();
        if a.len() == b.len() {
            let mut j = 0;
            while j < a.len() {
                if a[j] != b[j] {
                    break;
                }
                j += 1;
            }
            if j == a.len() {
                return Some(i as u32);
            }
        }
        i += 1;
    }
    None
}

/// Const lookup of a `BlockKind` whose `BLOCK_ITEM` entry matches `item_id`,
/// falling back to exact registry-name equality for multi-state blocks whose
/// `BLOCK_ITEM` entry is unset (candles, potted plants, candle cakes).
pub const fn block_kind_by_item(item_id: u32) -> Option<crate::generated::BlockKind> {
    let table = crate::generated::BLOCK_ITEM;
    let mut i = 0;
    while i < table.len() {
        if table[i] == item_id {
            return Some(crate::generated::kind_of(
                crate::generated::BLOCK_FIRST_STATE[i],
            ));
        }
        i += 1;
    }
    let name = crate::generated::ITEM_NAMES[item_id as usize];
    let blocks = crate::generated::BLOCK_NAMES;
    let mut j = 0;
    while j < blocks.len() {
        if const_str_eq(blocks[j], name) {
            return Some(crate::generated::kind_of(
                crate::generated::BLOCK_FIRST_STATE[j],
            ));
        }
        j += 1;
    }
    None
}

/// Item ID for a block kind: generated `BLOCK_ITEM` or exact name match.
pub const fn item_id_for_block_kind(kind: crate::generated::BlockKind) -> Option<u32> {
    match kind.item_id() {
        Some(id) => Some(id),
        None => item_by_name(kind.as_str()),
    }
}

/// Item consumption / durability / replacement produced by a use action.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ConsumedItem {
    pub count: u8,
    pub durability: u16,
    pub replacement: Option<u32>,
}

impl ConsumedItem {
    pub const NONE: Self = Self { count: 0, durability: 0, replacement: None };
    pub const ONE: Self = Self { count: 1, durability: 0, replacement: None };
}

/// Container / inventory-level action signalled to the host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContainerAction {
    OpenMenu(Menu),
    AddToComposter,
    TakeFromComposter,
    InsertRecord,
    EjectRecord,
    InsertFlower,
    TakeFlower,
    InsertBook { slot: u8 },
    TakeBook { slot: u8 },
    InsertShelfItem,
    TakeShelfItem,
    InsertDecoratedPotItem,
    TakeDecoratedPotItem,
    DyeCauldron,
    FillCauldron { liquid: FluidKind, level: u8 },
    EmptyCauldron { liquid: FluidKind },
    TakeHoneyBottle,
    ShearBeehive,
    PickSweetBerries,
    PickGlowBerries,
    EatCake,
    PlaceCandleOnCake,
    ExtinguishCandle,
    ChargeRespawnAnchor,
    TriggerDispense,
    DropBlockEntityContents,
    InsertItemIntoBlockEntity,
    TakeItemFromBlockEntity,
    RemoveCopperGolemStatue,
    DyeBlock,
    BrushSuspiciousBlock,
    Fertilize,
    WaxCopper,
    UnwaxCopper,
    ScrapeCopper,
}

/// Damage sources used by vanilla 26.4.1 `DamageSources`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DamageSource {
    Cactus,
    SweetBerryBush,
    HotFloor,
    Campfire,
    Fire,
    SoulFire,
    Lava,
    PowderSnow,
    Wither,
    Sting,
    PlayerAttack,
    Fall,
}

/// Structured effect applied to an entity by a block hook.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Effect {
    Damage { source: DamageSource, amount: f32, interval_ticks: u16 },
    SetFire { ticks: u16 },
    Extinguish,
    ClearFreeze,
    Freeze { ticks: u16 },
    Slow { speed_factor: f32, jump_factor: f32 },
    Bounce { restitution: f32 },
    Slide { speed_factor: f32, jump_factor: f32 },
    Movement { kind: MovementKind, strength: f32 },
    /// Cactus destroys minecarts and dropped items.
    DestroyDroppedItem,
    /// Pressure plates, tripwires and detector rails emit redstone power.
    TriggerRedstone { power: u8 },
    TrampleCrop,
    BreakTurtleEgg,
    TiltDripleaf,
    BreakLilyPad,
    DestroyFrogspawn,
    PortalTeleport { portal: PortalKind },
    RingBell,
    PlayNote,
    SetRespawnPoint,
    AngerBees,
    Vibrate { event: GameEvent },
    SculkShriek,
    PoisonBees,
    WitherEffect,
    BreakBlock,
    IgniteTnt,
    PopChorusFruit,
    ReleaseCopperGolem,
    Fertilize,
    FallDamageMultiplier(f32),
    StepBounce { horizontal_factor: f32, vertical_factor: f32 },
    AbsorbDroppedItem,
    LightRedstoneOre,
    CrackBrittleIce,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MovementKind {
    BubbleUp,
    BubbleDown,
    HoneySlide,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PortalKind {
    Nether,
    End,
    EndGateway,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GameEvent {
    Step,
    BlockOpen,
    BlockClose,
    BlockChange,
    BlockDestroy,
    Shear,
    FluidPickup,
    Hit,
}

/// Fixed-capacity, `Copy` effect bundle returned by entity hooks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EntityEffects {
    pub effects: [Effect; 4],
    pub len: u8,
}

impl Default for EntityEffects {
    fn default() -> Self { Self::EMPTY }
}

impl EntityEffects {
    pub const EMPTY: Self = Self { effects: [Effect::Extinguish; 4], len: 0 };

    pub const fn new() -> Self { Self::EMPTY }

    pub const fn with(effect: Effect) -> Self {
        Self { effects: [effect, Effect::Extinguish, Effect::Extinguish, Effect::Extinguish], len: 1 }
    }

    pub const fn push(mut self, effect: Effect) -> Self {
        if (self.len as usize) < self.effects.len() {
            self.effects[self.len as usize] = effect;
            self.len += 1;
        }
        self
    }

    pub fn as_slice(&self) -> &[Effect] {
        &self.effects[..self.len as usize]
    }

    pub const fn is_empty(&self) -> bool { self.len == 0 }
}

/// Full structured result of `use_without_item` / `use_item_on`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct UseOutcome {
    pub result: UseResult,
    pub menu: Option<Menu>,
    pub block_entity: Option<BlockEntityKind>,
    /// Kind transition caused by waxing/scraping/stripping/carving (no state prop).
    pub replacement_kind: Option<crate::generated::BlockKind>,
    pub sound: Option<Sound>,
    pub consumed: ConsumedItem,
    pub container: Option<ContainerAction>,
    pub state_changes: [StateChange; 4],
    pub change_count: u8,
    pub schedule_tick: Option<u32>,
    pub effect: Option<Effect>,
    pub flags: UpdateFlags,
}

impl UseOutcome {
    pub const fn menu_open(menu: Menu, block_entity: Option<BlockEntityKind>) -> Self {
        Self {
            result: UseResult::Success,
            menu: Some(menu),
            block_entity,
            replacement_kind: None,
            sound: None,
            consumed: ConsumedItem::NONE,
            container: Some(ContainerAction::OpenMenu(menu)),
            state_changes: [StateChange::here(Prop::Power, Value::False); 4],
            change_count: 0,
            schedule_tick: None,
            effect: None,
            flags: UpdateFlags::empty(),
        }
    }

    pub const fn state(change: StateChange) -> Self {
        Self {
            result: UseResult::Success,
            menu: None,
            block_entity: None,
            replacement_kind: None,
            sound: None,
            consumed: ConsumedItem::NONE,
            container: None,
            state_changes: [change, change, change, change],
            change_count: 1,
            schedule_tick: None,
            effect: None,
            flags: UpdateFlags::CLIENTS.with(UpdateFlags::NEIGHBORS),
        }
    }

    pub const fn action() -> Self {
        Self {
            result: UseResult::Success,
            menu: None,
            block_entity: None,
            replacement_kind: None,
            sound: None,
            consumed: ConsumedItem::NONE,
            container: None,
            state_changes: [StateChange::here(Prop::Power, Value::False); 4],
            change_count: 0,
            schedule_tick: None,
            effect: None,
            flags: UpdateFlags::empty(),
        }
    }

    pub const fn with_kind(mut self, kind: crate::generated::BlockKind) -> Self {
        self.replacement_kind = Some(kind);
        self
    }

    pub const fn with_result(mut self, result: UseResult) -> Self {
        self.result = result;
        self
    }

    pub const fn with_block_entity(mut self, block_entity: Option<BlockEntityKind>) -> Self {
        self.block_entity = block_entity;
        self
    }

    pub const fn with_sound(mut self, sound: Sound) -> Self {
        self.sound = Some(sound);
        self
    }

    pub const fn with_consumed(mut self, consumed: ConsumedItem) -> Self {
        self.consumed = consumed;
        self
    }

    pub const fn with_container(mut self, action: ContainerAction) -> Self {
        self.container = Some(action);
        self
    }

    pub const fn with_effect(mut self, effect: Effect) -> Self {
        self.effect = Some(effect);
        self
    }

    pub const fn with_flags(mut self, flags: UpdateFlags) -> Self {
        self.flags = flags;
        self
    }

    pub const fn with_tick(mut self, delay: u32) -> Self {
        self.schedule_tick = Some(delay);
        self
    }

    pub const fn push_state(mut self, change: StateChange) -> Self {
        if (self.change_count as usize) < self.state_changes.len() {
            self.state_changes[self.change_count as usize] = change;
            self.change_count += 1;
        }
        self
    }

    pub fn state_changes_slice(&self) -> &[StateChange] {
        &self.state_changes[..self.change_count as usize]
    }
}

/// Result of `on_projectile_hit`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ProjectileOutcome {
    pub effects: EntityEffects,
    pub ignite: bool,
    pub extinguish: bool,
    pub break_block: bool,
    pub state_changes: [StateChange; 2],
    pub change_count: u8,
    pub sound: Option<Sound>,
}

impl ProjectileOutcome {
    pub const fn state(change: StateChange) -> Self {
        Self {
            effects: EntityEffects::EMPTY,
            ignite: false,
            extinguish: false,
            break_block: false,
            state_changes: [change, change],
            change_count: 1,
            sound: None,
        }
    }
    pub fn state_changes_slice(&self) -> &[StateChange] {
        &self.state_changes[..self.change_count as usize]
    }
}

/// Result of `on_explosion_hit`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ExplosionOutcome {
    pub state_changes: [StateChange; 2],
    pub change_count: u8,
    pub drop: Option<u32>,
    pub sound: Option<Sound>,
    pub anger_bees: bool,
    pub remove_creaking_protector: bool,
}

impl ExplosionOutcome {
    pub fn state_changes_slice(&self) -> &[StateChange] {
        &self.state_changes[..self.change_count as usize]
    }
}

/// Vanilla fluid kinds (`Fluids.WATER`, `Fluids.LAVA`, `Fluids.EMPTY`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FluidKind {
    #[default]
    Empty,
    Water,
    Lava,
}

/// Vanilla `FluidState` projection: amount `0..8` (`8` = source), falling flag,
/// plus bubble-column drag direction.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FluidState {
    pub kind: FluidKind,
    pub amount: u8,
    pub falling: bool,
    pub drag_down: bool,
}

impl FluidState {
    pub const EMPTY: Self = Self { kind: FluidKind::Empty, amount: 0, falling: false, drag_down: false };
    pub const WATER_SOURCE: Self = Self { kind: FluidKind::Water, amount: 8, falling: false, drag_down: false };
    pub const LAVA_SOURCE: Self = Self { kind: FluidKind::Lava, amount: 8, falling: false, drag_down: false };

    pub const fn is_empty(self) -> bool { matches!(self.kind, FluidKind::Empty) }
    pub const fn is_source(self) -> bool { !self.is_empty() && self.amount == 8 }
    pub const fn is_water(self) -> bool { matches!(self.kind, FluidKind::Water) }
    pub const fn is_lava(self) -> bool { matches!(self.kind, FluidKind::Lava) }
    /// Vanilla `FluidState.isSourceOfType(Fluid)`.
    pub const fn is_source_of(self, kind: FluidKind) -> bool {
        (self.kind as u8) == (kind as u8) && self.amount == 8 && !self.is_empty()
    }
}

/// Context for `player_will_destroy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DestroyContext {
    pub silk_touch: bool,
    pub creative: bool,
    pub has_correct_tool: bool,
    pub main_hand: Option<u32>,
}

/// Structured `playerWillDestroy` outcome.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DestroyOutcome {
    /// Companion half of a two-part block (door, bed, tall plant, piston head).
    pub companion: Option<(i32, i32, i32)>,
    /// Drop override for the broken block.
    pub drop: Option<u32>,
    /// Drop override for the companion half.
    pub companion_drop: Option<u32>,
    /// Suppress normal drops on the broken block (vanilla returns `Blocks.AIR`).
    pub suppress_drop: bool,
    /// Carry block entity contents / component data onto the dropped item stack.
    pub preserve_block_entity: bool,
    /// Drop stored container contents separately (shulker box / decorated pot).
    pub drop_contents: bool,
    /// Bees inside a beehive / bee nest become angry on break.
    pub anger_bees: bool,
    /// Prime TNT when broken in creative or by explosion-like triggers.
    pub prime_tnt: bool,
    /// Disarm tripwire (`DISARMED=true`) instead of normal drop.
    pub disarm_tripwire: bool,
    /// Crack a decorated pot instead of shattering it (brush / silk touch).
    pub crack_decorated_pot: bool,
    pub sound: Option<Sound>,
    pub flags: UpdateFlags,
}

/// Structured `getCloneItemStack` outcome.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CloneOutcome {
    /// Protocol item ID; `None` == `ItemStack.EMPTY`.
    pub item: Option<u32>,
    /// Vanilla `BlockItemStateProperties` carried on the stack (beehive honey).
    pub honey_level: Option<u8>,
    /// `LightBlock` stack light level `0..15`.
    pub light_level: Option<u8>,
}

/// Direction of a two-part companion block relative to the broken position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CompanionDirection {
    Above,
    Below,
    Horizontal(Facing),
}

impl CompanionDirection {
    pub const fn offset(self) -> (i32, i32, i32) {
        match self {
            Self::Above => (0, 1, 0),
            Self::Below => (0, -1, 0),
            Self::Horizontal(f) => f.offset(),
        }
    }
}
