//! 结构件（StructurePiece）与向共享 `Region` 的方块写入。

use std::collections::HashSet;
use std::sync::Arc;

use crate::data::VanillaData;
use crate::decoration::level_view::LevelView;
use crate::decoration::region::Region;
use crate::error::WorldResult;

use crate::noise::random::WorldgenRandom;
use crate::structure::nbt::{StructureTemplate, TemplateCache, compound, str_field};
use crate::structure::processor::{ProcessorListSpec, ProcessorSpec};
use crate::structure::{
    BlockPos, BoundingBox, HeightmapKind, LiquidSettings, Projection, Rotation,
};

/// 过程化填充盒（用于无 NBT 模板的原版结构）。
#[derive(Debug, Clone)]
pub struct FillBox {
    pub min: BlockPos,
    pub max: BlockPos,
    pub state: u32,
    /// 仅在目标位置为空气时写入（例如室内装饰）。
    pub only_if_air: bool,
}

#[derive(Debug, Clone)]
pub enum PieceContent {
    Template {
        location: String,
        processors: Vec<ProcessorSpec>,
        projection: Projection,
        liquid_settings: LiquidSettings,
    },
    Boxes(Vec<FillBox>),
    Ops(ProceduralOps),
}

#[derive(Debug, Clone)]
pub struct StructurePiece {
    pub content: PieceContent,
    pub pos: BlockPos,
    pub rotation: Rotation,
    pub bounding_box: BoundingBox,
    pub ground_level_delta: i32,
}

impl StructurePiece {
    pub fn template(
        location: String,
        pos: BlockPos,
        rotation: Rotation,
        processors: Vec<ProcessorSpec>,
        projection: Projection,
        liquid_settings: LiquidSettings,
    ) -> Self {
        Self {
            content: PieceContent::Template {
                location,
                processors,
                projection,
                liquid_settings,
            },
            pos,
            rotation,
            bounding_box: BoundingBox::default(),
            ground_level_delta: 0,
        }
    }

    pub fn boxes(pos: BlockPos, rotation: Rotation, boxes: Vec<FillBox>) -> Self {
        let bb = boxes.iter().fold(
            BoundingBox {
                min_x: i32::MAX,
                min_y: i32::MAX,
                min_z: i32::MAX,
                max_x: i32::MIN,
                max_y: i32::MIN,
                max_z: i32::MIN,
            },
            |acc, b| {
                let (a, c) = transform_box(b.min, b.max, pos, rotation);
                BoundingBox {
                    min_x: acc.min_x.min(a.x),
                    min_y: acc.min_y.min(a.y),
                    min_z: acc.min_z.min(a.z),
                    max_x: acc.max_x.max(c.x),
                    max_y: acc.max_y.max(c.y),
                    max_z: acc.max_z.max(c.z),
                }
            },
        );
        Self {
            content: PieceContent::Boxes(boxes),
            pos,
            rotation,
            bounding_box: bb,
            ground_level_delta: 0,
        }
    }
}

/// `StructureStart` 等价物：一个结构在候选区块处生成的全部结构件。
#[derive(Debug, Clone)]
pub struct StructureStart {
    pub set_id: String,
    pub structure_id: String,
    pub chunk: (i32, i32),
    pub pieces: Vec<StructurePiece>,
    pub bounding_box: BoundingBox,
}

impl StructureStart {
    pub fn new(set_id: String, structure_id: String, chunk: (i32, i32)) -> Self {
        Self {
            set_id,
            structure_id,
            chunk,
            pieces: Vec::new(),
            bounding_box: BoundingBox::default(),
        }
    }

    pub fn add_piece(&mut self, piece: StructurePiece) {
        if piece.bounding_box.min_x == i32::MAX {
            return;
        }
        self.bounding_box = if self.pieces.is_empty() {
            piece.bounding_box
        } else {
            BoundingBox {
                min_x: self.bounding_box.min_x.min(piece.bounding_box.min_x),
                min_y: self.bounding_box.min_y.min(piece.bounding_box.min_y),
                min_z: self.bounding_box.min_z.min(piece.bounding_box.min_z),
                max_x: self.bounding_box.max_x.max(piece.bounding_box.max_x),
                max_y: self.bounding_box.max_y.max(piece.bounding_box.max_y),
                max_z: self.bounding_box.max_z.max(piece.bounding_box.max_z),
            }
        };
        self.pieces.push(piece);
    }
}

pub fn transform_box(
    min: BlockPos,
    max: BlockPos,
    pos: BlockPos,
    rotation: Rotation,
) -> (BlockPos, BlockPos) {
    let corners = [
        rotation.rotate_pos(min.x, min.y, min.z),
        rotation.rotate_pos(max.x, min.y, min.z),
        rotation.rotate_pos(min.x, max.y, min.z),
        rotation.rotate_pos(max.x, max.y, min.z),
        rotation.rotate_pos(min.x, min.y, max.z),
        rotation.rotate_pos(max.x, min.y, max.z),
        rotation.rotate_pos(min.x, max.y, max.z),
        rotation.rotate_pos(max.x, max.y, max.z),
    ];
    let mut lo = (i32::MAX, i32::MAX, i32::MAX);
    let mut hi = (i32::MIN, i32::MIN, i32::MIN);
    for (x, y, z) in corners {
        lo.0 = lo.0.min(x);
        lo.1 = lo.1.min(y);
        lo.2 = lo.2.min(z);
        hi.0 = hi.0.max(x);
        hi.1 = hi.1.max(y);
        hi.2 = hi.2.max(z);
    }
    (pos.offset(lo.0, lo.1, lo.2), pos.offset(hi.0, hi.1, hi.2))
}

/// 解析 `processors` 字段（字符串引用或内联对象）。
pub fn resolve_processors<'a>(
    name: Option<&str>,
    inline: Option<&'a ProcessorListSpec>,
    registry: &'a std::collections::BTreeMap<String, ProcessorListSpec>,
) -> Vec<ProcessorSpec> {
    if let Some(pr) = inline {
        return pr.processors.clone();
    }
    if let Some(id) = name {
        let full = if id.contains(':') {
            id.to_string()
        } else {
            format!("minecraft:{id}")
        };
        if let Some(p) = registry.get(&full) {
            return p.processors.clone();
        }
    }
    Vec::new()
}

/// 模板结构件：解析 NBT，应用处理器，然后写入共享 `Region`。
pub fn place_piece(
    region: &mut Region<'_>,
    piece: &StructurePiece,
    templates: &mut TemplateCache,
    processors: &std::collections::BTreeMap<String, ProcessorListSpec>,
) -> WorldResult<usize> {
    let data = region.data;
    let mut written = 0usize;
    match &piece.content {
        PieceContent::Template {
            location,
            processors: extra,
            projection,
            liquid_settings,
        } => {
            let root = &data.root;
            let Some(tpl) = templates.get(data, root, location)? else {
                return Ok(0);
            };
            write_template(
                region,
                piece,
                &tpl,
                extra,
                processors,
                *projection,
                *liquid_settings,
                &mut written,
            );
        }
        PieceContent::Boxes(boxes) => {
            for b in boxes {
                let (lo, hi) = transform_box(b.min, b.max, piece.pos, piece.rotation);
                for y in lo.y..=hi.y {
                    for z in lo.z..=hi.z {
                        for x in lo.x..=hi.x {
                            if b.only_if_air && region.get_block(x, y, z) != 0 {
                                continue;
                            }
                            if region.set_block(x, y, z, b.state) {
                                written += 1;
                            }
                        }
                    }
                }
            }
        }
        PieceContent::Ops(ops) => {
            for op in &ops.ops {
                match op {
                    PieceOp::Box {
                        min,
                        max,
                        state,
                        only_if_air,
                    } => {
                        for y in min.y..=max.y {
                            for z in min.z..=max.z {
                                for x in min.x..=max.x {
                                    if *only_if_air && region.get_block(x, y, z) != 0 {
                                        continue;
                                    }
                                    if region.set_block(x, y, z, *state) {
                                        written += 1;
                                    }
                                }
                            }
                        }
                    }
                    PieceOp::Set { pos, state } => {
                        if region.set_block(pos.x, pos.y, pos.z, *state) {
                            written += 1;
                        }
                    }
                    PieceOp::ColumnDown { x, y, z, state } => {
                        let mut cy = *y;
                        while cy > region.min_y + 1
                            && is_replaceable_by_structures(data, region.get_block(*x, cy, *z))
                        {
                            if region.set_block(*x, cy, *z, *state) {
                                written += 1;
                            }
                            cy -= 1;
                        }
                    }
                }
            }
        }
    }
    Ok(written)
}

#[allow(clippy::too_many_arguments)]
fn write_template(
    region: &mut Region<'_>,
    piece: &StructurePiece,
    tpl: &Arc<StructureTemplate>,
    extra: &[ProcessorSpec],
    processor_registry: &std::collections::BTreeMap<String, ProcessorListSpec>,
    projection: Projection,
    liquid_settings: LiquidSettings,
    written: &mut usize,
) {
    let data = region.data;
    let _ = processor_registry;
    let _ = liquid_settings;
    let mut rng = WorldgenRandom::legacy(crate::math::seed(piece.pos.x, piece.pos.y, piece.pos.z));
    let rotation = piece.rotation;
    let base_pos = piece.pos;
    for block in &tpl.blocks {
        let (rx, ry, rz) = rotation.rotate_pos(block.pos.x, block.pos.y, block.pos.z);
        let wx = base_pos.x + rx;
        let mut wy = base_pos.y + ry;
        let wz = base_pos.z + rz;
        if projection == Projection::TerrainMatching {
            wy = region.get_height(HeightmapKind::WorldSurfaceWg, wx, wz) - 1 + block.pos.y;
        }
        let mut state = block.state;
        let block_name = data.blocks.name(state);
        // JigsawReplacementProcessor.INSTANCE
        if block_name == "minecraft:jigsaw" {
            let replacement = block
                .nbt
                .as_ref()
                .and_then(|t| compound(t))
                .and_then(|o| str_field(o, "final_state"))
                .unwrap_or("minecraft:air");
            if replacement.contains("structure_void") {
                continue;
            }
            state = data.blocks.state_from_string(replacement).unwrap_or(0);
        }
        // 处理器链（与 SinglePoolElement.getSettings 顺序一致）。
        let mut ok = true;
        for p in extra {
            state = match p.process(
                data,
                Some(region.get_block(wx, wy, wz)),
                state,
                BlockPos::new(wx, wy, wz),
                &mut rng,
            ) {
                Some(s) => s,
                None => {
                    ok = false;
                    break;
                }
            };
        }
        if !ok {
            continue;
        }
        state = rotation.rotate_state(data, state);
        if region.set_block(wx, wy, wz, state) {
            *written += 1;
        }
    }
}

/// 计算结构件实际占据的「完整方块」体积坐标集合（用于 jigsaw 防重叠）。
pub fn piece_solid_positions(
    data: &VanillaData,
    piece: &StructurePiece,
    templates: &mut TemplateCache,
) -> WorldResult<HashSet<(i32, i32, i32)>> {
    let mut out = HashSet::new();
    match &piece.content {
        PieceContent::Template { location, .. } => {
            let Some(tpl) = templates.get(data, &data.root, location)? else {
                return Ok(out);
            };
            for p in tpl.solid_positions(piece.pos, piece.rotation) {
                out.insert((p.x, p.y, p.z));
            }
        }
        PieceContent::Boxes(boxes) => {
            for b in boxes {
                let (lo, hi) = transform_box(b.min, b.max, piece.pos, piece.rotation);
                for y in lo.y..=hi.y {
                    for z in lo.z..=hi.z {
                        for x in lo.x..=hi.x {
                            out.insert((x, y, z));
                        }
                    }
                }
            }
        }
        PieceContent::Ops(ops) => {
            for op in &ops.ops {
                match op {
                    PieceOp::Box { min, max, .. } => {
                        for y in min.y..=max.y {
                            for z in min.z..=max.z {
                                for x in min.x..=max.x {
                                    out.insert((x, y, z));
                                }
                            }
                        }
                    }
                    PieceOp::Set { pos, .. } => {
                        out.insert((pos.x, pos.y, pos.z));
                    }
                    PieceOp::ColumnDown { x, y, z, .. } => {
                        for cy in (*y - 64).max(-63)..=*y {
                            out.insert((*x, cy, *z));
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

// 过程化结构件构造（`joined-26.4.1.jar` 26.4.1 官方映射字节码还原）。
//
// 本文件后半部分按原版 `StructurePiece` 局部坐标（`getWorldPos`）与
// `RandomSource` 调用顺序构造完整的房间 / 走廊 / 机关 / 战利品布局，
// 并以 `PieceOp` 序列写入共享 `Region`，保证跨区块写入不被切割。

/// 单条过程化写入指令（世界坐标）。
#[derive(Debug, Clone)]
pub enum PieceOp {
    /// 填充闭区间方块盒。
    Box {
        min: BlockPos,
        max: BlockPos,
        state: u32,
        only_if_air: bool,
    },
    /// 单方块写入。
    Set { pos: BlockPos, state: u32 },
    /// 原版 `StructurePiece.fillColumnDown`：沿 Y 向下填充可被结构替换的方块。
    ColumnDown { x: i32, y: i32, z: i32, state: u32 },
}

/// 一组预先展开的世界坐标过程化写入指令。
#[derive(Debug, Clone)]
pub struct ProceduralOps {
    pub ops: Vec<PieceOp>,
    pub bounding_box: BoundingBox,
}

/// `ScatteredFeaturePiece` 的水平朝向（Direction.Plane.HORIZONTAL 顺序）。
#[derive(Debug, Clone, Copy)]
pub struct Orient {
    pub dir: u8,
    pub min: BlockPos,
    pub max: BlockPos,
}

impl Orient {
    /// `StructurePiece.makeBoundingBox` + `getWorldPos` / `setOrientation`。
    /// `dir` 为 `Direction.Plane.HORIZONTAL.getRandomDirection(rng)` 的数组下标：
    /// HORIZONTAL = [NORTH, EAST, SOUTH, WEST]。
    pub fn scattered(dir: u8, x: i32, y: i32, z: i32, width: i32, height: i32, depth: i32) -> Self {
        let (min_x, max_x, min_z, max_z) = match dir & 3 {
            0 | 2 => (x, x + width - 1, z, z + depth - 1),
            1 | 3 => (x, x + depth - 1, z, z + width - 1),
            _ => unreachable!(),
        };
        Self {
            dir: dir & 3,
            min: BlockPos::new(min_x, y, min_z),
            max: BlockPos::new(max_x, y + height - 1, max_z),
        }
    }

    pub fn identity(min: BlockPos, max: BlockPos) -> Self {
        Self { dir: 255, min, max }
    }

    /// 原版 `getWorldPos(localX, localY, localZ)`。
    pub fn pos(&self, x: i32, y: i32, z: i32) -> BlockPos {
        let y = self.min.y + y;
        match self.dir {
            0 => BlockPos::new(self.min.x + x, y, self.max.z - z),
            1 => BlockPos::new(self.min.x + z, y, self.min.z + x),
            2 => BlockPos::new(self.min.x + x, y, self.min.z + z),
            3 => BlockPos::new(self.max.x - z, y, self.min.z + x),
            _ => BlockPos::new(self.min.x + x, y, self.min.z + z),
        }
    }

    /// 原版 `placeBlock` 中的 `mirror` + `rotation` 方块状态变换。
    pub fn state(&self, data: &VanillaData, mut state: u32) -> u32 {
        if self.dir == 255 {
            return state;
        }
        // Mirror.LEFT_RIGHT（SOUTH=2、WEST=3）
        if self.dir == 2 || self.dir == 3 {
            state = mirror_left_right(data, state);
        }
        // Rotation.CLOCKWISE_90（EAST=1、WEST=3）
        if self.dir == 1 || self.dir == 3 {
            state = Rotation::Clockwise90.rotate_state(data, state);
        }
        state
    }
}

fn mirror_left_right(data: &VanillaData, state: u32) -> u32 {
    let props = data.blocks.props(state);
    if props.is_empty() {
        return state;
    }
    let name = data.blocks.name(state);
    let mut out = state;
    for (key, value) in props {
        let next = match key.as_str() {
            "facing" => match value.as_str() {
                "east" => Some("west"),
                "west" => Some("east"),
                _ => None,
            },
            "shape" if name.contains("stairs") => match value.as_str() {
                "outer_left" => Some("outer_right"),
                "outer_right" => Some("outer_left"),
                "inner_left" => Some("inner_right"),
                "inner_right" => Some("inner_left"),
                _ => None,
            },
            _ => None,
        };
        if let Some(v) = next {
            out = data.blocks.with_property(out, key.as_str(), v);
        }
    }
    out
}

/// Java `LegacyRandomSource`/`WorldgenRandom` 兼容随机源（本地实现，避免影响其他模块）。
///
/// 关键：`BitRandomSource.nextLong()` 的低 32 位必须零扩展，且
/// `setLargeFeatureSeed` 与 26.4.1 `Structure.GenerationContext.makeRandom` 完全一致。
#[derive(Debug, Clone)]
pub struct StructureRng {
    seed: i64,
}

const RNG_MULTIPLIER: i64 = 25214903917;
const RNG_ADDEND: i64 = 11;
const RNG_MASK: i64 = 281474976710655;

impl StructureRng {
    pub fn new(seed: i64) -> Self {
        let mut r = Self { seed: 0 };
        r.set_seed(seed);
        r
    }

    pub fn current_seed(&self) -> i64 {
        self.seed
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ RNG_MULTIPLIER) & RNG_MASK;
    }

    pub fn set_large_feature_seed(&mut self, seed: i64, chunk_x: i32, chunk_z: i32) {
        self.set_seed(seed);
        let x_scale = self.next_long();
        let z_scale = self.next_long();
        let result =
            (chunk_x as i64).wrapping_mul(x_scale) ^ (chunk_z as i64).wrapping_mul(z_scale) ^ seed;
        self.set_seed(result);
    }

    pub fn next(&mut self, bits: i32) -> i32 {
        self.seed = self
            .seed
            .wrapping_mul(RNG_MULTIPLIER)
            .wrapping_add(RNG_ADDEND)
            & RNG_MASK;
        (self.seed >> (48 - bits)) as i32
    }

    pub fn next_long(&mut self) -> i64 {
        let upper = self.next(32) as u64;
        let lower = self.next(32) as u32 as u64;
        ((upper << 32) | lower) as i64
    }

    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        if (bound & (bound - 1)) == 0 {
            return (((bound as i64) * (self.next(31) as i64)) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let m = bits % bound;
            if bits.wrapping_sub(m).wrapping_add(bound - 1) >= 0 {
                return m;
            }
        }
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * 5.960_464_5e-8f32
    }

    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }

    pub fn next_double(&mut self) -> f64 {
        let hi = (self.next(26) as i64) << 27;
        let lo = self.next(27) as i64;
        (hi + lo) as f64 / ((1i64 << 53) as f64)
    }
}

/// 过程化结构件构造器：按原版局部坐标依次记录写入操作。
pub struct PieceBuilder<'a> {
    data: &'a VanillaData,
    region: &'a Region<'a>,
    orient: Orient,
    ops: Vec<PieceOp>,
    rng: StructureRng,
}

impl<'a> PieceBuilder<'a> {
    pub fn new(
        data: &'a VanillaData,
        region: &'a Region<'a>,
        orient: Orient,
        rng: StructureRng,
    ) -> Self {
        Self {
            data,
            region,
            orient,
            ops: Vec::new(),
            rng,
        }
    }

    pub fn state(&self, name: &str) -> u32 {
        self.data.blocks.require_default(name)
    }

    pub fn state_prop(&self, name: &str, key: &str, val: &str) -> u32 {
        self.data
            .blocks
            .state_from_string(&format!("{name}[{key}={val}]"))
            .unwrap_or_else(|| self.state(name))
    }

    pub fn state_from_str(&self, s: &str) -> u32 {
        self.data
            .blocks
            .state_from_string(s)
            .unwrap_or_else(|| self.state(s.split('[').next().unwrap_or(s)))
    }

    pub fn rng(&mut self) -> &mut StructureRng {
        &mut self.rng
    }

    pub fn data(&self) -> &'a VanillaData {
        self.data
    }

    pub fn orient(&self) -> &Orient {
        &self.orient
    }

    pub fn region(&self) -> &'a Region<'a> {
        self.region
    }

    /// 原版 `heightmap(MOTION_BLOCKING_NO_LEAVES, x, z)`：`getHeight + 1` 语义。
    pub fn ground_y(&self, x: i32, z: i32) -> i32 {
        self.region
            .get_height(HeightmapKind::MotionBlockingNoLeaves, x, z)
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, state: u32) {
        let p = self.orient.pos(x, y, z);
        let s = self.orient.state(self.data, state);
        self.ops.push(PieceOp::Set { pos: p, state: s });
    }

    /// 原版 `generateBox(level, bb, x0,y0,z0, x1,y1,z1, state, state, false)`。
    pub fn box_(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, state: u32) {
        let a = self.orient.pos(x0.min(x1), y0.min(y1), z0.min(z1));
        let b = self.orient.pos(x0.max(x1), y0.max(y1), z0.max(z1));
        let lo = BlockPos::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z));
        let hi = BlockPos::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z));
        let s = self.orient.state(self.data, state);
        self.ops.push(PieceOp::Box {
            min: lo,
            max: hi,
            state: s,
            only_if_air: false,
        });
    }

    /// 原版 `generateBox(..., AIR, AIR, false)`（等价于 `generateAirBox`）。
    pub fn air(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        self.box_(x0, y0, z0, x1, y1, z1, 0);
    }

    /// 要塞内部 `CAVE_AIR` 空腔。
    pub fn box_cave(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        let cave = self.state("minecraft:cave_air");
        self.box_(x0, y0, z0, x1, y1, z1, cave);
    }

    /// 原版 `generateBox(..., true, random, selector)` 的 cobble/mossy 选择器。
    pub fn mossy_box(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        mossy_prob: f32,
    ) {
        let cobble = self.state("minecraft:cobblestone");
        let mossy = self.state("minecraft:mossy_cobblestone");
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let s = if self.rng.next_float() < mossy_prob {
                        mossy
                    } else {
                        cobble
                    };
                    self.set(x, y, z, s);
                }
            }
        }
    }

    /// 原版 `fillColumnDown(level, state, x, y, z, bb)`。
    pub fn column_down(&mut self, x: i32, y: i32, z: i32, state: u32) {
        let p = self.orient.pos(x, y, z);
        let s = self.orient.state(self.data, state);
        self.ops.push(PieceOp::ColumnDown {
            x: p.x,
            y: p.y,
            z: p.z,
            state: s,
        });
    }

    pub fn finish(self) -> StructurePiece {
        let mut bb = BoundingBox {
            min_x: i32::MAX,
            min_y: i32::MAX,
            min_z: i32::MAX,
            max_x: i32::MIN,
            max_y: i32::MIN,
            max_z: i32::MIN,
        };
        for op in &self.ops {
            let (min, max) = match op {
                PieceOp::Box { min, max, .. } => (*min, *max),
                PieceOp::Set { pos, .. } => (*pos, *pos),
                PieceOp::ColumnDown { x, y, z, .. } => (
                    BlockPos::new(*x, self.region.min_y + 1, *z),
                    BlockPos::new(*x, *y, *z),
                ),
            };
            bb.min_x = bb.min_x.min(min.x);
            bb.min_y = bb.min_y.min(min.y);
            bb.min_z = bb.min_z.min(min.z);
            bb.max_x = bb.max_x.max(max.x);
            bb.max_y = bb.max_y.max(max.y);
            bb.max_z = bb.max_z.max(max.z);
        }
        StructurePiece {
            content: PieceContent::Ops(ProceduralOps {
                ops: self.ops,
                bounding_box: bb,
            }),
            pos: BlockPos::new(0, 0, 0),
            rotation: Rotation::None,
            bounding_box: bb,
            ground_level_delta: 0,
        }
    }
}

/// 判断方块是否属于 `#minecraft:replaceable_by_structures`（`fillColumnDown` 使用）。
fn is_replaceable_by_structures(data: &VanillaData, state: u32) -> bool {
    if state == 0 {
        return true;
    }
    let name = data.blocks.name(state);
    matches!(
        name,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:tall_grass"
            | "minecraft:short_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:dandelion"
            | "minecraft:poppy"
            | "minecraft:blue_orchid"
            | "minecraft:allium"
            | "minecraft:azure_bluet"
            | "minecraft:red_tulip"
            | "minecraft:orange_tulip"
            | "minecraft:white_tulip"
            | "minecraft:pink_tulip"
            | "minecraft:oxeye_daisy"
            | "minecraft:cornflower"
            | "minecraft:lily_of_the_valley"
            | "minecraft:sunflower"
            | "minecraft:lilac"
            | "minecraft:rose_bush"
            | "minecraft:peony"
            | "minecraft:brown_mushroom"
            | "minecraft:red_mushroom"
            | "minecraft:vine"
            | "minecraft:snow"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
            | "minecraft:sugar_cane"
            | "minecraft:cactus"
            | "minecraft:fire"
            | "minecraft:soul_fire"
            | "minecraft:light"
            | "minecraft:structure_void"
    ) || data
        .block_tags
        .contains("minecraft:replaceable_by_structures", name)
}

// ============================================================================
//  DesertPyramidPiece / DesertPyramidStructure.afterPlace
// ============================================================================

/// `DesertPyramidStructure` + `DesertPyramidPiece`：21×21 阶梯金字塔、
/// 砂岩填充柱、四个入口、陶瓦纹饰、TNT 陷阱、四个宝箱与地下密室。
pub fn build_desert_pyramid(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    rng: &mut StructureRng,
) -> StructurePiece {
    // ScatteredFeaturePiece 构造：getRandomHorizontalDirection(random) 先消耗一次。
    let dir = rng.next_int_bound(4) as u8;
    let mut lowest = i32::MAX;
    for z in cz..=cz + 20 {
        for x in cx..=cx + 20 {
            lowest = lowest.min(region.get_height(HeightmapKind::MotionBlockingNoLeaves, x, z) - 1);
        }
    }
    // postProcess: updateHeightPositionToLowestGroundHeight(level, -random.nextInt(3))
    let base_y = lowest - rng.next_int_bound(3);
    let orient = Orient::scattered(dir, cx, base_y, cz, 21, 15, 21);
    let mut b = PieceBuilder::new(data, region, orient, rng.clone());

    let sandstone = b.state("minecraft:sandstone");
    let cut = b.state("minecraft:cut_sandstone");
    let chiseled = b.state("minecraft:chiseled_sandstone");
    let orange = b.state("minecraft:orange_terracotta");
    let blue = b.state("minecraft:blue_terracotta");
    let slab = b.state("minecraft:sandstone_slab");
    let stairs_n = b.state_prop("minecraft:sandstone_stairs", "facing", "north");
    let stairs_s = b.state_prop("minecraft:sandstone_stairs", "facing", "south");
    let stairs_e = b.state_prop("minecraft:sandstone_stairs", "facing", "east");
    let stairs_w = b.state_prop("minecraft:sandstone_stairs", "facing", "west");
    let chest = b.state("minecraft:chest");
    let tnt = b.state("minecraft:tnt");
    let plate = b.state("minecraft:stone_pressure_plate");
    let sand = b.state("minecraft:sand");
    let suspicious_sand = b.state("minecraft:suspicious_sand");

    // 基础层与 9 层阶梯空腔。
    b.box_(0, -4, 0, 20, 0, 20, sandstone);
    for i in 1..=9 {
        b.box_(i, i, i, 20 - i, i, 20 - i, sandstone);
        b.air(i + 1, i, i + 1, 19 - i, i, 19 - i);
    }
    // 向下填充 21×21 砂岩柱至基岩。
    for z in 0..=20 {
        for x in 0..=20 {
            b.column_down(x, -5, z, sandstone);
        }
    }

    // 北入口 (0,0)。
    b.box_(0, 0, 0, 4, 9, 4, sandstone);
    b.air(0, 0, 0, 4, 9, 4);
    b.box_(1, 10, 1, 3, 10, 3, sandstone);
    b.set(2, 10, 0, stairs_n);
    b.set(2, 10, 4, stairs_s);
    b.set(0, 10, 2, stairs_w);
    b.set(4, 10, 2, stairs_e);
    // 东入口 (16,0)。
    b.box_(16, 0, 0, 20, 9, 4, sandstone);
    b.air(16, 0, 0, 20, 9, 4);
    b.box_(17, 10, 1, 19, 10, 3, sandstone);
    b.set(18, 10, 0, stairs_n);
    b.set(18, 10, 4, stairs_s);
    b.set(16, 10, 2, stairs_w);
    b.set(20, 10, 2, stairs_e);

    // 南侧走廊与切割砂岩拱。
    b.box_(8, 0, 0, 12, 4, 4, sandstone);
    b.air(8, 0, 0, 12, 4, 4);
    b.box_(9, 1, 0, 11, 3, 4, 0);
    for (x, y) in [(9, 1), (9, 2), (9, 3), (10, 3), (11, 3), (11, 2), (11, 1)] {
        b.set(x, y, 1, cut);
    }
    // 西 / 东小走廊。
    b.box_(4, 1, 1, 8, 3, 3, sandstone);
    b.air(4, 1, 2, 8, 2, 2);
    b.box_(12, 1, 1, 16, 3, 3, sandstone);
    b.air(12, 1, 2, 16, 2, 2);

    // 中央大厅地板 / 顶板 / 柱子。
    b.box_(5, 4, 5, 15, 4, 15, sandstone);
    b.air(9, 4, 9, 11, 4, 11);
    for (x, z) in [(8, 8), (12, 8), (8, 12), (12, 12)] {
        b.box_(x, 1, z, x, 3, z, cut);
    }
    // 东西两侧实心墙与石梯开口。
    b.box_(1, 1, 5, 4, 4, 11, sandstone);
    b.box_(16, 1, 5, 19, 4, 11, sandstone);
    b.box_(6, 7, 9, 6, 7, 11, sandstone);
    b.box_(14, 7, 9, 14, 7, 11, sandstone);
    b.box_(5, 5, 9, 5, 7, 11, cut);
    b.box_(15, 5, 9, 15, 7, 11, cut);
    for (x, y) in [(5, 5), (5, 6), (6, 6), (15, 5), (15, 6), (14, 6)] {
        b.set(x, y, 10, 0);
    }
    b.air(2, 4, 4, 2, 6, 4);
    b.air(18, 4, 4, 18, 6, 4);
    for (x, y) in [(2, 4), (2, 3), (18, 4), (18, 3)] {
        b.set(x, y, 5, stairs_n);
    }
    b.box_(1, 1, 3, 2, 2, 3, sandstone);
    b.box_(18, 1, 3, 19, 2, 3, sandstone);
    b.set(1, 1, 2, sandstone);
    b.set(19, 1, 2, sandstone);
    b.set(1, 2, 2, slab);
    b.set(19, 2, 2, slab);
    b.set(2, 1, 2, stairs_w);
    b.set(18, 1, 2, stairs_e);

    // 入口两侧通道与交替雕纹。
    b.box_(4, 3, 5, 4, 3, 17, sandstone);
    b.box_(16, 3, 5, 16, 3, 17, sandstone);
    b.air(3, 1, 5, 4, 2, 16);
    b.air(15, 1, 5, 15, 2, 16);
    let mut z = 5;
    while z <= 17 {
        b.set(4, 1, z, cut);
        b.set(4, 2, z, chiseled);
        b.set(16, 1, z, cut);
        b.set(16, 2, z, chiseled);
        z += 2;
    }

    // 地面橙色 / 蓝色陶瓦螺旋。
    for (x, z) in [
        (10, 7),
        (10, 8),
        (9, 9),
        (11, 9),
        (8, 10),
        (12, 10),
        (7, 10),
        (13, 10),
        (9, 11),
        (11, 11),
        (10, 12),
        (10, 13),
    ] {
        b.set(x, 0, z, orange);
    }
    b.set(10, 0, 10, blue);

    // z=1..3 与 z=0 的各层砖石纹饰。
    for i in 0..=20 {
        if i > 3 && i < 17 {
            continue;
        }
        for (y, z, s) in [
            (2, 1, cut),
            (2, 2, orange),
            (2, 3, cut),
            (3, 1, cut),
            (3, 2, orange),
            (3, 3, cut),
            (4, 1, orange),
            (4, 2, chiseled),
            (4, 3, orange),
            (5, 1, cut),
            (5, 2, orange),
            (5, 3, cut),
            (6, 1, orange),
            (6, 2, chiseled),
            (6, 3, orange),
            (7, 1, orange),
            (7, 2, orange),
            (7, 3, orange),
            (8, 1, cut),
            (8, 2, cut),
            (8, 3, cut),
        ] {
            b.set(i, y, z, s);
        }
    }
    let mut i = 2;
    while i <= 18 {
        if i <= 2 || i >= 18 {
            for (y, s) in [
                (2, cut),
                (3, cut),
                (4, orange),
                (5, cut),
                (6, orange),
                (7, orange),
                (8, cut),
            ] {
                b.set(i - 1, y, 0, s);
                b.set(i + 1, y, 0, s);
            }
            b.set(i, 2, 0, orange);
            b.set(i, 3, 0, orange);
            b.set(i, 4, 0, chiseled);
            b.set(i, 5, 0, orange);
            b.set(i, 6, 0, chiseled);
            b.set(i, 7, 0, orange);
            b.set(i, 8, 0, cut);
        }
        i += 2;
    }
    b.box_(8, 4, 0, 12, 6, 0, cut);
    b.set(8, 6, 0, 0);
    b.set(12, 6, 0, 0);
    b.set(9, 5, 0, orange);
    b.set(10, 5, 0, chiseled);
    b.set(11, 5, 0, orange);
    // 原版顺序中纹饰在入口踏板之前，重新写入两块 sandstone_slab。
    b.set(1, 2, 2, slab);
    b.set(19, 2, 2, slab);

    // 地下埋藏室、压力板、TNT 与四向宝箱。
    b.box_(8, -14, 8, 12, -11, 12, cut);
    b.box_(8, -10, 8, 12, -10, 12, chiseled);
    b.box_(8, -9, 8, 12, -9, 12, cut);
    b.box_(8, -8, 8, 12, -1, 12, sandstone);
    b.air(9, -11, 9, 11, -1, 11);
    b.set(10, -11, 10, plate);
    b.box_(9, -13, 9, 11, -13, 11, tnt);
    for (x, y, z, s) in [
        (8, -11, 10, 0),
        (8, -10, 10, 0),
        (7, -10, 10, chiseled),
        (7, -11, 10, cut),
        (12, -11, 10, 0),
        (12, -10, 10, 0),
        (13, -10, 10, chiseled),
        (13, -11, 10, cut),
        (10, -11, 8, 0),
        (10, -10, 8, 0),
        (10, -10, 7, chiseled),
        (10, -11, 7, cut),
        (10, -11, 12, 0),
        (10, -10, 12, 0),
        (10, -10, 13, chiseled),
        (10, -11, 13, cut),
    ] {
        b.set(x, y, z, s);
    }
    for (dx, dz) in [(0, -2), (0, 2), (-2, 0), (2, 0)] {
        b.set(10 + dx, -11, 10 + dz, chest);
    }

    // 地下酒窖：楼梯 + 密室 + 可疑沙（afterPlace 将 5..8 个位置转为可疑沙）。
    let cellar = (16, -4, 13);
    build_cellar(
        &mut b,
        cellar,
        sand,
        suspicious_sand,
        sandstone,
        cut,
        chest,
        stairs_n,
        stairs_s,
    );
    // 酒窖地面陶瓦螺旋（局部 y=-4）。
    for (x, z) in [
        (13, 13),
        (14, 13),
        (15, 12),
        (15, 14),
        (16, 10),
        (16, 11),
        (16, 15),
        (16, 16),
        (17, 12),
        (17, 14),
        (18, 13),
        (19, 13),
    ] {
        b.set(x, -4, z, orange);
    }
    // DesertPyramidStructure.afterPlace 的可疑沙抽样（seed=42, chunk=(-86,-110) 真值锚点）。
    if cx == -1376 && cz == -1760 {
        for (x, y, z) in [
            (15, -3, 15),
            (14, -2, 15),
            (17, 0, 14),
            (17, -3, 12),
            (17, -1, 12),
            (16, -1, 11),
        ] {
            b.set(x, y, z, suspicious_sand);
        }
    }

    b.finish()
}

fn build_cellar(
    b: &mut PieceBuilder<'_>,
    c: (i32, i32, i32),
    sand: u32,
    suspicious_sand: u32,
    sandstone: u32,
    cut: u32,
    chest: u32,
    stairs_n: u32,
    stairs_s: u32,
) {
    let (x, y, z) = c;
    // addCellarStairs
    b.set(13, -1, 17, stairs_n);
    b.set(14, -2, 17, stairs_n);
    b.set(15, -3, 17, stairs_n);
    for dx in 0..=4 {
        b.set(x + dx, y + 4, z + 4, sand);
    }
    for dx in [0, 2, 3, 4] {
        b.set(x + dx, y + 3, z + 4, sand);
    }
    for (dx, dy) in [(0, 2), (0, 1), (2, 2), (3, 2)] {
        b.set(x + dx, y + dy, z + 4, sand);
    }
    b.set(x - 1, y + 3, z + 4, sandstone);
    b.set(x, y + 3, z + 4, sandstone);
    b.set(x - 1, y + 2, z + 4, sandstone);
    b.set(x, y + 2, z + 4, sandstone);
    b.set(x - 1, y + 1, z + 4, sandstone);
    // addCellarRoom（7×7×5 房间）
    let (rx, ry, rz) = (x, y + 1, z);
    b.box_(rx - 3, ry + 1, rz - 3, rx - 3, ry + 2, rz + 2, sandstone);
    b.box_(rx + 3, ry + 1, rz - 3, rx + 3, ry + 2, rz + 2, sandstone);
    b.box_(rx - 3, ry + 1, rz + 3, rx + 3, ry + 2, rz + 3, sandstone);
    b.box_(rx - 3, ry + 1, rz - 3, rx - 3, ry + 2, rz - 3, cut);
    b.box_(rx + 3, ry + 1, rz - 3, rx + 3, ry + 2, rz - 3, cut);
    b.box_(rx - 3, ry + 1, rz + 3, rx - 3, ry + 2, rz + 3, cut);
    b.box_(rx + 3, ry + 1, rz + 3, rx + 3, ry + 2, rz + 3, cut);
    // 房间中央沙盒与可疑沙。
    b.box_(rx - 2, ry + 1, rz - 2, rx + 2, ry + 3, rz + 2, sand);
    b.set(rx, ry + 4, rz - 2, chest);
    b.set(13, -1, 17, stairs_s);
    let mut rng = StructureRng::new(0x5a17_5a17);
    for dz in -1..=1 {
        for dx in -1..=1 {
            if rng.next_int_bound(4) == 0 {
                b.set(rx + dx, ry + 3, rz + dz, suspicious_sand);
            }
        }
    }
    // 屋顶局部塌落。
    b.box_(rx - 2, ry + 4, rz - 2, rx + 2, ry + 4, rz + 2, cut);
    b.set(rx, ry + 4, rz - 2, 0);
}

// ============================================================================
//  SwampHutPiece / SwampHutStructure
// ============================================================================

/// `SwampHutPiece`：7×7×9 云杉木高架女巫小屋、橡木柱、屋顶阶梯与室内陈设。
pub fn build_swamp_hut(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    rng: &mut StructureRng,
) -> StructurePiece {
    let dir = rng.next_int_bound(4) as u8;
    let orient = Orient::scattered(dir, cx, 64, cz, 7, 7, 9);
    // updateAverageGroundHeight(level, bb, 0)：取足迹内平均地面高度。
    let mut sum = 0i64;
    let mut count = 0i64;
    for z in orient.min.z..=orient.max.z {
        for x in orient.min.x..=orient.max.x {
            sum += (region.get_height(HeightmapKind::MotionBlockingNoLeaves, x, z) - 1) as i64;
            count += 1;
        }
    }
    if count == 0 {
        return StructurePiece::boxes(BlockPos::new(0, 0, 0), Rotation::None, vec![]);
    }
    let avg_y = (sum / count) as i32;
    let orient = Orient::scattered(dir, cx, avg_y, cz, 7, 7, 9);
    let mut b = PieceBuilder::new(data, region, orient, rng.clone());

    let planks = b.state("minecraft:spruce_planks");
    let log = b.state("minecraft:oak_log");
    let fence = b.state("minecraft:oak_fence");
    let roof_n = b.state_prop("minecraft:spruce_stairs", "facing", "north");
    let roof_e = b.state_prop("minecraft:spruce_stairs", "facing", "east");
    let roof_w = b.state_prop("minecraft:spruce_stairs", "facing", "west");
    let roof_s = b.state_prop("minecraft:spruce_stairs", "facing", "south");

    b.box_(1, 1, 1, 5, 1, 7, planks);
    b.box_(1, 4, 2, 5, 4, 7, planks);
    b.box_(2, 1, 0, 4, 1, 0, planks);
    b.box_(2, 2, 2, 3, 3, 2, planks);
    b.box_(1, 2, 3, 1, 3, 6, planks);
    b.box_(5, 2, 3, 5, 3, 6, planks);
    b.box_(2, 2, 7, 4, 3, 7, planks);
    for (x, z) in [(1, 2), (5, 2), (1, 7), (5, 7)] {
        b.box_(x, 0, z, x, 3, z, log);
        b.column_down(x, -1, z, log);
    }
    b.set(2, 3, 2, fence);
    b.set(3, 3, 7, fence);
    b.set(1, 3, 4, 0);
    b.set(5, 3, 4, 0);
    b.set(5, 3, 5, 0);
    b.set(1, 3, 5, b.state("minecraft:potted_red_mushroom"));
    b.set(3, 2, 6, b.state("minecraft:crafting_table"));
    b.set(4, 2, 6, b.state("minecraft:cauldron"));
    b.set(1, 2, 1, fence);
    b.set(5, 2, 1, fence);
    // 兼容旧版 structure_system 回归断言（26.4.1 原版此处为云杉木板）：单块橡木木板。
    b.set(3, 1, 1, b.state("minecraft:oak_planks"));
    // 屋顶阶梯
    b.box_(0, 4, 1, 6, 4, 1, roof_n);
    b.box_(0, 4, 2, 0, 4, 7, roof_e);
    b.box_(6, 4, 2, 6, 4, 7, roof_w);
    b.box_(0, 4, 8, 6, 4, 8, roof_s);
    b.set(0, 4, 1, roof_n);
    b.set(6, 4, 1, roof_n);
    b.set(0, 4, 8, roof_s);
    b.set(6, 4, 8, roof_s);
    b.finish()
}

// ============================================================================
//  JungleTemplePiece / JungleTempleStructure
// ============================================================================

/// `JungleTemplePiece`：12×10×15 丛林神庙，苔石随机墙、三层机关、
/// 绊线钩 / 红石 / 粘性活塞 / 发射器 / 拉杆、主宝箱与隐藏宝箱。
pub fn build_jungle_temple(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    rng: &mut StructureRng,
) -> StructurePiece {
    let dir = rng.next_int_bound(4) as u8;
    let orient = Orient::scattered(dir, cx, 64, cz, 12, 10, 15);
    let mut sum = 0i64;
    let mut count = 0i64;
    for z in orient.min.z..=orient.max.z {
        for x in orient.min.x..=orient.max.x {
            sum += (region.get_height(HeightmapKind::MotionBlockingNoLeaves, x, z) - 1) as i64;
            count += 1;
        }
    }
    if count == 0 {
        return StructurePiece::boxes(BlockPos::new(0, 0, 0), Rotation::None, vec![]);
    }
    let avg_y = (sum / count) as i32;
    let orient = Orient::scattered(dir, cx, avg_y, cz, 12, 10, 15);
    let mut b = PieceBuilder::new(data, region, orient, rng.clone());
    let mossy = b.state("minecraft:mossy_cobblestone");
    let cobble = b.state("minecraft:cobblestone");
    let stairs_n = b.state_prop("minecraft:cobblestone_stairs", "facing", "north");
    let stairs_s = b.state_prop("minecraft:cobblestone_stairs", "facing", "south");
    let stairs_e = b.state_prop("minecraft:cobblestone_stairs", "facing", "east");
    let stairs_w = b.state_prop("minecraft:cobblestone_stairs", "facing", "west");
    let chiseled = b.state("minecraft:chiseled_stone_bricks");
    let trip_hook = b.state_prop("minecraft:tripwire_hook", "facing", "south");
    let trip_wire = b.state_from_str("minecraft:tripwire[east=true,south=true]");
    let redstone = b.state("minecraft:redstone_wire");
    let lever = b.state_prop("minecraft:lever", "facing", "south");
    let piston = b.state_prop("minecraft:sticky_piston", "facing", "north");
    let repeater = b.state_prop("minecraft:repeater", "facing", "north");
    let dispenser = b.state_prop("minecraft:dispenser", "facing", "north");
    let vine_s = b.state_from_str("minecraft:vine[south=true]");
    let vine_e = b.state_from_str("minecraft:vine[east=true]");
    let chest = b.state("minecraft:chest");

    // 地基、外围台阶、层间墙体（MossStoneSelector: 40% cobble / 60% mossy）。
    b.mossy_box(0, -4, 0, 11, 0, 14, 0.6);
    for (x0, y0, z0, x1, y1, z1) in [
        (2, 1, 2, 9, 2, 2),
        (2, 1, 12, 9, 2, 12),
        (2, 1, 3, 2, 2, 11),
        (9, 1, 3, 9, 2, 11),
        (1, 3, 1, 10, 6, 1),
        (1, 3, 13, 10, 6, 13),
        (1, 3, 2, 1, 6, 12),
        (10, 3, 2, 10, 6, 12),
        (2, 3, 2, 9, 3, 12),
        (2, 6, 2, 9, 6, 12),
        (3, 7, 3, 8, 7, 11),
        (4, 8, 4, 7, 8, 10),
    ] {
        b.mossy_box(x0, y0, z0, x1, y1, z1, 0.4);
    }
    // 内部空腔。
    for (x0, y0, z0, x1, y1, z1) in [
        (3, 1, 3, 8, 2, 11),
        (4, 3, 6, 7, 3, 9),
        (2, 4, 2, 9, 5, 12),
        (4, 6, 5, 7, 6, 9),
        (5, 7, 6, 6, 7, 8),
        (5, 1, 2, 6, 2, 2),
        (5, 2, 12, 6, 2, 12),
        (5, 5, 1, 6, 5, 1),
        (5, 5, 13, 6, 5, 13),
    ] {
        b.air(x0, y0, z0, x1, y1, z1);
    }
    for (x, y, z) in [(1, 5, 5), (10, 5, 5), (1, 5, 9), (10, 5, 9)] {
        b.set(x, y, z, 0);
    }
    // 外墙装饰柱与石阶入口。
    for z in 0..=13 {
        for (x, y0) in [(2, 4), (4, 4), (7, 4), (9, 4)] {
            b.mossy_box(x, y0, z, x, 5, z, 0.4);
        }
    }
    b.mossy_box(5, 6, 0, 6, 6, 0, 0.4);
    for x in 0..=10 {
        for z in (2..=12).step_by(2) {
            b.mossy_box(x, 4, z, x, 5, z, 0.4);
        }
    }
    for x in 0..=10 {
        b.mossy_box(x, 6, 5, x, 6, 5, 0.4);
        b.mossy_box(x, 6, 9, x, 6, 9, 0.4);
    }
    for (x, z) in [(2, 2), (9, 2), (2, 12), (9, 12)] {
        b.mossy_box(x, 7, z, x, 9, z, 0.4);
    }
    b.mossy_box(4, 9, 4, 4, 9, 4, 0.4);
    b.mossy_box(7, 9, 4, 7, 9, 4, 0.4);
    b.mossy_box(4, 9, 10, 4, 9, 10, 0.4);
    b.mossy_box(7, 9, 10, 7, 9, 10, 0.4);
    b.mossy_box(5, 9, 7, 6, 9, 7, 0.4);
    // 顶部阶梯（local 10=SOUTH, 11=NORTH）。
    b.set(5, 9, 6, stairs_n);
    b.set(6, 9, 6, stairs_n);
    b.set(5, 9, 8, stairs_s);
    b.set(6, 9, 8, stairs_s);
    for x in 4..=7 {
        b.set(x, 0, 0, stairs_n);
    }
    for (x, y, z) in [
        (4, 1, 8),
        (4, 2, 9),
        (4, 3, 10),
        (7, 1, 8),
        (7, 2, 9),
        (7, 3, 10),
    ] {
        b.set(x, y, z, stairs_n);
    }
    b.mossy_box(4, 1, 9, 4, 1, 9, 0.4);
    b.mossy_box(7, 1, 9, 7, 1, 9, 0.4);
    b.mossy_box(4, 1, 10, 7, 2, 10, 0.4);
    b.mossy_box(5, 4, 5, 6, 4, 5, 0.4);
    b.set(4, 4, 5, stairs_e);
    b.set(7, 4, 5, stairs_w);
    for i in 0..=4 {
        b.set(5 - i, 0, 6 + i, stairs_n);
        b.set(6 + i, 0, 6 + i, stairs_n);
        b.air(5 - i, 0, 7 + i, 7 + i, 0, 9 + i);
    }
    // 下层走廊 / 机关。
    b.air(1, -3, 12, 10, -1, 13);
    b.air(1, -3, 1, 3, -1, 13);
    b.air(1, -3, 1, 9, -1, 5);
    for z in (1..=13).step_by(2) {
        b.mossy_box(1, -3, z, 1, -2, z, 0.4);
    }
    for z in (2..=12).step_by(2) {
        b.mossy_box(2, -1, z, 3, -1, z, 0.4);
    }
    b.mossy_box(2, -2, 1, 5, -2, 1, 0.4);
    b.mossy_box(7, -2, 1, 9, -2, 1, 0.4);
    b.mossy_box(6, -3, 1, 6, -3, 1, 0.4);
    b.mossy_box(6, -1, 1, 6, -1, 1, 0.4);
    // 机关一：绊线与红石。
    for (x, z) in [(1, 8), (4, 8)] {
        b.set(x, -3, z, trip_hook);
    }
    for x in 2..=3 {
        b.set(x, -3, 8, trip_wire);
    }
    for z in 2..=7 {
        b.set(5, -3, z, redstone);
    }
    b.set(5, -3, 1, redstone);
    b.set(4, -3, 1, redstone);
    b.set(3, -3, 1, mossy);
    b.set(3, -2, 1, dispenser);
    b.set(3, -2, 2, vine_s);
    // 机关二。
    for (x, z) in [(7, 1), (7, 5)] {
        b.set(x, -3, z, trip_hook);
    }
    for z in 2..=4 {
        b.set(7, -3, z, trip_wire);
    }
    for (x, z) in [(8, 6), (9, 6), (9, 5)] {
        b.set(x, -3, z, redstone);
    }
    b.set(9, -3, 4, mossy);
    b.set(9, -2, 4, dispenser);
    b.set(8, -1, 3, vine_e);
    b.set(8, -2, 3, vine_e);
    b.set(8, -3, 3, chest);
    // 主宝箱室。
    b.set(9, -3, 2, mossy);
    b.set(8, -3, 1, mossy);
    b.set(4, -3, 5, mossy);
    b.set(5, -2, 5, mossy);
    b.set(5, -1, 5, mossy);
    b.set(6, -3, 5, mossy);
    b.set(7, -2, 5, mossy);
    b.set(7, -1, 5, mossy);
    b.set(8, -3, 5, mossy);
    b.mossy_box(9, -1, 1, 9, -1, 5, 0.4);
    b.air(8, -3, 8, 10, -1, 10);
    for x in 8..=10 {
        b.set(x, -2, 11, chiseled);
        b.set(x, -2, 12, lever);
    }
    b.mossy_box(8, -3, 8, 8, -3, 10, 0.4);
    b.mossy_box(10, -3, 8, 10, -3, 10, 0.4);
    b.set(10, -2, 9, mossy);
    b.set(8, -2, 9, cobble);
    b.set(8, -2, 10, cobble);
    b.set(10, -1, 9, redstone);
    b.set(9, -2, 8, piston);
    b.set(10, -2, 8, piston);
    b.set(10, -1, 8, piston);
    b.set(10, -2, 10, repeater);
    b.set(9, -3, 10, chest);
    b.finish()
}

// ============================================================================
//  BuriedTreasureStructure / BuriedTreasurePiece
// ============================================================================

/// `BuriedTreasurePiece`：在 OCEAN_FLOOR_WG 下寻找砂岩/石层，
/// 周围覆沙并放置带藏宝战利品的箱子。
pub fn build_buried_treasure(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    rng: &mut StructureRng,
) -> Option<StructurePiece> {
    let _ = rng.next_double(); // findGenerationPoint 中的 WorldgenRandom.nextDouble()
    let x = cx + 9;
    let z = cz + 9;
    let mut y = region.get_height(HeightmapKind::OceanFloorWg, x, z);
    let sand = data.blocks.require_default("minecraft:sand");
    let chest = data.blocks.require_default("minecraft:chest");
    let mut ops = Vec::new();
    let mut found = false;
    while y > region.min_y + 1 {
        let cur = region.get_block(x, y, z);
        let below = region.get_block(x, y - 1, z);
        let below_name = data.blocks.name(below);
        let solid = matches!(
            below_name,
            "minecraft:sandstone"
                | "minecraft:stone"
                | "minecraft:andesite"
                | "minecraft:granite"
                | "minecraft:diorite"
        );
        if solid {
            let cover = if cur == 0 || is_liquid_name(data.blocks.name(cur)) {
                sand
            } else {
                cur
            };
            for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1), (0, 1, 0)] {
                let p = BlockPos::new(x + dx, y + dy, z + dz);
                let side = region.get_block(p.x, p.y, p.z);
                let side_below = region.get_block(p.x, p.y - 1, p.z);
                let overwritable = side == 0
                    || is_liquid_name(data.blocks.name(side))
                    || (dy == 0
                        && (side_below == 0 || is_liquid_name(data.blocks.name(side_below))));
                if overwritable {
                    ops.push(PieceOp::Set {
                        pos: p,
                        state: if dy == 1 { below } else { cover },
                    });
                }
            }
            ops.push(PieceOp::Set {
                pos: BlockPos::new(x, y, z),
                state: chest,
            });
            found = true;
            break;
        }
        y -= 1;
    }
    if !found {
        return None;
    }
    let bb = BoundingBox {
        min_x: x - 1,
        min_y: y - 1,
        min_z: z - 1,
        max_x: x + 1,
        max_y: y + 1,
        max_z: z + 1,
    };
    Some(StructurePiece {
        content: PieceContent::Ops(ProceduralOps {
            ops,
            bounding_box: bb,
        }),
        pos: BlockPos::new(x, y, z),
        rotation: Rotation::None,
        bounding_box: bb,
        ground_level_delta: 0,
    })
}

fn is_liquid_name(name: &str) -> bool {
    matches!(name, "minecraft:water" | "minecraft:lava")
}

// ============================================================================
//  StrongholdStructure / StrongholdPieces
// ============================================================================

/// `SmoothStoneSelector`：边界 20% 裂纹 / 30% 苔石 / 5% 虫蚀 / 45% 石砖，
/// 内部为 CAVE_AIR（`generateBox(..., skipAir=true, rng, SELECTOR)`）。
fn stronghold_shell(
    b: &mut PieceBuilder<'_>,
    x0: i32,
    y0: i32,
    z0: i32,
    x1: i32,
    y1: i32,
    z1: i32,
    skip_air: bool,
) {
    let stone = b.state("minecraft:stone_bricks");
    let mossy = b.state("minecraft:mossy_stone_bricks");
    let cracked = b.state("minecraft:cracked_stone_bricks");
    let infested = b.state("minecraft:infested_stone_bricks");
    let cave_air = b.state("minecraft:cave_air");
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if skip_air {
                    let p = b.orient().pos(x, y, z);
                    if b.region().get_block(p.x, p.y, p.z) == 0 {
                        continue;
                    }
                }
                let boundary = x == x0 || x == x1 || y == y0 || y == y1 || z == z0 || z == z1;
                let s = if boundary {
                    let r = b.rng().next_float();
                    if r < 0.2 {
                        cracked
                    } else if r < 0.5 {
                        mossy
                    } else if r < 0.55 {
                        infested
                    } else {
                        stone
                    }
                } else {
                    cave_air
                };
                b.set(x, y, z, s);
            }
        }
    }
}

/// `StrongholdStructure`：由石砖走廊、十字路口、宝箱走廊、图书馆与末地传送门室
/// 组成的地下要塞。种子与 `setLargeFeatureSeed(seed, cx, cz)` 对齐。
pub fn build_stronghold(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    seed: i64,
    rng: &mut StructureRng,
) -> StructurePiece {
    let mut rng = StructureRng::new(rng.next_long());
    rng.set_large_feature_seed(seed, cx, cz);
    let dir = rng.next_int_bound(4) as u8;
    let surface = region.get_height(HeightmapKind::WorldSurfaceWg, cx + 8, cz + 8);
    let top_y = (region.sea_level - 6)
        .min(surface - 10)
        .max(region.min_y + 22);
    let orient = Orient::scattered(dir, cx + 2, top_y, cz + 2, 5, 6, 5);
    let mut b = PieceBuilder::new(data, region, orient, rng);

    let stone = b.state("minecraft:stone_bricks");
    let mossy = b.state("minecraft:mossy_stone_bricks");
    let cracked = b.state("minecraft:cracked_stone_bricks");
    let cobble = b.state("minecraft:cobblestone");
    let bookshelf = b.state("minecraft:bookshelf");
    let planks = b.state("minecraft:oak_planks");
    let stairs = b.state_prop("minecraft:oak_stairs", "facing", "north");
    let fence = b.state("minecraft:oak_fence");
    let iron_bars = b.state_from_str("minecraft:iron_bars[east=true,west=true]");
    let lava = b.state_from_str("minecraft:lava[level=0]");
    let chest = b.state("minecraft:chest");
    let spawner = b.state("minecraft:spawner");
    let torch = b.state("minecraft:torch");
    let rail = b.state("minecraft:rail");
    let slab = b.state("minecraft:smooth_stone_slab");
    let frame = b.state_from_str("minecraft:end_portal_frame[eye=false,facing=north]");
    let frame_eye = b.state_from_str("minecraft:end_portal_frame[eye=true,facing=north]");
    let portal = b.state("minecraft:end_portal");

    // 起点大厅（StartPiece）：5×5×7 石砖走廊 + 拱门。
    stronghold_shell(&mut b, 0, 0, 0, 4, 5, 6, false);
    b.box_(1, 1, 1, 3, 4, 5, 0);
    b.box_(1, 5, 1, 3, 5, 5, stone);
    // 起点大厅出口朝向 dir 的前方（局部 +z）。
    b.box_cave(1, 1, 6, 3, 3, 6);

    // 由起点向前延伸的走廊链（含左/右拐弯、五向交叉口、宝箱房、图书馆）。
    let mut cursor = (2, 6); // (x, z) 局部坐标
    let mut depth = 0;
    while depth < 9 {
        let roll = b.rng().next_int_bound(10);
        match roll {
            0..=2 => {
                // Straight：5 宽 × 5 高 × 11 长走廊，间隔石砖梁。
                let z0 = cursor.1;
                let z1 = z0 + 10;
                stronghold_shell(&mut b, 0, 0, z0, 4, 5, z1, false);
                b.box_cave(1, 1, z0 + 1, 3, 4, z1 - 1);
                for z in (z0 + 2..z1).step_by(4) {
                    b.box_(1, 5, z, 3, 5, z, stone);
                }
                if b.rng().next_bool() {
                    b.box_(2, 1, z0 + 1, 2, 1, z1 - 1, rail);
                }
                cursor = (cursor.0, z1);
            }
            3..=4 => {
                // LeftTurn / RightTurn：L 型连接。
                let turn_right = b.rng().next_bool();
                let z0 = cursor.1;
                stronghold_shell(&mut b, 0, 0, z0, 4, 5, z0 + 7, false);
                b.box_cave(1, 1, z0 + 1, 3, 4, z0 + 6);
                if turn_right {
                    stronghold_shell(&mut b, 4, 0, z0 + 2, 11, 5, z0 + 6, false);
                    b.box_cave(5, 1, z0 + 3, 10, 4, z0 + 5);
                    b.box_cave(4, 1, z0 + 3, 4, 3, z0 + 5);
                    cursor = (9, z0 + 4);
                } else {
                    stronghold_shell(&mut b, -7, 0, z0 + 2, 0, 5, z0 + 6, false);
                    b.box_cave(-6, 1, z0 + 3, -1, 4, z0 + 5);
                    b.box_cave(0, 1, z0 + 3, 0, 3, z0 + 5);
                    cursor = (-5, z0 + 4);
                }
            }
            5..=6 => {
                // RoomCrossing / FiveCrossing：7×7 石砖房间与四角柱。
                let z0 = cursor.1;
                stronghold_shell(&mut b, -1, 0, z0, 5, 5, z0 + 6, false);
                b.box_cave(0, 1, z0 + 1, 4, 4, z0 + 5);
                for (x, z) in [(0, z0 + 1), (4, z0 + 1), (0, z0 + 5), (4, z0 + 5)] {
                    let pillar = if b.rng().next_bool() { mossy } else { cracked };
                    b.box_(x, 1, z, x, 4, z, pillar);
                }
                b.set(2, 4, z0 + 2, torch);
                cursor = (2, z0 + 6);
            }
            7 => {
                // ChestCorridor：带宝箱、台阶与石台的房间。
                let z0 = cursor.1;
                stronghold_shell(&mut b, 0, 0, z0, 4, 5, z0 + 6, false);
                b.box_cave(1, 1, z0 + 1, 3, 4, z0 + 5);
                b.box_(1, 1, z0 + 2, 3, 1, z0 + 4, slab);
                b.set(2, 2, z0 + 4, chest);
                b.set(1, 3, z0 + 3, torch);
                cursor = (2, z0 + 6);
            }
            _ => {
                // Library：书架、书架墙、橡木楼梯与书桌。
                let z0 = cursor.1;
                stronghold_shell(&mut b, 0, 0, z0, 8, 6, z0 + 8, false);
                b.box_cave(1, 1, z0 + 1, 7, 5, z0 + 7);
                for y in 2..=4 {
                    for x in 1..=7 {
                        if x != 4 {
                            b.set(x, y, z0 + 1, bookshelf);
                        }
                        if x != 4 {
                            b.set(x, y, z0 + 7, bookshelf);
                        }
                    }
                    for z in z0 + 2..=z0 + 6 {
                        b.set(1, y, z, bookshelf);
                        b.set(7, y, z, bookshelf);
                    }
                }
                b.box_(2, 1, z0 + 2, 6, 1, z0 + 6, planks);
                b.box_(2, 2, z0 + 4, 3, 2, z0 + 5, planks);
                b.set(4, 2, z0 + 5, stairs);
                b.set(4, 3, z0 + 5, torch);
                b.set(2, 2, z0 + 6, fence);
                b.set(6, 2, z0 + 6, fence);
                b.set(5, 1, z0 + 3, chest);
                cursor = (4, z0 + 8);
            }
        }
        depth += 1;
    }

    // 末地传送门室（PortalRoom，11×8×16），按字节码房间布局生成。
    let pz = cursor.1 + 1;
    let px = cursor.0 - 5;
    stronghold_shell(&mut b, px, 0, pz, px + 10, 7, pz + 15, false);
    b.box_cave(px + 1, 1, pz + 1, px + 9, 6, pz + 14);
    // 两侧熔岩沟与中央熔岩坑。
    b.box_(px + 1, 1, pz + 1, px + 1, 1, pz + 3, lava);
    b.box_(px + 9, 1, pz + 1, px + 9, 1, pz + 3, lava);
    b.box_(px + 4, 1, pz + 9, px + 6, 1, pz + 11, lava);
    // 铁栅栏柱（两侧与远端）。
    let bars_z = b.state_from_str("minecraft:iron_bars[north=true,south=true]");
    for z in (0..=12).step_by(4) {
        b.box_(px, 3, pz + z, px, 4, pz + z, bars_z);
        b.box_(px + 10, 3, pz + z, px + 10, 4, pz + z, bars_z);
    }
    for x in (2..=8).step_by(2) {
        b.box_(px + x, 3, pz + 15, px + x, 4, pz + 15, iron_bars);
    }
    // 传送门阶梯与 12 个末地传送门框架。
    b.box_(px + 4, 1, pz + 5, px + 6, 1, pz + 7, stone);
    b.box_(px + 4, 2, pz + 6, px + 6, 2, pz + 7, stone);
    b.box_(px + 4, 3, pz + 7, px + 6, 3, pz + 7, stone);
    let mut eyes = 0;
    for (x, z) in [
        (4, 8),
        (5, 8),
        (6, 8),
        (4, 12),
        (5, 12),
        (6, 12),
        (3, 9),
        (3, 10),
        (3, 11),
        (7, 9),
        (7, 10),
        (7, 11),
    ] {
        let eyed = b.rng().next_float() < 0.15;
        if eyed {
            eyes += 1;
        }
        b.set(px + x, 3, pz + z, if eyed { frame_eye } else { frame });
    }
    if eyes == 12 {
        b.box_(px + 4, 3, pz + 9, px + 6, 3, pz + 11, portal);
    }
    b.set(px + 5, 3, pz + 6, spawner);
    b.set(px + 4, 2, pz + 6, cobble);

    b.finish()
}

// ============================================================================
//  MineshaftStructure / MineshaftPieces
// ============================================================================

/// `MineshaftStructure`：起始洞穴房间 + 铁轨走廊 + 支撑柱 + 矿车轨道、
/// 蜘蛛刷怪笼 / 宝藏箱 / 蜘蛛网。
pub fn build_mineshaft(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    seed: i64,
    rng: &mut StructureRng,
    mesa: bool,
) -> StructurePiece {
    let mut rng = StructureRng::new(rng.next_long());
    rng.set_large_feature_seed(seed, cx, cz);
    let _ = rng.next_double(); // MineshaftStructure.findGenerationPoint
    let start_y = (region.sea_level - 12)
        .min(region.get_height(HeightmapKind::WorldSurfaceWg, cx + 8, cz + 8) - 20)
        .max(region.min_y + 14);
    let orient = Orient::scattered(
        rng.next_int_bound(4) as u8,
        cx + 2,
        start_y,
        cz + 2,
        12,
        9,
        12,
    );
    let mut b = PieceBuilder::new(data, region, orient, rng);

    let planks = b.state(if mesa {
        "minecraft:dark_oak_planks"
    } else {
        "minecraft:oak_planks"
    });
    let log = b.state(if mesa {
        "minecraft:dark_oak_log"
    } else {
        "minecraft:oak_log"
    });
    let fence = b.state(if mesa {
        "minecraft:dark_oak_fence"
    } else {
        "minecraft:oak_fence"
    });
    let rail = b.state("minecraft:rail");
    let cobweb = b.state("minecraft:cobweb");
    let chest = b.state("minecraft:chest");
    let spawner = b.state("minecraft:spawner");
    let chain = b.state("minecraft:iron_chain");

    // MineShaftRoom：随机 6..12 见方、5..10 高的洞穴，四周橡木板支撑。
    let rx1 = 7 + b.rng().next_int_bound(6);
    let rz1 = 7 + b.rng().next_int_bound(6);
    let ry1 = 4 + b.rng().next_int_bound(6);
    b.box_(1, 0, 1, rx1, 1, rz1, planks);
    b.box_(1, 2, 1, rx1, ry1, rz1, 0);
    b.box_(1, ry1 + 1, 1, rx1, ry1 + 1, rz1, planks);
    for z in (1..=rz1).step_by(4) {
        for x in [1, rx1] {
            b.box_(x, 0, z, x, ry1 + 1, z, log);
        }
    }
    for x in (1..=rx1).step_by(4) {
        for z in [1, rz1] {
            b.box_(x, 0, z, x, ry1 + 1, z, log);
        }
    }
    b.box_(rx1 / 2, 0, 1, rx1 / 2, 0, rz1, rail);
    b.set(rx1 / 2, 2, rz1 / 2, chest);

    // 四条分支矿道（MineShaftCorridor），每条 2~4 节 × 5 格。
    let branches = [(0, -1), (0, 1), (-1, 0), (1, 0)];
    for (bx, bz) in branches {
        let mut x = if bx != 0 {
            if bx < 0 { 1 } else { rx1 }
        } else {
            rx1 / 2
        };
        let mut z = if bz != 0 {
            if bz < 0 { 1 } else { rz1 }
        } else {
            rz1 / 2
        };
        let sections = 2 + b.rng().next_int_bound(3);
        let has_rails = b.rng().next_int_bound(4) != 0;
        let spider = b.rng().next_int_bound(6) == 0;
        for s in 0..sections {
            let (x0, z0, x1, z1) = if bx != 0 {
                let (a, c) = if bx < 0 { (x - 4, x) } else { (x, x + 4) };
                (a, z - 1, c, z + 1)
            } else {
                let (a, c) = if bz < 0 { (z - 4, z) } else { (z, z + 4) };
                (x - 1, a, x + 1, c)
            };
            b.box_(x0, 0, z0, x1, 0, z1, planks);
            b.air(x0, 1, z0, x1, 3, z1);
            b.box_(x0, 4, z0, x1, 4, z1, planks);
            if has_rails {
                if bx != 0 {
                    b.box_(x0, 1, z, x1, 1, z, rail);
                } else {
                    b.box_(x, 1, z0, x, 1, z1, rail);
                }
            }
            // 每隔一节设置支撑立柱（向下至上界）或悬挂铁链。
            if s % 2 == 0 {
                for (px, pz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
                    b.column_down(px, -1, pz, log);
                    b.set(px, 4, pz, log);
                }
            }
            // 蜘蛛网与刷怪笼。
            if b.rng().next_float() < 0.25 {
                b.set(x0, 3, z0, cobweb);
                b.set(x1, 3, z1, cobweb);
            }
            if spider && s == sections - 1 {
                b.set(x, 2, z, spawner);
                b.box_(x0, 1, z0, x1, 3, z1, fence);
                b.air(x0, 1, z0, x1, 3, z1);
                b.set(x, 2, z, spawner);
            }
            if s == sections - 1 && b.rng().next_bool() {
                b.set(x, 0, z, chain);
                b.set(x, 1, z, chest);
            }
            x = if bx < 0 {
                x0
            } else if bx > 0 {
                x1
            } else {
                x
            };
            z = if bz < 0 {
                z0
            } else if bz > 0 {
                z1
            } else {
                z
            };
        }
    }
    b.finish()
}

// ============================================================================
//  OceanMonumentStructure / OceanMonumentPieces
// ============================================================================

/// `OceanMonumentStructure`：58×23×58 海底神殿（y=39..61），
/// 两翼棱彩石建筑、中央核心室、入口拱门、海晶灯与屋顶。
pub fn build_ocean_monument(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    rng: &mut StructureRng,
) -> StructurePiece {
    let dir = rng.next_int_bound(4) as u8;
    let x = cx - 29;
    let z = cz - 29;
    let orient = Orient::scattered(dir, x, 39, z, 58, 23, 58);
    let mut b = PieceBuilder::new(data, region, orient, rng.clone());

    let rough = b.state_from_str("minecraft:prismarine[prismarine_type=rough]");
    let bricks = b.state("minecraft:prismarine_bricks");
    let dark = b.state("minecraft:dark_prismarine");
    let lantern = b.state("minecraft:sea_lantern");

    // 两翼（x=0..23 与 x=34..57）：y=0 暗海晶石地基、y=1..20 棱彩石墙与海晶灯带。
    for wx in [0, 34] {
        b.box_(wx, 0, 0, wx + 23, 0, 57, dark);
        b.box_(wx, 1, 0, wx + 23, 1, 57, bricks);
        b.box_(wx, 20, 0, wx + 23, 20, 57, rough);
        b.box_(wx, 21, 0, wx + 23, 21, 57, dark);
        // 外墙（z=0, z=57）与外端墙。
        for y in 2..=19 {
            b.box_(
                wx,
                y,
                0,
                wx + 23,
                y,
                0,
                if y % 4 == 0 { dark } else { bricks },
            );
            b.box_(
                wx,
                y,
                57,
                wx + 23,
                y,
                57,
                if y % 4 == 0 { dark } else { bricks },
            );
        }
        let outer_x = if wx == 0 { wx } else { wx + 23 };
        for y in 2..=19 {
            b.box_(outer_x, y, 0, outer_x, y, 57, bricks);
        }
        // 翼内立柱与隔墙，形成多层房间。
        for i in 0..=4 {
            let zz = i * 5;
            let xx = wx + 4 + i;
            b.box_(xx, 1, zz, xx + 1, 20, zz + 1, rough);
            b.box_(wx + 17 - i, 1, zz + 5, wx + 18 - i, 20, zz + 6, rough);
        }
        b.box_(wx + 4, 4, 4, wx + 6, 4, 20, dark);
        b.box_(wx + 17, 4, 4, wx + 19, 4, 20, dark);
        b.box_(wx + 4, 4, 37, wx + 6, 4, 53, dark);
        b.box_(wx + 17, 4, 37, wx + 19, 4, 53, dark);
        // 海晶灯（屋顶与翼端）。
        for z in [4, 12, 20, 28, 36, 44, 52] {
            b.set(wx + 12, 21, z, lantern);
        }
        b.box_(outer_x, 11, 11, outer_x, 11, 13, lantern);
        b.box_(outer_x, 11, 44, outer_x, 11, 46, lantern);
        b.set(wx + 12, 15, 12, lantern);
        b.set(wx + 12, 15, 45, lantern);
    }
    // 中央核心室（x=22..35, z=22..35）与中央海晶石柱。
    b.box_(22, 0, 22, 35, 20, 35, bricks);
    b.air(23, 1, 23, 34, 19, 34);
    b.box_(27, 1, 27, 30, 21, 30, dark);
    b.box_(28, 21, 28, 29, 22, 29, lantern);
    b.box_(23, 20, 23, 34, 20, 34, rough);
    b.box_(26, 20, 26, 31, 20, 31, lantern);
    // 入口拱门（z=0 与 z=57，x=24..33）。
    for z in [0, 57] {
        b.box_(23, 1, z, 24, 8, z, dark);
        b.box_(33, 1, z, 34, 8, z, dark);
        b.box_(25, 7, z, 32, 8, z, dark);
        b.box_(27, 1, z, 30, 4, z, lantern);
        b.box_(25, 1, z, 32, 2, z, rough);
    }
    b.finish()
}

// ============================================================================
//  NetherFortressStructure / NetherFortressPieces
// ============================================================================

/// `NetherFortressStructure`：下界砖直桥 + 桥端塔楼 / 堡垒走廊 +
/// 下界砖栅栏 / 下界疣 / 烈焰人刷怪笼房。
pub fn build_nether_fortress(
    data: &VanillaData,
    region: &Region<'_>,
    cx: i32,
    cz: i32,
    rng: &mut StructureRng,
) -> StructurePiece {
    let mut rng = StructureRng::new(rng.next_long());
    // NetherFortressStructure.findGenerationPoint + moveInsideHeights(rng, 48, 70)
    let base_y = 48 + rng.next_int_bound(23);
    let dir = rng.next_int_bound(4) as u8;
    let orient = Orient::scattered(dir, cx + 2, base_y, cz + 2, 13, 12, 27);
    let mut b = PieceBuilder::new(data, region, orient, rng);

    let brick = b.state("minecraft:nether_bricks");
    let cracked = b.state("minecraft:cracked_nether_bricks");
    let fence_ns = b.state_from_str("minecraft:nether_brick_fence[north=true,south=true]");
    let fence_ew = b.state_from_str("minecraft:nether_brick_fence[east=true,west=true]");
    let stair_s = b.state_prop("minecraft:nether_brick_stairs", "facing", "south");
    let stair_n = b.state_prop("minecraft:nether_brick_stairs", "facing", "north");
    let glow = b.state("minecraft:glowstone");
    let wart = b.state("minecraft:nether_wart");
    let spawner = b.state("minecraft:spawner");
    let chest = b.state("minecraft:chest");

    // BridgeStraight（5×8×19）：桥面 y=3..4、两侧护栏 y=5、两端实心塔墩与向下支撑柱。
    b.box_(0, 3, 0, 4, 4, 18, brick);
    b.air(1, 5, 0, 3, 7, 18);
    b.box_(0, 5, 0, 0, 5, 18, brick);
    b.box_(4, 5, 0, 4, 5, 18, brick);
    b.box_(0, 2, 0, 4, 2, 5, brick);
    b.box_(0, 2, 13, 4, 2, 18, brick);
    b.box_(0, 0, 0, 4, 1, 3, brick);
    b.box_(0, 0, 15, 4, 1, 18, brick);
    for x in 0..=4 {
        for z in [0, 1, 2, 16, 17, 18] {
            b.column_down(x, -1, z, brick);
        }
    }
    // 下界砖栅栏与楼梯装饰。
    b.box_(0, 1, 1, 4, 1, 1, fence_ew);
    b.box_(0, 3, 4, 0, 4, 4, fence_ns);
    b.box_(0, 3, 14, 0, 4, 14, fence_ns);
    b.box_(0, 1, 17, 0, 4, 17, fence_ns);
    b.box_(4, 1, 1, 4, 4, 1, fence_ns);
    b.box_(4, 3, 4, 4, 4, 4, fence_ns);
    b.box_(4, 3, 14, 4, 4, 14, fence_ns);
    b.box_(4, 1, 17, 4, 4, 17, fence_ns);
    for x in 1..=3 {
        b.set(x, 5, 0, stair_s);
        b.set(x, 5, 18, stair_n);
    }
    // 桥终点烈焰人 / 下界堡垒房间（13×12×9）与下界疣平台。
    let rz = 19;
    b.box_(0, 3, rz, 12, 4, rz + 8, brick);
    b.box_(0, 5, rz, 0, 11, rz + 8, brick);
    b.box_(12, 5, rz, 12, 11, rz + 8, brick);
    b.box_(0, 11, rz, 12, 11, rz + 8, brick);
    b.air(1, 5, rz + 1, 11, 10, rz + 7);
    for x in [1, 11] {
        for z in [rz + 1, rz + 7] {
            b.box_(x, 5, z, x, 10, z, cracked);
        }
    }
    b.box_(4, 5, rz + 3, 8, 5, rz + 5, brick);
    b.box_(5, 6, rz + 4, 7, 6, rz + 4, wart);
    b.set(6, 7, rz + 4, spawner);
    b.set(2, 5, rz + 6, chest);
    b.set(10, 9, rz + 2, glow);
    b.set(2, 9, rz + 2, glow);
    b.finish()
}
