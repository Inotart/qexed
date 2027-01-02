//! Food consumption settlement.

use crate::components::FoodProperties;
use crate::generated::ItemKind;
use crate::stack::ItemStack;

/// Result of consuming one food item.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FoodSettlement {
    pub nutrition: u32,
    pub saturation: f32,
    pub can_always_eat: bool,
    pub new_hunger: u32,
    pub new_saturation: f32,
    pub remainder: Option<ItemKind>,
}

/// Effective food properties, preferring the stack component over static meta.
pub fn food_properties(stack: &ItemStack) -> Option<FoodProperties> {
    if let Some(food) = stack.components().food() {
        return Some(*food);
    }
    stack.meta().food.map(|f| FoodProperties {
        nutrition: f.nutrition,
        saturation: f.saturation,
        can_always_eat: f.can_always_eat,
    })
}

/// Food nutrition value of `stack` (0 when not edible).
pub fn nutrition(stack: &ItemStack) -> u32 {
    food_properties(stack).map_or(0, |f| f.nutrition)
}

/// Food saturation value of `stack` (0.0 when not edible).
pub fn saturation(stack: &ItemStack) -> f32 {
    food_properties(stack).map_or(0.0, |f| f.saturation)
}

/// Whether the food can be eaten at the given hunger level.
pub fn can_eat(stack: &ItemStack, hunger: u32, max_hunger: u32) -> bool {
    food_properties(stack).is_some_and(|food| food.can_always_eat || hunger < max_hunger)
}

/// Eat one item from the stack and settle nutrition/saturation against the
/// player's current hunger and saturation. Returns `None` if not edible or the
/// player is full and the food is not always edible.
pub fn eat(
    stack: &mut ItemStack,
    hunger: u32,
    saturation: f32,
    max_hunger: u32,
) -> Option<FoodSettlement> {
    let food = food_properties(stack)?;
    if !food.can_always_eat && hunger >= max_hunger {
        return None;
    }
    let remainder = stack
        .components()
        .get_typed::<crate::components::UseRemainderComponentMarker>()
        .copied()
        .map(|r| r.item)
        .or_else(|| stack.meta().use_remainder.map(|r| r.item));
    if stack.count() > 1 {
        stack.shrink(1);
    } else if let Some(next_item) = remainder {
        *stack = ItemStack::new(next_item, 1);
    } else {
        stack.shrink(1);
    }
    let new_hunger = (hunger + food.nutrition).min(max_hunger);
    // Vanilla `FoodData#add`: saturation is clamped to `[0, new_food_level]`.
    let new_saturation = (saturation + food.saturation).clamp(0.0, new_hunger as f32);
    Some(FoodSettlement {
        nutrition: food.nutrition,
        saturation: food.saturation,
        can_always_eat: food.can_always_eat,
        new_hunger,
        new_saturation,
        remainder,
    })
}
