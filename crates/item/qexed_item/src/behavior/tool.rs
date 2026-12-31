//! Tool mining speed and attack damage modifiers.

use crate::behavior::armor::attribute_modifier_total;
use crate::behavior::enchantment::{EnchantmentModifier, efficiency_bonus, sharpness_bonus};
use crate::components::BlockSet;
use crate::generated::{AttributeKind, BlockSetMeta, BlockTag, ToolRuleMeta};
use crate::stack::ItemStack;

/// World/block view needed to evaluate tool rules.
pub trait BlockTarget {
    fn has_tag(&self, tag: BlockTag) -> bool;
    fn block_path(&self) -> &str;
}

fn matches_meta_rule(rule: &ToolRuleMeta, target: &impl BlockTarget) -> bool {
    match rule.blocks {
        BlockSetMeta::Tag(tag) => target.has_tag(tag),
        BlockSetMeta::Blocks(blocks) => blocks.iter().any(|p| *p == target.block_path()),
    }
}

fn matches_component_rule(rule: &crate::components::ToolRule, target: &impl BlockTarget) -> bool {
    match &rule.blocks {
        BlockSet::Tag(tag) => target.has_tag(*tag),
        BlockSet::Blocks(blocks) => blocks.iter().any(|b| b.path == target.block_path()),
    }
}

/// Base mining speed for `stack` against `target` (without enchantments).
pub fn mining_speed(stack: &ItemStack, target: &impl BlockTarget) -> f32 {
    if let Some(tool) = stack.components().tool() {
        let mut speed = tool.default_mining_speed;
        for rule in &tool.rules {
            if matches_component_rule(rule, target)
                && let Some(rule_speed) = rule.speed
            {
                speed = rule_speed;
            }
        }
        return speed;
    }
    let Some(tool) = stack.meta().tool else {
        return 1.0;
    };
    let mut speed = tool.default_mining_speed;
    for rule in tool.rules {
        if matches_meta_rule(rule, target)
            && let Some(rule_speed) = rule.speed
        {
            speed = rule_speed;
        }
    }
    speed
}

/// Mining speed including the efficiency enchantment modifier.
pub fn mining_speed_with_enchantments(
    stack: &ItemStack,
    target: &impl BlockTarget,
    enchantments: &impl EnchantmentModifier,
) -> f32 {
    let base = mining_speed(stack, target);
    if base > 1.0 {
        let level = enchantments.efficiency_level(stack);
        if level > 0 {
            return base + efficiency_bonus(level);
        }
    }
    base
}

/// Whether the tool is correct for drops against `target`.
pub fn correct_for_drops(stack: &ItemStack, target: &impl BlockTarget) -> bool {
    if let Some(tool) = stack.components().tool() {
        for rule in &tool.rules {
            if matches_component_rule(rule, target)
                && let Some(correct) = rule.correct_for_drops
            {
                return correct;
            }
        }
        return false;
    }
    let Some(tool) = stack.meta().tool else {
        return false;
    };
    for rule in tool.rules {
        if matches_meta_rule(rule, target)
            && let Some(correct) = rule.correct_for_drops
        {
            return correct;
        }
    }
    false
}

/// Durability damage taken by the weapon per attack (`minecraft:weapon`).
pub fn weapon_durability_damage(stack: &ItemStack) -> u32 {
    stack
        .components()
        .weapon()
        .map_or_else(|| stack.meta().weapon.map_or(0, |w| w.item_damage_per_attack), |w| w.item_damage_per_attack)
}

/// Total melee attack damage: base damage + attack-damage attribute modifiers
/// + sharpness enchantment bonus.
pub fn attack_damage(
    stack: &ItemStack,
    base_attack_damage: f64,
    enchantments: &impl EnchantmentModifier,
) -> f32 {
    let attr = attribute_modifier_total(stack, AttributeKind::AttackDamage);
    let sharpness = sharpness_bonus(enchantments.sharpness_level(stack));
    (base_attack_damage + attr) as f32 + sharpness
}
