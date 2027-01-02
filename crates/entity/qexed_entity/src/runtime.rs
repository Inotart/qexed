//! Entity runtime contracts (`tick` / `move` / `damage` / `spawn`) and metadata snapshot.
//!
//! This module defines an implementable interface and a minimal reference struct;
//! it deliberately does **not** simulate vanilla AI, collision, gravity, pathfinding,
//! potion effects, or block interactions.

use crate::behavior::EntityTickContext;
use crate::damage::{DamageCalculationInput, DamageSource, compute_damage};
use crate::facts::EntityTypeFacts;
use crate::generated::registry::EntityKind;
use crate::metadata::{
    EntityDataSerializerKind, MetadataEntry, MetadataSlot, MetadataValue, slots_for,
};
use crate::attribute::AttributeMap;

/// Simple 3D double vector (position / velocity / delta in blocks and blocks per tick).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub const fn add(self, other: Vec3) -> Self {
        Self { x: self.x + other.x, y: self.y + other.y, z: self.z + other.z }
    }

    pub const fn scale(self, factor: f64) -> Self {
        Self { x: self.x * factor, y: self.y * factor, z: self.z * factor }
    }
}

/// 26.4.1 `EntitySpawnReason` enum names (19 variants).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum SpawnReason {
    Natural = 0,
    ChunkGeneration = 1,
    Spawner = 2,
    Structure = 3,
    Breeding = 4,
    MobSummoned = 5,
    Jockey = 6,
    Event = 7,
    Conversion = 8,
    Reinforcement = 9,
    Triggered = 10,
    Bucket = 11,
    SpawnItemUse = 12,
    Command = 13,
    Dispenser = 14,
    Patrol = 15,
    TrialSpawner = 16,
    Load = 17,
    DimensionTravel = 18,
}

impl SpawnReason {
    pub const ALL: [SpawnReason; 19] = [
        Self::Natural, Self::ChunkGeneration, Self::Spawner, Self::Structure, Self::Breeding,
        Self::MobSummoned, Self::Jockey, Self::Event, Self::Conversion, Self::Reinforcement,
        Self::Triggered, Self::Bucket, Self::SpawnItemUse, Self::Command, Self::Dispenser,
        Self::Patrol, Self::TrialSpawner, Self::Load, Self::DimensionTravel,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Natural => "NATURAL",
            Self::ChunkGeneration => "CHUNK_GENERATION",
            Self::Spawner => "SPAWNER",
            Self::Structure => "STRUCTURE",
            Self::Breeding => "BREEDING",
            Self::MobSummoned => "MOB_SUMMONED",
            Self::Jockey => "JOCKEY",
            Self::Event => "EVENT",
            Self::Conversion => "CONVERSION",
            Self::Reinforcement => "REINFORCEMENT",
            Self::Triggered => "TRIGGERED",
            Self::Bucket => "BUCKET",
            Self::SpawnItemUse => "SPAWN_ITEM_USE",
            Self::Command => "COMMAND",
            Self::Dispenser => "DISPENSER",
            Self::Patrol => "PATROL",
            Self::TrialSpawner => "TRIAL_SPAWNER",
            Self::Load => "LOAD",
            Self::DimensionTravel => "DIMENSION_TRAVEL",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "NATURAL" => Some(Self::Natural),
            "CHUNK_GENERATION" => Some(Self::ChunkGeneration),
            "SPAWNER" => Some(Self::Spawner),
            "STRUCTURE" => Some(Self::Structure),
            "BREEDING" => Some(Self::Breeding),
            "MOB_SUMMONED" => Some(Self::MobSummoned),
            "JOCKEY" => Some(Self::Jockey),
            "EVENT" => Some(Self::Event),
            "CONVERSION" => Some(Self::Conversion),
            "REINFORCEMENT" => Some(Self::Reinforcement),
            "TRIGGERED" => Some(Self::Triggered),
            "BUCKET" => Some(Self::Bucket),
            "SPAWN_ITEM_USE" => Some(Self::SpawnItemUse),
            "COMMAND" => Some(Self::Command),
            "DISPENSER" => Some(Self::Dispenser),
            "PATROL" => Some(Self::Patrol),
            "TRIAL_SPAWNER" => Some(Self::TrialSpawner),
            "LOAD" => Some(Self::Load),
            "DIMENSION_TRAVEL" => Some(Self::DimensionTravel),
            _ => None,
        }
    }
}

/// 26.4.1 `MoverType` (movement origin passed to `Entity#move`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum MoveMode {
    SelfMovement = 0,
    Player = 1,
    Piston = 2,
    ShulkerBox = 3,
    Shulker = 4,
}

impl MoveMode {
    pub const ALL: [MoveMode; 5] = [
        Self::SelfMovement,
        Self::Player,
        Self::Piston,
        Self::ShulkerBox,
        Self::Shulker,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::SelfMovement => "SELF",
            Self::Player => "PLAYER",
            Self::Piston => "PISTON",
            Self::ShulkerBox => "SHULKER_BOX",
            Self::Shulker => "SHULKER",
        }
    }

    pub const fn is_server_and_client_simulated(self) -> bool {
        matches!(self, Self::SelfMovement | Self::Player)
    }
}

/// Static spawn description passed to an [`EntityRuntime`] factory.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpawnRequest {
    pub kind: EntityKind,
    pub position: Vec3,
    pub reason: SpawnReason,
}

impl SpawnRequest {
    pub const fn new(kind: EntityKind, position: Vec3, reason: SpawnReason) -> Self {
        Self { kind, position, reason }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntityRuntimeError {
    /// Non-living entity types have no health or attributes.
    NonLiving,
}

/// Minimal runtime contract for an entity instance.
///
/// Hosts implement collision, physics, AI goals and world access; this crate only
/// fixes the signature and the static facts each method must consult.
pub trait EntityRuntime {
    fn kind(&self) -> EntityKind;
    fn entity_id(&self) -> u32;
    fn position(&self) -> Vec3;
    fn velocity(&self) -> Vec3;
    fn attributes(&self) -> &AttributeMap;
    fn health(&self) -> f32;
    fn is_dead(&self) -> bool;

    /// Called once per server tick (vanilla `Entity#tick` / `commonTick`).
    fn tick(&mut self, ctx: &EntityTickContext);

    /// Applies a movement delta (vanilla `Entity#move(MoverType, Vec3)`).
    fn move_by(&mut self, delta: Vec3, mode: MoveMode);

    /// Applies `DamageSource` + amount and returns health damage actually dealt.
    fn damage(&mut self, source: &DamageSource, amount: f32) -> Result<f32, EntityRuntimeError>;

    /// Returns current synched metadata entries (vanilla `SynchedEntityData`).
    fn metadata_snapshot(&self) -> Vec<MetadataEntry>;
}

/// No-physics reference implementation for contract tests and host bootstrapping.
#[derive(Clone, Debug)]
pub struct SimpleEntityRuntime {
    kind: EntityKind,
    entity_id: u32,
    position: Vec3,
    velocity: Vec3,
    attributes: AttributeMap,
    health: f32,
    absorption: f32,
    tick_count: u64,
    on_ground: bool,
    dead: bool,
    extra_metadata: Vec<MetadataEntry>,
}

impl SimpleEntityRuntime {
    /// Creates an entity from a [`SpawnRequest`] with vanilla default attributes.
    pub fn spawn(request: SpawnRequest, entity_id: u32) -> Self {
        let attributes = crate::behavior::default_attributes(request.kind);
        let health = attributes
            .value(crate::generated::attributes::AttributeKind::MaxHealth)
            .unwrap_or(0.0) as f32;
        Self {
            kind: request.kind,
            entity_id,
            position: request.position,
            velocity: Vec3::ZERO,
            attributes,
            health,
            absorption: 0.0,
            tick_count: 0,
            on_ground: false,
            dead: false,
            extra_metadata: Vec::new(),
        }
    }

    pub const fn facts(&self) -> EntityTypeFacts {
        EntityTypeFacts::new(self.kind)
    }

    pub const fn tick_count(&self) -> u64 {
        self.tick_count
    }

    pub const fn on_ground(&self) -> bool {
        self.on_ground
    }

    pub const fn absorption(&self) -> f32 {
        self.absorption
    }

    pub fn set_absorption(&mut self, absorption: f32) {
        self.absorption = absorption.max(0.0);
    }

    pub fn push_metadata(&mut self, entry: MetadataEntry) {
        self.extra_metadata.push(entry);
    }

    pub fn primitive_slot(slot: MetadataSlot) -> Option<MetadataValue> {
        match slot.serializer {
            EntityDataSerializerKind::Byte => Some(MetadataValue::Byte(0)),
            EntityDataSerializerKind::Int
            | EntityDataSerializerKind::Pose
            | EntityDataSerializerKind::BlockState => Some(MetadataValue::Int(0)),
            EntityDataSerializerKind::Long => Some(MetadataValue::Long(0)),
            EntityDataSerializerKind::Float => Some(MetadataValue::Float(0.0)),
            EntityDataSerializerKind::Boolean => Some(MetadataValue::Boolean(false)),
            EntityDataSerializerKind::OptionalBlockState => Some(MetadataValue::OptionalBlockState(None)),
            _ => None,
        }
    }
}

impl EntityRuntime for SimpleEntityRuntime {
    fn kind(&self) -> EntityKind {
        self.kind
    }

    fn entity_id(&self) -> u32 {
        self.entity_id
    }

    fn position(&self) -> Vec3 {
        self.position
    }

    fn velocity(&self) -> Vec3 {
        self.velocity
    }

    fn attributes(&self) -> &AttributeMap {
        &self.attributes
    }

    fn health(&self) -> f32 {
        self.health
    }

    fn is_dead(&self) -> bool {
        self.dead
    }

    fn tick(&mut self, ctx: &EntityTickContext) {
        self.tick_count = ctx.tick;
        self.on_ground = ctx.on_ground;
    }

    fn move_by(&mut self, delta: Vec3, _mode: MoveMode) {
        self.velocity = delta;
        self.position = self.position.add(delta);
    }

    fn damage(&mut self, source: &DamageSource, amount: f32) -> Result<f32, EntityRuntimeError> {
        if !self.facts().has_attributes() {
            return Err(EntityRuntimeError::NonLiving);
        }
        let armor = self.attributes.value(crate::generated::attributes::AttributeKind::Armor).unwrap_or(0.0) as f32;
        let toughness = self
            .attributes
            .value(crate::generated::attributes::AttributeKind::ArmorToughness)
            .unwrap_or(0.0) as f32;
        let result = compute_damage(
            &DamageCalculationInput::new(*source, amount)
                .with_armor(armor, toughness)
                .with_absorption(self.absorption),
        );
        self.absorption = result.remaining_absorption;
        self.health = (self.health - result.health_damage).max(0.0);
        self.dead = self.health <= 0.0;
        Ok(result.health_damage)
    }

    fn metadata_snapshot(&self) -> Vec<MetadataEntry> {
        let mut entries: Vec<MetadataEntry> = slots_for(self.kind)
            .iter()
            .filter_map(|slot| {
                let mut value = Self::primitive_slot(*slot)?;
                if slot.field == "DATA_HEALTH_ID" {
                    value = MetadataValue::Float(self.health);
                }
                Some(MetadataEntry::new(slot.id, value))
            })
            .collect();
        entries.extend(self.extra_metadata.iter().cloned());
        entries
    }
}
