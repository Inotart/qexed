//! Damage type facts, `DamageSource` queries and vanilla armor/magic absorption formulas.
//!
//! Formula sources in `joined-26.4.1.jar`:
//! - `CombatRules.getDamageAfterAbsorb` / `getDamageAfterMagicAbsorb`
//! - `LivingEntity#getDamageAfterArmorAbsorb` / `getDamageAfterMagicAbsorb` / `actuallyHurt`
//! - `DamageSource#getFoodExhaustion` / `scalesWithDifficulty` / `isDirect`
//!
//! Note: 26.4.1 has no `IS_MAGIC` damage-type tag; `magic` is a `DamageType` and
//! magic/enchantment mitigation is controlled by `BYPASSES_EFFECTS` /
//! `BYPASSES_RESISTANCE` / `BYPASSES_ENCHANTMENTS`.

use crate::generated::ai::{AI_FLAG_LIVING, AI_FLAG_PLAYER};
use crate::generated::damage::{
    DAMAGE_FLAG_ALWAYS_HURTS_ENDER_DRAGONS, DAMAGE_FLAG_ALWAYS_KILLS_ARMOR_STANDS,
    DAMAGE_FLAG_ALWAYS_MOST_SIGNIFICANT_FALL, DAMAGE_FLAG_ALWAYS_TRIGGERS_SILVERFISH,
    DAMAGE_FLAG_AVOIDS_GUARDIAN_THORNS, DAMAGE_FLAG_BURN_FROM_STEPPING,
    DAMAGE_FLAG_BURNS_ARMOR_STANDS, DAMAGE_FLAG_BYPASSES_ARMOR, DAMAGE_FLAG_BYPASSES_COOLDOWN,
    DAMAGE_FLAG_BYPASSES_EFFECTS, DAMAGE_FLAG_BYPASSES_ENCHANTMENTS,
    DAMAGE_FLAG_BYPASSES_INVULNERABILITY, DAMAGE_FLAG_BYPASSES_RESISTANCE,
    DAMAGE_FLAG_BYPASSES_SHIELD, DAMAGE_FLAG_BYPASSES_WOLF_ARMOR,
    DAMAGE_FLAG_CAN_BREAK_ARMOR_STAND, DAMAGE_FLAG_CANNOT_HURT_PERCHING_ENDER_DRAGON,
    DAMAGE_FLAG_DAMAGES_HELMET, DAMAGE_FLAG_IGNITES_ARMOR_STANDS, DAMAGE_FLAG_IS_DROWNING,
    DAMAGE_FLAG_IS_EXPLOSION, DAMAGE_FLAG_IS_FALL, DAMAGE_FLAG_IS_FIRE, DAMAGE_FLAG_IS_FREEZING,
    DAMAGE_FLAG_IS_LIGHTNING, DAMAGE_FLAG_IS_PLAYER_ATTACK, DAMAGE_FLAG_IS_PROJECTILE,
    DAMAGE_FLAG_MACE_SMASH, DAMAGE_FLAG_NO_ANGER, DAMAGE_FLAG_NO_HURT_SOUND, DAMAGE_FLAG_NO_IMPACT,
    DAMAGE_FLAG_NO_KNOCKBACK, DAMAGE_FLAG_NO_WOLF_RETALIATION, DAMAGE_FLAG_PANIC_CAUSES,
    DAMAGE_FLAG_PANIC_ENVIRONMENTAL_CAUSES, DAMAGE_FLAG_SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO,
    DAMAGE_FLAG_WITCH_RESISTANT_TO, DAMAGE_FLAG_WITHER_IMMUNE_TO, DamageScaling, DamageType,
    DamageTypeMeta,
};
use crate::generated::registry::EntityKind;

impl DamageType {
    pub const fn is_fire(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_FIRE)
    }
    pub const fn is_projectile(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_PROJECTILE)
    }
    pub const fn is_explosion(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_EXPLOSION)
    }
    pub const fn is_fall(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_FALL)
    }
    pub const fn is_freezing(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_FREEZING)
    }
    pub const fn is_drowning(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_DROWNING)
    }
    pub const fn is_lightning(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_LIGHTNING)
    }
    pub const fn is_player_attack(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IS_PLAYER_ATTACK)
    }
    pub const fn bypasses_armor(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_ARMOR)
    }
    pub const fn bypasses_invulnerability(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_INVULNERABILITY)
    }
    pub const fn bypasses_cooldown(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_COOLDOWN)
    }
    pub const fn bypasses_effects(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_EFFECTS)
    }
    pub const fn bypasses_enchantments(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_ENCHANTMENTS)
    }
    pub const fn bypasses_resistance(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_RESISTANCE)
    }
    pub const fn bypasses_shield(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_SHIELD)
    }
    pub const fn bypasses_wolf_armor(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BYPASSES_WOLF_ARMOR)
    }
    pub const fn damages_helmet(self) -> bool {
        self.has_flag(DAMAGE_FLAG_DAMAGES_HELMET)
    }
    pub const fn ignites_armor_stands(self) -> bool {
        self.has_flag(DAMAGE_FLAG_IGNITES_ARMOR_STANDS)
    }
    pub const fn burns_armor_stands(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BURNS_ARMOR_STANDS)
    }
    pub const fn always_hurts_ender_dragons(self) -> bool {
        self.has_flag(DAMAGE_FLAG_ALWAYS_HURTS_ENDER_DRAGONS)
    }
    pub const fn always_kills_armor_stands(self) -> bool {
        self.has_flag(DAMAGE_FLAG_ALWAYS_KILLS_ARMOR_STANDS)
    }
    pub const fn always_most_significant_fall(self) -> bool {
        self.has_flag(DAMAGE_FLAG_ALWAYS_MOST_SIGNIFICANT_FALL)
    }
    pub const fn always_triggers_silverfish(self) -> bool {
        self.has_flag(DAMAGE_FLAG_ALWAYS_TRIGGERS_SILVERFISH)
    }
    pub const fn avoids_guardian_thorns(self) -> bool {
        self.has_flag(DAMAGE_FLAG_AVOIDS_GUARDIAN_THORNS)
    }
    pub const fn burn_from_stepping(self) -> bool {
        self.has_flag(DAMAGE_FLAG_BURN_FROM_STEPPING)
    }
    pub const fn can_break_armor_stand(self) -> bool {
        self.has_flag(DAMAGE_FLAG_CAN_BREAK_ARMOR_STAND)
    }
    pub const fn cannot_hurt_perching_ender_dragon(self) -> bool {
        self.has_flag(DAMAGE_FLAG_CANNOT_HURT_PERCHING_ENDER_DRAGON)
    }
    pub const fn is_mace_smash(self) -> bool {
        self.has_flag(DAMAGE_FLAG_MACE_SMASH)
    }
    pub const fn no_anger(self) -> bool {
        self.has_flag(DAMAGE_FLAG_NO_ANGER)
    }
    pub const fn no_hurt_sound(self) -> bool {
        self.has_flag(DAMAGE_FLAG_NO_HURT_SOUND)
    }
    pub const fn no_impact(self) -> bool {
        self.has_flag(DAMAGE_FLAG_NO_IMPACT)
    }
    pub const fn no_knockback(self) -> bool {
        self.has_flag(DAMAGE_FLAG_NO_KNOCKBACK)
    }
    pub const fn no_wolf_retaliation(self) -> bool {
        self.has_flag(DAMAGE_FLAG_NO_WOLF_RETALIATION)
    }
    pub const fn panic_causes(self) -> bool {
        self.has_flag(DAMAGE_FLAG_PANIC_CAUSES)
    }
    pub const fn panic_environmental_causes(self) -> bool {
        self.has_flag(DAMAGE_FLAG_PANIC_ENVIRONMENTAL_CAUSES)
    }
    pub const fn sulfur_cube_with_block_immune_to(self) -> bool {
        self.has_flag(DAMAGE_FLAG_SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO)
    }
    pub const fn witch_resistant_to(self) -> bool {
        self.has_flag(DAMAGE_FLAG_WITCH_RESISTANT_TO)
    }
    pub const fn wither_immune_to(self) -> bool {
        self.has_flag(DAMAGE_FLAG_WITHER_IMMUNE_TO)
    }
}

/// Static view of `DamageSource` (damage type + optional causing/direct entity kinds).
///
/// In 26.4.1 all `bypassesX` / `isX` predicates live on `DamageType` tags, queried
/// by `DamageSource#is(TagKey<DamageType>)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DamageSource {
    damage_type: DamageType,
    causing: Option<EntityKind>,
    direct: Option<EntityKind>,
    position: Option<[f64; 3]>,
}

impl DamageSource {
    pub const fn new(damage_type: DamageType) -> Self {
        Self { damage_type, causing: None, direct: None, position: None }
    }

    pub const fn with_attacker(mut self, causing: EntityKind) -> Self {
        self.causing = Some(causing);
        if self.direct.is_none() {
            self.direct = Some(causing);
        }
        self
    }

    pub const fn with_direct_attacker(mut self, direct: EntityKind) -> Self {
        self.direct = Some(direct);
        self
    }

    pub const fn with_position(mut self, x: f64, y: f64, z: f64) -> Self {
        self.position = Some([x, y, z]);
        self
    }

    pub const fn damage_type(self) -> DamageType {
        self.damage_type
    }

    pub const fn meta(self) -> &'static DamageTypeMeta {
        self.damage_type.meta()
    }

    pub const fn causing_entity(self) -> Option<EntityKind> {
        self.causing
    }

    pub const fn direct_entity(self) -> Option<EntityKind> {
        self.direct
    }

    pub const fn source_position(self) -> Option<[f64; 3]> {
        self.position
    }

    /// `DamageSource#isDirect`: `causingEntity == directEntity` (both `None` is direct).
    pub const fn is_direct(self) -> bool {
        match (self.causing, self.direct) {
            (Some(a), Some(b)) => a as u16 == b as u16,
            (None, None) => true,
            _ => false,
        }
    }

    /// `DamageSource#getFoodExhaustion` -> `DamageType.exhaustion`.
    pub const fn food_exhaustion(self) -> f32 {
        self.meta().exhaustion
    }

    /// `DamageSource#scalesWithDifficulty`.
    pub fn scales_with_difficulty(self) -> bool {
        match self.meta().scaling {
            DamageScaling::Always => true,
            DamageScaling::WhenCausedByLivingNonPlayer => match self.causing {
                Some(kind) => {
                    let flags = kind.ai_flags();
                    (flags & AI_FLAG_LIVING) != 0 && (flags & AI_FLAG_PLAYER) == 0
                }
                None => false,
            },
        }
    }

    pub const fn is_fire(self) -> bool {
        self.damage_type.is_fire()
    }
    pub const fn is_projectile(self) -> bool {
        self.damage_type.is_projectile()
    }
    pub const fn is_explosion(self) -> bool {
        self.damage_type.is_explosion()
    }
    pub const fn is_fall(self) -> bool {
        self.damage_type.is_fall()
    }
    pub const fn is_freezing(self) -> bool {
        self.damage_type.is_freezing()
    }
    pub const fn is_drowning(self) -> bool {
        self.damage_type.is_drowning()
    }
    pub const fn is_lightning(self) -> bool {
        self.damage_type.is_lightning()
    }
    pub const fn is_player_attack(self) -> bool {
        self.damage_type.is_player_attack()
    }
    pub const fn is_mace_smash(self) -> bool {
        self.damage_type.is_mace_smash()
    }
    pub const fn bypasses_armor(self) -> bool {
        self.damage_type.bypasses_armor()
    }
    pub const fn bypasses_invulnerability(self) -> bool {
        self.damage_type.bypasses_invulnerability()
    }
    pub const fn bypasses_cooldown(self) -> bool {
        self.damage_type.bypasses_cooldown()
    }
    pub const fn bypasses_effects(self) -> bool {
        self.damage_type.bypasses_effects()
    }
    pub const fn bypasses_enchantments(self) -> bool {
        self.damage_type.bypasses_enchantments()
    }
    pub const fn bypasses_resistance(self) -> bool {
        self.damage_type.bypasses_resistance()
    }
    pub const fn bypasses_shield(self) -> bool {
        self.damage_type.bypasses_shield()
    }
    pub const fn bypasses_wolf_armor(self) -> bool {
        self.damage_type.bypasses_wolf_armor()
    }
    pub const fn damages_helmet(self) -> bool {
        self.damage_type.damages_helmet()
    }
    pub const fn ignites_armor_stands(self) -> bool {
        self.damage_type.ignites_armor_stands()
    }
    pub const fn burns_armor_stands(self) -> bool {
        self.damage_type.burns_armor_stands()
    }
    pub const fn always_hurts_ender_dragons(self) -> bool {
        self.damage_type.always_hurts_ender_dragons()
    }
    pub const fn always_kills_armor_stands(self) -> bool {
        self.damage_type.always_kills_armor_stands()
    }
    pub const fn always_most_significant_fall(self) -> bool {
        self.damage_type.always_most_significant_fall()
    }
    pub const fn always_triggers_silverfish(self) -> bool {
        self.damage_type.always_triggers_silverfish()
    }
    pub const fn avoids_guardian_thorns(self) -> bool {
        self.damage_type.avoids_guardian_thorns()
    }
    pub const fn burn_from_stepping(self) -> bool {
        self.damage_type.burn_from_stepping()
    }
    pub const fn can_break_armor_stand(self) -> bool {
        self.damage_type.can_break_armor_stand()
    }
    pub const fn cannot_hurt_perching_ender_dragon(self) -> bool {
        self.damage_type.cannot_hurt_perching_ender_dragon()
    }
    pub const fn no_anger(self) -> bool {
        self.damage_type.no_anger()
    }
    pub const fn no_hurt_sound(self) -> bool {
        self.damage_type.no_hurt_sound()
    }
    pub const fn no_impact(self) -> bool {
        self.damage_type.no_impact()
    }
    pub const fn no_knockback(self) -> bool {
        self.damage_type.no_knockback()
    }
    pub const fn no_wolf_retaliation(self) -> bool {
        self.damage_type.no_wolf_retaliation()
    }
    pub const fn panic_causes(self) -> bool {
        self.damage_type.panic_causes()
    }
    pub const fn panic_environmental_causes(self) -> bool {
        self.damage_type.panic_environmental_causes()
    }
    pub const fn sulfur_cube_with_block_immune_to(self) -> bool {
        self.damage_type.sulfur_cube_with_block_immune_to()
    }
    pub const fn witch_resistant_to(self) -> bool {
        self.damage_type.witch_resistant_to()
    }
    pub const fn wither_immune_to(self) -> bool {
        self.damage_type.wither_immune_to()
    }
}

/// Constants from `CombatRules.<clinit>` and its `getDamageAfterAbsorb` bytecode.
pub const COMBAT_MAX_ARMOR: f32 = 20.0;
pub const COMBAT_ARMOR_PROTECTION_DIVIDER: f32 = 25.0;
pub const COMBAT_BASE_ARMOR_TOUGHNESS: f32 = 2.0;
pub const COMBAT_MIN_ARMOR_RATIO: f32 = 0.2;
pub const COMBAT_ARMOR_DIVISOR: f32 = 4.0;
pub const RESISTANCE_BASE: f32 = 25.0;
pub const RESISTANCE_PER_LEVEL: f32 = 5.0;

/// `CombatRules#getDamageAfterAbsorb` (without the enchantment-affected `h` override).
///
/// ```text
/// f = 2.0 + armor / 4.0
/// g = clamp(damage - damage / f, damage * 0.2, 20.0)  // Java Math.clamp
/// return damage * (1.0 - g / 25.0)
/// ```
///
/// `armor_toughness` is part of the vanilla signature but is not read by
/// `getDamageAfterAbsorb` in 26.4.1 (it affects enchantment armor effectiveness).
pub fn damage_after_armor_absorb(damage: f32, armor: f32, _armor_toughness: f32) -> f32 {
    let divisor = COMBAT_BASE_ARMOR_TOUGHNESS + armor / COMBAT_ARMOR_DIVISOR;
    let reduction = (damage - damage / divisor)
        .max(damage * COMBAT_MIN_ARMOR_RATIO)
        .min(COMBAT_MAX_ARMOR);
    damage * (1.0 - reduction / COMBAT_ARMOR_PROTECTION_DIVIDER)
}

/// `CombatRules#getDamageAfterMagicAbsorb` (`protection_factor` clamped to `[0, 20]`).
pub fn damage_after_magic_absorb(damage: f32, protection_factor: f32) -> f32 {
    let protection = protection_factor.clamp(0.0, COMBAT_MAX_ARMOR);
    damage * (1.0 - protection / COMBAT_ARMOR_PROTECTION_DIVIDER)
}

/// `LivingEntity#getDamageAfterMagicAbsorb`: Resistance level `amplifier` (0 = Resistance I).
pub fn resistance_factor(amplifier: u8) -> f32 {
    (RESISTANCE_BASE - (f32::from(amplifier) + 1.0) * RESISTANCE_PER_LEVEL) / RESISTANCE_BASE
}

/// Inputs for vanilla damage absorption in `LivingEntity#actuallyHurt` order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageCalculationInput {
    pub source: DamageSource,
    pub amount: f32,
    pub armor: f32,
    pub armor_toughness: f32,
    pub absorption: f32,
    /// Enchantment protection factor (`EnchantmentHelper#getDamageProtection`).
    pub enchantment_protection: f32,
    /// Resistance effect amplifier (`None` = no Resistance).
    pub resistance_amplifier: Option<u8>,
}

impl DamageCalculationInput {
    pub fn new(source: DamageSource, amount: f32) -> Self {
        Self {
            source,
            amount,
            armor: 0.0,
            armor_toughness: 0.0,
            absorption: 0.0,
            enchantment_protection: 0.0,
            resistance_amplifier: None,
        }
    }

    pub const fn with_armor(mut self, armor: f32, armor_toughness: f32) -> Self {
        self.armor = armor;
        self.armor_toughness = armor_toughness;
        self
    }

    pub const fn with_absorption(mut self, absorption: f32) -> Self {
        self.absorption = absorption;
        self
    }

    pub const fn with_protection(mut self, enchantment_protection: f32) -> Self {
        self.enchantment_protection = enchantment_protection;
        self
    }

    pub const fn with_resistance(mut self, amplifier: u8) -> Self {
        self.resistance_amplifier = Some(amplifier);
        self
    }
}

/// Result of vanilla damage absorption (before knockback, invulnerability timer, death checks).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageCalculation {
    pub after_armor: f32,
    pub after_magic: f32,
    pub absorbed_by_absorption: f32,
    pub health_damage: f32,
    pub remaining_absorption: f32,
}

/// Runs armor -> resistance -> enchantment protection -> absorption in vanilla order.
pub fn compute_damage(input: &DamageCalculationInput) -> DamageCalculation {
    // LivingEntity#hurtServer: negative -> 0, NaN/Infinite -> Float.MAX_VALUE.
    let amount = if !input.amount.is_finite() {
        f32::MAX
    } else {
        input.amount.max(0.0)
    };

    let after_armor = if input.source.bypasses_armor() {
        amount
    } else {
        damage_after_armor_absorb(amount, input.armor, input.armor_toughness)
    };

    let after_magic = if input.source.bypasses_effects() {
        after_armor
    } else {
        let mut value = after_armor;
        if let Some(amplifier) = input.resistance_amplifier
            && !input.source.bypasses_resistance()
        {
            value *= resistance_factor(amplifier);
        }
        if value > 0.0
            && !input.source.bypasses_enchantments()
            && input.enchantment_protection > 0.0
        {
            value = damage_after_magic_absorb(value, input.enchantment_protection);
        }
        value
    };

    let health_damage = (after_magic - input.absorption.max(0.0)).max(0.0);
    let absorbed = after_magic - health_damage;
    DamageCalculation {
        after_armor,
        after_magic,
        absorbed_by_absorption: absorbed,
        health_damage,
        remaining_absorption: (input.absorption.max(0.0) - absorbed).max(0.0),
    }
}

/// Mutable damage event passed through [`DamageModifier`] hooks.
#[derive(Clone, PartialEq, Debug)]
pub struct DamageInstance {
    pub damage_type: DamageType,
    pub amount: f32,
    pub final_amount: f32,
    pub attacker: Option<EntityKind>,
    pub direct_attacker: Option<EntityKind>,
    pub armor: f32,
    pub armor_toughness: f32,
    pub cancelled: bool,
}

impl DamageInstance {
    pub fn new(damage_type: DamageType, amount: f32) -> Self {
        Self {
            damage_type,
            amount,
            final_amount: amount,
            attacker: None,
            direct_attacker: None,
            armor: 0.0,
            armor_toughness: 0.0,
            cancelled: false,
        }
    }

    pub fn with_attacker(mut self, attacker: EntityKind) -> Self {
        self.attacker = Some(attacker);
        self
    }

    pub fn with_direct_attacker(mut self, entity: EntityKind) -> Self {
        self.direct_attacker = Some(entity);
        self
    }

    pub fn with_armor(mut self, armor: f32, armor_toughness: f32) -> Self {
        self.armor = armor;
        self.armor_toughness = armor_toughness;
        self
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    /// Converts to a [`DamageSource`] for [`compute_damage`].
    pub fn to_source(&self) -> DamageSource {
        let mut source = DamageSource::new(self.damage_type);
        if let Some(attacker) = self.attacker {
            source = source.with_attacker(attacker);
        }
        if let Some(direct) = self.direct_attacker {
            source = source.with_direct_attacker(direct);
        }
        source
    }

    /// Applies the vanilla absorption formula to `final_amount`.
    pub fn to_calculation(
        &self,
        absorption: f32,
        protection: f32,
        resistance: Option<u8>,
    ) -> DamageCalculation {
        let mut input = DamageCalculationInput::new(self.to_source(), self.final_amount)
            .with_armor(self.armor, self.armor_toughness)
            .with_absorption(absorption)
            .with_protection(protection);
        input.resistance_amplifier = resistance;
        compute_damage(&input)
    }
}

/// Hook implemented by behaviors / equipment / enchantment layers to adjust incoming damage.
pub trait DamageModifier {
    fn modify_damage(&self, damage: &mut DamageInstance);
}

/// Ordered modifier chain; each modifier sees previous `final_amount`.
#[derive(Default)]
pub struct DamageResolver {
    modifiers: Vec<Box<dyn DamageModifier>>,
}

impl DamageResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, modifier: impl DamageModifier + 'static) {
        self.modifiers.push(Box::new(modifier));
    }

    pub fn resolve(&self, mut damage: DamageInstance) -> DamageInstance {
        for modifier in &self.modifiers {
            if damage.cancelled {
                break;
            }
            modifier.modify_damage(&mut damage);
        }
        if damage.final_amount < 0.0 {
            damage.final_amount = 0.0;
        }
        damage
    }

    pub fn len(&self) -> usize {
        self.modifiers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.modifiers.is_empty()
    }
}
