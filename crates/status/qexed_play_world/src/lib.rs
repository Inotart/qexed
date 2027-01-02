//! `qexed_play_world`：协议 779（26.4.1）原生可玩世界层。
//!
//! 通过 `CoreSdk::generate_chunk(x, z)` 取默认/插件当前区块引擎的 26.4.1 命名 NBT，
//! 转换为 `level_chunk_with_light`（779），并处理 `player_action` / `use_item_on`
//! 实现原生客户端的方块破坏与放置；仅挂在 `PlayHooks` 上 opt-in，不改 `qexed_play`
//! 原有基线，保证 54 协议矩阵零回归。
//!
//! M29 起：经 `qexed_translate` 投影到 779 权威层的 `764..=779` 客户端（含 26.3/777）
//! 同样启用原生 Play 世界（[`hooks::supports_native_world`]）。

pub mod anvil;
pub mod beacon;
pub mod block_entities;
pub mod border;
pub mod brewing;
pub mod chat;
pub mod codec;
pub mod commands;
pub mod containers;
pub mod crafting;
pub mod durability;
pub mod debug_stick;
pub mod drops;
pub mod enchantment;
pub mod enchanting;
pub mod entity_sounds;
pub mod explosions;
pub mod external_bridge;
pub mod fire;
pub mod fluid;
pub mod furnace;
pub mod grindstone;
pub mod hooks;
pub mod light;
pub mod locate;
pub mod menus;
pub mod mob_attributes;
pub mod nbt_chunk;
pub mod orbs;
pub mod player;
pub mod projectiles;
pub mod random_ticks;
pub mod redstone;
pub mod registry_docs;
pub mod rules;
pub mod smithing;
pub mod sound;
pub mod spawning;
pub mod tools;
pub mod world;
pub mod micro_world;
pub mod micro_players;
pub mod micro_plugins;
pub mod network_sim;

pub use qexed_play_admin as admin;
pub use qexed_play_env::{dimension, effects, food, weather};
pub use qexed_play_region as region;
pub use qexed_play_registry as registry;

pub use admin::{BanEntry, OperatorEntry, ServerAdmin, WhitelistEntry};
pub use block_entities::BlockEntity;
pub use crafting::{CraftingGrid, match_grid};
pub use dimension::{OVERWORLD, THE_END, THE_NETHER};
pub use furnace::FurnaceState;
pub use chat::{
    ChatContext, ChatDispatch, ChatHook, ChatOutcome, DEFAULT_CHAT_FORMAT,
    DEFAULT_MAX_CHAT_LENGTH, LastSeenUpdate, MESSAGE_SIGNATURE_BYTES, SignPolicy, SignedChatInfo,
    decode_signed_chat_info,
};
pub use hooks::{
    CustomPayloadContext, CustomPayloadHook, CustomPayloadOutcome, MINECRAFT_BRAND_CHANNEL,
    decode_brand_payload, encode_brand_payload, supports_native_world, PlayWorldHooks,
    TRANSLATED_NATIVE_PROTOCOLS,
};
pub use nbt_chunk::ChunkData;
pub use player::{GameMode, Inventory, ItemStack, PlayerSession};
pub use registry::Registry;
pub use world::{CraftingRecipeContext, GameplayHooks, PlayWorld, ReplyFrames};
