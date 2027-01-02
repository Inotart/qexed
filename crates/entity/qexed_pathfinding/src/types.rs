//! Core value types, 26.4.1 enums and read-only world/mob contracts.

use qexed_entity::EntityTypeFacts;

use crate::data;

/// Integer block coordinate (vanilla `BlockPos`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Mirrors `Node.createHash(int,int,int)` from 26.4.1 bytecode exactly.
    ///
    /// Vanilla intentionally omits `y` from this hash (used as the
    /// `Int2ObjectMap<Node>` key with a `(x,y,z)` computeIfAbsent lambda); our
    /// node storage uses the full `(x,y,z)` key to avoid y-aliasing in Rust.
    pub const fn vanilla_node_hash(self) -> i32 {
        let x = self.x;
        let z = self.z;
        (z & 255)
            | ((x & 32767) << 8)
            | ((z & 32767) << 24)
            | (if x < 0 { -2147483648 } else { 0 })
            | (if z < 0 { 32768 } else { 0 })
    }

    pub const fn offset(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.z + dz)
    }

    pub const fn manhattan(self, other: Self) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs() + (self.z - other.z).abs()
    }
}

/// World-space coordinate (vanilla `Vec3`).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn distance_sqr(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        dx * dx + dy * dy + dz * dz
    }

    pub fn distance(self, other: Self) -> f64 {
        self.distance_sqr(other).sqrt()
    }
}

/// 26.4.1 `Goal$Flag` (4 flags: `MOVE`, `LOOK`, `JUMP`, `TARGET`).
///
/// `UNOBSTRUCTED` existed in older versions but was removed by 26.4.1; the
/// `Goal$Flag.<clinit>` enum has exactly four constants.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct GoalFlags(u8);

impl GoalFlags {
    pub const NONE: Self = Self(0);
    pub const MOVE: Self = Self(1 << 0);
    pub const LOOK: Self = Self(1 << 1);
    pub const JUMP: Self = Self(1 << 2);
    pub const TARGET: Self = Self(1 << 3);
    pub const ALL: Self = Self(0x0F);

    pub const fn empty() -> Self {
        Self::NONE
    }
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }
    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub const fn with(self, other: Self) -> Self {
        self.union(other)
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Parses a vanilla flag name from `Goal$Flag` (case-insensitive).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "MOVE" => Some(Self::MOVE),
            "LOOK" => Some(Self::LOOK),
            "JUMP" => Some(Self::JUMP),
            "TARGET" => Some(Self::TARGET),
            _ => None,
        }
    }
}

impl core::ops::BitOr for GoalFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

/// 26.4.1 `PathType` enum order + malus values (`PathType.<clinit>`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum PathType {
    Blocked = 0,
    Open = 1,
    Walkable = 2,
    WalkableDoor = 3,
    DropDown = 4,
    PowderSnow = 5,
    OnTopOfPowderSnow = 6,
    Fence = 7,
    Lava = 8,
    Water = 9,
    WaterBorder = 10,
    Rail = 11,
    UnpassableRail = 12,
    FireInNeighbor = 13,
    Fire = 14,
    DamagingInNeighbor = 15,
    Damaging = 16,
    DoorOpen = 17,
    DoorWoodClosed = 18,
    DoorIronClosed = 19,
    Breach = 20,
    Leaves = 21,
    Sticky = 22,
    AvoidInAir = 23,
    DamageCautious = 24,
    OnTopOfDropDown = 25,
    BigMobsCloseToDanger = 26,
}

impl PathType {
    /// Malus used by `Mob.getPathfindingMalus` when no override is present
    /// (`-1.0` means impassable).
    pub const fn malus(self) -> f32 {
        data::path_type_malus(self)
    }

    /// Vanilla `PathType.isForState` tag id, when the type is tag-driven.
    pub const fn block_tag(self) -> Option<&'static str> {
        crate::generated::tables::PATH_TYPE_TAGS[self as usize]
    }
}

/// Coarse category for statically decoded `registerGoals` rows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GoalCategory {
    Wander,
    LookAt,
    MeleeAttack,
    RangedAttack,
    FollowOwner,
    AvoidTarget,
    Water,
    TargetHurtBy,
    TargetNearest,
    Panic,
    BreedTempt,
    Custom,
}

/// Which `GoalSelector` a vanilla goal was registered into.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GoalSelectorKind {
    /// `Mob.goalSelector` (actions).
    Action,
    /// `Mob.targetSelector` (target selection).
    Target,
}

/// Vanilla `PathNavigation` implementation family.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NavigationKind {
    Ground,
    WaterBound,
    Amphibious,
    /// Detected from bytecode; search/pathing behaviour is data-only here.
    Flying,
    /// Detected from bytecode; search/pathing behaviour is data-only here.
    WallClimber,
}

/// Read-only terrain view contract (can be backed by `qexed_world` later).
///
/// State IDs are 26.4.1 `qexed_block` block states (`0..37840`, `0` = air).
pub trait PathWorldView {
    /// Block state ID at `pos`; `0` (air) for unloaded/out-of-bounds positions.
    fn state_id(&self, pos: BlockPos) -> u32;

    fn min_y(&self) -> i32 {
        -64
    }
    fn max_y(&self) -> i32 {
        319
    }
    fn sea_level(&self) -> i32 {
        63
    }
    fn can_see_sky(&self, _pos: BlockPos) -> bool {
        true
    }
}

/// Static + dynamic properties needed by a `NodeEvaluator` for one mob.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MobTraits {
    pub width: f32,
    pub height: f32,
    /// `LivingEntity.maxUpStep()` -> `Attributes.STEP_HEIGHT` (default `0.6`).
    pub step_height: f32,
    pub can_open_doors: bool,
    pub can_pass_doors: bool,
    pub can_float: bool,
    pub can_walk_over_fences: bool,
    /// `WaterBoundPathNavigation`: `mob.is(EntityTypes.DOLPHIN)` -> `SwimNodeEvaluator(true)`.
    pub allow_breaching: bool,
    pub movement_speed: f64,
    pub follow_range: f64,
    pub navigation: NavigationKind,
}

impl MobTraits {
    /// Builds traits from `EntityTypeFacts` (movement speed from
    /// `EntityTypeFacts::attribute(AttributeKind::MovementSpeed)`).
    pub fn from_facts(facts: EntityTypeFacts) -> Self {
        let dims = facts.dimensions();
        Self {
            width: dims.width,
            height: dims.height,
            step_height: data::step_height(facts) as f32,
            can_open_doors: false,
            can_pass_doors: true,
            can_float: false,
            can_walk_over_fences: false,
            allow_breaching: facts.kind() == qexed_entity::EntityKind::Dolphin,
            movement_speed: data::movement_speed(facts).unwrap_or(0.0),
            follow_range: data::follow_range(facts),
            navigation: data::navigation_for(facts.kind()),
        }
    }

    /// `WalkNodeEvaluator.getMobJumpHeight()`: `max(1.125, maxUpStep)`.
    pub const fn mob_jump_height(&self) -> f64 {
        crate::DEFAULT_MOB_JUMP_HEIGHT.max(self.step_height as f64)
    }

    /// `NodeEvaluator.prepare`: `floor(bbWidth + 1)` for width and depth,
    /// `floor(bbHeight + 1)` for height.
    pub const fn entity_width(&self) -> i32 {
        (self.width + 1.0).floor() as i32
    }

    pub const fn entity_height(&self) -> i32 {
        (self.height + 1.0).floor() as i32
    }

    pub const fn entity_depth(&self) -> i32 {
        (self.width + 1.0).floor() as i32
    }

    /// `Mob.getPathfindingMalus`: explicit overrides win over enum malus.
    pub fn pathfinding_malus(&self, kind: PathType, override_malus: Option<f32>) -> f32 {
        override_malus.unwrap_or_else(|| kind.malus())
    }
}
