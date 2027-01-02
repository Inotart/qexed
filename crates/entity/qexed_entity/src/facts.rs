//! High-level `EntityType` fact queries and `EquipmentSlot` layout (26.4.1).
//!
//! Everything here is derived from generated 779 registry/attribute/AI tables and
//! `joined-26.4.1.jar` (`EntityType`, `EntityType$Builder`, `EquipmentSlot`).
//! `BlockEntity` is not an `Entity` subclass in vanilla; see [`BLOCK_STATE_CARRIERS`].

use crate::attribute::AttributeMap;
use crate::behavior::{EntityFamily, default_attributes, family_of};
use crate::generated::ai::{AI_FLAG_MOUNT, AI_FLAG_PLAYER};
use crate::generated::attributes::AttributeKind;
use crate::generated::registry::{EntityKind, EntityMeta, EntityTypeId, MobCategory, meta};

/// Entities whose Java class carries a `BlockState` (`getBlockState()` or
/// `BLOCK_STATE` synched accessor): `BlockDisplay`, `FallingBlockEntity`, `PrimedTnt`.
pub const BLOCK_STATE_CARRIERS: [EntityKind; 3] = [
    EntityKind::BlockDisplay,
    EntityKind::FallingBlock,
    EntityKind::Tnt,
];

/// Collision box / eye height facts from `EntityDimensions`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EntityDimensions {
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
}

/// Ergonomic, zero-allocation query facade over one 26.4.1 `EntityType`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EntityTypeFacts {
    kind: EntityKind,
}

impl EntityTypeFacts {
    pub const fn new(kind: EntityKind) -> Self {
        Self { kind }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        EntityKind::from_name(name).map(Self::new)
    }

    pub const fn from_id(id: u16) -> Option<Self> {
        match EntityKind::from_id(id) {
            Some(kind) => Some(Self::new(kind)),
            None => None,
        }
    }

    pub const fn kind(self) -> EntityKind {
        self.kind
    }

    pub const fn meta(self) -> &'static EntityMeta {
        meta(self.kind)
    }

    pub const fn name(self) -> &'static str {
        self.kind.name()
    }

    pub const fn key(self) -> &'static str {
        self.kind.key()
    }

    pub const fn id(self) -> u16 {
        self.kind.id()
    }

    pub const fn type_id(self) -> EntityTypeId {
        self.kind.type_id()
    }

    pub const fn entity_class(self) -> &'static str {
        self.meta().entity_class
    }

    /// Vanilla `MobCategory` (natural spawn group of the entity type).
    pub const fn spawn_group(self) -> MobCategory {
        self.meta().category
    }

    pub const fn category(self) -> MobCategory {
        self.meta().category
    }

    pub const fn dimensions(self) -> EntityDimensions {
        let m = self.meta();
        EntityDimensions { width: m.width, height: m.height, eye_height: m.eye_height }
    }

    pub const fn width(self) -> f32 {
        self.meta().width
    }

    pub const fn height(self) -> f32 {
        self.meta().height
    }

    pub const fn eye_height(self) -> f32 {
        self.meta().eye_height
    }

    pub const fn fixed_dimensions(self) -> bool {
        self.meta().fixed_dimensions
    }

    pub const fn spawn_dimensions_scale(self) -> f32 {
        self.meta().spawn_dimensions_scale
    }

    /// Default `max_health` attribute from `DefaultAttributes` (0.0 for non-living).
    pub const fn max_health(self) -> f64 {
        self.meta().max_health
    }

    /// Exact generated `DefaultAttributes` entries (empty for non-living types).
    pub const fn exact_attribute_entries(self) -> &'static [(AttributeKind, f64)] {
        self.meta().attributes()
    }

    /// Full default attribute map (family baseline overlaid with exact generated values).
    pub fn default_attributes(self) -> AttributeMap {
        default_attributes(self.kind)
    }

    /// Effective default value of one attribute, or `None` for non-living entities.
    pub fn attribute(self, attribute: AttributeKind) -> Option<f64> {
        self.default_attributes().value(attribute)
    }

    pub fn speed(self) -> Option<f64> {
        self.attribute(AttributeKind::MovementSpeed)
    }

    pub fn armor(self) -> Option<f64> {
        self.attribute(AttributeKind::Armor)
    }

    pub fn armor_toughness(self) -> Option<f64> {
        self.attribute(AttributeKind::ArmorToughness)
    }

    pub fn attack_damage(self) -> Option<f64> {
        self.attribute(AttributeKind::AttackDamage)
    }

    pub fn follow_range(self) -> Option<f64> {
        self.attribute(AttributeKind::FollowRange)
    }

    /// `EntityType#canSummon` (`/summon` availability), false for `player`.
    pub const fn is_summonable(self) -> bool {
        self.meta().summonable
    }

    /// `EntityType#canSerialize` (saved with the world).
    pub const fn is_serializable(self) -> bool {
        self.meta().serialize
    }

    pub const fn can_spawn_far_from_player(self) -> bool {
        self.meta().can_spawn_far_from_player
    }

    pub const fn is_allowed_in_peaceful(self) -> bool {
        self.meta().allowed_in_peaceful
    }

    pub const fn is_fire_immune(self) -> bool {
        self.meta().fire_immune
    }

    pub const fn burns_in_daylight(self) -> bool {
        self.meta().burns_in_daylight
    }

    pub const fn track_deltas(self) -> bool {
        self.meta().track_deltas
    }

    pub const fn tracking_range(self) -> u8 {
        self.meta().tracking_range
    }

    pub const fn client_tracking_range(self) -> u8 {
        self.meta().client_tracking_range
    }

    pub const fn update_interval(self) -> u32 {
        self.meta().update_interval
    }

    pub const fn has_update_interval(self) -> bool {
        self.meta().has_update_interval
    }

    pub const fn immune_to(self) -> &'static str {
        self.meta().immune_to
    }

    /// Saddleable / rideable mob set from `AI_FLAG_MOUNT` (`can_equip_saddle`,
    /// `can_float_while_ridden` entity tags and `AbstractHorse` hierarchy).
    pub const fn is_rideable(self) -> bool {
        (self.meta().ai_flags & AI_FLAG_MOUNT) != 0
    }

    pub const fn is_mount(self) -> bool {
        self.is_rideable()
    }

    /// True for entities that hold a `BlockState` (see [`BLOCK_STATE_CARRIERS`]).
    pub const fn carries_block_state(self) -> bool {
        matches!(self.kind, EntityKind::BlockDisplay | EntityKind::FallingBlock | EntityKind::Tnt)
    }

    pub const fn ai_flags(self) -> u32 {
        self.meta().ai_flags
    }

    pub const fn is_living(self) -> bool {
        (self.meta().ai_flags & crate::generated::ai::AI_FLAG_LIVING) != 0
    }

    pub const fn is_mob(self) -> bool {
        (self.meta().ai_flags & crate::generated::ai::AI_FLAG_MOB) != 0
    }

    pub const fn is_hostile(self) -> bool {
        (self.meta().ai_flags & crate::generated::ai::AI_FLAG_HOSTILE) != 0
    }

    pub const fn is_player(self) -> bool {
        (self.meta().ai_flags & AI_FLAG_PLAYER) != 0
    }

    pub fn family(self) -> EntityFamily {
        family_of(self.kind)
    }

    pub const fn has_attributes(self) -> bool {
        self.meta().has_attributes
    }
}

/// 26.4.1 `EquipmentSlot` enum layout (`EquipmentSlot.<clinit>`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum EquipmentSlot {
    Mainhand = 0,
    Offhand = 1,
    Feet = 2,
    Legs = 3,
    Chest = 4,
    Head = 5,
    Body = 6,
    Saddle = 7,
}

impl EquipmentSlot {
    pub const ALL: [EquipmentSlot; 8] = [
        EquipmentSlot::Mainhand,
        EquipmentSlot::Offhand,
        EquipmentSlot::Feet,
        EquipmentSlot::Legs,
        EquipmentSlot::Chest,
        EquipmentSlot::Head,
        EquipmentSlot::Body,
        EquipmentSlot::Saddle,
    ];
    pub const NO_COUNT_LIMIT: i32 = 0;

    pub const fn ordinal(self) -> u8 {
        self as u8
    }

    /// `EquipmentSlot#getIndex`: 0/1 for hands, 0..=3 for humanoid armor, 0 otherwise.
    pub const fn index(self) -> u8 {
        match self {
            EquipmentSlot::Mainhand | EquipmentSlot::Feet | EquipmentSlot::Body
            | EquipmentSlot::Saddle => 0,
            EquipmentSlot::Offhand | EquipmentSlot::Legs => 1,
            EquipmentSlot::Chest => 2,
            EquipmentSlot::Head => 3,
        }
    }

    /// `EquipmentSlot#limit` stack count limit (`NO_COUNT_LIMIT = 0` for mainhand).
    pub const fn count_limit(self) -> i32 {
        match self {
            EquipmentSlot::Mainhand => Self::NO_COUNT_LIMIT,
            EquipmentSlot::Offhand => 5,
            EquipmentSlot::Feet | EquipmentSlot::Legs | EquipmentSlot::Chest
            | EquipmentSlot::Head | EquipmentSlot::Body | EquipmentSlot::Saddle => 1,
        }
    }

    /// `EquipmentSlot#getId` (filter bit offset; 5 unused in 26.4.1).
    pub const fn id(self) -> u8 {
        match self {
            EquipmentSlot::Mainhand | EquipmentSlot::Offhand => 0,
            EquipmentSlot::Feet => 1,
            EquipmentSlot::Legs => 2,
            EquipmentSlot::Chest => 3,
            EquipmentSlot::Head => 4,
            EquipmentSlot::Body => 6,
            EquipmentSlot::Saddle => 7,
        }
    }

    pub const fn serialized_name(self) -> &'static str {
        match self {
            EquipmentSlot::Mainhand => "mainhand",
            EquipmentSlot::Offhand => "offhand",
            EquipmentSlot::Feet => "feet",
            EquipmentSlot::Legs => "legs",
            EquipmentSlot::Chest => "chest",
            EquipmentSlot::Head => "head",
            EquipmentSlot::Body => "body",
            EquipmentSlot::Saddle => "saddle",
        }
    }

    /// `EquipmentSlot#isArmor` (humanoid or animal armor, excluding saddle).
    pub const fn is_armor(self) -> bool {
        matches!(
            self,
            EquipmentSlot::Feet
                | EquipmentSlot::Legs
                | EquipmentSlot::Chest
                | EquipmentSlot::Head
                | EquipmentSlot::Body
        )
    }

    /// `EquipmentSlot#canIncreaseExperience` (false for saddle).
    pub const fn can_increase_experience(self) -> bool {
        !matches!(self, EquipmentSlot::Saddle)
    }

    pub fn by_name(name: &str) -> Option<Self> {
        match name {
            "mainhand" => Some(EquipmentSlot::Mainhand),
            "offhand" => Some(EquipmentSlot::Offhand),
            "feet" => Some(EquipmentSlot::Feet),
            "legs" => Some(EquipmentSlot::Legs),
            "chest" => Some(EquipmentSlot::Chest),
            "head" => Some(EquipmentSlot::Head),
            "body" => Some(EquipmentSlot::Body),
            "saddle" => Some(EquipmentSlot::Saddle),
            _ => None,
        }
    }
}
