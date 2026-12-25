//! `qexed_play_world`：协议 779（26.4.1）原生可玩世界层。
//!
//! 通过 `CoreSdk::generate_chunk(x, z)` 取默认/插件当前区块引擎的 26.4.1 命名 NBT，
//! 转换为 `level_chunk_with_light`（779），并处理 `player_action` / `use_item_on`
//! 实现原生客户端的方块破坏与放置；仅挂在 `PlayHooks` 上 opt-in，不改 `qexed_play`
//! 原有基线，保证 54 协议矩阵零回归。

pub mod codec;
pub mod commands;
pub mod dimension;
pub mod hooks;
pub mod nbt_chunk;
pub mod player;
pub mod registry;
pub mod world;

pub use dimension::{OVERWORLD, THE_END, THE_NETHER};
pub use hooks::PlayWorldHooks;
pub use nbt_chunk::ChunkData;
pub use player::{GameMode, Inventory, ItemStack, PlayerSession};
pub use registry::Registry;
pub use world::{PlayWorld, ReplyFrames};
