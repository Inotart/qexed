//! Damage type helpers (26.4.1 data tags) and hand-written damage modification interface.

use crate::generated::damage::{
    DAMAGE_FLAG_ALWAYS_HURTS_ENDER_DRAGONS, DAMAGE_FLAG_BURNS_ARMOR_STANDS,
    DAMAGE_FLAG_BYPASSES_ARMOR, DAMAGE_FLAG_BYPASSES_COOLDOWN, DAMAGE_FLAG_BYPASSES_EFFECTS,
    DAMAGE_FLAG_BYPASSES_ENCHANTMENTS, DAMAGE_FLAG_BYPASSES_INVULNERABILITY,
    DAMAGE_FLAG_BYPASSES_RESISTANCE, DAMAGE_FLAG_BYPASSES_SHIELD, DAMAGE_FLAG_BYPASSES_WOLF_ARMOR,
    DAMAGE_FLAG_DAMAGES_HELMET, DAMAGE_FLAG_IGNITES_ARMOR_STANDS, DAMAGE_FLAG_IS_DROWNING,
    DAMAGE_FLAG_IS_EXPLOSION, DAMAGE_FLAG_IS_FALL, DAMAGE_FLAG_IS_FIRE, DAMAGE_FLAG_IS_FREEZING,
    DAMAGE_FLAG_IS_LIGHTNING, DAMAGE_FLAG_IS_PLAYER_ATTACK, DAMAGE_FLAG_IS_PROJECTILE,
    DamageType,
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
