//! Rust-side wrappers around the generated AI classification bitset.

use crate::behavior::defaults::family_of;
use crate::behavior::EntityFamily;
use crate::generated::ai::{
    AI_FLAG_AGGRESSIVE, AI_FLAG_AQUATIC, AI_FLAG_BOAT, AI_FLAG_BURN_IN_DAYLIGHT, AI_FLAG_DISPLAY,
    AI_FLAG_EXPERIENCE_ORB, AI_FLAG_FALL_DAMAGE_IMMUNE, AI_FLAG_FLYING, AI_FLAG_HOSTILE,
    AI_FLAG_ITEM, AI_FLAG_LIVING, AI_FLAG_MINECART, AI_FLAG_MOB, AI_FLAG_MOUNT,
    AI_FLAG_NON_LIVING, AI_FLAG_PASSIVE, AI_FLAG_PLAYER, AI_FLAG_PROJECTILE, AI_FLAG_TAMEABLE,
    AI_FLAG_UNDEAD, AiFlags,
};
use crate::generated::registry::EntityKind;

/// Ergonomic profile view over [`EntityMeta`]'s generated AI bitset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiProfile {
    pub kind: EntityKind,
    pub flags: AiFlags,
}

impl AiProfile {
    pub const fn new(kind: EntityKind) -> Self {
        Self { kind, flags: kind.ai() }
    }

    pub const fn flags(self) -> AiFlags {
        self.flags
    }

    pub fn family(self) -> EntityFamily {
        family_of(self.kind)
    }

    pub const fn is_living(self) -> bool {
        self.flags.contains(AI_FLAG_LIVING)
    }
    pub const fn is_mob(self) -> bool {
        self.flags.contains(AI_FLAG_MOB)
    }
    pub const fn is_hostile(self) -> bool {
        self.flags.contains(AI_FLAG_HOSTILE)
    }
    pub const fn is_aggressive(self) -> bool {
        self.flags.contains(AI_FLAG_AGGRESSIVE)
    }
    pub const fn is_passive(self) -> bool {
        self.flags.contains(AI_FLAG_PASSIVE)
    }
    pub const fn is_aquatic(self) -> bool {
        self.flags.contains(AI_FLAG_AQUATIC)
    }
    pub const fn is_flying(self) -> bool {
        self.flags.contains(AI_FLAG_FLYING)
    }
    pub const fn is_projectile(self) -> bool {
        self.flags.contains(AI_FLAG_PROJECTILE)
    }
    pub const fn is_minecart(self) -> bool {
        self.flags.contains(AI_FLAG_MINECART)
    }
    pub const fn is_boat(self) -> bool {
        self.flags.contains(AI_FLAG_BOAT)
    }
    pub const fn is_item(self) -> bool {
        self.flags.contains(AI_FLAG_ITEM)
    }
    pub const fn is_experience_orb(self) -> bool {
        self.flags.contains(AI_FLAG_EXPERIENCE_ORB)
    }
    pub const fn is_display(self) -> bool {
        self.flags.contains(AI_FLAG_DISPLAY)
    }
    pub const fn is_player(self) -> bool {
        self.flags.contains(AI_FLAG_PLAYER)
    }
    pub const fn is_undead(self) -> bool {
        self.flags.contains(AI_FLAG_UNDEAD)
    }
    pub const fn is_tameable(self) -> bool {
        self.flags.contains(AI_FLAG_TAMEABLE)
    }
    pub const fn is_mount(self) -> bool {
        self.flags.contains(AI_FLAG_MOUNT)
    }
    pub const fn is_fall_damage_immune(self) -> bool {
        self.flags.contains(AI_FLAG_FALL_DAMAGE_IMMUNE)
    }
    pub const fn burns_in_daylight(self) -> bool {
        self.flags.contains(AI_FLAG_BURN_IN_DAYLIGHT)
    }
    pub const fn is_non_living(self) -> bool {
        self.flags.contains(AI_FLAG_NON_LIVING)
    }
}

/// Convenience constructor.
pub const fn profile_for(kind: EntityKind) -> AiProfile {
    AiProfile::new(kind)
}
