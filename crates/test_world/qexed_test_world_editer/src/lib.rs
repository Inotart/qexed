//! 方块测试世界编辑器（独立世界，非标准 Play 世界）。
//!
//! 职责单一：像 Minecraft GameTest 结构编辑器一样摆放方块，然后把结构导出为
//! **独立 `.rs` 文件**（零外部依赖的 `apply(impl FnMut(...))` 函数 + `BLOCKS` 常量），
//! 供 `qexed_block_test`、`qexed_play_world` 等测试 crate 直接 `include!` 使用。
//!
//! 不包含服务端网络/逻辑/调试棒运行时；测试结果断言仍由各测试 crate 自行完成。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// 纯方块编辑世界：按坐标保存完整 26.4.1 方块状态名。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockEditor {
    name: String,
    blocks: BTreeMap<(i32, i32, i32), String>,
}

impl BlockEditor {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            blocks: BTreeMap::new(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 放置/替换一个方块状态（裸基名或完整 `minecraft:...[k=v]` 均原样保存）。
    pub fn set(&mut self, x: i32, y: i32, z: i32, state: impl Into<String>) -> &mut Self {
        self.blocks.insert((x, y, z), state.into());
        self
    }

    /// 填充轴对齐长方体（含端点）。
    pub fn fill(&mut self, min: (i32, i32, i32), max: (i32, i32, i32), state: impl Into<String>) -> &mut Self {
        let state = state.into();
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                for z in min.2..=max.2 {
                    self.blocks.insert((x, y, z), state.clone());
                }
            }
        }
        self
    }

    /// 清除坐标处方块。
    pub fn remove(&mut self, x: i32, y: i32, z: i32) -> Option<String> {
        self.blocks.remove(&(x, y, z))
    }

    pub fn get(&self, x: i32, y: i32, z: i32) -> Option<&str> {
        self.blocks.get(&(x, y, z)).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn blocks(&self) -> impl Iterator<Item = ((i32, i32, i32), &str)> {
        self.blocks.iter().map(|(&pos, name)| (pos, name.as_str()))
    }

    /// 导出零依赖 Rust 源码：`apply(impl FnMut(i32,i32,i32,&str))` + `BLOCKS` 常量。
    /// 顺序按 `(y, z, x)` 排序，保证生成文件稳定可 diff。
    pub fn to_rust_source(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "// 由 qexed_test_world_editer 生成的结构 `{}`。", self.name);
        let _ = writeln!(out, "// 零外部依赖，可直接 include! 到 qexed_block_test 等测试 crate。");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "pub const BLOCKS: &[((i32, i32, i32), &str)] = &["
        );
        for ((x, y, z), state) in self.blocks() {
            let escaped = state.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = writeln!(out, "    (({x}, {y}, {z}), \"{escaped}\"),");
        }
        let _ = writeln!(out, "];");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "pub fn apply(mut set_block: impl FnMut(i32, i32, i32, &str)) {{"
        );
        for ((x, y, z), state) in self.blocks() {
            let escaped = state.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = writeln!(out, "    set_block({x}, {y}, {z}, \"{escaped}\");");
        }
        let _ = writeln!(out, "}}");
        out
    }

    /// 将结构写成 `.rs` 文件（父目录自动创建）。
    pub fn write_rs(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.to_rust_source())
    }
}

// ---------------------------------------------------------------------------
// 录像机：按 tick 保存指定区域的全部方块信息，可导出 .rs 供测试直接 include!
// ---------------------------------------------------------------------------

/// 区域方块状态源；`V` 可为 `u32`（真实运行时 state ID）或 `&str`（纯编辑器的状态名）。
pub trait BlockField<V: Clone> {
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<V>;
}

impl BlockField<String> for BlockEditor {
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<String> {
        self.get(x, y, z).map(str::to_string)
    }
}

/// 单 tick 的区域全量方块帧。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionFrame<V> {
    pub tick: u64,
    pub blocks: std::collections::BTreeMap<(i32, i32, i32), V>,
}

/// 区域录像机：保存指定 tick 数的指定区域全部方块信息。
///
/// 例：tick=1 时 (x,y,z) 是泥土，tick=55 时变成了草方块——
/// 可用 `block_at(1, pos)` / `block_at(55, pos)` 精确断言，
/// 也可用 `changes(1, 55)` 列出所有变化坐标与前后值。
#[derive(Debug, Clone)]
pub struct FrameRecorder<V> {
    min: (i32, i32, i32),
    max: (i32, i32, i32),
    frames: Vec<RegionFrame<V>>,
}

impl<V: Clone + PartialEq + std::fmt::Debug> FrameRecorder<V> {
    pub fn new(min: (i32, i32, i32), max: (i32, i32, i32)) -> Self {
        Self {
            min,
            max,
            frames: Vec::new(),
        }
    }

    pub fn min(&self) -> (i32, i32, i32) {
        self.min
    }

    pub fn max(&self) -> (i32, i32, i32) {
        self.max
    }

    pub fn frames(&self) -> &[RegionFrame<V>] {
        &self.frames
    }

    /// 录制一个 tick 的区域全量方块状态。
    pub fn record(&mut self, tick: u64, field: &impl BlockField<V>) {
        let mut blocks = std::collections::BTreeMap::new();
        for x in self.min.0..=self.max.0 {
            for y in self.min.1..=self.max.1 {
                for z in self.min.2..=self.max.2 {
                    if let Some(value) = field.block_at(x, y, z) {
                        blocks.insert((x, y, z), value);
                    }
                }
            }
        }
        self.frames.push(RegionFrame { tick, blocks });
    }

    pub fn frame(&self, tick: u64) -> Option<&RegionFrame<V>> {
        self.frames.iter().find(|f| f.tick == tick)
    }

    pub fn block_at(&self, tick: u64, pos: (i32, i32, i32)) -> Option<&V> {
        self.frame(tick)?.blocks.get(&pos)
    }

    /// 列出 `from_tick -> to_tick` 之间发生变化的全部坐标 `(pos, before, after)`。
    pub fn changes(
        &self,
        from_tick: u64,
        to_tick: u64,
    ) -> Vec<((i32, i32, i32), V, V)> {
        let (Some(from), Some(to)) = (self.frame(from_tick), self.frame(to_tick)) else {
            return Vec::new();
        };
        from.blocks
            .iter()
            .filter_map(|(&pos, before)| {
                to.blocks
                    .get(&pos)
                    .filter(|after| *after != before)
                    .map(|after| (pos, before.clone(), after.clone()))
            })
            .collect()
    }

    /// 导出为零依赖 `.rs` 录像文件，可在 `qexed_block_test` 等 crate 直接 include!。
    pub fn to_rust_source(&self, value_rust_type: &str) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "// 由 qexed_test_world_editer::FrameRecorder 生成的区域录像。");
        let _ = writeln!(out, "// 区域 {:?}..={:?}，共 {} 帧。", self.min, self.max, self.frames.len());
        let _ = writeln!(out, "pub const FRAMES: &[(u64, &[((i32, i32, i32), {value_rust_type})])] = &[");
        for frame in &self.frames {
            let _ = writeln!(out, "    ({}, &[", frame.tick);
            for (&pos, value) in &frame.blocks {
                let _ = writeln!(out, "        (({}, {}, {}), {:?}),", pos.0, pos.1, pos.2, value);
            }
            let _ = writeln!(out, "    ]),");
        }
        let _ = writeln!(out, "];");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "pub fn block_at(tick: u64, pos: (i32, i32, i32)) -> Option<{value_rust_type}> {{"
        );
        let _ = writeln!(
            out,
            "    FRAMES.iter().find(|(t, _)| *t == tick)?.1.iter().find(|(p, _)| *p == pos).map(|(_, v)| *v)"
        );
        let _ = writeln!(out, "}}");
        out
    }

    pub fn write_rs(&self, path: impl AsRef<Path>, value_rust_type: &str) -> std::io::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.to_rust_source(value_rust_type))
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[test]
    fn recorder_captures_tick_1_dirt_and_tick_55_grass_block() {
        let mut editor = BlockEditor::new("crop_growth");
        editor.set(8, 64, 8, "minecraft:dirt");
        let mut rec = FrameRecorder::new((8, 64, 8), (8, 64, 8));
        rec.record(1, &editor);
        editor.set(8, 64, 8, "minecraft:grass_block[snowy=false]");
        rec.record(55, &editor);

        assert_eq!(rec.block_at(1, (8, 64, 8)).map(String::as_str), Some("minecraft:dirt"));
        assert_eq!(
            rec.block_at(55, (8, 64, 8)).map(String::as_str),
            Some("minecraft:grass_block[snowy=false]")
        );
        assert_eq!(
            rec.changes(1, 55),
            vec![(
                (8, 64, 8),
                "minecraft:dirt".to_string(),
                "minecraft:grass_block[snowy=false]".to_string()
            )]
        );
        let src = rec.to_rust_source("&'static str");
        assert!(src.contains("pub fn block_at(tick: u64, pos: (i32, i32, i32)) -> Option<&'static str>"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_exports_deterministic_standalone_rs() {
        let mut editor = BlockEditor::new("redstone_clock");
        editor.set(0, 0, 0, "minecraft:stone");
        editor.set(0, 1, 0, "minecraft:redstone_wire[power=0]");
        let src = editor.to_rust_source();
        assert!(src.contains("pub fn apply(mut set_block: impl FnMut(i32, i32, i32, &str))"));
        assert!(src.contains("set_block(0, 1, 0, \"minecraft:redstone_wire[power=0]\");"));
        assert_eq!(editor.get(0, 1, 0), Some("minecraft:redstone_wire[power=0]"));
        assert_eq!(editor.remove(0, 1, 0).as_deref(), Some("minecraft:redstone_wire[power=0]"));
        assert_eq!(editor.len(), 1);
    }

    #[test]
    fn fill_and_remove_are_inclusive() {
        let mut editor = BlockEditor::new("floor");
        editor.fill((0, 0, 0), (1, 0, 1), "minecraft:stone");
        assert_eq!(editor.len(), 4);
        editor.remove(1, 0, 1);
        assert_eq!(editor.len(), 3);
    }
}
