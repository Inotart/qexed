//! Structured, host-agnostic 26.4.1 block-entity state machines.
//!
//! Every per-kind model mirrors the fields saved by `saveAdditional` /
//! `loadAdditional` and exposes pure methods for the corresponding vanilla
//! `serverTick` / comparator / interaction behaviour.  Host-specific data
//! (recipes, loot tables, entity spawning, entity inventories) is passed in
//! through small argument structs or callbacks instead of being hard-coded.

use super::core::{ItemStack, Pos};
use crate::generated::Facing;

/// Exact vanilla `AbstractContainerMenu.getRedstoneSignalFromContainer`.
/// `container_max_stack` is `Container.getMaxStackSize()` (64 for every
/// vanilla container here; 1 for single-item blocks such as decorated pots).
pub fn container_comparator_signal(items: &[ItemStack], container_max_stack: u8) -> u8 {
    if items.is_empty() {
        return 0;
    }
    let mut fullness = 0.0_f32;
    for stack in items {
        if !stack.is_empty() {
            let max = stack.max_stack.min(container_max_stack).max(1);
            fullness += f32::from(stack.count) / f32::from(max);
        }
    }
    fullness /= items.len() as f32;
    if fullness <= 0.0 {
        return 0;
    }
    let signal = (fullness * 14.0).floor() as i32 + 1;
    signal.clamp(0, 15) as u8
}

/// Common container block-entity payload (`Items`, `CustomName`, `Lock`,
/// `LootTable`, `LootTableSeed`, plus open counter for lid blocks).
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerState {
    pub items: Vec<ItemStack>,
    pub open_count: i32,
    pub custom_name: Option<String>,
    pub lock: Option<String>,
    pub loot_table: Option<&'static str>,
    pub loot_table_seed: i64,
}

impl ContainerState {
    pub fn new(slots: usize) -> Self {
        Self {
            items: vec![ItemStack::EMPTY; slots],
            open_count: 0,
            custom_name: None,
            lock: None,
            loot_table: None,
            loot_table_seed: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.iter().all(|stack| stack.is_empty())
    }

    pub fn get(&self, slot: usize) -> ItemStack {
        self.items.get(slot).copied().unwrap_or(ItemStack::EMPTY)
    }

    /// Returns `false` when the slot index is out of range.
    pub fn set(&mut self, slot: usize, stack: ItemStack) -> bool {
        if let Some(target) = self.items.get_mut(slot) {
            *target = if stack.is_empty() { ItemStack::EMPTY } else { stack };
            true
        } else {
            false
        }
    }

    /// Removes up to `count` items from `slot` (`Container.removeItem`).
    pub fn remove(&mut self, slot: usize, count: u8) -> ItemStack {
        let Some(target) = self.items.get_mut(slot) else {
            return ItemStack::EMPTY;
        };
        let taken = target.count.min(count);
        if taken == 0 {
            return ItemStack::EMPTY;
        }
        let mut out = *target;
        out.count = taken;
        target.shrink(taken);
        out
    }

    /// Standard comparator output over all container slots (max stack 64).
    pub fn comparator_signal(&self) -> u8 {
        container_comparator_signal(&self.items, 64)
    }

    /// All non-empty stacks, used by vanilla drop behaviour.
    pub fn non_empty_stacks(&self) -> Vec<ItemStack> {
        self.items.iter().copied().filter(|s| !s.is_empty()).collect()
    }
}

/// One resolved smelting recipe (`AbstractCookingRecipe`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FurnaceRecipe {
    pub id: &'static str,
    pub result: ItemStack,
    /// Base cooking time in ticks (200 furnace, 100 blast furnace/smoker).
    pub cooking_time: u16,
}

/// Host supplied fuel/recipe view for a single furnace tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FurnaceTickInput {
    pub recipe: Option<FurnaceRecipe>,
    /// `AbstractFurnaceBlockEntity.getBurnDuration` for the item in slot 1.
    pub fuel_burn_time: Option<u16>,
    /// Crafting remainder left behind when the last fuel item is consumed.
    pub fuel_remainder: Option<ItemStack>,
}

/// Outcome of one `AbstractFurnaceBlockEntity.serverTick`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FurnaceTickResult {
    /// `Some(lit)` when the block-state `LIT` property must change.
    pub lit_changed: Option<bool>,
    /// Recipe result added to the output slot this tick.
    pub cooked: Option<ItemStack>,
    pub consumed_fuel: bool,
    pub lit: bool,
}

/// `lit_time_remaining`, `lit_total_time`, `cooking_time_spent`,
/// `cooking_total_time`, `speed_multiplier`, `recipesUsed` and 3 `Items`.
#[derive(Clone, Debug, PartialEq)]
pub struct FurnaceState {
    /// 0 = input, 1 = fuel, 2 = result.
    pub items: [ItemStack; 3],
    pub lit_time_remaining: i32,
    pub lit_total_time: i32,
    pub cooking_timer: i32,
    pub cooking_total_time: i32,
    pub speed_multiplier: f32,
    pub recipes_used: Vec<(&'static str, i32)>,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self {
            items: [ItemStack::EMPTY; 3],
            lit_time_remaining: 0,
            lit_total_time: 0,
            cooking_timer: 0,
            cooking_total_time: 0,
            speed_multiplier: 1.0,
            recipes_used: Vec::new(),
        }
    }
}

impl FurnaceState {
    pub fn comparator_signal(&self) -> u8 {
        container_comparator_signal(&self.items, 64)
    }

    pub fn is_lit(&self) -> bool {
        self.lit_time_remaining > 0
    }

    fn result_fits(output: ItemStack, result: ItemStack) -> bool {
        if result.is_empty() {
            return false;
        }
        let max = if result.max_stack == 0 { 64 } else { result.max_stack };
        if output.is_empty() {
            return result.count <= max;
        }
        output.item == result.item
            && output.max_stack == result.max_stack
            && output.count.saturating_add(result.count) <= max
    }

    fn consume_fuel_slot(&mut self, remainder: Option<ItemStack>) {
        let fuel = &mut self.items[1];
        if fuel.count <= 1 {
            *fuel = match remainder {
                Some(rem) if !rem.is_empty() => rem,
                _ => ItemStack::EMPTY,
            };
        } else {
            fuel.count -= 1;
        }
    }

    /// Vanilla `AbstractFurnaceBlockEntity.serverTick`.
    ///
    /// Missing hooks are supplied by [`FurnaceTickInput`]:
    /// * `recipe` = `level.recipeAccess().getRecipeFor(...)`
    /// * `fuel_burn_time` = `getBurnDuration(level, fuelStack)`
    /// * `fuel_remainder` = `fuelItem.getCraftingRemainder()`
    pub fn server_tick(&mut self, input: FurnaceTickInput) -> FurnaceTickResult {
        let was_lit = self.lit_time_remaining > 0;
        if was_lit {
            self.lit_time_remaining -= 1;
        }
        let mut lit = self.lit_time_remaining > 0;

        let input_present = !self.items[0].is_empty();
        let output = self.items[2];
        let can_burn = input_present
            && input.recipe.is_some_and(|recipe| Self::result_fits(output, recipe.result));

        let mut consumed_fuel = false;
        if !lit
            && can_burn
            && !self.items[1].is_empty()
            && let Some(burn_time) = input.fuel_burn_time
            && burn_time > 0
        {
            self.lit_time_remaining = i32::from(burn_time);
            self.lit_total_time = i32::from(burn_time);
            self.consume_fuel_slot(input.fuel_remainder);
            consumed_fuel = true;
            lit = true;
        }

        let mut cooked = None;
        if lit {
            if can_burn {
                let recipe = input.recipe.expect("can_burn guarantees a recipe");
                let speed = if self.speed_multiplier.is_finite() && self.speed_multiplier > 0.0 {
                    self.speed_multiplier
                } else {
                    1.0
                };
                let total = ((f32::from(recipe.cooking_time) / speed).round() as i32).max(1);
                if self.cooking_total_time != total {
                    self.cooking_total_time = total;
                    if self.cooking_timer > total {
                        self.cooking_timer = 0;
                    }
                }
                self.cooking_timer += 1;
                if self.cooking_timer >= total {
                    self.cooking_timer = 0;
                    if let Some(mut out) = self.items.get(2).copied() {
                        if out.is_empty() {
                            out = recipe.result;
                        } else {
                            out.grow(recipe.result.count);
                        }
                        self.items[2] = out;
                    }
                    self.items[0].shrink(1);
                    if let Some(entry) = self
                        .recipes_used
                        .iter_mut()
                        .find(|(id, _)| *id == recipe.id)
                    {
                        entry.1 += 1;
                    } else {
                        self.recipes_used.push((recipe.id, 1));
                    }
                    cooked = Some(recipe.result);
                }
            } else {
                self.cooking_timer = 0;
            }
        } else {
            self.cooking_timer = 0;
        }

        let now_lit = self.lit_time_remaining > 0;
        FurnaceTickResult {
            lit_changed: if was_lit != now_lit { Some(now_lit) } else { None },
            cooked,
            consumed_fuel,
            lit: now_lit,
        }
    }
}

/// `BrewingFuel` component data for the item in the fuel slot (slot 4).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BrewingFuel {
    pub uses: i32,
    pub speed_multiplier: f32,
    pub remainder: Option<ItemStack>,
}

/// Host recipe view for `BrewingStandBlockEntity`.
pub trait BrewingRules {
    fn fuel_for(&self, stack: &ItemStack) -> Option<BrewingFuel>;
    fn is_ingredient(&self, stack: &ItemStack) -> bool;
    fn brew(&self, potion: &ItemStack, ingredient: &ItemStack) -> Option<ItemStack>;
}

/// Outcome of one `BrewingStandBlockEntity.serverTick`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BrewingTickResult {
    pub brewed: bool,
    pub fuel_consumed: bool,
    pub started: bool,
    pub brew_time: i32,
    pub total_brew_time: i32,
    /// Matches block-state `has_bottle_0..2` after the tick.
    pub potion_bits: [bool; 3],
}

/// 0..2 potion slots, 3 ingredient slot, 4 fuel slot.
#[derive(Clone, Debug, PartialEq)]
pub struct BrewingStandState {
    pub items: [ItemStack; 5],
    pub brew_time: i32,
    pub total_brew_time: i32,
    pub ingredient: Option<&'static str>,
    pub fuel: i32,
    pub total_fuel: i32,
    pub speed_multiplier: f32,
    pub last_potion_count: [bool; 3],
}

impl Default for BrewingStandState {
    fn default() -> Self {
        Self {
            items: [ItemStack::EMPTY; 5],
            brew_time: 0,
            total_brew_time: 0,
            ingredient: None,
            fuel: 0,
            total_fuel: 0,
            speed_multiplier: 1.0,
            last_potion_count: [false; 3],
        }
    }
}

impl BrewingStandState {
    pub fn comparator_signal(&self) -> u8 {
        container_comparator_signal(&self.items, 64)
    }

    pub fn potion_bits(&self) -> [bool; 3] {
        [
            !self.items[0].is_empty(),
            !self.items[1].is_empty(),
            !self.items[2].is_empty(),
        ]
    }

    fn is_brewable(&self, rules: &impl BrewingRules) -> bool {
        let ingredient = self.items[3];
        if ingredient.is_empty() || !rules.is_ingredient(&ingredient) {
            return false;
        }
        (0..3).any(|slot| {
            let potion = self.items[slot];
            !potion.is_empty() && rules.brew(&potion, &ingredient).is_some()
        })
    }

    fn do_brew(&mut self, rules: &impl BrewingRules) {
        let ingredient = self.items[3];
        for slot in 0..3 {
            let potion = self.items[slot];
            if potion.is_empty() {
                continue;
            }
            if let Some(result) = rules.brew(&potion, &ingredient)
                && !result.is_empty()
            {
                self.items[slot] = result;
            }
        }
        self.items[3].shrink(1);
        if self.items[3].is_empty() {
            self.ingredient = None;
        }
    }

    /// Vanilla `BrewingStandBlockEntity.serverTick` (400-tick default brew).
    pub fn server_tick(&mut self, rules: &impl BrewingRules) -> BrewingTickResult {
        let mut fuel_consumed = false;
        let mut started = false;
        let mut brewed = false;

        if self.fuel <= 0
            && let Some(fuel) = rules.fuel_for(&self.items[4])
        {
            self.fuel = fuel.uses;
            self.total_fuel = fuel.uses;
            self.speed_multiplier = fuel.speed_multiplier;
            let remainder = fuel.remainder;
            if self.items[4].count <= 1 {
                self.items[4] = match remainder {
                    Some(rest) if !rest.is_empty() => rest,
                    _ => ItemStack::EMPTY,
                };
            } else {
                self.items[4].count -= 1;
            }
            fuel_consumed = true;
        }

        let brewable = self.is_brewable(rules);
        let was_brewing = self.brew_time > 0;
        if was_brewing {
            self.brew_time -= 1;
            let finished = self.brew_time == 0;
            if finished && brewable {
                self.do_brew(rules);
                brewed = true;
            } else if !brewable || self.ingredient != Some(self.items[3].item) {
                self.brew_time = 0;
            }
        } else if brewable && self.fuel > 0 {
            let speed = if self.speed_multiplier.is_finite() && self.speed_multiplier > 0.0 {
                self.speed_multiplier
            } else {
                1.0
            };
            self.fuel -= 1;
            self.brew_time = (400.0_f32 / speed).ceil() as i32;
            self.total_brew_time = self.brew_time;
            self.ingredient = Some(self.items[3].item);
            started = true;
        }

        let bits = self.potion_bits();
        self.last_potion_count = bits;
        BrewingTickResult {
            brewed,
            fuel_consumed,
            started,
            brew_time: self.brew_time,
            total_brew_time: self.total_brew_time,
            potion_bits: bits,
        }
    }
}

/// Next hopper action after `HopperBlockEntity.pushItemsTick`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HopperTickAction {
    /// Cooldown still active or hopper disabled.
    Idle,
    /// `!isOnCooldown && ENABLED`: host should attempt push/pull; then call
    /// [`HopperState::finish_transfer`] with whether an item moved.
    TryMove,
}

/// `HopperBlockEntity`: 5 slots, `TransferCooldown`, `tickedGameTime`.
#[derive(Clone, Debug, PartialEq)]
pub struct HopperState {
    pub container: ContainerState,
    pub cooldown_time: i32,
    pub ticked_game_time: i64,
}

impl Default for HopperState {
    fn default() -> Self {
        Self {
            container: ContainerState::new(5),
            cooldown_time: -1,
            ticked_game_time: 0,
        }
    }
}

impl HopperState {
    pub fn comparator_signal(&self) -> u8 {
        self.container.comparator_signal()
    }

    /// Vanilla `pushItemsTick` prologue: decrement cooldown, record game time,
    /// reset negative cooldown to 0, and signal whether a transfer is due.
    pub fn server_tick(&mut self, game_time: i64, enabled: bool) -> HopperTickAction {
        self.cooldown_time -= 1;
        self.ticked_game_time = game_time;
        if self.cooldown_time > 0 {
            return HopperTickAction::Idle;
        }
        self.cooldown_time = 0;
        if enabled { HopperTickAction::TryMove } else { HopperTickAction::Idle }
    }

    /// `setCooldown(8)` when an item moved into/out of the hopper.
    pub fn finish_transfer(&mut self, moved: bool) {
        if moved {
            self.cooldown_time = 8;
        }
    }
}

/// Vanilla hopper `tryMoveInItem` simplification: moves one item from the
/// first non-empty source slot into a matching/empty destination slot.
pub fn move_one_item(from: &mut [ItemStack], to: &mut [ItemStack]) -> bool {
    let Some(source_index) = from.iter().position(|stack| !stack.is_empty()) else {
        return false;
    };
    let mut moving = from[source_index];
    for destination in to.iter_mut() {
        if destination.is_empty() {
            let mut placed = moving;
            placed.count = 1;
            *destination = placed;
            moving.shrink(1);
            break;
        }
        if destination.same_item(moving) {
            let max = if destination.max_stack == 0 { 64 } else { destination.max_stack };
            if destination.count < max {
                destination.count += 1;
                moving.shrink(1);
                break;
            }
        } else {
            continue;
        }
    }
    if moving.count < from[source_index].count {
        from[source_index] = moving;
        true
    } else {
        false
    }
}

/// Single cooked result produced by a campfire slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CampfireCooked {
    pub slot: usize,
    pub result: ItemStack,
}

/// `CampfireBlockEntity`: 4 food slots, per-slot progress / total time.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CampfireState {
    pub items: [ItemStack; 4],
    pub cooking_progress: [i32; 4],
    pub cooking_times: [i32; 4],
}

impl CampfireState {
    pub fn place_food(&mut self, slot: usize, stack: ItemStack, cooking_time: i32) -> bool {
        if slot >= 4 || !self.items[slot].is_empty() || stack.is_empty() {
            return false;
        }
        let mut single = stack;
        single.count = 1;
        self.items[slot] = single;
        self.cooking_progress[slot] = 0;
        self.cooking_times[slot] = cooking_time;
        true
    }

    /// Vanilla `cookTick` when the campfire block-state `LIT` is true.
    /// `recipe` returns the cooked result for an input stack; vanilla falls
    /// back to dropping the raw input when no recipe is found.
    pub fn cook_tick<F: FnMut(&ItemStack) -> Option<ItemStack>>(
        &mut self,
        mut recipe: F,
    ) -> Vec<CampfireCooked> {
        let mut cooked = Vec::new();
        for slot in 0..4 {
            let input = self.items[slot];
            if input.is_empty() {
                continue;
            }
            self.cooking_progress[slot] += 1;
            if self.cooking_progress[slot] >= self.cooking_times[slot] {
                let result = recipe(&input)
                    .filter(|stack| !stack.is_empty())
                    .unwrap_or(input);
                self.items[slot] = ItemStack::EMPTY;
                self.cooking_progress[slot] = 0;
                self.cooking_times[slot] = 0;
                cooked.push(CampfireCooked { slot, result });
            }
        }
        cooked
    }

    /// Vanilla `cooldownTick`: progress decreases by 2, clamped to
    /// `[0, max(0, cookingTime)]`.
    pub fn cooldown_tick(&mut self) -> bool {
        let mut changed = false;
        for slot in 0..4 {
            if self.cooking_progress[slot] > 0 {
                changed = true;
                let upper = self.cooking_times[slot].max(0);
                self.cooking_progress[slot] = (self.cooking_progress[slot] - 2).clamp(0, upper);
            }
        }
        changed
    }
}

/// `ChiseledBookShelfBlockEntity`: 6 single-book slots + last interacted slot.
#[derive(Clone, Debug, PartialEq)]
pub struct ChiseledBookshelfState {
    pub items: [ItemStack; 6],
    pub last_interacted_slot: i8,
}

impl Default for ChiseledBookshelfState {
    fn default() -> Self {
        Self { items: [ItemStack::EMPTY; 6], last_interacted_slot: -1 }
    }
}

impl ChiseledBookshelfState {
    /// Inserts a single book; returns false when the slot is out of range or
    /// already occupied (`canPlaceItem` / `setItem` rules).
    pub fn set_book(&mut self, slot: usize, mut stack: ItemStack) -> bool {
        if slot >= 6 || stack.is_empty() || !self.items[slot].is_empty() {
            return false;
        }
        stack.count = 1;
        stack.max_stack = 1;
        self.items[slot] = stack;
        self.last_interacted_slot = slot as i8;
        true
    }

    pub fn remove_book(&mut self, slot: usize) -> ItemStack {
        if slot >= 6 || self.items[slot].is_empty() {
            return ItemStack::EMPTY;
        }
        let removed = self.items[slot];
        self.items[slot] = ItemStack::EMPTY;
        self.last_interacted_slot = slot as i8;
        removed
    }

    pub fn occupied_flags(&self) -> [bool; 6] {
        let mut flags = [false; 6];
        for (index, flag) in flags.iter_mut().enumerate() {
            *flag = !self.items[index].is_empty();
        }
        flags
    }

    pub fn occupied_mask(&self) -> u8 {
        let mut mask = 0_u8;
        for index in 0..6 {
            if !self.items[index].is_empty() {
                mask |= 1 << index;
            }
        }
        mask
    }

    /// `ChiseledBookShelfBlock.getAnalogOutputSignal` =
    /// `last_interacted_slot + 1`, or 0 when no slot was interacted with.
    pub fn comparator_signal(&self) -> u8 {
        if self.last_interacted_slot < 0 {
            0
        } else {
            (self.last_interacted_slot as i32 + 1).clamp(0, 15) as u8
        }
    }
}

/// `ShelfBlockEntity`: 3 item slots + `align_items_to_bottom`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShelfState {
    pub items: [ItemStack; 3],
    pub align_items_to_bottom: bool,
}

impl ShelfState {
    pub fn set_item(&mut self, slot: usize, stack: ItemStack) -> bool {
        if slot >= 3 {
            return false;
        }
        self.items[slot] = if stack.is_empty() { ItemStack::EMPTY } else { stack };
        true
    }

    pub fn comparator_signal(&self, facing: Facing, query_direction: Facing) -> u8 {
        if query_direction != facing.opposite() {
            return 0;
        }
        let mut mask = 0_u8;
        for index in 0..3 {
            if !self.items[index].is_empty() {
                mask |= 1 << index;
            }
        }
        mask
    }
}

/// `DecoratedPotBlockEntity.WobbleStyle`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WobbleStyle {
    Positive,
    Negative,
}

pub const DEFAULT_POT_SHERD: &str = "minecraft:brick";

/// `DecoratedPotBlockEntity`: 4 sherds (`back, left, right, front` codec order,
/// modelled as `[left, back, front, right]` matching `sherds` NBT list order),
/// single stored item, wobble event, loot table.
#[derive(Clone, Debug, PartialEq)]
pub struct DecoratedPotState {
    pub sherds: [&'static str; 4],
    pub item: ItemStack,
    pub wobble_started_at_tick: i64,
    pub last_wobble_style: Option<WobbleStyle>,
    pub loot_table: Option<&'static str>,
    pub loot_table_seed: i64,
}

impl Default for DecoratedPotState {
    fn default() -> Self {
        Self {
            sherds: [DEFAULT_POT_SHERD; 4],
            item: ItemStack::EMPTY,
            wobble_started_at_tick: 0,
            last_wobble_style: None,
            loot_table: None,
            loot_table_seed: 0,
        }
    }
}

impl DecoratedPotState {
    pub fn set_item(&mut self, stack: ItemStack) {
        self.item = if stack.is_empty() {
            ItemStack::EMPTY
        } else {
            let mut single = stack;
            single.count = 1;
            single.max_stack = 1;
            single
        };
    }

    pub fn take_item(&mut self) -> ItemStack {
        std::mem::replace(&mut self.item, ItemStack::EMPTY)
    }

    pub fn wobble(&mut self, style: WobbleStyle, game_time: i64) {
        self.wobble_started_at_tick = game_time;
        self.last_wobble_style = Some(style);
    }

    /// One-slot `ContainerSingleItem` comparator: signal 15 when non-empty.
    pub fn comparator_signal(&self) -> u8 {
        if self.item.is_empty() {
            0
        } else {
            container_comparator_signal(&[self.item], 1)
        }
    }
}

/// `CrafterBlockEntity`: 9 crafting slots, disabled slot bitmask (saved as
/// sorted index array in `disabled_slots`), `crafting_ticks_remaining`,
/// `triggered`.
#[derive(Clone, Debug, PartialEq)]
pub struct CrafterState {
    pub container: ContainerState,
    pub crafting_ticks_remaining: i32,
    pub triggered: bool,
    pub disabled_slots: u16,
}

impl Default for CrafterState {
    fn default() -> Self {
        Self {
            container: ContainerState::new(9),
            crafting_ticks_remaining: 0,
            triggered: false,
            disabled_slots: 0,
        }
    }
}

/// Outcome of `CrafterBlockEntity.serverTick`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CrafterTickResult {
    pub crafting_finished: bool,
    pub crafting_ticks_remaining: i32,
}

impl CrafterState {
    pub fn is_slot_disabled(&self, slot: usize) -> bool {
        slot < 9 && (self.disabled_slots & (1 << slot)) != 0
    }

    /// `setSlotState`: only empty slots may be disabled.
    pub fn set_slot_state(&mut self, slot: usize, disabled: bool) -> bool {
        if slot >= 9 {
            return false;
        }
        if disabled && !self.container.items[slot].is_empty() {
            return false;
        }
        if disabled {
            self.disabled_slots |= 1 << slot;
        } else {
            self.disabled_slots &= !(1 << slot);
        }
        true
    }

    /// NBT `disabled_slots` int array: disabled slot indices in ascending order.
    pub fn disabled_slot_indices(&self) -> Vec<u8> {
        (0..9_u8).filter(|slot| self.is_slot_disabled(usize::from(*slot))).collect()
    }

    /// `CrafterBlockEntity.getRedstoneSignal`: slots that contain an item OR
    /// are disabled, counted over all 9 slots (0..=9).
    pub fn comparator_signal(&self) -> u8 {
        let mut signal = 0_u8;
        for slot in 0..9 {
            if !self.container.items[slot].is_empty() || self.is_slot_disabled(slot) {
                signal += 1;
            }
        }
        signal
    }

    /// Vanilla `serverTick`: decrement `crafting_ticks_remaining` while >= 0;
    /// when it reaches zero the block's `CRAFTING` property clears.
    pub fn server_tick(&mut self) -> CrafterTickResult {
        let next = self.crafting_ticks_remaining - 1;
        if next < 0 {
            return CrafterTickResult {
                crafting_finished: false,
                crafting_ticks_remaining: self.crafting_ticks_remaining,
            };
        }
        self.crafting_ticks_remaining = next;
        CrafterTickResult {
            crafting_finished: next == 0,
            crafting_ticks_remaining: next,
        }
    }
}

/// `JukeboxBlockEntity`: one record slot, playlist position, song playback
/// counter. `song_length_ticks` and `song_comparator_output` mirror data
/// resolved from the `JukeboxSong` component of the stored disc.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct JukeboxState {
    pub item: ItemStack,
    pub playlist_position: Option<i32>,
    pub ticks_since_song_started: i64,
    pub song_length_ticks: Option<i64>,
    pub song_comparator_output: u8,
    pub playing: bool,
}

/// Outcome of `JukeboxBlockEntity.tickWithRecord`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JukeboxTickResult {
    pub song_finished: bool,
    pub ticks_since_song_started: i64,
}

impl JukeboxState {
    pub fn set_record(
        &mut self,
        mut stack: ItemStack,
        song_length_ticks: Option<i64>,
        comparator_output: u8,
    ) -> bool {
        if stack.is_empty() {
            return false;
        }
        stack.count = 1;
        stack.max_stack = 1;
        self.item = stack;
        self.song_length_ticks = song_length_ticks;
        self.song_comparator_output = comparator_output.min(15);
        self.ticks_since_song_started = 0;
        self.playing = true;
        self.playlist_position = Some(0);
        true
    }

    pub fn clear_record(&mut self) -> ItemStack {
        let removed = std::mem::replace(&mut self.item, ItemStack::EMPTY);
        self.playing = false;
        self.ticks_since_song_started = 0;
        self.song_length_ticks = None;
        self.song_comparator_output = 0;
        self.playlist_position = None;
        removed
    }

    /// `JukeboxBlockEntity.getComparatorOutput` = active song comparator output.
    pub fn comparator_signal(&self) -> u8 {
        if self.item.is_empty() {
            0
        } else {
            self.song_comparator_output.min(15)
        }
    }

    /// Vanilla `tickWithRecord`: advance play time while a song is playing;
    /// once `ticks_since_song_started >= song_length_ticks` the song stops.
    pub fn tick_with_record(&mut self) -> JukeboxTickResult {
        if self.item.is_empty() || !self.playing {
            return JukeboxTickResult {
                song_finished: false,
                ticks_since_song_started: self.ticks_since_song_started,
            };
        }
        self.ticks_since_song_started += 1;
        let finished = self
            .song_length_ticks
            .is_some_and(|length| length > 0 && self.ticks_since_song_started >= length);
        if finished {
            self.playing = false;
        }
        JukeboxTickResult {
            song_finished: finished,
            ticks_since_song_started: self.ticks_since_song_started,
        }
    }

    /// Vanilla `tickWithoutRecord` in playlist mode: advances to the next
    /// playlist slot only when one exists.
    pub fn tick_without_record(&mut self, has_next: bool) -> bool {
        if self.item.is_empty() || !has_next {
            return false;
        }
        if let Some(position) = self.playlist_position.as_mut() {
            *position += 1;
        } else {
            self.playlist_position = Some(1);
        }
        true
    }
}

/// `LecternBlockEntity`: one book slot, current page, derived page count.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LecternState {
    pub book: ItemStack,
    pub page: i32,
    pub page_count: i32,
}

impl LecternState {
    pub fn has_book(&self) -> bool {
        !self.book.is_empty()
    }

    pub fn set_book(&mut self, stack: ItemStack, page_count: i32) {
        self.book = if stack.is_empty() {
            ItemStack::EMPTY
        } else {
            let mut single = stack;
            single.count = 1;
            single.max_stack = 1;
            single
        };
        self.page_count = page_count.max(0);
        self.page = 0;
    }

    pub fn clear_book(&mut self) -> ItemStack {
        self.page = 0;
        self.page_count = 0;
        std::mem::replace(&mut self.book, ItemStack::EMPTY)
    }

    pub fn page_in_range(&self) -> i32 {
        if self.page_count <= 1 {
            0
        } else {
            self.page.clamp(0, self.page_count - 1)
        }
    }

    pub fn set_page(&mut self, page: i32) -> i32 {
        self.page = page.max(0);
        self.page_in_range()
    }

    /// `LecternBlock.getAnalogOutputSignal`: guarded by block-state `HAS_BOOK`;
    /// page ratio over pageCount-1 scaled by 14 plus 1.
    pub fn comparator_signal(&self) -> u8 {
        if !self.has_book() {
            return 0;
        }
        let f = if self.page_count > 1 {
            self.page as f32 / (self.page_count - 1) as f32
        } else {
            1.0
        };
        ((f * 14.0).floor() as i32 + 1).clamp(0, 15) as u8
    }
}

/// Sign text payload (`SignText`) for one side.
#[derive(Clone, Debug, PartialEq)]
pub struct SignText {
    pub messages: [String; 4],
    pub color: &'static str,
    pub has_glowing_text: bool,
}

impl Default for SignText {
    fn default() -> Self {
        Self {
            messages: std::array::from_fn(|_| String::new()),
            color: "black",
            has_glowing_text: false,
        }
    }
}

impl SignText {
    pub fn set_message(&mut self, line: usize, message: impl Into<String>) {
        if let Some(slot) = self.messages.get_mut(line) {
            *slot = message.into();
        }
    }

    pub fn is_blank(&self) -> bool {
        self.messages.iter().all(String::is_empty)
    }
}

/// `SignBlockEntity` / `HangingSignBlockEntity` payload.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SignState {
    pub front_text: SignText,
    pub back_text: SignText,
    pub is_waxed: bool,
    pub allow_op_features: bool,
    pub player_who_may_edit: Option<u128>,
}

impl SignState {
    /// `SignBlockEntity.tick`: clears the editor UUID once the player is out
    /// of editing range (host computes `player_too_far`).
    pub fn tick_editor(&mut self, player_too_far: bool) -> bool {
        if self.player_who_may_edit.is_some() && player_too_far {
            self.player_who_may_edit = None;
            true
        } else {
            false
        }
    }

    pub fn set_editor(&mut self, player: u128) {
        self.player_who_may_edit = Some(player);
    }
}

/// Minimal `ResolvableProfile` payload for skulls.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GameProfileLite {
    pub name: Option<String>,
    pub id: Option<u128>,
    pub properties: Vec<(String, String)>,
}

impl GameProfileLite {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.id.is_none() && self.properties.is_empty()
    }
}

/// `SkullBlockEntity` payload + animation state.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SkullState {
    pub owner_profile: Option<GameProfileLite>,
    pub note_block_sound: Option<String>,
    pub custom_name: Option<String>,
    pub animation_tick_count: i32,
    pub is_animating: bool,
}

impl SkullState {
    /// `SkullBlockEntity.animation`: powered skulls advance the animation.
    pub fn animation_tick(&mut self, powered: bool) {
        if powered {
            self.is_animating = true;
            self.animation_tick_count += 1;
        } else {
            self.is_animating = false;
        }
    }

    pub fn animation(&self, partial_tick: f32) -> f32 {
        if self.is_animating {
            self.animation_tick_count as f32 + partial_tick
        } else {
            self.animation_tick_count as f32
        }
    }
}

/// Banner pattern layer (`patterns` list inside `BannerBlockEntity`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BannerPatternLayer {
    pub pattern: &'static str,
    pub color: &'static str,
}

/// Vanilla 49th block entity (`minecraft:banner`) which is absent from the
/// generated `BlockEntityKind` enum.  Exposed separately so hosts can still
/// store/behave correctly until the generated table gains a variant.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BannerState {
    pub custom_name: Option<String>,
    pub patterns: Vec<BannerPatternLayer>,
}

impl BannerState {
    pub const TYPE_ID: &'static str = super::core::BANNER_VANILLA_TYPE_ID;
    pub const NBT_FIELDS: &'static [&'static str] = &["CustomName", "patterns"];
    pub const DROP_NOTE: &'static str =
        "drops banner item with saved pattern layers/color and custom name components";
}

/// `BrushableBlockEntity`: suspicious sand / gravel brushing state.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushableState {
    pub item: ItemStack,
    pub hit_direction: Option<Facing>,
    pub brush_count: u8,
    pub brush_count_resets_at_tick: i64,
    pub cooldown_ends_at_tick: i64,
    pub loot_table: Option<&'static str>,
    pub loot_table_seed: i64,
}

impl Default for BrushableState {
    fn default() -> Self {
        Self {
            item: ItemStack::EMPTY,
            hit_direction: None,
            brush_count: 0,
            brush_count_resets_at_tick: 0,
            cooldown_ends_at_tick: 0,
            loot_table: None,
            loot_table_seed: 0,
        }
    }
}

/// Result of brushing a suspicious block once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrushResult {
    Cooldown { remaining_ticks: i64 },
    Progress { brush_count: u8 },
    Completed { item: ItemStack },
}

impl BrushableState {
    pub const BRUSH_COOLDOWN_TICKS: i64 = 10;
    pub const BRUSH_RESET_TICKS: i64 = 40;
    pub const REQUIRED_BRUSHES_TO_BREAK: u8 = 10;

    pub fn brush(&mut self, game_time: i64) -> BrushResult {
        if game_time < self.cooldown_ends_at_tick {
            return BrushResult::Cooldown {
                remaining_ticks: self.cooldown_ends_at_tick - game_time,
            };
        }
        if self.brush_count_resets_at_tick > 0 && game_time > self.brush_count_resets_at_tick {
            self.brush_count = 0;
        }
        self.brush_count = self.brush_count.saturating_add(1);
        self.brush_count_resets_at_tick = game_time + Self::BRUSH_RESET_TICKS;
        self.cooldown_ends_at_tick = game_time + Self::BRUSH_COOLDOWN_TICKS;
        if self.brush_count >= Self::REQUIRED_BRUSHES_TO_BREAK {
            self.brush_count = 0;
            let item = std::mem::replace(&mut self.item, ItemStack::EMPTY);
            BrushResult::Completed { item }
        } else {
            BrushResult::Progress { brush_count: self.brush_count }
        }
    }
}

/// Vanilla beacon primary/secondary effect pair encoded as status-effect ids.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BeaconEffect {
    pub effect: &'static str,
    pub amplifier: u8,
    pub duration_ticks: i32,
}

/// Outcome of `BeaconBlockEntity.serverTick`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeaconTickResult {
    pub levels: u8,
    pub active: bool,
    pub range: u8,
    pub effects: Vec<BeaconEffect>,
    pub levels_changed: bool,
}

/// `BeaconBlockEntity`: stored effects/name/lock plus derived pyramid level.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BeaconState {
    pub levels: u8,
    pub last_check_y: i32,
    pub primary_effect: Option<&'static str>,
    pub secondary_effect: Option<&'static str>,
    pub custom_name: Option<String>,
    pub lock: Option<String>,
}

/// Vanilla beacon effect table (levels 1..4, secondary only at level 4).
pub const BEACON_EFFECTS: [&str; 6] = [
    "minecraft:speed",
    "minecraft:haste",
    "minecraft:resistance",
    "minecraft:jump_boost",
    "minecraft:strength",
    "minecraft:regeneration",
];

impl BeaconState {
    /// `BeaconBlockEntity.serverTick` pyramid validation is delegated to the
    /// host (`computed_levels` = number of full 3x3..9x9 layers, 0..=4).
    /// Effects are applied for 260 ticks (`EFFECT_DURATION` 13 seconds) within
    /// `levels * 10 + 10` blocks.
    pub fn server_tick(&mut self, computed_levels: u8) -> BeaconTickResult {
        let levels = computed_levels.min(4);
        let levels_changed = levels != self.levels;
        self.levels = levels;
        let mut effects = Vec::new();
        if levels > 0 {
            if let Some(primary) = self.primary_effect
                && BEACON_EFFECTS[..5].contains(&primary)
            {
                let amplifier = u8::from(levels >= 4 && self.secondary_effect == Some(primary));
                effects.push(BeaconEffect {
                    effect: primary,
                    amplifier,
                    duration_ticks: 260,
                });
            }
            if levels >= 4
                && let Some(secondary) = self.secondary_effect
                && BEACON_EFFECTS.contains(&secondary)
            {
                let amplifier = u8::from(self.primary_effect == Some(secondary));
                effects.push(BeaconEffect {
                    effect: secondary,
                    amplifier,
                    duration_ticks: 260,
                });
            }
        }
        BeaconTickResult {
            levels,
            active: levels > 0,
            range: levels * 10 + 10,
            effects,
            levels_changed,
        }
    }

    pub fn set_effects(&mut self, primary: Option<&'static str>, secondary: Option<&'static str>) {
        self.primary_effect = primary;
        self.secondary_effect = secondary;
    }
}

/// One bee occupant inside a hive/nest (`bees` list entry).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BeeOccupant {
    pub entity_id: &'static str,
    pub ticks_in_hive: i32,
    pub min_ticks_in_hive: i32,
    pub has_nectar: bool,
}

impl BeeOccupant {
    pub const fn new(entity_id: &'static str, has_nectar: bool) -> Self {
        Self {
            entity_id,
            ticks_in_hive: 0,
            min_ticks_in_hive: if has_nectar { 2400 } else { 600 },
            has_nectar,
        }
    }
}

/// Outcome of `BeehiveBlockEntity.serverTick`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BeehiveTickResult {
    pub released: Vec<BeeOccupant>,
    pub work_sound: bool,
}

/// `BeehiveBlockEntity`: up to 3 bees + optional saved flower position.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BeehiveState {
    pub bees: Vec<BeeOccupant>,
    pub flower_pos: Option<Pos>,
}

impl BeehiveState {
    pub const MAX_OCCUPANTS: usize = 3;
    pub const MIN_TICKS_BEFORE_REENTERING_HIVE: i32 = 400;
    pub const MIN_OCCUPATION_TICKS_NECTAR: i32 = 2400;
    pub const MIN_OCCUPATION_TICKS_NECTARLESS: i32 = 600;

    pub fn occupant_count(&self) -> usize {
        self.bees.len()
    }

    pub fn is_full(&self) -> bool {
        self.bees.len() >= Self::MAX_OCCUPANTS
    }

    pub fn add_bee(&mut self, occupant: BeeOccupant) -> bool {
        if self.is_full() {
            return false;
        }
        self.bees.push(occupant);
        true
    }

    /// `BeehiveBlockEntity.tickOccupants` + periodic `BEEHIVE_WORK` sound
    /// roll (0.005 chance when non-empty). `can_leave` lets the host encode
    /// night/rain/bee-attached conditions.
    pub fn server_tick(&mut self, can_leave: bool, random_u64: u64) -> BeehiveTickResult {
        let mut released = Vec::new();
        let mut remaining = Vec::with_capacity(self.bees.len());
        for mut bee in self.bees.drain(..) {
            bee.ticks_in_hive += 1;
            if bee.ticks_in_hive >= bee.min_ticks_in_hive && can_leave {
                released.push(bee);
            } else {
                remaining.push(bee);
            }
        }
        self.bees = remaining;
        let work_sound = !self.bees.is_empty() && random_u64.is_multiple_of(200);
        BeehiveTickResult { released, work_sound }
    }

    /// `BeehiveBlock.getAnalogOutputSignal` = block-state `HONEY_LEVEL`.
    pub fn comparator_signal(honey_level: u8) -> u8 {
        honey_level.min(5)
    }
}

/// Outcome of `BellBlockEntity.tick`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BellTickResult {
    pub shaking: bool,
    pub resonating: bool,
    pub glow_tick: bool,
    pub changed: bool,
}

/// `BellBlockEntity` transient ringing state.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BellState {
    pub ticks: i32,
    pub shaking: bool,
    pub click_direction: Option<Facing>,
    pub resonating: bool,
    pub resonation_ticks: i32,
    pub last_ring_timestamp: i64,
}

impl BellState {
    pub const DURATION: i32 = 50;
    pub const GLOW_DURATION: i64 = 60;
    pub const MAX_RESONATION_TICKS: i32 = 40;
    pub const TICKS_BEFORE_RESONATION: i32 = 5;

    /// `BellBlockEntity.onHit`.
    pub fn ring(&mut self, game_time: i64, direction: Facing) {
        self.shaking = true;
        self.ticks = 0;
        self.click_direction = Some(direction);
        self.last_ring_timestamp = game_time;
        self.resonating = false;
        self.resonation_ticks = 0;
    }

    pub fn is_glowing(&self, game_time: i64) -> bool {
        self.last_ring_timestamp > 0
            && game_time.saturating_sub(self.last_ring_timestamp) < Self::GLOW_DURATION
    }

    pub fn server_tick(&mut self) -> BellTickResult {
        let was_shaking = self.shaking;
        let was_resonating = self.resonating;
        let mut glow_tick = false;
        if self.shaking {
            self.ticks += 1;
            if self.ticks >= Self::TICKS_BEFORE_RESONATION && !self.resonating {
                self.resonating = true;
                self.resonation_ticks = 0;
            }
            if self.ticks >= Self::DURATION {
                self.shaking = false;
                self.ticks = 0;
                self.resonating = false;
                self.resonation_ticks = 0;
            }
        } else if self.resonating {
            self.resonation_ticks += 1;
            glow_tick = true;
            if self.resonation_ticks >= Self::MAX_RESONATION_TICKS {
                self.resonating = false;
                self.resonation_ticks = 0;
            }
        }
        BellTickResult {
            shaking: self.shaking,
            resonating: self.resonating,
            glow_tick,
            changed: was_shaking != self.shaking || was_resonating != self.resonating,
        }
    }
}

/// Outcome of one conduit cycle.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ConduitTickResult {
    pub active: bool,
    pub hunting: bool,
    pub ambient_sound: bool,
    pub refresh_frame: bool,
    pub effect_duration_ticks: i32,
    pub hunting_range: u8,
}

/// `ConduitBlockEntity`: frame/hunting state recomputed every 2 ticks.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ConduitState {
    pub tick_count: i32,
    pub active_rotation: f32,
    pub is_active: bool,
    pub is_hunting: bool,
    pub effect_blocks: Vec<Pos>,
    pub destroy_target: Option<u128>,
    pub next_ambient_sound_activation: i64,
}

impl ConduitState {
    pub const BLOCK_REFRESH_RATE: i32 = 2;
    pub const EFFECT_DURATION: i32 = 13;
    pub const EFFECT_DURATION_TICKS: i32 = 260;
    pub const ROTATION_SPEED: f32 = -0.0375;
    pub const MIN_ACTIVE_SIZE: u32 = 16;
    pub const MIN_KILL_SIZE: u32 = 42;
    pub const KILL_RANGE: u8 = 8;

    /// Host provides `frame_blocks` (valid conduit frame blocks, 16+ active,
    /// 42+ hunting).  Rotation/ambient sound/effect durations mirror vanilla.
    pub fn server_tick(&mut self, frame_blocks: u32, game_time: i64) -> ConduitTickResult {
        self.tick_count += 1;
        self.active_rotation = (self.active_rotation + Self::ROTATION_SPEED) % 360.0;
        let refresh_frame = self.tick_count % Self::BLOCK_REFRESH_RATE == 0;
        if refresh_frame {
            self.is_active = frame_blocks >= Self::MIN_ACTIVE_SIZE;
            self.is_hunting = frame_blocks >= Self::MIN_KILL_SIZE;
        }
        let ambient_sound = if self.is_active && game_time >= self.next_ambient_sound_activation {
            self.next_ambient_sound_activation = game_time + 60;
            true
        } else {
            false
        };
        ConduitTickResult {
            active: self.is_active,
            hunting: self.is_hunting,
            ambient_sound,
            refresh_frame,
            effect_duration_ticks: if self.is_active { Self::EFFECT_DURATION_TICKS } else { 0 },
            hunting_range: if self.is_hunting { Self::KILL_RANGE } else { 0 },
        }
    }
}

/// Client animation snapshot of an enchanting table.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct EnchantingAnimationFrame {
    pub time: i32,
    pub flip: f32,
    pub open: f32,
    pub rot: f32,
}

/// `EnchantingTableBlockEntity` animation fields + custom name.
#[derive(Clone, Debug, PartialEq)]
pub struct EnchantingTableState {
    pub custom_name: Option<String>,
    pub time: i32,
    pub flip: f32,
    pub o_flip: f32,
    pub flip_t: f32,
    pub flip_a: f32,
    pub open: f32,
    pub o_open: f32,
    pub rot: f32,
    pub o_rot: f32,
    pub t_rot: f32,
}

impl Default for EnchantingTableState {
    fn default() -> Self {
        Self {
            custom_name: None,
            time: 0,
            flip: 0.0,
            o_flip: 0.0,
            flip_t: 0.0,
            flip_a: 0.0,
            open: 0.0,
            o_open: 0.0,
            rot: 0.0,
            o_rot: 0.0,
            t_rot: 0.0,
        }
    }
}

impl EnchantingTableState {
    /// Deterministic approximation of the client `EnchantingTableBlockEntity`
    /// book levitation/flip animation (vanilla uses `RandomSource`).
    pub fn animation_tick(&mut self) -> EnchantingAnimationFrame {
        self.time += 1;
        self.o_flip = self.flip;
        self.o_open = self.open;
        self.o_rot = self.rot;
        if self.time % 40 == 0 {
            self.flip_t = (self.time as f32 * 0.37) % 6.283_185_5;
            self.flip_a = 0.02 + ((self.time % 9) as f32) * 0.004;
        }
        if self.flip < self.flip_t {
            self.flip += self.flip_a;
        } else if self.flip > self.flip_t {
            self.flip -= self.flip_a;
        } else {
            self.flip_t =
                ((self.flip_t + std::f32::consts::PI + 1.0) % (2.0 * std::f32::consts::PI)) - 0.5;
        }
        self.open += 0.1;
        self.t_rot += 0.1;
        self.rot += (self.t_rot - self.rot) * 0.4;
        EnchantingAnimationFrame {
            time: self.time,
            flip: self.flip,
            open: self.open,
            rot: self.rot,
        }
    }

    pub fn levitation_height(&self, partial_tick: f32) -> f32 {
        let open = self.o_open + (self.open - self.o_open) * partial_tick;
        (open * 0.1).sin() * 0.5 + 0.5
    }
}

/// `TheEndGatewayBlockEntity`: age, teleport cooldown, exit portal data.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EndGatewayState {
    pub age: i64,
    pub teleport_cooldown: i32,
    pub exit_portal: Option<Pos>,
    pub exact_teleport: bool,
}

impl EndGatewayState {
    pub const SPAWN_TIME: i64 = 200;
    pub const COOLDOWN_TIME: i32 = 40;
    pub const ATTENTION_INTERVAL: i64 = 2400;

    pub fn is_spawning(&self) -> bool {
        self.age < Self::SPAWN_TIME
    }

    pub fn is_cooling_down(&self) -> bool {
        self.teleport_cooldown > 0
    }

    pub fn spawn_percent(&self, partial_tick: f32) -> f32 {
        ((self.age as f32 + partial_tick) / Self::SPAWN_TIME as f32).clamp(0.0, 1.0)
    }

    pub fn cooldown_percent(&self, partial_tick: f32) -> f32 {
        1.0 - ((self.teleport_cooldown as f32 - partial_tick) / Self::COOLDOWN_TIME as f32)
            .clamp(0.0, 1.0)
    }

    pub fn trigger_cooldown(&mut self) {
        self.teleport_cooldown = Self::COOLDOWN_TIME;
    }

    pub fn set_exit_portal(&mut self, pos: Pos, exact_teleport: bool) {
        self.exit_portal = Some(pos);
        self.exact_teleport = exact_teleport;
    }

    /// `TheEndGatewayBlockEntity.portalTick`: age increments and teleport
    /// cooldown decrements; every `ATTENTION_INTERVAL` ticks the gateway
    /// resets to spawn state (`age = 0`).  Teleportation itself is host-owned.
    pub fn server_tick(&mut self) -> bool {
        self.age += 1;
        if self.teleport_cooldown > 0 {
            self.teleport_cooldown -= 1;
        }
        if self.age >= Self::ATTENTION_INTERVAL {
            self.age = 0;
            true
        } else {
            false
        }
    }
}

/// One weighted spawner potential (entity id + weight).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpawnPotential {
    pub entity: &'static str,
    pub weight: i32,
}

/// Outcome of one active spawner cycle (`BaseSpawner.serverTick`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MobSpawnerTickResult {
    pub broadcast_spawn: bool,
    pub spawn_count: i32,
    pub entity: Option<&'static str>,
    pub delay: i32,
}

/// `SpawnerBlockEntity` / `BaseSpawner` persisted fields + client spin.
#[derive(Clone, Debug, PartialEq)]
pub struct MobSpawnerState {
    pub spawn_delay: i32,
    pub min_spawn_delay: i32,
    pub max_spawn_delay: i32,
    pub spawn_count: i32,
    pub max_nearby_entities: i32,
    pub required_player_range: i32,
    pub spawn_range: i32,
    pub spin: f64,
    pub o_spin: f64,
    pub spawn_potentials: Vec<SpawnPotential>,
    pub next_entity: Option<&'static str>,
}

impl Default for MobSpawnerState {
    fn default() -> Self {
        Self {
            spawn_delay: 20,
            min_spawn_delay: 200,
            max_spawn_delay: 800,
            spawn_count: 4,
            max_nearby_entities: 6,
            required_player_range: 16,
            spawn_range: 4,
            spin: 0.0,
            o_spin: 0.0,
            spawn_potentials: Vec::new(),
            next_entity: None,
        }
    }
}

impl MobSpawnerState {
    /// Vanilla `BaseSpawner.serverTick` skeleton: returns early when no
    /// player is in range or spawner blocks are disabled; otherwise counts
    /// down `Delay` and fires a spawn event every `SpawnCount` attempts,
    /// resetting `Delay` to `next_delay` clamped to `[min, max]`.
    pub fn server_tick(
        &mut self,
        player_near: bool,
        spawner_enabled: bool,
        next_delay: i32,
    ) -> MobSpawnerTickResult {
        if !player_near || !spawner_enabled {
            return MobSpawnerTickResult::default();
        }
        if self.spawn_delay == -1 {
            self.spawn_delay = self.roll_delay(next_delay);
        }
        if self.spawn_delay > 0 {
            self.spawn_delay -= 1;
            return MobSpawnerTickResult { delay: self.spawn_delay, ..Default::default() };
        }
        let entity = self.next_entity.or_else(|| {
            self.spawn_potentials
                .first()
                .map(|potential| potential.entity)
        });
        self.spawn_delay = self.roll_delay(next_delay);
        MobSpawnerTickResult {
            broadcast_spawn: true,
            spawn_count: self.spawn_count,
            entity,
            delay: self.spawn_delay,
        }
    }

    fn roll_delay(&self, suggested: i32) -> i32 {
        suggested.clamp(self.min_spawn_delay.max(0), self.max_spawn_delay.max(0))
    }

    /// Client tick spin interpolation (`BaseSpawner.clientTick`).
    pub fn client_tick(&mut self) {
        self.o_spin = self.spin;
        self.spin = (self.spin + 1.0) % 360.0;
    }
}

/// Outcome of one `PistonMovingBlockEntity.tick`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct PistonTickResult {
    pub finalize_state: Option<u32>,
    pub remove_entity: bool,
    pub death_ticks: i32,
    pub progress: f32,
}

/// `PistonMovingBlockEntity` (`moving_piston`): moved state, direction,
/// extending/source flags, progress and client death ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct MovingPistonState {
    pub moved_state: u32,
    pub direction: Facing,
    pub extending: bool,
    pub is_source_piston: bool,
    pub progress: f32,
    pub progress_o: f32,
    pub last_ticked: i64,
    pub death_ticks: i32,
}

impl Default for MovingPistonState {
    fn default() -> Self {
        Self {
            moved_state: 0,
            direction: Facing::North,
            extending: false,
            is_source_piston: false,
            progress: 0.0,
            progress_o: 0.0,
            last_ticked: 0,
            death_ticks: 0,
        }
    }
}

impl MovingPistonState {
    /// Vanilla progress/finalize step.  Entity collision pushing is host-owned
    /// (its result is the `moveCollidedEntities` / `moveStuckEntities` calls).
    pub fn tick(&mut self, game_time: i64) -> PistonTickResult {
        self.last_ticked = game_time;
        self.progress_o = self.progress;
        if self.progress_o >= 1.0 {
            return PistonTickResult {
                finalize_state: Some(self.moved_state),
                remove_entity: true,
                death_ticks: self.death_ticks,
                progress: self.progress,
            };
        }
        let next = (self.progress + 0.5).min(1.0);
        self.progress = next;
        PistonTickResult {
            finalize_state: None,
            remove_entity: false,
            death_ticks: self.death_ticks,
            progress: next,
        }
    }

    /// Client-only death animation: holds for 5 extra ticks after finalize.
    pub fn client_death_tick(&mut self) -> bool {
        if self.progress_o >= 1.0 && self.death_ticks < 5 {
            self.death_ticks += 1;
            false
        } else {
            true
        }
    }
}

/// Block-state `potent_sulfur_state` values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PotentSulfurPhase {
    Dry,
    Wet,
    Dormant,
    Erupting,
    Continuous,
}

/// Outcome of `PotentSulfurBlockEntity` ticker family.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PotentSulfurTickResult {
    pub effect_tick: bool,
    pub particle_tick: bool,
    pub sound_tick: bool,
    pub erupted: bool,
    pub launch_entities: bool,
    pub waiting_countdown: i32,
}

/// `PotentSulfurBlockEntity`: saved `countdown` + runtime `eruptionTick`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PotentSulfurState {
    pub waiting_countdown: i32,
    pub eruption_tick: i64,
}

impl PotentSulfurState {
    pub const EFFECT_APPLICATION_FREQUENCY_TICKS: i64 = 10;
    pub const EFFECT_DURATION_IN_TICKS: i32 = 80;
    pub const EFFECT_RANGE: f32 = 3.0;
    pub const PARTICLE_FREQUENCY_TICKS: i64 = 20;
    pub const SOUND_FREQUENCY_TICKS: i64 = 40;
    pub const GEYSER_BASE_LAUNCH_SPEED: f32 = 0.3;
    pub const GEYSER_LAUNCH_FORCE: f32 = 0.2;

    /// Combines the four vanilla tickers into flags the host turns into
    /// nausea application, gas particles, geyser sounds and entity launch.
    pub fn server_tick(&mut self, game_time: i64, phase: PotentSulfurPhase) -> PotentSulfurTickResult {
        let mut erupted = false;
        if self.waiting_countdown > 0 {
            self.waiting_countdown -= 1;
            if self.waiting_countdown == 0 {
                self.eruption_tick = game_time;
                erupted = true;
            }
        }
        let active_phase = matches!(
            phase,
            PotentSulfurPhase::Wet | PotentSulfurPhase::Erupting | PotentSulfurPhase::Continuous
        );
        PotentSulfurTickResult {
            effect_tick: active_phase
                && game_time % Self::EFFECT_APPLICATION_FREQUENCY_TICKS == 0,
            particle_tick: game_time % Self::PARTICLE_FREQUENCY_TICKS == 0,
            sound_tick: active_phase && game_time % Self::SOUND_FREQUENCY_TICKS == 0,
            erupted,
            launch_entities: matches!(
                phase,
                PotentSulfurPhase::Erupting | PotentSulfurPhase::Continuous
            ),
            waiting_countdown: self.waiting_countdown,
        }
    }
}

/// Saved `listener` vibration data shared by sculk sensor/shrieker.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct VibrationData {
    pub last_event_frequency: u8,
    pub last_event_pos: Option<Pos>,
    pub last_event_game_time: i64,
    pub travel_time_in_ticks: i32,
    pub listener_selector: Option<&'static str>,
}

impl VibrationData {
    pub fn receive(
        &mut self,
        frequency: u8,
        source_pos: Pos,
        game_time: i64,
        travel_time_in_ticks: i32,
        selector: Option<&'static str>,
    ) {
        self.last_event_frequency = frequency;
        self.last_event_pos = Some(source_pos);
        self.last_event_game_time = game_time;
        self.travel_time_in_ticks = travel_time_in_ticks.max(0);
        self.listener_selector = selector;
    }

    /// Decrements travel time; returns true when a vibration arrives this tick.
    pub fn server_tick(&mut self) -> bool {
        if self.travel_time_in_ticks > 0 {
            self.travel_time_in_ticks -= 1;
            self.travel_time_in_ticks == 0
        } else {
            false
        }
    }

    pub fn has_pending(&self) -> bool {
        self.travel_time_in_ticks > 0
    }
}

/// `SculkSensorBlockEntity` / `CalibratedSculkSensorBlockEntity` payload.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SculkSensorState {
    pub last_vibration_frequency: u8,
    pub listener: VibrationData,
}

impl SculkSensorState {
    pub fn receive_vibration(
        &mut self,
        frequency: u8,
        source_pos: Pos,
        game_time: i64,
        travel_time_in_ticks: i32,
        selector: Option<&'static str>,
    ) {
        self.listener.receive(
            frequency,
            source_pos,
            game_time,
            travel_time_in_ticks,
            selector,
        );
    }

    /// Advances vibration travel; returns the arrived frequency when the
    /// sensor should activate this tick.
    pub fn server_tick(&mut self) -> Option<u8> {
        if self.listener.server_tick() {
            let frequency = self.listener.last_event_frequency;
            self.last_vibration_frequency = frequency;
            Some(frequency)
        } else {
            None
        }
    }

    /// `SculkSensorBlock.getAnalogOutputSignal`: only while block-state phase
    /// is `ACTIVE` does the sensor output `last_vibration_frequency`.
    pub fn comparator_signal(&self, phase_is_active: bool) -> u8 {
        if phase_is_active {
            self.last_vibration_frequency.min(15)
        } else {
            0
        }
    }
}

/// Calibrated sculk sensor only hears vibrations from its facing side; the
/// direction helper mirrors the `FACING` block-state filter.
pub const fn calibrated_accepts_from(sensor_facing: Facing, source_direction: Facing) -> bool {
    matches!(
        (sensor_facing, source_direction),
        (Facing::North, Facing::North)
            | (Facing::South, Facing::South)
            | (Facing::East, Facing::East)
            | (Facing::West, Facing::West)
            | (Facing::Up, Facing::Up)
            | (Facing::Down, Facing::Down)
    )
}

/// Result of a sculk shrieker shriek request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SculkShriekerEvent {
    Warning { level: u8 },
    SummonWarden,
}

/// `SculkShriekerBlockEntity`: saved warning level + listener + shriek timer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SculkShriekerState {
    pub warning_level: u8,
    pub listener: VibrationData,
    /// Remaining `SHRIEKING_TICKS` (90) while block-state shrieking is active.
    pub shrieking_ticks: i32,
}

impl SculkShriekerState {
    pub const SHRIEKING_TICKS: i32 = 90;
    pub const WARDEN_SPAWN_ATTEMPTS: i32 = 20;
    pub const WARNING_SOUND_RADIUS: u8 = 10;
    pub const DARKNESS_RADIUS: u8 = 40;

    /// `tryShriek`: levels 0..3 increment warning level and play a warning
    /// sound; at level 4 the next shriek summons a warden and resets to 0.
    pub fn on_shriek_request(&mut self) -> SculkShriekerEvent {
        self.shrieking_ticks = Self::SHRIEKING_TICKS;
        if self.warning_level >= 4 {
            self.warning_level = 0;
            SculkShriekerEvent::SummonWarden
        } else {
            self.warning_level += 1;
            SculkShriekerEvent::Warning { level: self.warning_level }
        }
    }

    pub fn server_tick(&mut self) -> bool {
        if self.shrieking_ticks > 0 {
            self.shrieking_ticks -= 1;
            self.shrieking_ticks == 0
        } else {
            false
        }
    }
}

/// `CreakingHeartBlockEntity` runtime result.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CreakingHeartTickResult {
    pub particles: bool,
    pub hurt_sound: bool,
    pub output_signal_changed: bool,
}

/// `CreakingHeartBlockEntity` saved `creaking` UUID + runtime state.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CreakingHeartState {
    pub creaking: Option<u128>,
    pub ticks_existed: i64,
    pub ticker: i32,
    pub emitter: i32,
    pub emitter_target: Option<Pos>,
    pub output_signal: i32,
}

impl CreakingHeartState {
    pub const CREAKING_ROAMING_RADIUS: f64 = 32.0;
    pub const HURT_CALL_TOTAL_TICKS: i32 = 100;
    pub const HURT_CALL_INTERVAL: i32 = 10;
    pub const UPDATE_TICKS: i32 = 20;
    pub const UPDATE_TICKS_VARIANCE: i32 = 5;

    /// Exact vanilla `computeAnalogOutputSignal`: 0 without a bound creaking
    /// or protector; otherwise `15 - floor(clamp(distance, 0, 32) / 32 * 15)`.
    pub fn comparator_signal_for_distance(distance: f64, bound: bool) -> u8 {
        if !bound {
            return 0;
        }
        let normalized = distance.clamp(0.0, Self::CREAKING_ROAMING_RADIUS)
            / Self::CREAKING_ROAMING_RADIUS;
        (15.0 - (normalized * 15.0).floor()) as u8
    }

    pub fn refresh_output_signal(&mut self, distance: Option<f64>) -> bool {
        let next = distance
            .map(|value| i32::from(Self::comparator_signal_for_distance(value, true)))
            .unwrap_or(0);
        let changed = next != self.output_signal;
        self.output_signal = next;
        changed
    }

    pub fn comparator_signal(&self) -> i32 {
        self.output_signal.clamp(0, 15)
    }

    pub fn start_hurt_call(&mut self, target: Option<Pos>) {
        self.emitter = Self::HURT_CALL_TOTAL_TICKS;
        self.emitter_target = target;
    }

    pub fn server_tick(&mut self) -> CreakingHeartTickResult {
        self.ticks_existed += 1;
        let mut particles = false;
        let mut hurt_sound = false;
        if self.emitter > 0 {
            if self.emitter > 50 {
                particles = true;
            }
            if self.emitter % Self::HURT_CALL_INTERVAL == 0 && self.emitter_target.is_some() {
                hurt_sound = true;
            }
            self.emitter -= 1;
        } else {
            self.emitter_target = None;
        }
        CreakingHeartTickResult {
            particles,
            hurt_sound,
            output_signal_changed: false,
        }
    }
}

/// `TrialSpawnerConfig` record subset used by the state machine.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TrialSpawnerConfig {
    pub spawn_range: i32,
    pub total_mobs: f32,
    pub simultaneous_mobs: f32,
    pub total_mobs_added_per_player: f32,
    pub simultaneous_mobs_added_per_player: f32,
    pub ticks_between_spawn: i32,
}

impl Default for TrialSpawnerConfig {
    fn default() -> Self {
        // Default trial-spawner values: 6 total / 2 simultaneous at one player,
        // +2 total / +1 simultaneous per extra player, 40 ticks between spawns.
        Self {
            spawn_range: 4,
            total_mobs: 6.0,
            simultaneous_mobs: 2.0,
            total_mobs_added_per_player: 2.0,
            simultaneous_mobs_added_per_player: 1.0,
            ticks_between_spawn: 40,
        }
    }
}

impl TrialSpawnerConfig {
    pub fn target_total_mobs(self, additional_players: i32) -> i32 {
        (self.total_mobs + additional_players.max(0) as f32 * self.total_mobs_added_per_player)
            .floor() as i32
    }

    pub fn target_simultaneous_mobs(self, additional_players: i32) -> i32 {
        (self.simultaneous_mobs
            + additional_players.max(0) as f32 * self.simultaneous_mobs_added_per_player)
            .floor() as i32
    }
}

/// Block-state `trial_spawner_state` values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrialSpawnerGuiState {
    Inactive,
    WaitingForPlayers,
    Active,
    WaitingForRewardEjection,
    EjectingReward,
    Cooldown,
}

impl TrialSpawnerGuiState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inactive => "inactive",
            Self::WaitingForPlayers => "waiting_for_players",
            Self::Active => "active",
            Self::WaitingForRewardEjection => "waiting_for_reward_ejection",
            Self::EjectingReward => "ejecting_reward",
            Self::Cooldown => "cooldown",
        }
    }
}

/// Outcome of one trial-spawner state tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TrialSpawnerTickResult {
    pub previous_state: Option<TrialSpawnerGuiState>,
    pub state: Option<TrialSpawnerGuiState>,
    pub spawn_ready: bool,
    pub eject_ready: bool,
}

/// `TrialSpawnerBlockEntity` saved `TrialSpawnerStateData` fields + runtime
/// spin/state cache/config.
#[derive(Clone, Debug, PartialEq)]
pub struct TrialSpawnerState {
    pub detected_players: Vec<u128>,
    pub current_mobs: Vec<u128>,
    pub cooldown_ends_at: i64,
    pub next_mob_spawns_at: i64,
    pub total_mobs_spawned: i32,
    pub next_spawn_data: Option<&'static str>,
    pub ejecting_loot_table: Option<&'static str>,
    pub spin: f64,
    pub o_spin: f64,
    pub is_ominous: bool,
    pub gui_state: TrialSpawnerGuiState,
    pub config: TrialSpawnerConfig,
    pub ominous_config: TrialSpawnerConfig,
    pub waiting_for_reward_ticks: i32,
}

impl Default for TrialSpawnerState {
    fn default() -> Self {
        Self {
            detected_players: Vec::new(),
            current_mobs: Vec::new(),
            cooldown_ends_at: 0,
            next_mob_spawns_at: 0,
            total_mobs_spawned: 0,
            next_spawn_data: None,
            ejecting_loot_table: None,
            spin: 0.0,
            o_spin: 0.0,
            is_ominous: false,
            gui_state: TrialSpawnerGuiState::Inactive,
            config: TrialSpawnerConfig::default(),
            ominous_config: TrialSpawnerConfig::default(),
            waiting_for_reward_ticks: 0,
        }
    }
}

impl TrialSpawnerState {
    pub const TRIAL_SPAWNER_COOLDOWN_TICKS: i64 = 36_000;
    pub const WAITING_FOR_REWARD_TICKS: i32 = 40;

    pub fn active_config(&self) -> TrialSpawnerConfig {
        if self.is_ominous { self.ominous_config } else { self.config }
    }

    pub fn additional_players(&self) -> i32 {
        self.detected_players.len().saturating_sub(1) as i32
    }

    pub fn target_total_mobs(&self) -> i32 {
        self.active_config().target_total_mobs(self.additional_players())
    }

    pub fn target_simultaneous_mobs(&self) -> i32 {
        self.active_config().target_simultaneous_mobs(self.additional_players())
    }

    pub fn detect_players(&mut self, players: &[u128]) {
        self.detected_players.clear();
        self.detected_players.extend_from_slice(players);
    }

    pub fn prune_dead_mobs(&mut self, alive_mobs: &[u128]) -> bool {
        let before = self.current_mobs.len();
        self.current_mobs.retain(|mob| alive_mobs.contains(mob));
        before != self.current_mobs.len()
    }

    pub fn on_mob_spawned(&mut self, uuid: u128, game_time: i64) {
        self.current_mobs.push(uuid);
        self.total_mobs_spawned += 1;
        self.next_mob_spawns_at = game_time + i64::from(self.active_config().ticks_between_spawn);
    }

    pub fn can_spawn_next(&self, game_time: i64) -> bool {
        self.gui_state == TrialSpawnerGuiState::Active
            && self.total_mobs_spawned < self.target_total_mobs()
            && (self.current_mobs.len() as i32) < self.target_simultaneous_mobs()
            && game_time >= self.next_mob_spawns_at
    }

    /// Simplified 26.4.1 `TrialSpawnerState.tickAndGetNext` state machine.
    /// Mob spawning, loot ejection and player detection ranges remain host
    /// responsibilities; the saved timers/counters and state transitions are
    /// modelled here.
    pub fn server_tick(&mut self, game_time: i64) -> TrialSpawnerTickResult {
        let previous = self.gui_state;
        let mut spawn_ready = false;
        let mut eject_ready = false;
        match self.gui_state {
            TrialSpawnerGuiState::Inactive => {
                if !self.detected_players.is_empty() {
                    self.gui_state = TrialSpawnerGuiState::WaitingForPlayers;
                }
            }
            TrialSpawnerGuiState::WaitingForPlayers => {
                if self.detected_players.is_empty() {
                    self.gui_state = TrialSpawnerGuiState::Inactive;
                } else {
                    self.gui_state = TrialSpawnerGuiState::Active;
                    self.total_mobs_spawned = 0;
                    self.current_mobs.clear();
                    self.next_mob_spawns_at =
                        game_time + i64::from(self.active_config().ticks_between_spawn);
                }
            }
            TrialSpawnerGuiState::Active => {
                if self.detected_players.is_empty() {
                    self.gui_state = TrialSpawnerGuiState::WaitingForPlayers;
                } else if self.total_mobs_spawned >= self.target_total_mobs()
                    && self.current_mobs.is_empty()
                {
                    self.gui_state = TrialSpawnerGuiState::WaitingForRewardEjection;
                    self.waiting_for_reward_ticks = Self::WAITING_FOR_REWARD_TICKS;
                } else {
                    spawn_ready = self.can_spawn_next(game_time);
                }
            }
            TrialSpawnerGuiState::WaitingForRewardEjection => {
                if self.detected_players.is_empty() {
                    self.gui_state = TrialSpawnerGuiState::Inactive;
                } else if self.waiting_for_reward_ticks > 0 {
                    self.waiting_for_reward_ticks -= 1;
                } else {
                    self.gui_state = TrialSpawnerGuiState::EjectingReward;
                    self.ejecting_loot_table =
                        Some("minecraft:chests/trial_chambers/reward");
                }
            }
            TrialSpawnerGuiState::EjectingReward => {
                if self.detected_players.is_empty() {
                    self.gui_state = TrialSpawnerGuiState::Inactive;
                } else {
                    eject_ready = true;
                    self.gui_state = TrialSpawnerGuiState::Cooldown;
                    self.cooldown_ends_at = game_time + Self::TRIAL_SPAWNER_COOLDOWN_TICKS;
                }
            }
            TrialSpawnerGuiState::Cooldown => {
                if game_time >= self.cooldown_ends_at {
                    self.gui_state = TrialSpawnerGuiState::WaitingForPlayers;
                    self.total_mobs_spawned = 0;
                    self.current_mobs.clear();
                }
            }
        }
        TrialSpawnerTickResult {
            previous_state: Some(previous),
            state: if previous != self.gui_state {
                Some(self.gui_state)
            } else {
                None
            },
            spawn_ready,
            eject_ready,
        }
    }
}

/// Block-state `vault_state` values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VaultGuiState {
    Inactive,
    Active,
    Unlocking,
    Ejecting,
}

impl VaultGuiState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inactive => "inactive",
            Self::Active => "active",
            Self::Unlocking => "unlocking",
            Self::Ejecting => "ejecting",
        }
    }
}

/// `VaultBlockEntity` `config` component.
#[derive(Clone, Debug, PartialEq)]
pub struct VaultConfigData {
    pub loot_table: &'static str,
    pub activation_range: f64,
    pub deactivation_range: f64,
    pub key_item: &'static str,
    pub override_loot_table_to_display: Option<&'static str>,
}

impl Default for VaultConfigData {
    fn default() -> Self {
        Self {
            loot_table: "minecraft:chests/trial_chambers/reward",
            activation_range: 4.0,
            deactivation_range: 4.5,
            key_item: "minecraft:trial_key",
            override_loot_table_to_display: None,
        }
    }
}

/// `VaultBlockEntity` `server_data` component.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct VaultServerData {
    pub rewarded_players: Vec<u128>,
    pub state_updating_resumes_at: i64,
    pub items_to_eject: Vec<ItemStack>,
    pub last_insert_fail_timestamp: i64,
    pub total_ejections_needed: i32,
}

/// `VaultBlockEntity` `shared_data` component.
#[derive(Clone, Debug, PartialEq)]
pub struct VaultSharedData {
    pub display_item: ItemStack,
    pub connected_players: Vec<u128>,
    pub connected_particles_range: f64,
}

impl Default for VaultSharedData {
    fn default() -> Self {
        Self {
            display_item: ItemStack::EMPTY,
            connected_players: Vec::new(),
            connected_particles_range: 0.0,
        }
    }
}

/// Outcome of one vault state tick.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VaultTickResult {
    pub previous_state: Option<VaultGuiState>,
    pub state: Option<VaultGuiState>,
    pub ejected: Vec<ItemStack>,
    pub sound: Option<&'static str>,
}

/// `VaultBlockEntity`: config + server_data + shared_data + client rotation.
#[derive(Clone, Debug, PartialEq)]
pub struct VaultState {
    pub config: VaultConfigData,
    pub server_data: VaultServerData,
    pub shared_data: VaultSharedData,
    pub client_rotation: f32,
    pub gui_state: VaultGuiState,
}

impl Default for VaultState {
    fn default() -> Self {
        Self {
            config: VaultConfigData::default(),
            server_data: VaultServerData::default(),
            shared_data: VaultSharedData::default(),
            client_rotation: 0.0,
            gui_state: VaultGuiState::Inactive,
        }
    }
}

impl VaultState {
    pub const UPDATE_CONNECTED_PLAYERS_TICK_RATE: i64 = 20;
    pub const DELAY_BETWEEN_EJECTIONS_TICKS: i64 = 20;
    pub const DELAY_AFTER_LAST_EJECTION_TICKS: i64 = 20;
    pub const DELAY_BEFORE_FIRST_EJECTION_TICKS: i64 = 20;

    pub fn add_rewarded_player(&mut self, player: u128) -> bool {
        if self.server_data.rewarded_players.contains(&player) {
            return false;
        }
        if self.server_data.rewarded_players.len() >= 128 {
            return false;
        }
        self.server_data.rewarded_players.push(player);
        true
    }

    pub fn is_rewarded(&self, player: u128) -> bool {
        self.server_data.rewarded_players.contains(&player)
    }

    pub fn update_connected_players(&mut self, players_in_range: &[u128]) -> bool {
        if self.shared_data.connected_players == players_in_range {
            return false;
        }
        self.shared_data.connected_players.clear();
        self.shared_data.connected_players.extend_from_slice(players_in_range);
        self.shared_data.connected_particles_range =
            if players_in_range.is_empty() { 0.0 } else { self.config.activation_range };
        true
    }

    pub fn set_display_item(&mut self, stack: ItemStack) {
        self.shared_data.display_item = stack;
    }

    pub fn queue_ejections(&mut self, items: Vec<ItemStack>) {
        self.server_data.total_ejections_needed = items.len() as i32;
        self.server_data.items_to_eject = items;
    }

    /// Simplified `VaultState.tickAndGetNext` transition table:
    /// inactive <-> active based on connected players, active -> unlocking when
    /// a key is inserted (20 tick delay), unlocking -> ejecting, ejecting
    /// pops one queued item every 20 ticks, then returns to active/inactive.
    pub fn server_tick(
        &mut self,
        game_time: i64,
        players_in_range: &[u128],
        key_inserted: bool,
    ) -> VaultTickResult {
        self.update_connected_players(players_in_range);
        let previous = self.gui_state;
        let mut ejected = Vec::new();
        let mut sound = None;
        match self.gui_state {
            VaultGuiState::Inactive => {
                if !self.shared_data.connected_players.is_empty() {
                    self.gui_state = VaultGuiState::Active;
                }
            }
            VaultGuiState::Active => {
                if self.shared_data.connected_players.is_empty() {
                    self.gui_state = VaultGuiState::Inactive;
                } else if key_inserted {
                    self.gui_state = VaultGuiState::Unlocking;
                    self.server_data.state_updating_resumes_at =
                        game_time + Self::DELAY_BEFORE_FIRST_EJECTION_TICKS;
                }
            }
            VaultGuiState::Unlocking => {
                if self.shared_data.connected_players.is_empty() {
                    self.gui_state = VaultGuiState::Inactive;
                } else if game_time >= self.server_data.state_updating_resumes_at {
                    self.gui_state = VaultGuiState::Ejecting;
                    self.server_data.total_ejections_needed =
                        self.server_data.items_to_eject.len() as i32;
                }
            }
            VaultGuiState::Ejecting => {
                if self.shared_data.connected_players.is_empty() {
                    self.gui_state = VaultGuiState::Inactive;
                } else if game_time >= self.server_data.state_updating_resumes_at {
                    if let Some(stack) = self.server_data.items_to_eject.pop() {
                        ejected.push(stack);
                        self.server_data.total_ejections_needed =
                            self.server_data.items_to_eject.len() as i32;
                        sound = Some("minecraft:block.vault.eject_item");
                        self.server_data.state_updating_resumes_at = game_time
                            + if self.server_data.items_to_eject.is_empty() {
                                Self::DELAY_AFTER_LAST_EJECTION_TICKS
                            } else {
                                Self::DELAY_BETWEEN_EJECTIONS_TICKS
                            };
                    } else {
                        self.gui_state = VaultGuiState::Active;
                    }
                }
            }
        }
        VaultTickResult {
            previous_state: Some(previous),
            state: if previous != self.gui_state {
                Some(self.gui_state)
            } else {
                None
            },
            ejected,
            sound,
        }
    }
}

/// Placeholder payload for block entities that save no NBT fields and have no
/// mutable runtime model (`CopperGolemStatue`, `DaylightDetector`, `EndPortal`,
/// `SculkCatalyst`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EmptyBlockEntityState;

/// `EnderChestBlockEntity`: no persisted NBT; only lid animation + open count.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EnderChestState {
    pub open_count: i32,
    pub lid_openness: f32,
    pub lid_openness_old: f32,
}

impl EnderChestState {
    pub fn start_open(&mut self) {
        self.open_count += 1;
    }

    pub fn stop_open(&mut self) {
        self.open_count = (self.open_count - 1).max(0);
    }

    pub fn lid_tick(&mut self) {
        self.lid_openness_old = self.lid_openness;
        let target = if self.open_count > 0 { 1.0 } else { 0.0 };
        if self.lid_openness < target {
            self.lid_openness = (self.lid_openness + 0.1).min(1.0);
        } else if self.lid_openness > target {
            self.lid_openness = (self.lid_openness - 0.1).max(0.0);
        }
    }

    pub fn openness(&self, partial_tick: f32) -> f32 {
        self.lid_openness_old + (self.lid_openness - self.lid_openness_old) * partial_tick
    }
}

/// `ShulkerBoxBlockEntity.AnimationStatus`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ShulkerAnimationStatus {
    #[default]
    Closed,
    Opening,
    Open,
    Closing,
}

/// `ShulkerBoxBlockEntity`: 27-slot container + lid animation (10 ticks).
#[derive(Clone, Debug, PartialEq)]
pub struct ShulkerBoxState {
    pub container: ContainerState,
    pub open_count: i32,
    pub animation_status: ShulkerAnimationStatus,
    pub progress: f32,
    pub progress_old: f32,
    pub color: Option<&'static str>,
}

impl Default for ShulkerBoxState {
    fn default() -> Self {
        Self {
            container: ContainerState::new(27),
            open_count: 0,
            animation_status: ShulkerAnimationStatus::Closed,
            progress: 0.0,
            progress_old: 0.0,
            color: None,
        }
    }
}

impl ShulkerBoxState {
    pub const OPENING_TICK_LENGTH: i32 = 10;
    pub const MAX_LID_HEIGHT: f32 = 0.5;
    pub const MAX_LID_ROTATION: f32 = 270.0;

    pub fn comparator_signal(&self) -> u8 {
        self.container.comparator_signal()
    }

    pub fn start_open(&mut self) {
        self.open_count += 1;
    }

    pub fn stop_open(&mut self) {
        self.open_count = (self.open_count - 1).max(0);
    }

    /// Vanilla `ShulkerBoxBlockEntity.tick` lid state machine.
    pub fn lid_tick(&mut self) -> bool {
        match self.animation_status {
            ShulkerAnimationStatus::Closed if self.open_count > 0 => {
                self.animation_status = ShulkerAnimationStatus::Opening;
            }
            ShulkerAnimationStatus::Open if self.open_count == 0 => {
                self.animation_status = ShulkerAnimationStatus::Closing;
            }
            _ => {}
        }
        self.progress_old = self.progress;
        match self.animation_status {
            ShulkerAnimationStatus::Opening => {
                self.progress += 0.1;
                if self.progress >= 1.0 {
                    self.progress = 1.0;
                    self.animation_status = ShulkerAnimationStatus::Open;
                }
                true
            }
            ShulkerAnimationStatus::Closing => {
                self.progress -= 0.1;
                if self.progress <= 0.0 {
                    self.progress = 0.0;
                    self.animation_status = ShulkerAnimationStatus::Closed;
                }
                true
            }
            _ => {
                self.progress = self.progress.clamp(0.0, 1.0);
                false
            }
        }
    }

    pub fn openness(&self, partial_tick: f32) -> f32 {
        self.progress_old + (self.progress - self.progress_old) * partial_tick
    }
}

/// `CommandBlockEntity` flags + `BaseCommandBlock` command result fields.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandBlockState {
    pub powered: bool,
    pub automatic: bool,
    pub condition_met: bool,
    pub command: String,
    pub success_count: i32,
    pub track_output: bool,
    pub last_output: Option<String>,
    pub custom_name: Option<String>,
    pub update_last_execution: bool,
    pub last_execution: i64,
}

impl Default for CommandBlockState {
    fn default() -> Self {
        Self {
            powered: false,
            automatic: true,
            condition_met: false,
            command: String::new(),
            success_count: 0,
            track_output: false,
            last_output: None,
            custom_name: None,
            update_last_execution: true,
            last_execution: -1,
        }
    }
}

impl CommandBlockState {
    /// `CommandBlock.getAnalogOutputSignal` returns `SuccessCount`.
    pub fn comparator_signal(&self) -> u8 {
        self.success_count.clamp(0, 15) as u8
    }

    pub fn set_powered(&mut self, powered: bool) -> bool {
        let changed = self.powered != powered;
        self.powered = powered;
        changed
    }

    pub fn set_execution_result(
        &mut self,
        success_count: i32,
        output: Option<String>,
        game_time: i64,
    ) {
        self.success_count = success_count.max(0);
        self.last_output = output;
        if self.update_last_execution {
            self.last_execution = game_time;
        }
    }
}

/// `ComparatorBlockEntity` stored `OutputSignal` (0..=15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ComparatorState {
    pub output: i32,
}

impl ComparatorState {
    pub fn set_output(&mut self, output: i32) {
        self.output = output.clamp(0, 15);
    }

    pub fn comparator_signal(&self) -> u8 {
        self.output.clamp(0, 15) as u8
    }
}

/// `JigsawBlockEntity` joint type.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum JigsawJoint {
    #[default]
    Rollable,
    Aligned,
}

impl JigsawJoint {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rollable => "rollable",
            Self::Aligned => "aligned",
        }
    }
}

/// `JigsawBlockEntity` saved template-pool fields.
#[derive(Clone, Debug, PartialEq)]
pub struct JigsawState {
    pub name: String,
    pub target: String,
    pub pool: String,
    pub final_state: String,
    pub joint: JigsawJoint,
    pub placement_priority: i32,
    pub selection_priority: i32,
}

impl Default for JigsawState {
    fn default() -> Self {
        Self {
            name: "minecraft:empty".to_string(),
            target: "minecraft:empty".to_string(),
            pool: "minecraft:empty".to_string(),
            final_state: "minecraft:air".to_string(),
            joint: JigsawJoint::Rollable,
            placement_priority: 0,
            selection_priority: 0,
        }
    }
}

/// `StructureBlockEntity` mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StructureMode {
    Save,
    #[default]
    Load,
    Corner,
    Data,
}

impl StructureMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Save => "SAVE",
            Self::Load => "LOAD",
            Self::Corner => "CORNER",
            Self::Data => "DATA",
        }
    }
}

/// `StructureBlockEntity` mirror.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StructureMirror {
    #[default]
    None,
    LeftRight,
    FrontBack,
}

impl StructureMirror {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::LeftRight => "LEFT_RIGHT",
            Self::FrontBack => "FRONT_BACK",
        }
    }
}

/// `StructureBlockEntity` rotation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StructureRotation {
    #[default]
    None,
    Clockwise90,
    Clockwise180,
    CounterClockwise90,
}

impl StructureRotation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Clockwise90 => "CLOCKWISE_90",
            Self::Clockwise180 => "CLOCKWISE_180",
            Self::CounterClockwise90 => "COUNTERCLOCKWISE_90",
        }
    }
}

/// `StructureBlockEntity` saved structure metadata/config.
#[derive(Clone, Debug, PartialEq)]
pub struct StructureBlockState {
    pub structure_name: String,
    pub author: String,
    pub metadata: String,
    pub structure_pos: Pos,
    pub structure_size: Pos,
    pub mirror: StructureMirror,
    pub rotation: StructureRotation,
    pub mode: StructureMode,
    pub ignore_entities: bool,
    pub strict: bool,
    pub powered: bool,
    pub show_air: bool,
    pub show_bounding_box: bool,
    pub integrity: f32,
    pub seed: i64,
}

impl Default for StructureBlockState {
    fn default() -> Self {
        Self {
            structure_name: String::new(),
            author: String::new(),
            metadata: String::new(),
            structure_pos: (0, 1, 0),
            structure_size: (1, 1, 1),
            mirror: StructureMirror::None,
            rotation: StructureRotation::None,
            mode: StructureMode::Load,
            ignore_entities: true,
            strict: false,
            powered: false,
            show_air: false,
            show_bounding_box: true,
            integrity: 1.0,
            seed: 0,
        }
    }
}

/// `TestBlockMode` saved in block state and `TestBlockEntity.mode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TestBlockMode {
    #[default]
    Start,
    Log,
    Fail,
    Accept,
}

impl TestBlockMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Log => "log",
            Self::Fail => "fail",
            Self::Accept => "accept",
        }
    }
}

/// `TestBlockEntity`: mode, message, powered/triggered transient flags.
#[derive(Clone, Debug, PartialEq)]
pub struct TestBlockState {
    pub mode: TestBlockMode,
    pub message: String,
    pub powered: bool,
    pub triggered: bool,
}

impl Default for TestBlockState {
    fn default() -> Self {
        Self {
            mode: TestBlockMode::Start,
            message: String::new(),
            powered: false,
            triggered: false,
        }
    }
}

impl TestBlockState {
    pub fn trigger(&mut self) -> bool {
        if self.triggered {
            return false;
        }
        self.triggered = true;
        true
    }

    pub fn reset(&mut self) {
        self.triggered = false;
    }
}

/// `TestInstanceBlockEntity.Status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TestInstanceStatus {
    #[default]
    Cleared,
    Running,
    Finished,
}

impl TestInstanceStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cleared => "cleared",
            Self::Running => "running",
            Self::Finished => "finished",
        }
    }
}

/// `TestInstanceBlockEntity.Data` saved payload.
#[derive(Clone, Debug, PartialEq)]
pub struct TestInstanceState {
    pub test: Option<String>,
    pub size: Pos,
    pub rotation: &'static str,
    pub ignore_entities: bool,
    pub status: TestInstanceStatus,
    pub error_message: Option<String>,
    pub errors: Vec<String>,
}

impl Default for TestInstanceState {
    fn default() -> Self {
        Self {
            test: None,
            size: (1, 1, 1),
            rotation: "NONE",
            ignore_entities: false,
            status: TestInstanceStatus::Cleared,
            error_message: None,
            errors: Vec::new(),
        }
    }
}
