//! 26.4.1（协议 779）光照引擎：天空光 / 方块光、静态属性表与增量更新。
//!
//! 属性表由 `joined-26.4.1.jar` 的 `BlockState.getLightEmission()` /
//! `BlockState.getLightDampening()` 对 `Block.BLOCK_STATE_REGISTRY` 全量 37,840 个状态导出，
//! 与 `registry_779.gz` 的状态顺序逐项一致（仅 0/1/15 三档衰减）。
//! 传播规则对齐 `LightEngine.getOpacity`（`max(1, dampening)`）与
//! `SkyLightEngine`/`BlockLightEngine`：直射天空光在 dampening==0 的列中为 15，
//! 横向/斜向每格衰减至少 1；不透明方块 dampening=15 阻断传播。

use std::sync::OnceLock;

use crate::codec::{CHUNK_HEIGHT, CHUNK_VOLUME, MIN_Y, SECTION_COUNT};

/// 每个 16³ section 的 4-bit nibble 数组字节数。
pub const LIGHT_SECTION_BYTES: usize = 2048;
/// 协议光照段数：世界 24 段 + 上下各 1 个 padding 段（`LevelLightEngine`）。
pub const LIGHT_SECTION_COUNT: usize = SECTION_COUNT + 2;
pub const MAX_LIGHT: u8 = 15;
const BLOCK_STATE_COUNT: usize = 37_840;
/// 调用方用该哨兵表示未加载区块：按不透明（dampening=15、emission=0）保守处理。
pub(crate) const UNLOADED_STATE: u32 = u32::MAX;
const REGION_RADIUS: i32 = 15;
const REGION_WIDTH: usize = (2 * REGION_RADIUS + 1) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightProps {
    pub emission: u8,
    pub dampening: u8,
}

impl LightProps {
    pub const AIR: Self = Self {
        emission: 0,
        dampening: 0,
    };
    pub const OPAQUE: Self = Self {
        emission: 0,
        dampening: 15,
    };

    #[inline]
    pub const fn opacity(self) -> u8 {
        if self.dampening > 1 { self.dampening } else { 1 }
    }

    #[inline]
    pub const fn packed(self) -> u8 {
        ((self.emission & 0x0f) << 4) | (self.dampening & 0x0f)
    }

    #[inline]
    pub const fn from_packed(value: u8) -> Self {
        Self {
            emission: value >> 4,
            dampening: value & 0x0f,
        }
    }
}

static PROPS: OnceLock<Vec<LightProps>> = OnceLock::new();

#[inline]
fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => 0,
    }
}

fn apply_bitset(hex: &str, props: &mut [LightProps], dampening: u8) {
    let bytes = hex.as_bytes();
    for (byte_index, chunk) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let packed = (hex_nibble(chunk[0]) << 4) | hex_nibble(chunk[1]);
        for bit in 0..8 {
            if packed & (1 << bit) != 0 {
                let state_id = byte_index * 8 + bit;
                if let Some(entry) = props.get_mut(state_id) {
                    entry.dampening = dampening;
                }
            }
        }
    }
}

fn build_props() -> Vec<LightProps> {
    let mut props = vec![LightProps::AIR; BLOCK_STATE_COUNT];
    for &(state_id, emission) in EMISSION_STATES {
        if let Some(entry) = props.get_mut(state_id as usize) {
            entry.emission = emission;
        }
    }
    apply_bitset(DAMP_15_HEX, &mut props, 15);
    apply_bitset(DAMP_1_HEX, &mut props, 1);
    props
}

#[inline]
pub fn props(state_id: u32) -> LightProps {
    if state_id == UNLOADED_STATE {
        return LightProps::OPAQUE;
    }
    PROPS
        .get_or_init(build_props)
        .get(state_id as usize)
        .copied()
        .unwrap_or(LightProps::OPAQUE)
}

#[inline]
pub fn light_emission(state_id: u32) -> u8 {
    props(state_id).emission
}

#[inline]
pub fn light_dampening(state_id: u32) -> u8 {
    props(state_id).dampening
}

#[inline]
pub fn light_props_changed(old_state: u32, new_state: u32) -> bool {
    props(old_state) != props(new_state)
}

#[inline]
fn packed_opacity(packed: u8) -> u8 {
    let dampening = packed & 0x0f;
    if dampening > 1 { dampening } else { 1 }
}

#[inline]
fn packed_emission(packed: u8) -> u8 {
    packed >> 4
}

/// 一个区块的完整光照缓存（未打包的 u8 等级数组，索引与 `ChunkData::blocks` 相同）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkLight {
    pub sky: Vec<u8>,
    pub block: Vec<u8>,
}

impl Default for ChunkLight {
    fn default() -> Self {
        Self {
            sky: vec![0; CHUNK_VOLUME],
            block: vec![0; CHUNK_VOLUME],
        }
    }
}

#[inline]
fn for_each_chunk_neighbor(index: usize, mut visit: impl FnMut(usize)) {
    let x = index & 15;
    let z = (index >> 4) & 15;
    let y = index >> 8;
    if x > 0 {
        visit(index - 1);
    }
    if x < 15 {
        visit(index + 1);
    }
    if z > 0 {
        visit(index - 16);
    }
    if z < 15 {
        visit(index + 16);
    }
    if y > 0 {
        visit(index - 256);
    }
    if y < CHUNK_HEIGHT as usize - 1 {
        visit(index + 256);
    }
}

#[inline]
fn for_each_region_neighbor(index: usize, height: usize, mut visit: impl FnMut(usize)) {
    let x = index % REGION_WIDTH;
    let rest = index / REGION_WIDTH;
    let z = rest % REGION_WIDTH;
    let y = rest / REGION_WIDTH;
    if x > 0 {
        visit(index - 1);
    }
    if x + 1 < REGION_WIDTH {
        visit(index + 1);
    }
    if z > 0 {
        visit(index - REGION_WIDTH);
    }
    if z + 1 < REGION_WIDTH {
        visit(index + REGION_WIDTH);
    }
    if y > 0 {
        visit(index - REGION_WIDTH * REGION_WIDTH);
    }
    if y + 1 < height {
        visit(index + REGION_WIDTH * REGION_WIDTH);
    }
}

fn compute_chunk_sky(props: &[u8]) -> Vec<u8> {
    let mut sky = vec![0u8; CHUNK_VOLUME];
    for z in 0..16usize {
        for x in 0..16usize {
            for y_index in (0..CHUNK_HEIGHT as usize).rev() {
                let index = y_index * 256 + z * 16 + x;
                if props[index] & 0x0f == 0 {
                    sky[index] = MAX_LIGHT;
                } else {
                    break;
                }
            }
        }
    }
    let mut queue: Vec<usize> = Vec::new();
    for index in 0..CHUNK_VOLUME {
        let level = sky[index];
        if level <= 1 {
            continue;
        }
        let mut improves = false;
        for_each_chunk_neighbor(index, |neighbor| {
            if !improves {
                let candidate = level.saturating_sub(packed_opacity(props[neighbor]));
                if candidate > sky[neighbor] {
                    improves = true;
                }
            }
        });
        if improves {
            queue.push(index);
        }
    }
    let mut head = 0usize;
    while head < queue.len() {
        let index = queue[head];
        head += 1;
        let level = sky[index];
        if level <= 1 {
            continue;
        }
        for_each_chunk_neighbor(index, |neighbor| {
            let candidate = level.saturating_sub(packed_opacity(props[neighbor]));
            if candidate > sky[neighbor] {
                sky[neighbor] = candidate;
                if candidate > 1 {
                    queue.push(neighbor);
                }
            }
        });
    }
    sky
}

fn compute_chunk_block(props: &[u8]) -> Vec<u8> {
    let mut block = vec![0u8; CHUNK_VOLUME];
    let mut queue: Vec<usize> = Vec::new();
    for index in 0..CHUNK_VOLUME {
        let emission = packed_emission(props[index]);
        if emission > 0 {
            block[index] = emission;
            if emission > 1 {
                queue.push(index);
            }
        }
    }
    let mut head = 0usize;
    while head < queue.len() {
        let index = queue[head];
        head += 1;
        let level = block[index];
        if level <= 1 {
            continue;
        }
        for_each_chunk_neighbor(index, |neighbor| {
            let candidate = level.saturating_sub(packed_opacity(props[neighbor]));
            if candidate > block[neighbor] {
                block[neighbor] = candidate;
                if candidate > 1 {
                    queue.push(neighbor);
                }
            }
        });
    }
    block
}

/// 独立区块光照计算：区块外部按不透明边界保守处理（完整高度图与常见地形无接缝）。
pub fn compute_chunk_light(blocks: &[u32]) -> ChunkLight {
    let mut packed_props = Vec::with_capacity(CHUNK_VOLUME);
    for &state_id in blocks {
        packed_props.push(props(state_id).packed());
    }
    ChunkLight {
        sky: compute_chunk_sky(&packed_props),
        block: compute_chunk_block(&packed_props),
    }
}

/// 单格光照变化（世界坐标与新的 0..=15 等级）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightChange {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub level: u8,
}

fn region_y_bounds(y0: i32, y1: i32) -> (i32, usize) {
    let lo = y0.max(MIN_Y);
    let hi = y1.min(MIN_Y + CHUNK_HEIGHT - 1);
    if hi < lo {
        (lo, 0)
    } else {
        (lo, (hi - lo + 1) as usize)
    }
}

fn build_region<B, L>(
    gx: i32,
    gz: i32,
    y0: i32,
    height: usize,
    get_block: &B,
    get_light: &L,
) -> (Vec<u8>, Vec<u8>)
where
    B: Fn(i32, i32, i32) -> u32,
    L: Fn(i32, i32, i32) -> u8,
{
    let x0 = gx - REGION_RADIUS;
    let z0 = gz - REGION_RADIUS;
    let volume = REGION_WIDTH * REGION_WIDTH * height;
    let mut region_props = Vec::with_capacity(volume);
    let mut levels = Vec::with_capacity(volume);
    for yi in 0..height {
        let y = y0 + yi as i32;
        for zi in 0..REGION_WIDTH {
            let z = z0 + zi as i32;
            for xi in 0..REGION_WIDTH {
                let x = x0 + xi as i32;
                region_props.push(props(get_block(x, y, z)).packed());
                levels.push(get_light(x, y, z));
            }
        }
    }
    (region_props, levels)
}

#[allow(clippy::too_many_arguments)]
fn seed_boundary_light<L>(
    levels: &mut [u8],
    props: &[u8],
    gx: i32,
    gz: i32,
    y0: i32,
    height: usize,
    get_light: &L,
    inc: &mut Vec<usize>,
) where
    L: Fn(i32, i32, i32) -> u8,
{
    if height == 0 {
        return;
    }
    let x0 = gx - REGION_RADIUS;
    let z0 = gz - REGION_RADIUS;
    let mut consider = |idx: usize, out: u8, inc: &mut Vec<usize>| {
        if out == 0 {
            return;
        }
        let candidate = out.saturating_sub(packed_opacity(props[idx]));
        if candidate > levels[idx] {
            levels[idx] = candidate;
            if candidate > 1 {
                inc.push(idx);
            }
        }
    };
    for yi in 0..height {
        let y = y0 + yi as i32;
        let y_base = yi * REGION_WIDTH * REGION_WIDTH;
        for zi in 0..REGION_WIDTH {
            let z = z0 + zi as i32;
            for xi in 0..REGION_WIDTH {
                let x = x0 + xi as i32;
                let idx = y_base + zi * REGION_WIDTH + xi;
                if xi == 0 {
                    consider(idx, get_light(x - 1, y, z), inc);
                }
                if xi + 1 == REGION_WIDTH {
                    consider(idx, get_light(x + 1, y, z), inc);
                }
                if zi == 0 {
                    consider(idx, get_light(x, y, z - 1), inc);
                }
                if zi + 1 == REGION_WIDTH {
                    consider(idx, get_light(x, y, z + 1), inc);
                }
                if yi == 0 {
                    consider(idx, get_light(x, y - 1, z), inc);
                }
                if yi + 1 == height {
                    consider(idx, get_light(x, y + 1, z), inc);
                }
            }
        }
    }
}

fn collect_region_changes(
    old_levels: &[u8],
    new_levels: &[u8],
    gx: i32,
    gz: i32,
    y0: i32,
    height: usize,
) -> Vec<LightChange> {
    let x0 = gx - REGION_RADIUS;
    let z0 = gz - REGION_RADIUS;
    let mut changes = Vec::new();
    for yi in 0..height {
        let y = y0 + yi as i32;
        for zi in 0..REGION_WIDTH {
            let z = z0 + zi as i32;
            let row = (yi * REGION_WIDTH + zi) * REGION_WIDTH;
            for xi in 0..REGION_WIDTH {
                let idx = row + xi;
                if old_levels[idx] != new_levels[idx] {
                    changes.push(LightChange {
                        x: x0 + xi as i32,
                        y,
                        z,
                        level: new_levels[idx],
                    });
                }
            }
        }
    }
    changes
}

fn neighbors_low_light<L>(x: i32, y: i32, z: i32, get_light: &L) -> bool
where
    L: Fn(i32, i32, i32) -> u8,
{
    const DIRS: [(i32, i32, i32); 6] = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    DIRS.iter()
        .all(|&(dx, dy, dz)| get_light(x + dx, y + dy, z + dz) <= 1)
}

/// 方块光在编辑点附近 `±15` 立方区域增量重算。
pub fn recompute_block_light_edit<B, L>(
    gx: i32,
    gy: i32,
    gz: i32,
    old_state: u32,
    new_state: u32,
    get_block: B,
    get_light: L,
) -> Vec<LightChange>
where
    B: Fn(i32, i32, i32) -> u32,
    L: Fn(i32, i32, i32) -> u8,
{
    let old_emission = props(old_state).emission;
    let new_emission = props(new_state).emission;
    if old_emission == 0
        && new_emission == 0
        && get_light(gx, gy, gz) == 0
        && neighbors_low_light(gx, gy, gz, &get_light)
    {
        return Vec::new();
    }
    let (y0, height) = region_y_bounds(gy - REGION_RADIUS, gy + REGION_RADIUS);
    if height == 0 {
        return Vec::new();
    }
    let (region_props, old_levels) =
        build_region(gx, gz, y0, height, &get_block, &get_light);
    let mut levels = old_levels.clone();
    let pos_y = (gy - y0) as usize;
    let pos_idx =
        (pos_y * REGION_WIDTH + REGION_RADIUS as usize) * REGION_WIDTH + REGION_RADIUS as usize;
    let base_new = props(new_state).emission;

    let mut dec: Vec<(usize, u8)> = Vec::new();
    let mut inc: Vec<usize> = Vec::new();
    let old_level = levels[pos_idx];
    levels[pos_idx] = base_new;
    if old_level > base_new {
        dec.push((pos_idx, old_level));
    }
    if base_new > 1 {
        inc.push(pos_idx);
    }

    let mut head = 0usize;
    while head < dec.len() {
        let (index, from_level) = dec[head];
        head += 1;
        let bound = from_level.saturating_sub(1);
        for_each_region_neighbor(index, height, |neighbor| {
            let level = levels[neighbor];
            if level == 0 || level > bound {
                if level > 1 {
                    inc.push(neighbor);
                }
                return;
            }
            let base = packed_emission(region_props[neighbor]);
            if level > base {
                levels[neighbor] = base;
                dec.push((neighbor, level));
                if base > 1 {
                    inc.push(neighbor);
                }
            } else if level > 1 {
                inc.push(neighbor);
            }
        });
    }

    seed_boundary_light(
        &mut levels,
        &region_props,
        gx,
        gz,
        y0,
        height,
        &get_light,
        &mut inc,
    );
    if levels[pos_idx] > 1 {
        inc.push(pos_idx);
    }
    for_each_region_neighbor(pos_idx, height, |neighbor| {
        if levels[neighbor] > 1 {
            inc.push(neighbor);
        }
    });

    let mut head = 0usize;
    while head < inc.len() {
        let index = inc[head];
        head += 1;
        let level = levels[index];
        if level <= 1 {
            continue;
        }
        for_each_region_neighbor(index, height, |neighbor| {
            let candidate = level.saturating_sub(packed_opacity(region_props[neighbor]));
            if candidate > levels[neighbor] {
                levels[neighbor] = candidate;
                if candidate > 1 {
                    inc.push(neighbor);
                }
            }
        });
    }

    collect_region_changes(
        &old_levels,
        &levels,
        gx,
        gz,
        y0,
        height,
    )
}

fn direct_low_y<B>(
    gx: i32,
    gy: i32,
    gz: i32,
    at_gy_state: u32,
    get_block: &B,
) -> Option<i32>
where
    B: Fn(i32, i32, i32) -> u32,
{
    let mut low = None;
    let mut y = gy;
    while y >= MIN_Y {
        let state = if y == gy {
            at_gy_state
        } else {
            get_block(gx, y, gz)
        };
        if props(state).dampening == 0 {
            low = Some(y);
            y -= 1;
        } else {
            break;
        }
    }
    low
}

/// 天空光在编辑点附近的增量重算：直射柱向下传播，同时横向/纵向 `±15` 传播。
pub fn recompute_sky_light_edit<B, L>(
    gx: i32,
    gy: i32,
    gz: i32,
    old_state: u32,
    new_state: u32,
    get_block: B,
    get_light: L,
) -> Vec<LightChange>
where
    B: Fn(i32, i32, i32) -> u32,
    L: Fn(i32, i32, i32) -> u8,
{
    let old_dampening = props(old_state).dampening;
    let new_dampening = props(new_state).dampening;
    let open_above = if gy + 1 >= MIN_Y + CHUNK_HEIGHT {
        true
    } else {
        get_light(gx, gy + 1, gz) == MAX_LIGHT
    };
    let direct_changes =
        open_above && old_dampening != new_dampening && (old_dampening == 0 || new_dampening == 0);
    if !direct_changes
        && get_light(gx, gy, gz) == 0
        && neighbors_low_light(gx, gy, gz, &get_light)
    {
        return Vec::new();
    }
    let (y0, height) = region_y_bounds(MIN_Y, gy + REGION_RADIUS);
    if height == 0 {
        return Vec::new();
    }
    let (region_props, old_levels) =
        build_region(gx, gz, y0, height, &get_block, &get_light);
    let mut levels = old_levels.clone();

    let old_low = if open_above && old_dampening == 0 {
        direct_low_y(gx, gy, gz, old_state, &get_block)
    } else {
        None
    };
    let new_low = if open_above && new_dampening == 0 {
        direct_low_y(gx, gy, gz, new_state, &get_block)
    } else {
        None
    };

    let mut dec: Vec<(usize, u8)> = Vec::new();
    let mut inc: Vec<usize> = Vec::new();
    let pos_y = (gy - y0) as usize;
    let pos_idx =
        (pos_y * REGION_WIDTH + REGION_RADIUS as usize) * REGION_WIDTH + REGION_RADIUS as usize;

    for y in MIN_Y..=gy {
        let old_direct = old_low.is_some_and(|low| y >= low);
        let new_direct = new_low.is_some_and(|low| y >= low);
        if old_direct == new_direct {
            continue;
        }
        let yi = (y - y0) as usize;
        let idx =
            (yi * REGION_WIDTH + REGION_RADIUS as usize) * REGION_WIDTH + REGION_RADIUS as usize;
        if new_direct {
            if levels[idx] < MAX_LIGHT {
                levels[idx] = MAX_LIGHT;
                inc.push(idx);
            }
        } else {
            let old_level = levels[idx];
            if old_level > 0 {
                levels[idx] = 0;
                dec.push((idx, old_level));
            }
        }
    }
    if new_low.is_none() {
        let old_level = levels[pos_idx];
        if old_level > 0 {
            levels[pos_idx] = 0;
            dec.push((pos_idx, old_level));
        }
    }

    let mut head = 0usize;
    while head < dec.len() {
        let (index, from_level) = dec[head];
        head += 1;
        let bound = from_level.saturating_sub(1);
        for_each_region_neighbor(index, height, |neighbor| {
            let level = levels[neighbor];
            if level == 0 || level > bound {
                if level > 1 {
                    inc.push(neighbor);
                }
                return;
            }
            if level < MAX_LIGHT {
                levels[neighbor] = 0;
                dec.push((neighbor, level));
            } else if level > 1 {
                inc.push(neighbor);
            }
        });
    }

    seed_boundary_light(
        &mut levels,
        &region_props,
        gx,
        gz,
        y0,
        height,
        &get_light,
        &mut inc,
    );
    if levels[pos_idx] > 1 {
        inc.push(pos_idx);
    }
    for_each_region_neighbor(pos_idx, height, |neighbor| {
        if levels[neighbor] > 1 {
            inc.push(neighbor);
        }
    });

    let mut head = 0usize;
    while head < inc.len() {
        let index = inc[head];
        head += 1;
        let level = levels[index];
        if level <= 1 {
            continue;
        }
        for_each_region_neighbor(index, height, |neighbor| {
            let candidate = level.saturating_sub(packed_opacity(region_props[neighbor]));
            if candidate > levels[neighbor] {
                levels[neighbor] = candidate;
                if candidate > 1 {
                    inc.push(neighbor);
                }
            }
        });
    }

    collect_region_changes(
        &old_levels,
        &levels,
        gx,
        gz,
        y0,
        height,
    )
}

/// 将未打包等级数组打包为 4-bit nibble（低 nibble 在前），每 section 2048 字节。
pub fn pack_section_nibbles(levels: &[u8], out: &mut Vec<u8>) {
    let mut index = 0usize;
    while index < levels.len() {
        let low = levels[index] & 0x0f;
        let high = levels.get(index + 1).copied().unwrap_or(0) & 0x0f;
        out.push(low | (high << 4));
        index += 2;
    }
}

/// 读取某个 section 的 4096 格等级（用于测试/编码辅助）。
pub fn section_levels(levels: &[u8], section: usize) -> &[u8] {
    let start = section * 4096;
    &levels[start..start + 4096]
}

/// 比较更新前后各 section 是否变化。
pub fn changed_sections(old_levels: &[u8], new_levels: &[u8]) -> [bool; SECTION_COUNT] {
    let mut changed = [false; SECTION_COUNT];
    for (section, flag) in changed.iter_mut().enumerate() {
        let start = section * 4096;
        let end = start + 4096;
        *flag = old_levels[start..end] != new_levels[start..end];
    }
    changed
}

const EMISSION_STATES: &[(u32, u8)] = &[
    (105, 15), (106, 15), (107, 15), (108, 15), (109, 15), (110, 15),
    (111, 15), (112, 15), (113, 15), (114, 15), (115, 15), (116, 15),
    (117, 15), (118, 15), (119, 15), (120, 15), (3828, 1), (4926, 14),
    (4927, 14), (4928, 14), (4929, 14), (4930, 14), (4931, 15), (4932, 15),
    (4933, 15), (4934, 15), (4935, 15), (4936, 15), (4937, 15), (4938, 15),
    (4939, 15), (4940, 15), (4941, 15), (4942, 15), (4943, 15), (4944, 15),
    (4945, 15), (4946, 15), (4947, 15), (4948, 15), (4949, 15), (4950, 15),
    (4951, 15), (4952, 15), (4953, 15), (4954, 15), (4955, 15), (4956, 15),
    (4957, 15), (4958, 15), (4959, 15), (4960, 15), (4961, 15), (4962, 15),
    (4963, 15), (4964, 15), (4965, 15), (4966, 15), (4967, 15), (4968, 15),
    (4969, 15), (4970, 15), (4971, 15), (4972, 15), (4973, 15), (4974, 15),
    (4975, 15), (4976, 15), (4977, 15), (4978, 15), (4979, 15), (4980, 15),
    (4981, 15), (4982, 15), (4983, 15), (4984, 15), (4985, 15), (4986, 15),
    (4987, 15), (4988, 15), (4989, 15), (4990, 15), (4991, 15), (4992, 15),
    (4993, 15), (4994, 15), (4995, 15), (4996, 15), (4997, 15), (4998, 15),
    (4999, 15), (5000, 15), (5001, 15), (5002, 15), (5003, 15), (5004, 15),
    (5005, 15), (5006, 15), (5007, 15), (5008, 15), (5009, 15), (5010, 15),
    (5011, 15), (5012, 15), (5013, 15), (5014, 15), (5015, 15), (5016, 15),
    (5017, 15), (5018, 15), (5019, 15), (5020, 15), (5021, 15), (5022, 15),
    (5023, 15), (5024, 15), (5025, 15), (5026, 15), (5027, 15), (5028, 15),
    (5029, 15), (5030, 15), (5031, 15), (5032, 15), (5033, 15), (5034, 15),
    (5035, 15), (5036, 15), (5037, 15), (5038, 15), (5039, 15), (5040, 15),
    (5041, 15), (5042, 15), (5043, 15), (5044, 15), (5045, 15), (5046, 15),
    (5047, 15), (5048, 15), (5049, 15), (5050, 15), (5051, 15), (5052, 15),
    (5053, 15), (5054, 15), (5055, 15), (5056, 15), (5057, 15), (5058, 15),
    (5059, 15), (5060, 15), (5061, 15), (5062, 15), (5063, 15), (5064, 15),
    (5065, 15), (5066, 15), (5067, 15), (5068, 15), (5069, 15), (5070, 15),
    (5071, 15), (5072, 15), (5073, 15), (5074, 15), (5075, 15), (5076, 15),
    (5077, 15), (5078, 15), (5079, 15), (5080, 15), (5081, 15), (5082, 15),
    (5083, 15), (5084, 15), (5085, 15), (5086, 15), (5087, 15), (5088, 15),
    (5089, 15), (5090, 15), (5091, 15), (5092, 15), (5093, 15), (5094, 15),
    (5095, 15), (5096, 15), (5097, 15), (5098, 15), (5099, 15), (5100, 15),
    (5101, 15), (5102, 15), (5103, 15), (5104, 15), (5105, 15), (5106, 15),
    (5107, 15), (5108, 15), (5109, 15), (5110, 15), (5111, 15), (5112, 15),
    (5113, 15), (5114, 15), (5115, 15), (5116, 15), (5117, 15), (5118, 15),
    (5119, 15), (5120, 15), (5121, 15), (5122, 15), (5123, 15), (5124, 15),
    (5125, 15), (5126, 15), (5127, 15), (5128, 15), (5129, 15), (5130, 15),
    (5131, 15), (5132, 15), (5133, 15), (5134, 15), (5135, 15), (5136, 15),
    (5137, 15), (5138, 15), (5139, 15), (5140, 15), (5141, 15), (5142, 15),
    (5143, 15), (5144, 15), (5145, 15), (5146, 15), (5147, 15), (5148, 15),
    (5149, 15), (5150, 15), (5151, 15), (5152, 15), (5153, 15), (5154, 15),
    (5155, 15), (5156, 15), (5157, 15), (5158, 15), (5159, 15), (5160, 15),
    (5161, 15), (5162, 15), (5163, 15), (5164, 15), (5165, 15), (5166, 15),
    (5167, 15), (5168, 15), (5169, 15), (5170, 15), (5171, 15), (5172, 15),
    (5173, 15), (5174, 15), (5175, 15), (5176, 15), (5177, 15), (5178, 15),
    (5179, 15), (5180, 15), (5181, 15), (5182, 15), (5183, 15), (5184, 15),
    (5185, 15), (5186, 15), (5187, 15), (5188, 15), (5189, 15), (5190, 15),
    (5191, 15), (5192, 15), (5193, 15), (5194, 15), (5195, 15), (5196, 15),
    (5197, 15), (5198, 15), (5199, 15), (5200, 15), (5201, 15), (5202, 15),
    (5203, 15), (5204, 15), (5205, 15), (5206, 15), (5207, 15), (5208, 15),
    (5209, 15), (5210, 15), (5211, 15), (5212, 15), (5213, 15), (5214, 15),
    (5215, 15), (5216, 15), (5217, 15), (5218, 15), (5219, 15), (5220, 15),
    (5221, 15), (5222, 15), (5223, 15), (5224, 15), (5225, 15), (5226, 15),
    (5227, 15), (5228, 15), (5229, 15), (5230, 15), (5231, 15), (5232, 15),
    (5233, 15), (5234, 15), (5235, 15), (5236, 15), (5237, 15), (5238, 15),
    (5239, 15), (5240, 15), (5241, 15), (5242, 15), (5243, 15), (5244, 15),
    (5245, 15), (5246, 15), (5247, 15), (5248, 15), (5249, 15), (5250, 15),
    (5251, 15), (5252, 15), (5253, 15), (5254, 15), (5255, 15), (5256, 15),
    (5257, 15), (5258, 15), (5259, 15), (5260, 15), (5261, 15), (5262, 15),
    (5263, 15), (5264, 15), (5265, 15), (5266, 15), (5267, 15), (5268, 15),
    (5269, 15), (5270, 15), (5271, 15), (5272, 15), (5273, 15), (5274, 15),
    (5275, 15), (5276, 15), (5277, 15), (5278, 15), (5279, 15), (5280, 15),
    (5281, 15), (5282, 15), (5283, 15), (5284, 15), (5285, 15), (5286, 15),
    (5287, 15), (5288, 15), (5289, 15), (5290, 15), (5291, 15), (5292, 15),
    (5293, 15), (5294, 15), (5295, 15), (5296, 15), (5297, 15), (5298, 15),
    (5299, 15), (5300, 15), (5301, 15), (5302, 15), (5303, 15), (5304, 15),
    (5305, 15), (5306, 15), (5307, 15), (5308, 15), (5309, 15), (5310, 15),
    (5311, 15), (5312, 15), (5313, 15), (5314, 15), (5315, 15), (5316, 15),
    (5317, 15), (5318, 15), (5319, 15), (5320, 15), (5321, 15), (5322, 15),
    (5323, 15), (5324, 15), (5325, 15), (5326, 15), (5327, 15), (5328, 15),
    (5329, 15), (5330, 15), (5331, 15), (5332, 15), (5333, 15), (5334, 15),
    (5335, 15), (5336, 15), (5337, 15), (5338, 15), (5339, 15), (5340, 15),
    (5341, 15), (5342, 15), (5343, 15), (5344, 15), (5345, 15), (5346, 15),
    (5347, 15), (5348, 15), (5349, 15), (5350, 15), (5351, 15), (5352, 15),
    (5353, 15), (5354, 15), (5355, 15), (5356, 15), (5357, 15), (5358, 15),
    (5359, 15), (5360, 15), (5361, 15), (5362, 15), (5363, 15), (5364, 15),
    (5365, 15), (5366, 15), (5367, 15), (5368, 15), (5369, 15), (5370, 15),
    (5371, 15), (5372, 15), (5373, 15), (5374, 15), (5375, 15), (5376, 15),
    (5377, 15), (5378, 15), (5379, 15), (5380, 15), (5381, 15), (5382, 15),
    (5383, 15), (5384, 15), (5385, 15), (5386, 15), (5387, 15), (5388, 15),
    (5389, 15), (5390, 15), (5391, 15), (5392, 15), (5393, 15), (5394, 15),
    (5395, 15), (5396, 15), (5397, 15), (5398, 15), (5399, 15), (5400, 15),
    (5401, 15), (5402, 15), (5403, 15), (5404, 15), (5405, 15), (5406, 15),
    (5407, 15), (5408, 15), (5409, 15), (5410, 15), (5411, 15), (5412, 15),
    (5413, 15), (5414, 15), (5415, 15), (5416, 15), (5417, 15), (5418, 15),
    (5419, 15), (5420, 15), (5421, 15), (5422, 15), (5423, 15), (5424, 15),
    (5425, 15), (5426, 15), (5427, 15), (5428, 15), (5429, 15), (5430, 15),
    (5431, 15), (5432, 15), (5433, 15), (5434, 15), (5435, 15), (5436, 15),
    (5437, 15), (5438, 15), (5439, 15), (5440, 15), (5441, 15), (5442, 15),
    (5443, 10), (6883, 13), (6885, 13), (6887, 13), (6889, 13), (8551, 9),
    (8553, 9), (8555, 7), (8557, 7), (8559, 7), (8561, 7), (8563, 7),
    (9089, 10), (9090, 10), (9091, 10), (9092, 10), (9093, 10), (9094, 14),
    (9095, 14), (9096, 14), (9097, 14), (9098, 14), (9099, 15), (9100, 11),
    (9101, 11), (9106, 15), (9107, 15), (9108, 15), (9109, 15), (10537, 7),
    (10538, 7), (10539, 7), (10540, 7), (10541, 7), (10542, 7), (10543, 7),
    (10544, 7), (10545, 7), (10546, 7), (10547, 7), (10548, 7), (10549, 7),
    (10550, 7), (10551, 7), (10552, 7), (10553, 7), (10554, 7), (10555, 7),
    (10556, 7), (10557, 7), (10558, 7), (10559, 7), (10560, 7), (10561, 7),
    (10562, 7), (10563, 7), (10564, 7), (10565, 7), (10566, 7), (10567, 7),
    (10568, 7), (10569, 7), (10570, 7), (10571, 7), (10572, 7), (10573, 7),
    (10574, 7), (10575, 7), (10576, 7), (10577, 7), (10578, 7), (10579, 7),
    (10580, 7), (10581, 7), (10582, 7), (10583, 7), (10584, 7), (10585, 7),
    (10586, 7), (10587, 7), (10588, 7), (10589, 7), (10590, 7), (10591, 7),
    (10592, 7), (10593, 7), (10594, 7), (10595, 7), (10596, 7), (10597, 7),
    (10598, 7), (10599, 7), (10600, 7), (10601, 7), (10602, 7), (10603, 7),
    (10604, 7), (10605, 7), (10606, 7), (10607, 7), (10608, 7), (10609, 7),
    (10610, 7), (10611, 7), (10612, 7), (10613, 7), (10614, 7), (10615, 7),
    (10616, 7), (10617, 7), (10618, 7), (10619, 7), (10620, 7), (10621, 7),
    (10622, 7), (10623, 7), (10624, 7), (10625, 7), (10626, 7), (10627, 7),
    (10628, 7), (10629, 7), (10630, 7), (10631, 7), (10632, 7), (10633, 7),
    (10634, 7), (10635, 7), (10636, 7), (10637, 7), (10638, 7), (10639, 7),
    (10640, 7), (10641, 7), (10642, 7), (10643, 7), (10644, 7), (10645, 7),
    (10646, 7), (10647, 7), (10648, 7), (10649, 7), (10650, 7), (10651, 7),
    (10652, 7), (10653, 7), (10654, 7), (10655, 7), (10656, 7), (10657, 7),
    (10658, 7), (10659, 7), (10660, 7), (10661, 7), (10663, 7), (11598, 7),
    (11599, 1), (11600, 1), (11601, 1), (11602, 1), (11603, 1), (11604, 1),
    (11605, 1), (11606, 1), (11611, 15), (11615, 15), (11616, 1), (11617, 1),
    (11618, 1), (11619, 1), (11620, 1), (11621, 1), (11622, 1), (11623, 1),
    (11625, 1), (11626, 15), (11730, 7), (11731, 7), (11732, 7), (11733, 7),
    (11734, 7), (11735, 7), (11736, 7), (11737, 7), (12135, 15), (14797, 1),
    (14798, 1), (14799, 2), (14800, 2), (14801, 3), (14802, 3), (14803, 4),
    (14804, 4), (14805, 5), (14806, 5), (14807, 6), (14808, 6), (14809, 7),
    (14810, 7), (14811, 8), (14812, 8), (14813, 9), (14814, 9), (14815, 10),
    (14816, 10), (14817, 11), (14818, 11), (14819, 12), (14820, 12), (14821, 13),
    (14822, 13), (14823, 14), (14824, 14), (14825, 15), (14826, 15), (15152, 15),
    (17436, 14), (17437, 14), (17438, 14), (17439, 14), (17440, 14), (17441, 14),
    (17622, 15), (17655, 3), (19453, 6), (19455, 9), (19457, 12), (19459, 15),
    (19462, 15), (19463, 15), (24940, 13), (24942, 13), (24944, 13), (24946, 13),
    (24948, 13), (24950, 13), (24952, 13), (24954, 13), (25023, 15), (25024, 15),
    (25025, 15), (25026, 15), (25027, 10), (25028, 10), (25029, 10), (25030, 10),
    (25031, 15), (25032, 15), (25033, 15), (25034, 15), (25035, 15), (25036, 15),
    (25037, 15), (25038, 15), (25039, 15), (25040, 15), (25041, 15), (25042, 15),
    (25043, 15), (25044, 15), (25045, 15), (25046, 15), (25047, 15), (25048, 15),
    (25049, 15), (25050, 15), (25051, 15), (25052, 15), (25053, 15), (25054, 15),
    (25055, 15), (25056, 15), (25057, 15), (25058, 15), (25059, 15), (25060, 15),
    (25061, 15), (25062, 15), (25063, 15), (25064, 15), (25065, 15), (25066, 15),
    (25071, 15), (25072, 15), (25073, 15), (25074, 15), (25079, 15), (25080, 15),
    (25081, 15), (25082, 15), (25087, 15), (25088, 15), (25089, 15), (25090, 15),
    (25095, 10), (25096, 10), (25097, 10), (25098, 10), (25103, 10), (25104, 10),
    (25105, 10), (25106, 10), (25111, 10), (25112, 10), (25113, 10), (25114, 10),
    (25119, 10), (25120, 10), (25121, 10), (25122, 10), (25162, 15), (26006, 10),
    (26008, 3), (26009, 7), (26010, 11), (26011, 15), (27282, 3), (27283, 3),
    (27286, 6), (27287, 6), (27290, 9), (27291, 9), (27294, 12), (27295, 12),
    (27298, 3), (27299, 3), (27302, 6), (27303, 6), (27306, 9), (27307, 9),
    (27310, 12), (27311, 12), (27314, 3), (27315, 3), (27318, 6), (27319, 6),
    (27322, 9), (27323, 9), (27326, 12), (27327, 12), (27330, 3), (27331, 3),
    (27334, 6), (27335, 6), (27338, 9), (27339, 9), (27342, 12), (27343, 12),
    (27346, 3), (27347, 3), (27350, 6), (27351, 6), (27354, 9), (27355, 9),
    (27358, 12), (27359, 12), (27362, 3), (27363, 3), (27366, 6), (27367, 6),
    (27370, 9), (27371, 9), (27374, 12), (27375, 12), (27378, 3), (27379, 3),
    (27382, 6), (27383, 6), (27386, 9), (27387, 9), (27390, 12), (27391, 12),
    (27394, 3), (27395, 3), (27398, 6), (27399, 6), (27402, 9), (27403, 9),
    (27406, 12), (27407, 12), (27410, 3), (27411, 3), (27414, 6), (27415, 6),
    (27418, 9), (27419, 9), (27422, 12), (27423, 12), (27426, 3), (27427, 3),
    (27430, 6), (27431, 6), (27434, 9), (27435, 9), (27438, 12), (27439, 12),
    (27442, 3), (27443, 3), (27446, 6), (27447, 6), (27450, 9), (27451, 9),
    (27454, 12), (27455, 12), (27458, 3), (27459, 3), (27462, 6), (27463, 6),
    (27466, 9), (27467, 9), (27470, 12), (27471, 12), (27474, 3), (27475, 3),
    (27478, 6), (27479, 6), (27482, 9), (27483, 9), (27486, 12), (27487, 12),
    (27490, 3), (27491, 3), (27494, 6), (27495, 6), (27498, 9), (27499, 9),
    (27502, 12), (27503, 12), (27506, 3), (27507, 3), (27510, 6), (27511, 6),
    (27514, 9), (27515, 9), (27518, 12), (27519, 12), (27522, 3), (27523, 3),
    (27526, 6), (27527, 6), (27530, 9), (27531, 9), (27534, 12), (27535, 12),
    (27538, 3), (27539, 3), (27542, 6), (27543, 6), (27546, 9), (27547, 9),
    (27550, 12), (27551, 12), (27554, 3), (27556, 3), (27558, 3), (27560, 3),
    (27562, 3), (27564, 3), (27566, 3), (27568, 3), (27570, 3), (27572, 3),
    (27574, 3), (27576, 3), (27578, 3), (27580, 3), (27582, 3), (27584, 3),
    (27586, 3), (27589, 4), (27590, 4), (27591, 4), (27592, 4), (27593, 4),
    (27594, 4), (27595, 4), (27596, 4), (27597, 4), (27598, 4), (27599, 4),
    (27600, 4), (27602, 5), (27603, 5), (27604, 5), (27605, 5), (27606, 5),
    (27607, 5), (27608, 5), (27609, 5), (27610, 5), (27611, 5), (27612, 5),
    (27613, 5), (27614, 4), (27615, 4), (27616, 4), (27617, 4), (27618, 4),
    (27619, 4), (27620, 4), (27621, 4), (27622, 4), (27623, 4), (27624, 4),
    (27625, 4), (27626, 2), (27627, 2), (27628, 2), (27629, 2), (27630, 2),
    (27631, 2), (27632, 2), (27633, 2), (27634, 2), (27635, 2), (27636, 2),
    (27637, 2), (27638, 1), (27639, 1), (27640, 1), (27641, 1), (27642, 1),
    (27643, 1), (27644, 1), (27645, 1), (27646, 1), (27647, 1), (27648, 1),
    (27649, 1), (32596, 1), (32597, 1), (32598, 1), (32599, 1), (32600, 1),
    (32601, 1), (32602, 1), (32603, 1), (32604, 1), (32605, 1), (32606, 1),
    (32607, 1), (32608, 1), (32609, 1), (32610, 1), (32611, 1), (32612, 1),
    (32613, 1), (32614, 1), (32615, 1), (32616, 1), (32617, 1), (32618, 1),
    (32619, 1), (32620, 1), (32621, 1), (32622, 1), (32623, 1), (32624, 1),
    (32625, 1), (32626, 1), (32627, 1), (32628, 1), (32629, 1), (32630, 1),
    (32631, 1), (32632, 1), (32633, 1), (32634, 1), (32635, 1), (32636, 1),
    (32637, 1), (32638, 1), (32639, 1), (32640, 1), (32641, 1), (32642, 1),
    (32643, 1), (32644, 1), (32645, 1), (32646, 1), (32647, 1), (32648, 1),
    (32649, 1), (32650, 1), (32651, 1), (32652, 1), (32653, 1), (32654, 1),
    (32655, 1), (32656, 1), (32657, 1), (32658, 1), (32659, 1), (32660, 1),
    (32661, 1), (32662, 1), (32663, 1), (32664, 1), (32665, 1), (32666, 1),
    (32667, 1), (32668, 1), (32669, 1), (32670, 1), (32671, 1), (32672, 1),
    (32673, 1), (32674, 1), (32675, 1), (32676, 1), (32677, 1), (32678, 1),
    (32679, 1), (32680, 1), (32681, 1), (32682, 1), (32683, 1), (32684, 1),
    (32685, 1), (32686, 1), (32687, 1), (32688, 1), (32689, 1), (32690, 1),
    (32691, 1), (32692, 1), (32693, 1), (32694, 1), (32695, 1), (32696, 1),
    (32697, 1), (32698, 1), (32699, 1), (32700, 1), (32701, 1), (32702, 1),
    (32703, 1), (32704, 1), (32705, 1), (32706, 1), (32707, 1), (32708, 1),
    (32709, 1), (32710, 1), (32711, 1), (32712, 1), (32713, 1), (32714, 1),
    (32715, 1), (32716, 1), (32717, 1), (32718, 1), (32719, 1), (32720, 1),
    (32721, 1), (32722, 1), (32723, 1), (32724, 1), (32725, 1), (32726, 1),
    (32727, 1), (32728, 1), (32729, 1), (32730, 1), (32731, 1), (32732, 1),
    (32733, 1), (32734, 1), (32735, 1), (32736, 1), (32737, 1), (32738, 1),
    (32739, 1), (32740, 1), (32741, 1), (32742, 1), (32743, 1), (32744, 1),
    (32745, 1), (32746, 1), (32747, 1), (32748, 1), (32749, 1), (32750, 1),
    (32751, 1), (32752, 1), (32753, 1), (32754, 1), (32755, 1), (32756, 1),
    (32757, 1), (32758, 1), (32759, 1), (32760, 1), (32761, 1), (32762, 1),
    (32763, 1), (32764, 1), (32765, 1), (32766, 1), (32767, 1), (32768, 1),
    (32769, 1), (32770, 1), (32771, 1), (32772, 1), (32773, 1), (32774, 1),
    (32775, 1), (32776, 1), (32777, 1), (32778, 1), (32779, 1), (32780, 1),
    (32781, 1), (32782, 1), (32783, 1), (32784, 1), (32785, 1), (32786, 1),
    (32787, 1), (32788, 1), (32789, 1), (32790, 1), (32791, 1), (32792, 1),
    (32793, 1), (32794, 1), (32795, 1), (32796, 1), (32797, 1), (32798, 1),
    (32799, 1), (32800, 1), (32801, 1), (32802, 1), (32803, 1), (32804, 1),
    (32805, 1), (32806, 1), (32807, 1), (32808, 1), (32809, 1), (32810, 1),
    (32811, 1), (32812, 1), (32813, 1), (32814, 1), (32815, 1), (32816, 1),
    (32817, 1), (32818, 1), (32819, 1), (32820, 1), (32821, 1), (32822, 1),
    (32823, 1), (32824, 1), (32825, 1), (32826, 1), (32827, 1), (32828, 1),
    (32829, 1), (32830, 1), (32831, 1), (32832, 1), (32833, 1), (32834, 1),
    (32835, 1), (32836, 1), (32837, 1), (32838, 1), (32839, 1), (32840, 1),
    (32841, 1), (32842, 1), (32843, 1), (32844, 1), (32845, 1), (32846, 1),
    (32847, 1), (32848, 1), (32849, 1), (32850, 1), (32851, 1), (32852, 1),
    (32853, 1), (32854, 1), (32855, 1), (32856, 1), (32857, 1), (32858, 1),
    (32859, 1), (32860, 1), (32861, 1), (32862, 1), (32863, 1), (32864, 1),
    (32865, 1), (32866, 1), (32867, 1), (32868, 1), (32869, 1), (32870, 1),
    (32871, 1), (32872, 1), (32873, 1), (32874, 1), (32875, 1), (32876, 1),
    (32877, 1), (32878, 1), (32879, 1), (32880, 1), (32881, 1), (32882, 1),
    (32883, 1), (32884, 1), (32885, 1), (32886, 1), (32887, 1), (32888, 1),
    (32889, 1), (32890, 1), (32891, 1), (32892, 1), (32893, 1), (32894, 1),
    (32895, 1), (32896, 1), (32897, 1), (32898, 1), (32899, 1), (32900, 1),
    (32901, 1), (32902, 1), (32903, 1), (32904, 1), (32905, 1), (32906, 1),
    (32907, 1), (32908, 1), (32909, 1), (32910, 1), (32911, 1), (32912, 1),
    (32913, 1), (32914, 1), (32915, 1), (32916, 1), (32917, 1), (32918, 1),
    (32919, 1), (32920, 1), (32921, 1), (32922, 1), (32923, 1), (32924, 1),
    (32925, 1), (32926, 1), (32927, 1), (32928, 1), (32929, 1), (32930, 1),
    (32931, 1), (32932, 1), (32933, 1), (32934, 1), (32935, 1), (32936, 1),
    (32937, 1), (32938, 1), (32939, 1), (32940, 1), (32941, 1), (32942, 1),
    (32943, 1), (32944, 1), (32945, 1), (32946, 1), (32947, 1), (32948, 1),
    (32949, 1), (32950, 1), (32951, 1), (32952, 1), (32953, 1), (32954, 1),
    (32955, 1), (32956, 1), (32957, 1), (32958, 1), (32959, 1), (32960, 1),
    (32961, 1), (32962, 1), (32963, 1), (32964, 1), (32965, 1), (32966, 1),
    (32967, 1), (32968, 1), (32969, 1), (32970, 1), (32971, 1), (32972, 1),
    (32973, 1), (32974, 1), (32975, 1), (32976, 1), (32977, 1), (32978, 1),
    (32979, 1), (32980, 1), (32981, 1), (32982, 1), (32983, 1), (32984, 1),
    (32985, 1), (32986, 1), (32987, 1), (32988, 1), (32989, 1), (32990, 1),
    (32991, 1), (32992, 1), (32993, 1), (32994, 1), (32995, 1), (32996, 1),
    (32997, 1), (32998, 1), (32999, 1), (33000, 1), (33001, 1), (33002, 1),
    (33003, 1), (33004, 1), (33005, 1), (33006, 1), (33007, 1), (33008, 1),
    (33009, 1), (33010, 1), (33011, 1), (33012, 1), (33013, 1), (33014, 1),
    (33015, 1), (33016, 1), (33017, 1), (33018, 1), (33019, 1), (33020, 1),
    (33021, 1), (33022, 1), (33023, 1), (33024, 1), (33025, 1), (33026, 1),
    (33027, 1), (33028, 1), (33029, 1), (33030, 1), (33031, 1), (33032, 1),
    (33033, 1), (33034, 1), (33035, 1), (33036, 1), (33037, 1), (33038, 1),
    (33039, 1), (33040, 1), (33041, 1), (33042, 1), (33043, 1), (33044, 1),
    (33045, 1), (33046, 1), (33047, 1), (33048, 1), (33049, 1), (33050, 1),
    (33051, 1), (33052, 1), (33053, 1), (33054, 1), (33055, 1), (33056, 1),
    (33057, 1), (33058, 1), (33059, 1), (33060, 1), (33061, 1), (33062, 1),
    (33063, 1), (33064, 1), (33065, 1), (33066, 1), (33067, 1), (33068, 1),
    (33069, 1), (33070, 1), (33071, 1), (33072, 1), (33073, 1), (33074, 1),
    (33075, 1), (33205, 6), (33206, 6), (34970, 15), (34971, 15), (34974, 12),
    (34975, 12), (34978, 8), (34979, 8), (34982, 4), (34983, 4), (34986, 15),
    (34987, 15), (34990, 12), (34991, 12), (34994, 8), (34995, 8), (34998, 4),
    (34999, 4), (35723, 14), (35725, 14), (35727, 14), (35729, 14), (35731, 14),
    (35733, 14), (35735, 14), (35737, 14), (35739, 14), (35741, 14), (35743, 14),
    (35745, 14), (35747, 14), (35749, 14), (35751, 14), (35753, 14), (35755, 14),
    (35757, 14), (35759, 14), (35761, 14), (35763, 14), (35765, 14), (35767, 14),
    (35769, 14), (35771, 14), (35773, 14), (35775, 14), (37549, 15), (37550, 15),
    (37551, 15), (37552, 15), (37553, 15), (37554, 15), (37555, 15), (37556, 15),
    (37557, 15), (37625, 4), (37626, 8), (37627, 8), (37628, 8), (37631, 4),
    (37632, 8), (37633, 8), (37634, 8), (37636, 6), (37637, 12), (37638, 12),
    (37639, 12), (37640, 6), (37641, 12), (37642, 12), (37643, 12), (37644, 6),
    (37645, 12), (37646, 12), (37647, 12), (37648, 6), (37649, 12), (37650, 12),
    (37651, 12), (37652, 6), (37653, 12), (37654, 12), (37655, 12), (37656, 6),
    (37657, 12), (37658, 12), (37659, 12), (37660, 6), (37661, 12), (37662, 12),
    (37663, 12), (37664, 6), (37665, 12), (37666, 12), (37667, 12), (37839, 2),
];

const DAMP_15_HEX: &str = concat!(
    "feffff3f0000000000000001000000fefffffffffff9ffffffffffffffffffffff070000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000d8ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "ffffffffffffffffffffffffff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000f00300f80100",
    "00feff010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000601886611886611886611886010000c0ff",
    "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff0f00000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000e0ff7f00000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000800700f8070000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800700000000d03000000000",
    "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800f000000000ff01c83f00",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000e0ffffffffffffffffffffffffffffffffffffffffffff",
    "ffffff010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008001000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000036000000000000000000000c000000000000000000000000000000000000000000000000000000000000000000000000000000000300000000",
    "000000000000000000000000000d00000000000000000000000003000000000000000000000000000000000000040000000000000000000000000000",
    "000000000000000000000000000000f87f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000018800f000000000000000000000000f0ffffff0000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00380000000000000000000000000000000000000000000000000000000000000cc30f00f03000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000400000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000008003000000000000000000c0300cc3300cc3300cc3300cc3300cc3300c870f0000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000e103000000000000000000040080ffff7f80dfff0300000000000000000000",
    "0000ffffffffffffffffffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000300cc3300cc3300c",
    "c3300cc3ffff000000080000000000f81f00000000000000000000000000000020000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c0300cc330",
    "0cc3300cc300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f0ffffff3f",
    "000000040000000000000000000000000000000000f8fff2ff050000000000000cc30000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f0ff",
    "ff00fcfffffffffffffffb0f030000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000fc3000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000400000000",
    "000000000080010000000000000000000000000000000000000000000000000000000000000000000000000000000000008003000000000000000000",
    "000000000000000000000000000000000000000000000000000000001000020000000000840100000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000200c00000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000c300000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000f087010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000200c0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000610000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000180600000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000803000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000008401000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000e0c3000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000010060000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000080300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000040000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000000000",
    "000000000000000000006080ffffff030000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000000000c0300cc3300c03000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000fcffffff0300000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000040000000000000000000000000000000000000000000020000000000000003f000000000000000000000c0000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000001000000000000000000600000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000008000000000000000000000300000000000000000000000000000000000000",
    "000000000000000000000000000000000000000040000000000000000000001800000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000fee7bf0000ffffffffffff000000000040000000000000000000000000000000000000000000",
);

const DAMP_1_HEX: &str = concat!(
    "0000000000405555555515feffffff010000000000060000000000000000000000f8ffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "ffffffffffffffffffffffffffffffffffffffffffff0700000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000004055555555551500041c000000",
    "000000aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa8aa2288aa2288aa2288aa2280000000000",
    "000000000000000000000000000000000000000000000000000000000000005055555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555050000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000100080aaaaaaaaaaaaaaaaaaaaaaaa2a000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000a8aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaa0200000000000000a8aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa2a00000000000000000000000000000000000000204555555555",
    "5555555555d5711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7710000000000333333330000000000",
    "000000000000000000a0aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa0a00000000000000000000000000000000000000000000",
    "000000666666666666666666666666666666666666666666666666666666666666666666666666aaaaaaaaaaaaaa9999991900000000000000666666",
    "666666666666666666666666666666666666666666666666666666666601000000aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaa4055555555555555555555711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711ccccccccc54",
    "555555555555555555010000000000005555555555555555555554010000000000000000000000000000000000a8aaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa0280c7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711c00000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000a8aaaa02000000",
    "000000000000000050555555555555555555555555050000003333333333333333333333333333333333333333333333333333333333333333333333",
    "333333333333333333333333333333333333333333333333333333333355555555555555555555555555555555555555555555555555555555555555",
    "55555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555abaaaaaaaaaaaaaaaaaaaa",
    "aa42555555555555555555555555555555555555555555555555555555555555511400000045555555555555555555d5711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7710000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000005455555555555555555515455114455114455114455114455114455128000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000003033333333333333333333333333333333333333333333333333333333333333333333333333333303",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000fcffffffffffffffff0a545555555555555555550100400000807f0000fcffffffffffffffffffff",
    "ffff00000000000000000000555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555554551144551144551",
    "144551140000ffffff0700a8aaaaaa02a0aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa4a000057555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555551545511445",
    "5114455114c7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7515555550500000000",
    "0000000000000080aaaaaaaaaaaaaaaaaaaaaaaa2a000000000000000000000050143033333333333333535555555555555555555555555555550500",
    "000000000000505555555555555555555555555555555555555505000000000000000000000000000000000000000000505555555555555555550500",
    "000100000000000000000400545555555555555555551dc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711c470145555555555555555555d5711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc771a8aaaaaaaa",
    "aaaaaaaaaa2a000000388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3380e54555555555555555555",
    "55555555555555555555555555555555555555555555555501000000a0aa54555555555529aaaaaaaaaaaaaaaaaaaa8ee3388ee3388ee3388ee3388e",
    "e3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388e4351555555555555555555751cc7711cc7711cc7711cc7711cc7711cc7711cc771",
    "1cc7711cc7711cc7711cc7711cc7711cc7711c1455555555555555555555c7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711c",
    "c7711cc7711cc7711cc70128aaaaaaaaaaaaaaaaaaaa8ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3",
    "388e4351555555555555555555751cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711c8aaaaaaaaaaa",
    "aaaaaaaaaae3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3a0a8aaaaaaaaaaaaaaaaaa3a8ee338",
    "8ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3380e45555555555555555555d5711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc77128aaaaaaaaaaaaaaaaaaaa8ee3388ee3388ee3388ee3388ee3388ee3388ee338",
    "8ee3388ee3388ee3388ee3388ee3388ee3388e031455555555555555555555c7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc771",
    "1cc7711cc7711cc7711cc7a1a8aaaaaaaaaaaaaaaaaa3a8ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388e",
    "e3380e45555555555555555555d5711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc771585555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555656666666666",
    "66666666666666666666967f000000545555555555555555555555555555555555555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555515455114455100000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000545555555555555555555555555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555550100000000005455555555",
    "555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555555",
    "555555555555555555555555555555a9aaaaaaaaaaaaaaaaaa0200000000000000000000000040555555555555554055555555555555555555711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711cc7711caaaaaaaaaaaaaaaaaaaa8ae3388ee3388ee3388ee338",
    "8ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee350555555555555555555551cc7711cc7711cc7711cc7711cc7711cc7711cc7",
    "711cc7711cc7711cc7711cc7711cc7711cc7711c87aaaaaaaaaaaaaaaaaaaae2388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee3388ee338",
    "8ee3388ee3388ee3388ee3380000005555000000000000ffffffffff1f000000000000000000000000000000000000000000",
);
