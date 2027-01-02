//! `StructureSystem`：加载结构注册表并生成结构，向共享 `Region` 写入方块。
//!
//! 入口 [`generate_structures_for_chunk`] 与
//! `decoration/pipeline.rs` 的 `structures` 回调签名直接对接。

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::data::VanillaData;
use crate::decoration::level_view::LevelView;
use crate::decoration::region::Region;
use crate::error::WorldResult;
use crate::noise::random::WorldgenRandom;
use crate::structure::jigsaw;
use crate::structure::nbt::TemplateCache;
use crate::structure::pieces::{self, StructureRng, StructureStart};
use crate::structure::placement::{
    Placement, StructureSetSpec, generate_ring_positions, load_structure_sets, select_structure,
};
use crate::structure::processor::ProcessorListSpec;
use crate::structure::registry::{
    HolderSet, StructureSpec, TemplatePoolSpec, load_structures, load_template_pools,
};
use crate::structure::{BlockPos, BoundingBox, HeightmapKind, Projection, Rotation};

/// 结构系统（按 seed 缓存已生成的结构起点，避免同一个结构在多个 step 重复生成）。
pub struct StructureSystem {
    pub sets: BTreeMap<String, StructureSetSpec>,
    pub structures: BTreeMap<String, StructureSpec>,
    pub pools: BTreeMap<String, TemplatePoolSpec>,
    pub processors: BTreeMap<String, ProcessorListSpec>,
    pub templates: TemplateCache,
    pub seed: i64,
    pub origin_chunk: (i32, i32),
    starts: HashMap<(String, i32, i32), Option<Arc<StructureStart>>>,
    ring_positions: HashMap<String, Vec<(i32, i32)>>,
}

impl StructureSystem {
    pub fn new(data: &VanillaData) -> WorldResult<Self> {
        Self::with_seed(data, 0, (0, 0))
    }

    pub fn with_seed(data: &VanillaData, seed: i64, origin_chunk: (i32, i32)) -> WorldResult<Self> {
        Ok(Self {
            sets: load_structure_sets(data)?,
            structures: load_structures(data)?,
            pools: load_template_pools(data)?,
            processors: crate::structure::processor::load_processor_lists(data)?,
            templates: TemplateCache::new(),
            seed,
            origin_chunk,
            starts: HashMap::new(),
            ring_positions: HashMap::new(),
        })
    }

    /// 与 `decoration/pipeline.rs` 的 `structures` 回调一致：
    /// `(region, random, decoration_seed, step_index)`。
    /// `structure_sets` 通常传 `dim_meta.structure_sets`；为空时遍历全部结构集。
    pub fn generate_structures_for_chunk(
        &mut self,
        region: &mut Region<'_>,
        random: &mut WorldgenRandom,
        decoration_seed: i64,
        step_index: i32,
        structure_sets: &[String],
    ) -> WorldResult<usize> {
        let set_ids: Vec<String> = if structure_sets.is_empty() {
            self.sets.keys().cloned().collect()
        } else {
            structure_sets.to_vec()
        };
        let center = region.center;
        let write_radius = region.write_radius.max(0);
        // 结构可能从较远的候选区块延伸到当前写入区域（最大 128 格 ≈ 8 区块）。
        let reach = 8 + write_radius;
        let mut placed = 0usize;

        for set_id in set_ids {
            let Some(set) = self.sets.get(&set_id).cloned() else {
                continue;
            };
            let candidates = self.candidate_chunks(&set, center, reach, region);
            for (cx, cz) in candidates {
                // 频率削减与排除区（exclusion_zone）。
                if !set
                    .placement
                    .apply_additional_chunk_restrictions(self.seed, cx, cz)
                    || !self.exclusion_allows(set.placement.exclusion_zone(), cx, cz)
                {
                    continue;
                }
                let key = (set_id.clone(), cx, cz);
                if self.starts.contains_key(&key) {
                    continue;
                }
                let mut structure_rng = WorldgenRandom::legacy(0);
                structure_rng.set_large_feature_seed(self.seed, cx, cz);
                let chosen = select_structure(&set.structures, &mut structure_rng);
                let Some(structure_id) = chosen else {
                    self.starts.insert(key, None);
                    continue;
                };
                let Some(spec) = self.structures.get(structure_id).cloned() else {
                    self.starts.insert(key, None);
                    continue;
                };
                if spec.step != step_index {
                    continue; // 不缓存：同一候选区块可能在不同 step 触发
                }
                let reach_chunks = if spec.short_type() == "jigsaw" {
                    ((spec.max_distance_horizontal + 24) / 16).max(3)
                } else if spec.short_type() == "ocean_monument" {
                    5
                } else {
                    3
                };
                if (cx - center.0).abs() > reach_chunks + write_radius
                    || (cz - center.1).abs() > reach_chunks + write_radius
                {
                    self.starts.insert(key, None);
                    continue;
                }
                let start =
                    self.generate_start(region, &set_id, &spec, (cx, cz), &mut structure_rng)?;
                let mut start = start;
                if let Some(s) = &mut start {
                    // 只放置与写入区域相交的结构件（共享 Region 自动裁剪到 write_radius）。
                    let writable = BoundingBox {
                        min_x: (center.0 - write_radius) << 4,
                        min_y: region.min_y,
                        min_z: (center.1 - write_radius) << 4,
                        max_x: ((center.0 + write_radius) << 4) + 15,
                        max_y: region.max_y,
                        max_z: ((center.1 + write_radius) << 4) + 15,
                    };
                    if s.bounding_box.intersects(writable) {
                        for piece in &s.pieces {
                            placed += crate::structure::pieces::place_piece(
                                region,
                                piece,
                                &mut self.templates,
                                &self.processors,
                            )?;
                        }
                    }
                }
                self.starts.insert(key, start.map(Arc::new));
            }
        }
        // `random` 在 vanilla 中由回调按 step 设置 seed，这里只需推进装饰种子一致性。
        random.set_feature_seed(decoration_seed, 0, step_index);
        Ok(placed)
    }

    fn exclusion_allows(
        &self,
        zone: Option<&crate::structure::placement::ExclusionZone>,
        cx: i32,
        cz: i32,
    ) -> bool {
        let Some(zone) = zone else {
            return true;
        };
        if zone.chunk_count <= 0 {
            return false;
        }
        let Some(other) = self.sets.get(&zone.other_set) else {
            return true;
        };
        // `ChunkGeneratorStructureState.hasStructureChunkInRange`
        for x in (cx - zone.chunk_count)..=(cx + zone.chunk_count) {
            for z in (cz - zone.chunk_count)..=(cz + zone.chunk_count) {
                let Placement::RandomSpread(p) = &other.placement else {
                    continue;
                };
                if p.is_placement_chunk(self.seed, x, z)
                    && p.apply_additional_chunk_restrictions(self.seed, x, z)
                {
                    return false;
                }
            }
        }
        true
    }

    fn candidate_chunks(
        &mut self,
        set: &StructureSetSpec,
        center: (i32, i32),
        reach: i32,
        region: &Region<'_>,
    ) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        match &set.placement {
            Placement::RandomSpread(p) => {
                let min_cell_x = (center.0 - reach - p.spacing).div_euclid(p.spacing);
                let max_cell_x = (center.0 + reach + p.spacing).div_euclid(p.spacing);
                let min_cell_z = (center.1 - reach - p.spacing).div_euclid(p.spacing);
                let max_cell_z = (center.1 + reach + p.spacing).div_euclid(p.spacing);
                for cell_x in min_cell_x..=max_cell_x {
                    for cell_z in min_cell_z..=max_cell_z {
                        let pos = p.potential_structure_chunk(self.seed, cell_x, cell_z);
                        if (pos.0 - center.0).abs() <= reach
                            && (pos.1 - center.1).abs() <= reach
                            && p.is_placement_chunk(self.seed, pos.0, pos.1)
                        {
                            out.push(pos);
                        }
                    }
                }
            }
            Placement::ConcentricRings(p) => {
                if !self.ring_positions.contains_key(&set.id) {
                    let preferred =
                        HolderSet::parse(&serde_json::Value::String(p.preferred_biomes.clone()));
                    let positions = generate_ring_positions(p, self.seed, |x, z| {
                        let cx = x >> 4;
                        let cz = z >> 4;
                        let name = region
                            .chunk(cx, cz)
                            .map(|c| c.get_biome(x, region.min_y + 1, z).to_string())
                            .unwrap_or_else(|| region.biome_at(x, region.min_y + 1, z));
                        preferred.contains(&name, &region.data.biome_tags)
                    });
                    self.ring_positions.insert(set.id.clone(), positions);
                }
                if let Some(positions) = self.ring_positions.get(&set.id) {
                    for &(cx, cz) in positions {
                        if (cx - center.0).abs() <= reach && (cz - center.1).abs() <= reach {
                            out.push((cx, cz));
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 在候选区块生成一个结构的全部结构件（不写入方块）。
    pub fn generate_start(
        &mut self,
        region: &Region<'_>,
        set_id: &str,
        spec: &StructureSpec,
        chunk: (i32, i32),
        rng: &mut WorldgenRandom,
    ) -> WorldResult<Option<StructureStart>> {
        let data = region.data;
        let cx = chunk.0 << 4;
        let cz = chunk.1 << 4;
        let surface = region.get_height(HeightmapKind::WorldSurfaceWg, cx + 8, cz + 8);
        let start = StructureStart::new(set_id.to_string(), spec.id.clone(), chunk);
        let kind = spec.short_type().to_string();
        let top = crate::structure::pieces::StructurePiece::template;
        let mut result = Some(start);

        let mut proc_rng = StructureRng::new(0);
        proc_rng.set_large_feature_seed(self.seed, cx, cz);
        match kind.as_str() {
            "jigsaw" => {
                let y = spec
                    .start_height
                    .sample(rng, region.min_y, region.gen_height, surface);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else if let Some(jr) = jigsaw::add_pieces(
                    data,
                    region,
                    &mut self.templates,
                    &self.pools,
                    &self.processors,
                    spec,
                    origin,
                    rng,
                )? {
                    let s = result.as_mut().unwrap();
                    for p in jr.pieces {
                        s.add_piece(p);
                    }
                    if s.pieces.is_empty() {
                        result = None;
                    }
                } else {
                    result = None;
                }
            }
            "fixed" => {
                let y = spec
                    .start_height
                    .sample(rng, region.min_y, region.gen_height, surface);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else if let Some(loc) = &spec.start_pool {
                    let rot = Rotation::random(rng);
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        loc.clone(),
                        origin,
                        rot,
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                } else {
                    result = None;
                }
            }
            "igloo" => {
                let y = region.get_height(HeightmapKind::WorldSurfaceWg, cx + 5, cz + 5);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    let rot = Rotation::random(rng);
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        "minecraft:igloo/top".into(),
                        origin,
                        rot,
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                    if rng.next_double() < 0.5 {
                        let depth = 4 + rng.next_int_bound(8);
                        for i in 0..depth {
                            let p = origin.offset(0, -(i + 1) * 3, 0);
                            s.add_piece(top(
                                "minecraft:igloo/middle".into(),
                                p,
                                rot,
                                Vec::new(),
                                Projection::Rigid,
                                spec.liquid_settings,
                            ));
                        }
                        let p = origin.offset(0, -depth * 3 - 3, 0);
                        s.add_piece(top(
                            "minecraft:igloo/bottom".into(),
                            p,
                            rot,
                            Vec::new(),
                            Projection::Rigid,
                            spec.liquid_settings,
                        ));
                    }
                }
            }
            "shipwreck" => {
                let hm = if spec.is_beached {
                    HeightmapKind::WorldSurfaceWg
                } else {
                    HeightmapKind::OceanFloorWg
                };
                let y = region.get_height(hm, cx + 8, cz + 8);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    const VARIANTS: [&str; 6] = [
                        "rightsideup_full",
                        "rightsideup_backhalf",
                        "rightsideup_fronthalf",
                        "sideways_full",
                        "upsidedown_full",
                        "with_mast",
                    ];
                    let suffix = VARIANTS[rng.next_int_bound(VARIANTS.len() as i32) as usize];
                    let degraded = if rng.next_bool() { "_degraded" } else { "" };
                    let loc = format!("minecraft:shipwreck/{suffix}{degraded}");
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        loc,
                        origin,
                        Rotation::random(rng),
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                }
            }
            "ocean_ruin" => {
                let hm = HeightmapKind::OceanFloorWg;
                let y = region.get_height(hm, cx + 8, cz + 8);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    let warm = spec.biome_temp == "warm";
                    let large = rng.next_double() < spec.large_probability;
                    let family = if warm {
                        "warm"
                    } else if rng.next_double() < 0.5 {
                        "mossy"
                    } else {
                        "brick"
                    };
                    let idx = 1 + rng.next_int_bound(8);
                    let loc = format!(
                        "minecraft:underwater_ruin/{}{}_{}",
                        if large { "big_" } else { "" },
                        family,
                        idx
                    );
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        loc,
                        origin,
                        Rotation::random(rng),
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                }
            }
            "ruined_portal" => {
                let y = region.get_height(HeightmapKind::WorldSurfaceWg, cx + 5, cz + 5);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    let loc = if rng.next_double() < 0.05 {
                        format!(
                            "minecraft:ruined_portal/giant_portal_{}",
                            1 + rng.next_int_bound(3)
                        )
                    } else {
                        format!(
                            "minecraft:ruined_portal/portal_{}",
                            1 + rng.next_int_bound(10)
                        )
                    };
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        loc,
                        origin,
                        Rotation::random(rng),
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                }
            }
            "nether_fossil" => {
                let y = spec
                    .height
                    .as_ref()
                    .map(|h| h.sample(rng, region.min_y, region.gen_height, surface))
                    .unwrap_or(surface - 10);
                let origin = BlockPos::new(cx, y, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    let loc = format!(
                        "minecraft:nether_fossils/fossil_{}",
                        1 + rng.next_int_bound(14)
                    );
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        loc,
                        origin,
                        Rotation::random(rng),
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                }
            }
            "end_city" => {
                let y = region.get_height(HeightmapKind::WorldSurfaceWg, cx + 8, cz + 8);
                let origin = BlockPos::new(cx, y - 1, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    let s = result.as_mut().unwrap();
                    let rot = Rotation::random(rng);
                    s.add_piece(top(
                        "minecraft:end_city/tower_base".into(),
                        origin,
                        rot,
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                    s.add_piece(top(
                        "minecraft:end_city/tower_top".into(),
                        origin.offset(0, 12, 0),
                        rot,
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                }
            }
            "woodland_mansion" => {
                let y = region.get_height(HeightmapKind::WorldSurfaceWg, cx + 8, cz + 8);
                let origin = BlockPos::new(cx, y - 1, cz);
                if !self.biome_ok(region, spec, origin) {
                    result = None;
                } else {
                    let s = result.as_mut().unwrap();
                    s.add_piece(top(
                        "minecraft:woodland_mansion/entrance".into(),
                        origin,
                        Rotation::random(rng),
                        Vec::new(),
                        Projection::Rigid,
                        spec.liquid_settings,
                    ));
                }
            }
            "desert_pyramid" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let piece = pieces::build_desert_pyramid(data, region, cx, cz, &mut proc_rng);
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            "jungle_temple" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let piece = pieces::build_jungle_temple(data, region, cx, cz, &mut proc_rng);
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            "swamp_hut" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let piece = pieces::build_swamp_hut(data, region, cx, cz, &mut proc_rng);
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            "buried_treasure" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else if let Some(piece) =
                    pieces::build_buried_treasure(data, region, cx, cz, &mut proc_rng)
                {
                    result.as_mut().unwrap().add_piece(piece);
                } else {
                    result = None;
                }
            }
            "stronghold" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let piece =
                        pieces::build_stronghold(data, region, cx, cz, self.seed, &mut proc_rng);
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            "mineshaft" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let mesa = spec.mineshaft_type == "mesa";
                    let piece = pieces::build_mineshaft(
                        data,
                        region,
                        cx,
                        cz,
                        self.seed,
                        &mut proc_rng,
                        mesa,
                    );
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            "ocean_monument" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let piece = pieces::build_ocean_monument(data, region, cx, cz, &mut proc_rng);
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            "fortress" => {
                if !self.biome_ok(region, spec, BlockPos::new(cx + 8, surface, cz + 8)) {
                    result = None;
                } else {
                    let piece = pieces::build_nether_fortress(data, region, cx, cz, &mut proc_rng);
                    result.as_mut().unwrap().add_piece(piece);
                }
            }
            _ => {
                // 未知结构类型：不产生方块。
                result = None;
            }
        }
        Ok(result)
    }

    fn biome_ok(&self, region: &Region<'_>, spec: &StructureSpec, pos: BlockPos) -> bool {
        let candidate = region
            .chunk(pos.x >> 4, pos.z >> 4)
            .map(|c| c.get_biome(pos.x, pos.y, pos.z).to_string());
        let name = candidate.unwrap_or_else(|| {
            region
                .chunk(region.center.0, region.center.1)
                .and_then(|c| c.biome_palette.first().cloned())
                .unwrap_or_else(|| "minecraft:plains".to_string())
        });
        spec.biomes.contains(&name, &region.data.biome_tags)
    }
}

/// `decoration/pipeline.rs` 的 `structures` 回调入口。
pub fn generate_structures_for_chunk(
    system: &mut StructureSystem,
    region: &mut Region<'_>,
    random: &mut WorldgenRandom,
    decoration_seed: i64,
    step_index: i32,
    structure_sets: &[String],
) -> WorldResult<usize> {
    system.generate_structures_for_chunk(
        region,
        random,
        decoration_seed,
        step_index,
        structure_sets,
    )
}
