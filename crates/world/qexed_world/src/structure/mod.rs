//! 原版（Minecraft Java 26.4.1）结构系统。
//!
//! 覆盖数据包注册表：`structure_set`、`structure`、`template_pool`、
//! `processor_list`，以及 `data/minecraft/structure/**/*.nbt` 模板。
//!
//! 参考 `joined-26.4.1.jar` 中的 `StructurePlacement`、`RandomSpreadStructurePlacement`、
//! `ConcentricRingsStructurePlacement`、`ChunkGeneratorStructureState`、`StructureSet`、
//! `JigsawStructure`、`JigsawPlacement`、`StructureTemplatePool`、`StructureTemplate`、
//! `StructureProcessor*` 与 MC Wiki（Structure / Jigsaw block / Structure set）。
//!
//! 所有方块写入都经过共享的 [`crate::decoration::region::Region`]，因此跨区块的
//! 结构件不会被切割：同一次 `Region` 中的相邻区块都接收该结构件的写入。

pub mod generate;
pub mod jigsaw;
pub mod nbt;
pub mod pieces;
pub mod placement;
pub mod processor;
pub mod registry;

pub use generate::{StructureSystem, generate_structures_for_chunk};

use crate::decoration::direction::Direction;

/// 与 `net.minecraft.world.level.block.Rotation` 一致（绕 Y 轴旋转）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Rotation {
    #[default]
    None = 0,
    Clockwise90 = 1,
    Clockwise180 = 2,
    Counterclockwise90 = 3,
}

impl Rotation {
    pub const ALL: [Rotation; 4] = [
        Rotation::None,
        Rotation::Clockwise90,
        Rotation::Clockwise180,
        Rotation::Counterclockwise90,
    ];

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i & 3]
    }

    pub fn from_name(s: &str) -> Self {
        match s {
            "CLOCKWISE_90" => Rotation::Clockwise90,
            "CLOCKWISE_180" => Rotation::Clockwise180,
            "COUNTERCLOCKWISE_90" => Rotation::Counterclockwise90,
            _ => Rotation::None,
        }
    }

    pub fn random(rng: &mut crate::noise::random::WorldgenRandom) -> Self {
        Self::from_index(rng.next_int_bound(4) as usize)
    }

    /// `Rotation.getShuffled(RandomSource)`。
    pub fn shuffled(rng: &mut crate::noise::random::WorldgenRandom) -> [Rotation; 4] {
        let mut out = Self::ALL;
        for i in (1..4).rev() {
            let j = rng.next_int_bound(i + 1) as usize;
            out.swap(i as usize, j);
        }
        out
    }

    /// `Vec3i.rotate(Rotation)`（绕原点，仅 X/Z 平面）。
    pub fn rotate_pos(self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        match self {
            Rotation::None => (x, y, z),
            Rotation::Clockwise90 => (-z, y, x),
            Rotation::Clockwise180 => (-x, y, -z),
            Rotation::Counterclockwise90 => (z, y, -x),
        }
    }

    /// 绕 Y 轴旋转一个水平方向（竖直方向不变）。
    pub fn rotate_dir(self, dir: Direction) -> Direction {
        match self {
            Rotation::None => dir,
            Rotation::Clockwise90 => dir.clockwise_around_y(),
            Rotation::Clockwise180 => dir.clockwise_around_y().clockwise_around_y(),
            Rotation::Counterclockwise90 => dir.counter_clockwise_around_y(),
        }
    }

    /// 与 `Rotation.rotate(BlockState)` 等效：旋转方块状态中的方向属性。
    pub fn rotate_state(self, data: &crate::data::VanillaData, state: u32) -> u32 {
        if self == Rotation::None {
            return state;
        }
        let props = data.blocks.props(state);
        if props.is_empty() {
            return state;
        }
        let name = data.blocks.name(state);
        let mut out = state;
        for (key, value) in props {
            let next = match key.as_str() {
                "facing" => {
                    let d = Direction::from_name(value);
                    let r = self.rotate_dir(d);
                    if r != d {
                        Some(r.name().to_string())
                    } else {
                        None
                    }
                }
                "axis" if self != Rotation::Clockwise180 => match value.as_str() {
                    "x" => Some("z".to_string()),
                    "z" => Some("x".to_string()),
                    _ => None,
                },
                "orientation" => {
                    // FrontAndTop: "<front>_<top>"，绕 Y 轴旋转同时作用于 front 与 top。
                    let mut it = value.split('_');
                    let front = it.next().unwrap_or("north");
                    let top = it.next().unwrap_or("up");
                    let rf = self.rotate_dir(Direction::from_name(front));
                    let rt = self.rotate_dir(Direction::from_name(top));
                    if rf.name() != front || rt.name() != top {
                        Some(format!("{}_{}", rf.name(), rt.name()))
                    } else {
                        None
                    }
                }
                "north" | "south" | "east" | "west" => {
                    let side = Direction::from_name(key);
                    let new_side = self.rotate_dir(side);
                    // 只有当新旧方向的属性值不同才需要改写（避免无意义抖动）。
                    if new_side.name() != key {
                        Some(value.clone())
                    } else {
                        None
                    }
                }
                "shape" if name.contains("stairs") => {
                    // 阶梯形状随旋转交换左右。
                    let swap = matches!(self, Rotation::Clockwise90 | Rotation::Clockwise180);
                    if swap {
                        match value.as_str() {
                            "inner_left" => Some("inner_right".to_string()),
                            "inner_right" => Some("inner_left".to_string()),
                            "outer_left" => Some("outer_right".to_string()),
                            "outer_right" => Some("outer_left".to_string()),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(v) = next {
                out = data.blocks.with_property(out, key, &v);
            }
        }
        // 侧面连接属性（fence/wall/redstone）旋转后需要整体换槽。
        let side_keys = ["north", "south", "east", "west"];
        let has_side = side_keys
            .iter()
            .any(|k| props.iter().any(|(pk, _)| pk == k));
        if has_side {
            let vals: Vec<(String, String)> = props
                .iter()
                .filter(|(k, _)| side_keys.contains(&k.as_str()))
                .map(|(k, v)| {
                    (
                        self.rotate_dir(Direction::from_name(k)).name().to_string(),
                        v.clone(),
                    )
                })
                .collect();
            let mut combined: Vec<(String, String)> = props
                .iter()
                .filter(|(k, _)| !side_keys.contains(&k.as_str()) && *k != "facing")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if let Some((_, fv)) = props.iter().find(|(k, _)| k == "facing") {
                combined.push(("facing".to_string(), fv.clone()));
            }
            for (k, v) in vals {
                combined.push((k, v));
            }
            let pairs: Vec<(&str, &str)> = combined
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            if let Some(id) = data.blocks.state(name, &pairs) {
                out = id;
            }
        }
        out
    }
}

/// 结构模板的投影模式（`StructureTemplatePool$Projection`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Projection {
    #[default]
    Rigid,
    TerrainMatching,
}

impl Projection {
    pub fn from_name(s: &str) -> Self {
        match s {
            "terrain_matching" | "TERRAIN_MATCHING" => Projection::TerrainMatching,
            _ => Projection::Rigid,
        }
    }
}

/// 高度图类型（复用 `LevelView::get_height` 的 `HeightmapType`）。
pub use crate::decoration::level_view::HeightmapType as HeightmapKind;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub fn offset(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    pub fn relative(self, dir: Direction) -> Self {
        self.offset(dir.step_x(), dir.step_y(), dir.step_z())
    }

    pub fn subtract(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

/// 闭区间包围盒（`BoundingBox`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BoundingBox {
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub max_z: i32,
}

impl BoundingBox {
    pub fn from_pos_size(pos: BlockPos, size: [i32; 3]) -> Self {
        Self {
            min_x: pos.x,
            min_y: pos.y,
            min_z: pos.z,
            max_x: pos.x + size[0].saturating_sub(1),
            max_y: pos.y + size[1].saturating_sub(1),
            max_z: pos.z + size[2].saturating_sub(1),
        }
    }

    pub fn moved(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self {
            min_x: self.min_x + dx,
            min_y: self.min_y + dy,
            min_z: self.min_z + dz,
            max_x: self.max_x + dx,
            max_y: self.max_y + dy,
            max_z: self.max_z + dz,
        }
    }

    pub fn contains(self, p: BlockPos) -> bool {
        p.x >= self.min_x
            && p.x <= self.max_x
            && p.y >= self.min_y
            && p.y <= self.max_y
            && p.z >= self.min_z
            && p.z <= self.max_z
    }

    pub fn intersects(self, other: Self) -> bool {
        self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
            && self.min_z <= other.max_z
            && self.max_z >= other.min_z
    }

    pub fn inflate(self, amount: i32) -> Self {
        Self {
            min_x: self.min_x - amount,
            min_y: self.min_y - amount,
            min_z: self.min_z - amount,
            max_x: self.max_x + amount,
            max_y: self.max_y + amount,
            max_z: self.max_z + amount,
        }
    }

    pub fn center_xz(self) -> (i32, i32) {
        ((self.min_x + self.max_x) / 2, (self.min_z + self.max_z) / 2)
    }

    pub fn y_span(self) -> i32 {
        self.max_y - self.min_y + 1
    }
}

/// `JigsawBlockEntity$JointType`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joint {
    Aligned,
    Rollable,
}

impl Joint {
    pub fn from_name(s: &str) -> Self {
        if s == "rollable" || s == "ROLLABLE" {
            Joint::Rollable
        } else {
            Joint::Aligned
        }
    }

    /// `StructureTemplate.getDefaultJointType`。
    pub fn default_for(front: Direction) -> Self {
        if front.is_horizontal() {
            Joint::Aligned
        } else {
            Joint::Rollable
        }
    }
}

/// 模板中一个拼图（jigsaw）方块的信息。
#[derive(Debug, Clone)]
pub struct JigsawInfo {
    pub pos: BlockPos,
    pub name: String,
    pub target: String,
    pub pool: String,
    pub final_state: Option<u32>,
    pub joint: Joint,
    pub placement_priority: i32,
    pub selection_priority: i32,
    pub front: Direction,
    pub top: Direction,
}

impl JigsawInfo {
    /// `JigsawBlock.canAttach`：方向相反、rollable 允许顶向不同、
    /// 且父节点的 target 与子节点的 name 匹配（子节点 name 为空时任意匹配）。
    pub fn can_attach(&self, child: &JigsawInfo) -> bool {
        if self.front.get_opposite() != child.front {
            return false;
        }
        if self.joint != Joint::Rollable && self.top != child.top {
            return false;
        }
        child.name.is_empty() || self.target == child.name
    }
}

/// 从 `orientation` 属性解析 `FrontAndTop`（front, top）。
pub fn orientation_facing(orientation: &str) -> (Direction, Direction) {
    let mut it = orientation.split('_');
    let front = Direction::from_name(it.next().unwrap_or("north"));
    let top = Direction::from_name(it.next().unwrap_or("up"));
    (front, top)
}

/// 液体处理策略（`LiquidSettings`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiquidSettings {
    #[default]
    ApplyWaterlogging,
    IgnoreWaterlogging,
}

impl LiquidSettings {
    pub fn from_name(s: &str) -> Self {
        match s {
            "ignore_waterlogging" | "IGNORE_WATERLOGGING" => LiquidSettings::IgnoreWaterlogging,
            _ => LiquidSettings::ApplyWaterlogging,
        }
    }
}

/// 生成步骤（`GenerationStep.Decoration` 26.4.1 顺序）。
pub const DECORATION_STEPS: &[&str] = &[
    "raw_generation",
    "lakes",
    "local_modifications",
    "underground_structures",
    "surface_structures",
    "strongholds",
    "underground_ores",
    "underground_decoration",
    "fluid_springs",
    "vegetal_decoration",
    "top_layer_modification",
];

pub fn step_index(name: &str) -> i32 {
    let s = name.rsplit(':').next().unwrap_or(name);
    DECORATION_STEPS
        .iter()
        .position(|&v| v == s)
        .unwrap_or(DECORATION_STEPS.len() - 1) as i32
}
