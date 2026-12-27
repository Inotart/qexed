//! 确定性轻量 26.4.1 区块源与 4 种编码压力样本（真实 PlayWorld 基准专用）。
//!
//! 与 `qexed_play_world/tests/chunk_streaming.rs::FastChunkSource` 同口径，但额外提供
//! 生成计数与多调色板/含流体样本；不触碰原版地形噪声，便于隔离编码与流送开销。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use qexed_kernel::ChunkSource;
use qexed_nbt::{ListHeader, Tag, to_vec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkVariant {
    /// 全空气 24 个 section。
    Air,
    /// 均质：y<16 石头，其余空气（单条目调色板）。
    Uniform,
    /// 多调色板：地下多个 block state 混合 + 打包 data 数组。
    Palettes,
    /// 含流体：地下石头/水混合，y=16..31 空气/水混合。
    Fluid,
}

impl ChunkVariant {
    pub const ALL: [Self; 4] = [Self::Air, Self::Uniform, Self::Palettes, Self::Fluid];

    pub fn name(self) -> &'static str {
        match self {
            Self::Air => "air",
            Self::Uniform => "uniform",
            Self::Palettes => "palettes",
            Self::Fluid => "fluid",
        }
    }
}

/// 带生成计数的 `ChunkSource`：用于 `chunk-stream` 去重不变量断言。
pub struct FastChunkSource {
    pub generated: AtomicU64,
    pub variant: ChunkVariant,
}

impl FastChunkSource {
    pub fn new(variant: ChunkVariant) -> Self {
        Self {
            generated: AtomicU64::new(0),
            variant,
        }
    }

    pub fn generated(&self) -> u64 {
        self.generated.load(Ordering::Relaxed)
    }
}

impl ChunkSource for FastChunkSource {
    fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
        self.generated.fetch_add(1, Ordering::Relaxed);
        chunk_nbt(x, z, self.variant)
    }
}

fn string_list(items: &[&str]) -> Tag {
    Tag::List(
        ListHeader {
            tag_id: 8,
            length: items.len() as i32,
        },
        Arc::from(
            items
                .iter()
                .map(|s| Tag::String(Arc::from(*s)))
                .collect::<Vec<_>>(),
        ),
    )
}

/// 4-bit 调色板索引打包（每 section 4096 格 = 256 个 i64）。
fn packed_4bit(palette_len: usize, phase: usize) -> Vec<i64> {
    let mut words = vec![0_i64; 256];
    for (w, word) in words.iter_mut().enumerate() {
        let mut bits = 0_u64;
        for k in 0..16 {
            let idx = (phase + w * 16 + k) % palette_len;
            bits |= (idx as u64) << (k * 4);
        }
        *word = bits as i64;
    }
    words
}

fn block_states(palette: &[&str], phase: usize) -> Tag {
    let mut map = HashMap::new();
    map.insert("palette".to_string(), string_list(palette));
    if palette.len() > 1 {
        map.insert(
            "data".to_string(),
            Tag::LongArray(Arc::from(packed_4bit(palette.len(), phase))),
        );
    }
    Tag::Compound(Arc::new(map))
}

/// 生成最小合法 26.4.1 命名 NBT（`DataVersion=5141`、24 sections、3 张高度图）。
pub fn chunk_nbt(x: i32, z: i32, variant: ChunkVariant) -> Result<Vec<u8>, String> {
    let mut sections = Vec::with_capacity(24);
    for sy in -4..20i8 {
        let palette: &[&str] = match variant {
            ChunkVariant::Air => &["minecraft:air"],
            ChunkVariant::Uniform => {
                if sy <= 0 {
                    &["minecraft:stone"]
                } else {
                    &["minecraft:air"]
                }
            }
            ChunkVariant::Palettes => {
                if sy <= 0 {
                    &[
                        "minecraft:stone",
                        "minecraft:dirt",
                        "minecraft:deepslate[axis=y]",
                        "minecraft:gravel",
                        "minecraft:sand",
                    ]
                } else {
                    &["minecraft:air"]
                }
            }
            ChunkVariant::Fluid => {
                if sy <= 0 {
                    &["minecraft:stone", "minecraft:water[level=0]"]
                } else if sy == 1 {
                    &["minecraft:air", "minecraft:water[level=0]"]
                } else {
                    &["minecraft:air"]
                }
            }
        };
        let mut sm = HashMap::new();
        sm.insert("Y".to_string(), Tag::Byte(sy));
        sm.insert(
            "block_states".to_string(),
            block_states(palette, (sy.unsigned_abs() as usize) + (x.rem_euclid(7) as usize)),
        );
        let mut bio = HashMap::new();
        bio.insert("palette".to_string(), string_list(&["minecraft:plains"]));
        sm.insert("biomes".to_string(), Tag::Compound(Arc::new(bio)));
        sections.push(Tag::Compound(Arc::new(sm)));
    }
    let mut hms = HashMap::new();
    for name in [
        "WORLD_SURFACE",
        "MOTION_BLOCKING",
        "MOTION_BLOCKING_NO_LEAVES",
    ] {
        hms.insert(name.to_string(), Tag::LongArray(Arc::from(vec![0_i64; 36])));
    }
    let mut root = HashMap::new();
    root.insert("DataVersion".to_string(), Tag::Int(5141));
    root.insert("xPos".to_string(), Tag::Int(x));
    root.insert("zPos".to_string(), Tag::Int(z));
    root.insert("status".to_string(), Tag::String(Arc::from("minecraft:full")));
    root.insert("Heightmaps".to_string(), Tag::Compound(Arc::new(hms)));
    root.insert(
        "sections".to_string(),
        Tag::List(
            ListHeader {
                tag_id: 10,
                length: sections.len() as i32,
            },
            Arc::from(sections),
        ),
    );
    to_vec("", &Tag::Compound(Arc::new(root))).map_err(|e| e.to_string())
}
