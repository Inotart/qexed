//! Multi-chunk world model (`WorldGenRegion` equivalent).

use crate::chunk::Chunk;
use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView};
use crate::noise::random::WorldgenRandom;
use std::collections::BTreeMap;

pub struct Region<'a> {
    pub data: &'a VanillaData,
    pub chunks: BTreeMap<(i32, i32), Chunk>,
    pub center: (i32, i32),
    pub write_radius: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub sea_level: i32,
    pub seed: i64,
    /// `ChunkGenerator.getMinY()` / `getGenDepth()` (clamped noise settings).
    pub gen_min_y: i32,
    pub gen_height: i32,
    pub level_random: WorldgenRandom,
    pub read_radius: i32,
    /// 多目标批次共享装饰窗口：`(min_cx, min_cz, max_cx, max_cz)`。
    /// 设置后 `get_block`/`set_block`/`ensure_can_write` 的裁剪由该矩形决定，
    /// 不再依赖单个 `center`；`center`/`write_radius` 仍保留给结构生成使用。
    pub write_bounds: Option<(i32, i32, i32, i32)>,
}

impl<'a> Region<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data: &'a VanillaData,
        center: (i32, i32),
        write_radius: i32,
        min_y: i32,
        height: i32,
        sea_level: i32,
        seed: i64,
        gen_min_y: i32,
        gen_height: i32,
        level_random: WorldgenRandom,
    ) -> Self {
        Self {
            data,
            chunks: BTreeMap::new(),
            center,
            write_radius,
            min_y,
            max_y: min_y + height - 1,
            sea_level,
            seed,
            gen_min_y,
            gen_height,
            level_random,
            read_radius: write_radius,
            write_bounds: None,
        }
    }

    /// 将共享 `Region` 的读写窗口扩展到多目标并集矩形，使其与 `center` 解耦。
    pub fn set_write_bounds(&mut self, min_cx: i32, min_cz: i32, max_cx: i32, max_cz: i32) {
        self.write_bounds = Some((min_cx, min_cz, max_cx, max_cz));
    }

    #[inline]
    pub fn in_read_bounds(&self, cx: i32, cz: i32) -> bool {
        self.in_bounds(cx, cz, self.read_radius)
    }

    #[inline]
    fn in_bounds(&self, cx: i32, cz: i32, radius: i32) -> bool {
        match self.write_bounds {
            Some((min_cx, min_cz, max_cx, max_cz)) => {
                cx >= min_cx && cx <= max_cx && cz >= min_cz && cz <= max_cz
            }
            None => (cx - self.center.0).abs() <= radius && (cz - self.center.1).abs() <= radius,
        }
    }

    pub fn chunk(&self, cx: i32, cz: i32) -> Option<&Chunk> {
        self.chunks.get(&(cx, cz))
    }
    pub fn chunk_mut(&mut self, cx: i32, cz: i32) -> Option<&mut Chunk> {
        self.chunks.get_mut(&(cx, cz))
    }
}

impl<'a> LevelView for Region<'a> {
    fn data(&self) -> &VanillaData {
        self.data
    }

    fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        if y < self.min_y || y > self.max_y {
            return 0;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        if !self.in_bounds(cx, cz, self.read_radius) {
            return 0;
        }
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.get_block_world(x, y, z),
            None => 0,
        }
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u32) -> bool {
        if y < self.min_y || y > self.max_y {
            return false;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        if !self.in_bounds(cx, cz, self.write_radius) {
            return false;
        }
        match self.chunks.get_mut(&(cx, cz)) {
            Some(c) => {
                let (_, changed) = c.set_block_world(self.data, x, y, z, state);
                changed
            }
            None => false,
        }
    }

    fn biome_at(&self, x: i32, y: i32, z: i32) -> String {
        let cx = x >> 4;
        let cz = z >> 4;
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.get_biome(x, y, z).to_string(),
            None => "minecraft:plains".to_string(),
        }
    }

    fn get_height(&self, htype: HeightmapType, x: i32, z: i32) -> i32 {
        let cx = x >> 4;
        let cz = z >> 4;
        match self.chunks.get(&(cx, cz)) {
            Some(c) => {
                let lx = (x - (cx << 4)) as usize;
                let lz = (z - (cz << 4)) as usize;
                match &c.heightmaps[htype.index()] {
                    Some(hm) => hm[lz * 16 + lx],
                    None => self.min_y,
                }
            }
            None => self.min_y,
        }
    }

    fn min_y(&self) -> i32 {
        self.min_y
    }
    fn max_y(&self) -> i32 {
        self.max_y
    }
    fn sea_level(&self) -> i32 {
        self.sea_level
    }
    fn gen_min_y(&self) -> i32 {
        self.gen_min_y
    }
    fn gen_height(&self) -> i32 {
        self.gen_height
    }
    fn seed(&self) -> i64 {
        self.seed
    }

    fn level_random(&mut self) -> &mut WorldgenRandom {
        &mut self.level_random
    }
    fn ensure_can_write(&self, x: i32, _y: i32, z: i32) -> bool {
        let cx = x >> 4;
        let cz = z >> 4;
        self.in_bounds(cx, cz, self.write_radius)
    }
}
