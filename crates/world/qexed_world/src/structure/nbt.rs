//! `data/minecraft/structure/**/*.nbt` 模板读取（26.4.1 命名 NBT）。
//!
//! `StructureTemplate.loadFrom` 等价：`size`、`palette`（或 `palettes`）、
//! `blocks`（`pos` / `state` / `nbt`）、`entities`，并提取 jigsaw 方块信息。

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use qexed_nbt::{Tag, from_file};

use crate::data::VanillaData;
use crate::error::{WorldError, WorldResult};
use crate::structure::{BlockPos, BoundingBox, JigsawInfo, Joint, Rotation, orientation_facing};

#[derive(Debug, Clone)]
pub struct TemplateBlock {
    pub pos: BlockPos,
    pub state: u32,
    pub nbt: Option<Tag>,
}

#[derive(Debug, Clone)]
pub struct StructureTemplate {
    pub location: String,
    pub size: [i32; 3],
    pub blocks: Vec<TemplateBlock>,
    pub jigsaws: Vec<JigsawInfo>,
    pub solid_offsets: Vec<BlockPos>,
}

impl StructureTemplate {
    pub fn load(data: &VanillaData, root: &std::path::Path, location: &str) -> WorldResult<Self> {
        let path = template_path(root, location);
        let (_, root_tag) = from_file(&path)
            .map_err(|e| WorldError::Data(format!("structure template {location}: {e}")))?;
        Self::from_tag(data, location, &root_tag)
    }

    pub fn from_tag(data: &VanillaData, location: &str, tag: &Tag) -> WorldResult<Self> {
        let obj = compound(tag).ok_or_else(|| {
            WorldError::Data(format!("structure template {location}: root not compound"))
        })?;
        let size_arr = obj.get("size").map(list).unwrap_or_default();
        let size = [
            int_at(&size_arr, 0),
            int_at(&size_arr, 1),
            int_at(&size_arr, 2),
        ];
        let blocks_arr = obj.get("blocks").map(list).unwrap_or_default();
        let palettes = obj.get("palettes").map(list);
        let primary_palette = if let Some(palettes) = palettes {
            palettes.first().map_or(Vec::new(), |p| list(p))
        } else {
            obj.get("palette").map(list).unwrap_or_default()
        };
        // 与 NbtUtils.readBlockState 对齐：name + properties -> 全局 state id。
        let palette: Vec<u32> = primary_palette
            .iter()
            .map(|p| {
                let po = compound(p)?;
                let name = str_field(po, "id")?;
                let props = po
                    .get("properties")
                    .and_then(compound)
                    .map(|m| {
                        m.iter()
                            .map(|(k, v)| (k.as_str(), str_val(v).unwrap_or("")))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                data.blocks.state(name, &props)
            })
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default();

        let mut blocks = Vec::with_capacity(blocks_arr.len());
        let mut jigsaws = Vec::new();
        let mut solid_offsets = Vec::new();
        for b in &blocks_arr {
            let Some(bo) = compound(b) else { continue };
            let pos_arr = bo.get("pos").map_or(Vec::new(), list);
            let pos = BlockPos::new(
                int_at(&pos_arr, 0),
                int_at(&pos_arr, 1),
                int_at(&pos_arr, 2),
            );
            let state_idx = int_field(bo, "state") as usize;
            let Some(&state) = palette.get(state_idx) else {
                continue;
            };
            let nbt = bo.get("nbt").cloned();
            let name = data.blocks.name(state);
            if name == "minecraft:structure_block" {
                continue;
            }
            if name == "minecraft:jigsaw"
                && let Some(info) = parse_jigsaw(data, pos, state, nbt.as_ref())
            {
                jigsaws.push(info);
            }
            if data.blocks.collision_full_block(state) {
                solid_offsets.push(pos);
            }
            blocks.push(TemplateBlock { pos, state, nbt });
        }
        // 与 `StructureTemplate.buildInfoList` 一致：按 Y -> X -> Z 排序，
        // 使 processor 的随机序列与写入顺序稳定。
        blocks.sort_by_key(|b| (b.pos.y, b.pos.x, b.pos.z));
        solid_offsets.sort_unstable_by_key(|p| (p.y, p.x, p.z));
        Ok(Self {
            location: location.to_string(),
            size,
            blocks,
            jigsaws,
            solid_offsets,
        })
    }

    pub fn rotated_size(&self, rotation: Rotation) -> [i32; 3] {
        match rotation {
            Rotation::Clockwise90 | Rotation::Counterclockwise90 => {
                [self.size[2], self.size[1], self.size[0]]
            }
            _ => self.size,
        }
    }

    /// `StructureTemplate.getJigsaws(pos, rotation)` + `Util.shuffle` +
    /// `SinglePoolElement.sortBySelectionPriority`（selection_priority 降序）。
    pub fn shuffled_jigsaws(
        &self,
        data: &VanillaData,
        pos: BlockPos,
        rotation: Rotation,
        rng: &mut crate::noise::random::WorldgenRandom,
    ) -> Vec<JigsawInfo> {
        let mut out: Vec<JigsawInfo> = self
            .jigsaws
            .iter()
            .map(|j| {
                let (rx, ry, rz) = rotation.rotate_pos(j.pos.x, j.pos.y, j.pos.z);
                let front = rotation.rotate_dir(j.front);
                JigsawInfo {
                    pos: pos.offset(rx, ry, rz),
                    name: j.name.clone(),
                    target: j.target.clone(),
                    pool: j.pool.clone(),
                    final_state: j.final_state,
                    joint: j.joint,
                    placement_priority: j.placement_priority,
                    selection_priority: j.selection_priority,
                    front,
                    top: j.top,
                }
            })
            .collect();
        // Fisher-Yates，随后按 selection_priority 稳定降序（与 Java List.sort 一致）。
        for i in (1..out.len()).rev() {
            let j = rng.next_int_bound(i as i32 + 1) as usize;
            out.swap(i, j);
        }
        out.sort_by_key(|j| std::cmp::Reverse(j.selection_priority));
        let _ = data;
        out
    }

    pub fn bounding_box(&self, pos: BlockPos, rotation: Rotation) -> BoundingBox {
        let mut bb = BoundingBox {
            min_x: i32::MAX,
            min_y: i32::MAX,
            min_z: i32::MAX,
            max_x: i32::MIN,
            max_y: i32::MIN,
            max_z: i32::MIN,
        };
        for b in &self.blocks {
            let (rx, ry, rz) = rotation.rotate_pos(b.pos.x, b.pos.y, b.pos.z);
            let p = pos.offset(rx, ry, rz);
            bb.min_x = bb.min_x.min(p.x);
            bb.min_y = bb.min_y.min(p.y);
            bb.min_z = bb.min_z.min(p.z);
            bb.max_x = bb.max_x.max(p.x);
            bb.max_y = bb.max_y.max(p.y);
            bb.max_z = bb.max_z.max(p.z);
        }
        if bb.min_x == i32::MAX {
            BoundingBox::from_pos_size(pos, self.rotated_size(rotation))
        } else {
            bb
        }
    }

    pub fn solid_positions(&self, pos: BlockPos, rotation: Rotation) -> Vec<BlockPos> {
        self.solid_offsets
            .iter()
            .map(|p| {
                let (rx, ry, rz) = rotation.rotate_pos(p.x, p.y, p.z);
                pos.offset(rx, ry, rz)
            })
            .collect()
    }
}

fn parse_jigsaw(
    data: &VanillaData,
    pos: BlockPos,
    state: u32,
    nbt: Option<&Tag>,
) -> Option<JigsawInfo> {
    let obj = compound(nbt?)?;
    let orientation = data
        .blocks
        .prop_str(state, "orientation")
        .unwrap_or("north_up");
    let (front, top) = orientation_facing(orientation);
    let joint = str_field(obj, "joint")
        .map(Joint::from_name)
        .unwrap_or_else(|| Joint::default_for(front));
    let final_state = str_field(obj, "final_state").and_then(|s| {
        if s.starts_with("minecraft:structure_void") {
            None
        } else {
            data.blocks.state_from_string(s)
        }
    });
    Some(JigsawInfo {
        pos,
        name: str_field(obj, "name").unwrap_or("").to_string(),
        target: str_field(obj, "target").unwrap_or("").to_string(),
        pool: str_field(obj, "pool").unwrap_or("").to_string(),
        final_state,
        joint,
        placement_priority: int_field(obj, "placement_priority"),
        selection_priority: int_field(obj, "selection_priority"),
        front,
        top,
    })
}

/// 模板文件缓存，按 `minecraft:<path>`（或带命名空间的完整 id）索引。
#[derive(Debug, Default, Clone)]
pub struct TemplateCache {
    templates: HashMap<String, Arc<StructureTemplate>>,
    missing: BTreeMap<String, ()>,
}

impl TemplateCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(
        &mut self,
        data: &VanillaData,
        root: &std::path::Path,
        location: &str,
    ) -> WorldResult<Option<Arc<StructureTemplate>>> {
        let key = normalize_location(location);
        if let Some(t) = self.templates.get(&key) {
            return Ok(Some(Arc::clone(t)));
        }
        if self.missing.contains_key(&key) {
            return Ok(None);
        }
        let path = template_path(root, &key);
        if !path.is_file() {
            self.missing.insert(key, ());
            return Ok(None);
        }
        match StructureTemplate::load(data, root, &key) {
            Ok(t) => {
                let arc = Arc::new(t);
                self.templates.insert(key, Arc::clone(&arc));
                Ok(Some(arc))
            }
            Err(e) => {
                self.missing.insert(key, ());
                Err(e)
            }
        }
    }

    pub fn len(&self) -> usize {
        self.templates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }
}

pub fn normalize_location(location: &str) -> String {
    let path = location.split_once(':').map(|(_, p)| p).unwrap_or(location);
    if path.starts_with("structure/") {
        format!("minecraft:{path}")
    } else {
        format!("minecraft:{path}")
    }
}

/// `data/minecraft/structure/<path>.nbt`。
pub fn template_path(root: &std::path::Path, location: &str) -> PathBuf {
    let path = location.split_once(':').map(|(_, p)| p).unwrap_or(location);
    root.join("data")
        .join("minecraft")
        .join("structure")
        .join(format!("{path}.nbt"))
}

pub fn compound(t: &Tag) -> Option<&HashMap<String, Tag>> {
    match t {
        Tag::Compound(map) => Some(map),
        _ => None,
    }
}

pub fn list(t: &Tag) -> Vec<&Tag> {
    match t {
        Tag::List(_, items) => items.iter().collect(),
        _ => Vec::new(),
    }
}

pub fn str_val(t: &Tag) -> Option<&str> {
    match t {
        Tag::String(s) => Some(s),
        _ => None,
    }
}

pub fn str_field<'a>(obj: &'a HashMap<String, Tag>, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(str_val)
}

pub fn int_field(obj: &HashMap<String, Tag>, key: &str) -> i32 {
    match obj.get(key) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        Some(Tag::Long(v)) => *v as i32,
        _ => 0,
    }
}

pub fn int_at(arr: &[&Tag], index: usize) -> i32 {
    match arr.get(index) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        Some(Tag::Long(v)) => *v as i32,
        _ => 0,
    }
}
