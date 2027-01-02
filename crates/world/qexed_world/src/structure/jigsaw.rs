//! `JigsawPlacement` 等价：按 template_pool + jigsaw 方块约束递归拼装结构件。

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet, VecDeque};
use std::sync::Arc;

use crate::data::VanillaData;
use crate::decoration::level_view::LevelView;
use crate::decoration::region::Region;
use crate::error::WorldResult;
use crate::noise::random::WorldgenRandom;
use crate::structure::nbt::{StructureTemplate, TemplateCache};
use crate::structure::pieces::StructurePiece;
use crate::structure::processor::ProcessorListSpec;
use crate::structure::registry::{PoolElementSpec, StructureSpec, TemplatePoolSpec};
use crate::structure::{BlockPos, BoundingBox, HeightmapKind, JigsawInfo, Projection, Rotation};

#[derive(Debug, Clone)]
struct AliasLookup {
    aliases: BTreeMap<String, Vec<(String, i32)>>,
}

impl AliasLookup {
    fn new(spec: &StructureSpec) -> Self {
        Self {
            aliases: spec.pool_aliases.clone(),
        }
    }

    fn lookup(&self, id: &str, rng: &mut WorldgenRandom) -> String {
        let key = normalize(id);
        if let Some(targets) = self.aliases.get(&key)
            && !targets.is_empty()
        {
            let total: i32 = targets.iter().map(|(_, w)| (*w).max(1)).sum();
            let mut pick = rng.next_int_bound(total);
            for (t, w) in targets {
                pick -= (*w).max(1);
                if pick < 0 {
                    return normalize(t);
                }
            }
            return normalize(&targets[0].0);
        }
        key
    }
}

fn normalize(id: &str) -> String {
    if id.is_empty() {
        return "minecraft:empty".to_string();
    }
    if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    }
}

/// 拼装队列元素（按 placement_priority 降序，同优先级 FIFO）。
#[derive(Debug, Clone)]
struct PieceState {
    piece: StructurePiece,
    element: PoolElementSpec,
    free: Option<BoundingBox>,
    depth: i32,
    priority: i32,
    seq: u64,
}

impl PartialEq for PieceState {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}
impl Eq for PieceState {}
impl PartialOrd for PieceState {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for PieceState {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.priority, Reverse(self.seq)).cmp(&(other.priority, Reverse(other.seq)))
    }
}

/// `JigsawPlacement.addPieces` 的结果。
pub struct JigsawResult {
    pub pieces: Vec<StructurePiece>,
    pub stub: BlockPos,
}

/// 解析一个池元素到其 NBT 模板（list_pool_element 取第一个有效子元素）。
fn element_template<'a>(
    data: &VanillaData,
    templates: &mut TemplateCache,
    el: &'a PoolElementSpec,
) -> WorldResult<Option<(Arc<StructureTemplate>, &'a PoolElementSpec)>> {
    match el.element_type.rsplit(':').next().unwrap_or("") {
        "single_pool_element" | "legacy_single_pool_element" => {
            let Some(loc) = &el.location else {
                return Ok(None);
            };
            let Some(tpl) = templates.get(data, &data.root, loc)? else {
                return Ok(None);
            };
            Ok(Some((tpl, el)))
        }
        "list_pool_element" => {
            for child in &el.children {
                if let Some(found) = element_template(data, templates, child)? {
                    return Ok(Some(found));
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

fn shuffled_element_jigsaws(
    data: &VanillaData,
    templates: &mut TemplateCache,
    el: &PoolElementSpec,
    pos: BlockPos,
    rotation: Rotation,
    rng: &mut WorldgenRandom,
) -> WorldResult<Vec<JigsawInfo>> {
    match element_template(data, templates, el)? {
        Some((tpl, _)) => Ok(tpl.shuffled_jigsaws(data, pos, rotation, rng)),
        None => Ok(Vec::new()),
    }
}

fn pool_elements<'a>(
    pools: &'a BTreeMap<String, TemplatePoolSpec>,
    pool_id: &str,
    rng: &mut WorldgenRandom,
) -> Vec<&'a PoolElementSpec> {
    let Some(pool) = pools.get(pool_id) else {
        return Vec::new();
    };
    let mut indices = pool.expanded.clone();
    for i in (1..indices.len()).rev() {
        let j = rng.next_int_bound(i as i32 + 1) as usize;
        indices.swap(i, j);
    }
    indices
        .into_iter()
        .filter_map(|i| pool.elements.get(i))
        .collect()
}

fn pool_max_size(
    data: &VanillaData,
    templates: &mut TemplateCache,
    pools: &BTreeMap<String, TemplatePoolSpec>,
    pool_id: &str,
) -> WorldResult<i32> {
    let Some(pool) = pools.get(pool_id) else {
        return Ok(0);
    };
    let mut max = 0i32;
    for el in &pool.elements {
        if let Some((tpl, _)) = element_template(data, templates, el)? {
            max = max.max(
                tpl.bounding_box(BlockPos::new(0, 0, 0), Rotation::None)
                    .y_span(),
            );
        }
    }
    Ok(max)
}

fn surface_height(region: &Region<'_>, x: i32, z: i32) -> i32 {
    region.get_height(HeightmapKind::WorldSurfaceWg, x, z)
}

#[allow(clippy::too_many_arguments)]
pub fn add_pieces(
    data: &VanillaData,
    region: &Region<'_>,
    templates: &mut TemplateCache,
    pools: &BTreeMap<String, TemplatePoolSpec>,
    processor_registry: &BTreeMap<String, ProcessorListSpec>,
    spec: &StructureSpec,
    origin: BlockPos,
    rng: &mut WorldgenRandom,
) -> WorldResult<Option<JigsawResult>> {
    let aliases = AliasLookup::new(spec);
    let start_pool_id = aliases.lookup(spec.start_pool.as_deref().unwrap_or(""), rng);
    let Some(start_pool) = pools.get(&start_pool_id) else {
        return Ok(None);
    };
    if start_pool.expanded.is_empty() {
        return Ok(None);
    }
    let el_idx = start_pool.expanded[rng.next_int_bound(start_pool.expanded.len() as i32) as usize];
    let Some(start_el) = start_pool.elements.get(el_idx) else {
        return Ok(None);
    };
    let Some((start_tpl, start_el_ref)) = element_template(data, templates, start_el)? else {
        return Ok(None);
    };
    let start_rotation = Rotation::random(rng);

    // start_jigsaw_name：将指定名称的拼图点对齐到 origin。
    let anchor = if let Some(wanted) = &spec.start_jigsaw_name {
        let wanted = wanted.rsplit(':').next().unwrap_or(wanted);
        let jigsaws = start_tpl.shuffled_jigsaws(data, origin, start_rotation, rng);
        jigsaws.iter().find(|j| j.name == wanted).map(|j| j.pos)
    } else {
        Some(origin)
    };
    let Some(anchor) = anchor else {
        return Ok(None);
    };
    let offset = anchor.subtract(origin);
    let mut piece_pos = origin.subtract(offset);

    let bb0 = start_tpl.bounding_box(piece_pos, start_rotation);
    let (cx, cz) = bb0.center_xz();
    let mut y = piece_pos.y;
    if let Some(hm) = spec.project_start_to_heightmap {
        let h = match hm {
            HeightmapKind::OceanFloorWg => region.get_height(HeightmapKind::OceanFloorWg, cx, cz),
            _ => surface_height(region, cx, cz),
        };
        y = origin.y + h;
    }
    let ground_y = bb0.min_y;
    piece_pos = piece_pos.offset(0, y - ground_y, 0);
    if spec.dimension_padding_bottom > 0
        && piece_pos.y < region.min_y + spec.dimension_padding_bottom
    {
        return Ok(None);
    }
    if spec.dimension_padding_top > 0 && piece_pos.y > region.max_y - spec.dimension_padding_top {
        return Ok(None);
    }

    let stub = BlockPos::new(cx, y + offset.y, cz);
    let processors = crate::structure::pieces::resolve_processors(
        start_el_ref.processors.as_deref(),
        start_el_ref.inline_processors.as_ref(),
        processor_registry,
    );
    let mut root_piece = StructurePiece::template(
        start_el_ref.location.clone().unwrap_or_default(),
        piece_pos,
        start_rotation,
        processors,
        start_el_ref.projection,
        spec.liquid_settings,
    );
    root_piece.bounding_box = start_tpl.bounding_box(piece_pos, start_rotation);
    root_piece.ground_level_delta = 0;

    let mut pieces = vec![root_piece.clone()];
    let mut occupied: HashSet<(i32, i32, i32)> = HashSet::new();
    for p in start_tpl.solid_positions(piece_pos, start_rotation) {
        occupied.insert((p.x, p.y, p.z));
    }
    let max_depth = spec.max_depth.max(0);
    let max_h = spec.max_distance_horizontal.clamp(0, 128);
    let max_v = spec.max_distance_vertical.clamp(0, 128);
    let global_free = BoundingBox {
        min_x: stub.x - max_h,
        min_y: stub.y - max_v,
        min_z: stub.z - max_h,
        max_x: stub.x + max_h,
        max_y: stub.y + max_v,
        max_z: stub.z + max_h,
    };

    let mut queue: BinaryHeap<PieceState> = BinaryHeap::new();
    let mut seq = 0u64;
    queue.push(PieceState {
        piece: root_piece.clone(),
        element: start_el_ref.clone(),
        free: Some(global_free),
        depth: 0,
        priority: 0,
        seq,
    });
    seq += 1;

    while let Some(state) = queue.pop() {
        if state.depth >= max_depth {
            continue;
        }
        let is_rigid = state.element.projection == Projection::Rigid;
        let min_y = state.piece.bounding_box.min_y;
        let jigsaws = shuffled_element_jigsaws(
            data,
            templates,
            &state.element,
            state.piece.pos,
            state.piece.rotation,
            rng,
        )?;
        let mut pending: VecDeque<PieceState> = VecDeque::new();

        for parent in &jigsaws {
            let front = parent.front;
            let attach = parent.pos.relative(front);
            let parent_dy = parent.pos.y - min_y;
            let target_pool_id = aliases.lookup(&parent.pool, rng);
            let Some(target_pool) = pools.get(&target_pool_id) else {
                continue;
            };
            if target_pool.expanded.is_empty() && target_pool.fallback == "minecraft:empty" {
                continue;
            }
            let fallback_id = aliases.lookup(&target_pool.fallback, rng);
            let inside = state.piece.bounding_box.contains(attach);
            let free_shape = if inside {
                state.piece.bounding_box.inflate(1)
            } else {
                state.free.unwrap_or(global_free)
            };
            let mut candidates: Vec<&PoolElementSpec> = Vec::new();
            if state.depth != max_depth {
                candidates.extend(pool_elements(pools, &target_pool_id, rng));
            }
            candidates.extend(pool_elements(pools, &fallback_id, rng));
            let placement_priority = parent.placement_priority;

            for cand in candidates {
                let Some((cand_tpl, cand_el)) = element_template(data, templates, cand)? else {
                    continue;
                };
                for rot in Rotation::shuffled(rng) {
                    let child_jigsaws = shuffled_element_jigsaws(
                        data,
                        templates,
                        cand_el,
                        BlockPos::new(0, 0, 0),
                        rot,
                        rng,
                    )?;
                    let bb_at_zero = cand_tpl.bounding_box(BlockPos::new(0, 0, 0), rot);
                    let mut expansion = 0i32;
                    if spec.use_expansion_hack && bb_at_zero.y_span() <= 16 {
                        expansion = 1 + bb_at_zero.y_span();
                        for j in &child_jigsaws {
                            if !bb_at_zero.contains(j.pos.relative(j.front)) {
                                continue;
                            }
                            let pid = aliases.lookup(&j.pool, rng);
                            let fid = pools
                                .get(&pid)
                                .map(|p| p.fallback.clone())
                                .unwrap_or_default();
                            let fid = aliases.lookup(&fid, rng);
                            expansion = expansion.max(
                                1 + pool_max_size(data, templates, pools, &pid)?
                                    .max(pool_max_size(data, templates, pools, &fid)?),
                            );
                        }
                    }
                    for child in &child_jigsaws {
                        if !parent.can_attach(child) {
                            continue;
                        }
                        let child_pos = attach.subtract(child.pos);
                        let mut candidate_bb = cand_tpl.bounding_box(child_pos, rot);
                        let cand_min_y = candidate_bb.min_y;
                        let cand_is_rigid = cand_el.projection == Projection::Rigid;
                        let child_jigsaw_y = child.pos.y;
                        let delta_y = parent_dy - child_jigsaw_y + front.step_y();
                        let y_offset = if is_rigid && cand_is_rigid {
                            min_y + delta_y
                        } else {
                            surface_height(region, attach.x, attach.z) - child_jigsaw_y
                        };
                        let shift = y_offset - cand_min_y;
                        let cand_pos = child_pos.offset(0, shift, 0);
                        candidate_bb = candidate_bb.moved(0, shift, 0);
                        if expansion > 0 {
                            candidate_bb.max_y =
                                candidate_bb.max_y.max(candidate_bb.min_y + expansion - 1);
                        }
                        // 体积约束：候选件必须落在允许空间内（0.25 内缩的近似）。
                        if !candidate_bb.inflate(-1).is_subset_of(free_shape.inflate(1)) {
                            continue;
                        }
                        // 防重叠：候选件的实心方块不得与已放置件重合。
                        let solids = cand_tpl.solid_positions(cand_pos, rot);
                        if solids.iter().any(|p| occupied.contains(&(p.x, p.y, p.z))) {
                            continue;
                        }
                        let ground_level_delta = if cand_is_rigid {
                            state.piece.ground_level_delta - delta_y
                        } else {
                            0
                        };
                        let processors = crate::structure::pieces::resolve_processors(
                            cand_el.processors.as_deref(),
                            cand_el.inline_processors.as_ref(),
                            processor_registry,
                        );
                        let mut piece = StructurePiece::template(
                            cand_el.location.clone().unwrap_or_default(),
                            cand_pos,
                            rot,
                            processors,
                            cand_el.projection,
                            cand_el
                                .override_liquid_settings
                                .unwrap_or(spec.liquid_settings),
                        );
                        piece.bounding_box = candidate_bb;
                        piece.ground_level_delta = ground_level_delta;
                        for p in &solids {
                            occupied.insert((p.x, p.y, p.z));
                        }
                        pieces.push(piece.clone());
                        pending.push_back(PieceState {
                            piece,
                            element: cand_el.clone(),
                            free: Some(global_free),
                            depth: state.depth + 1,
                            priority: placement_priority,
                            seq,
                        });
                        seq += 1;
                    }
                }
            }
        }
        for p in pending {
            queue.push(p);
        }
    }
    Ok(Some(JigsawResult { pieces, stub }))
}

impl BoundingBox {
    fn is_subset_of(self, other: Self) -> bool {
        self.min_x >= other.min_x
            && self.max_x <= other.max_x
            && self.min_y >= other.min_y
            && self.max_y <= other.max_y
            && self.min_z >= other.min_z
            && self.max_z <= other.max_z
    }
}
