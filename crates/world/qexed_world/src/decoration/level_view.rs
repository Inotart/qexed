//! Abstract view of blocks/biomes/heightmaps used by placement, predicates and
//! configured features (`WorldGenLevel` + `PlacementContext` equivalents).

use crate::data::VanillaData;

/// Mirrors `Heightmap.Types` (`firstAvailable` = highest matching block Y + 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeightmapType {
    WorldSurfaceWg,
    WorldSurface,
    OceanFloorWg,
    OceanFloor,
    MotionBlocking,
    MotionBlockingNoLeaves,
}

impl HeightmapType {
    pub const ALL: [HeightmapType; 6] = [
        HeightmapType::WorldSurfaceWg,
        HeightmapType::WorldSurface,
        HeightmapType::OceanFloorWg,
        HeightmapType::OceanFloor,
        HeightmapType::MotionBlocking,
        HeightmapType::MotionBlockingNoLeaves,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "WORLD_SURFACE_WG" => HeightmapType::WorldSurfaceWg,
            "WORLD_SURFACE" => HeightmapType::WorldSurface,
            "OCEAN_FLOOR_WG" => HeightmapType::OceanFloorWg,
            "OCEAN_FLOOR" => HeightmapType::OceanFloor,
            "MOTION_BLOCKING" => HeightmapType::MotionBlocking,
            "MOTION_BLOCKING_NO_LEAVES" => HeightmapType::MotionBlockingNoLeaves,
            _ => HeightmapType::WorldSurface,
        }
    }

    pub fn is_final(self) -> bool {
        !matches!(
            self,
            HeightmapType::WorldSurfaceWg | HeightmapType::OceanFloorWg
        )
    }
}

/// Heightmap opaque predicates (`Heightmap.Types.isOpaque`):
/// - `WORLD_SURFACE*`: `NOT_AIR` (`!state.isAir()`)
/// - `OCEAN_FLOOR*`: `MATERIAL_MOTION_BLOCKING` = tag `blocks_motion_in_heightmap` ONLY
/// - `MOTION_BLOCKING`: tag `blocks_motion_in_heightmap` || non-empty fluid
/// - `MOTION_BLOCKING_NO_LEAVES`: tag `blocks_motion_in_heightmap_no_leaves` || non-empty fluid
pub fn heightmap_is_opaque(data: &VanillaData, htype: HeightmapType, state: u32) -> bool {
    match htype {
        HeightmapType::WorldSurfaceWg | HeightmapType::WorldSurface => !data.blocks.is_air(state),
        HeightmapType::OceanFloorWg | HeightmapType::OceanFloor => data.block_tags.contains(
            "minecraft:blocks_motion_in_heightmap",
            data.blocks.name(state),
        ),
        HeightmapType::MotionBlocking => {
            data.block_tags.contains(
                "minecraft:blocks_motion_in_heightmap",
                data.blocks.name(state),
            ) || data.blocks.is_liquid(state)
        }
        HeightmapType::MotionBlockingNoLeaves => {
            data.block_tags.contains(
                "minecraft:blocks_motion_in_heightmap_no_leaves",
                data.blocks.name(state),
            ) || data.blocks.is_liquid(state)
        }
    }
}

/// `Heightmap.update` (`firstAvailable` semantics).
pub trait LevelView {
    fn data(&self) -> &VanillaData;
    fn get_block(&self, x: i32, y: i32, z: i32) -> u32;
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool;
    fn biome_at(&self, x: i32, y: i32, z: i32) -> String;
    /// `WorldGenRegion.getHeight(type, x, z)` -> `chunk.getHeight(...) + 1` =
    /// `heightmap.getFirstAvailable(x, z)`.
    fn get_height(&self, htype: HeightmapType, x: i32, z: i32) -> i32;
    fn min_y(&self) -> i32;
    fn max_y(&self) -> i32;
    fn sea_level(&self) -> i32;
    /// `ChunkGenerator.getMinY()` (`VerticalAnchor.Context.from` uses max with level minY).
    fn gen_min_y(&self) -> i32 {
        self.min_y()
    }
    /// `ChunkGenerator.getGenDepth()` (`VerticalAnchor.Context.from` uses min with level height).
    fn gen_height(&self) -> i32 {
        self.max_y() - self.min_y() + 1
    }

    fn anchor_min_y_resolved(&self) -> i32 {
        self.min_y().max(self.gen_min_y())
    }
    fn anchor_height_resolved(&self) -> i32 {
        (self.max_y() - self.min_y() + 1).min(self.gen_height())
    }

    fn is_outside_build_height(&self, y: i32) -> bool {
        y < self.min_y() || y > self.max_y()
    }

    fn is_inside_build_height(&self, y: i32) -> bool {
        !self.is_outside_build_height(y)
    }

    /// `WorldGenRegion.getRandom()` (center chunk positional random).
    fn level_random(&mut self) -> &mut crate::noise::random::WorldgenRandom;

    /// `WorldGenRegion.ensureCanWrite(pos)` (inside write zone and build height).
    fn ensure_can_write(&self, _x: i32, y: i32, _z: i32) -> bool {
        self.is_inside_build_height(y)
    }

    /// `WorldGenRegion.anyHeightMatches`.
    fn any_height_matches(
        &self,
        htype: HeightmapType,
        min_x: i32,
        min_z: i32,
        max_x: i32,
        max_z: i32,
        required_min_y: i32,
        required_max_y: i32,
    ) -> bool {
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                let h = self.get_height(htype, x, z);
                if h >= required_min_y && h <= required_max_y {
                    return true;
                }
            }
        }
        false
    }

    fn is_empty_block(&self, x: i32, y: i32, z: i32) -> bool {
        self.data().blocks.is_air(self.get_block(x, y, z))
    }

    fn is_solid_block(&self, x: i32, y: i32, z: i32) -> bool {
        self.data().blocks.is_solid(self.get_block(x, y, z))
    }

    fn is_water_at(&self, x: i32, y: i32, z: i32) -> bool {
        let b = self.get_block(x, y, z);
        self.data().blocks.is_liquid(b) && is_water_state(self.data(), b)
    }

    /// `LevelAccessor.getBlockState(pos).getFluidState()`-style fluid id ("water", "lava" or "empty").
    fn fluid_id_at(&self, x: i32, y: i32, z: i32) -> &'static str {
        let b = self.get_block(x, y, z);
        fluid_kind_of_state(self.data(), b)
    }
}

pub fn is_water_state(data: &VanillaData, state: u32) -> bool {
    let name = data.blocks.name(state);
    if name == "minecraft:bubble_column"
        || name == "minecraft:kelp"
        || name == "minecraft:kelp_plant"
        || name == "minecraft:seagrass"
        || name == "minecraft:tall_seagrass"
    {
        return true;
    }
    if data.blocks.prop_bool(state, "waterlogged").unwrap_or(false) {
        return true;
    }
    name == "minecraft:water"
}

/// Fluid id of a block state ("water", "lava" or "empty").
pub fn fluid_id_of_state(data: &VanillaData, state: u32) -> &'static str {
    let name = data.blocks.name(state);
    if name == "minecraft:lava" {
        return "lava";
    }
    if is_water_state(data, state) {
        return "water";
    }
    "empty"
}

pub fn fluid_id_at(
    data: &VanillaData,
    level: &dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
) -> &'static str {
    fluid_id_of_state(data, level.get_block(x, y, z))
}

pub fn fluid_kind_of_state(data: &VanillaData, state: u32) -> &'static str {
    fluid_id_of_state(data, state)
}

/// `FluidState.isSource()`.
pub fn fluid_is_source(data: &VanillaData, state: u32) -> bool {
    let name = data.blocks.name(state);
    if name == "minecraft:bubble_column"
        || name == "minecraft:kelp"
        || name == "minecraft:kelp_plant"
        || name == "minecraft:seagrass"
        || name == "minecraft:tall_seagrass"
    {
        return true;
    }
    if data.blocks.prop_bool(state, "waterlogged").unwrap_or(false) {
        return true;
    }
    if name == "minecraft:water" || name == "minecraft:lava" {
        return data.blocks.prop_str(state, "level").unwrap_or("0") == "0";
    }
    false
}

/// `FluidState.getAmount()` / level for `StatePropertiesPredicate` on fluids.
pub fn fluid_level_of_state(data: &VanillaData, state: u32) -> i32 {
    let name = data.blocks.name(state);
    if name == "minecraft:water" || name == "minecraft:lava" {
        let lvl: i32 = data
            .blocks
            .prop_str(state, "level")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        return 8 - lvl;
    }
    if is_water_state(data, state) {
        return 8;
    }
    0
}

/// `FluidState.is(tag)`: matches against `data.fluid_tags`.
pub fn fluid_matches_tag(data: &VanillaData, state: u32, tag: &str) -> bool {
    let id = fluid_id_of_state(data, state);
    if id == "empty" {
        return data.fluid_tags.contains(tag, "minecraft:empty");
    }
    data.fluid_tags.contains(tag, &format!("minecraft:{id}"))
}

/// `LevelReader.isWaterAt(pos)`.
pub fn is_water_at(data: &VanillaData, level: &dyn LevelView, x: i32, y: i32, z: i32) -> bool {
    fluid_id_of_state(data, level.get_block(x, y, z)) == "water"
}
