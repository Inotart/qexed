//! Feature decoration pipeline (26.4.1 `ChunkGenerator.applyBiomeDecoration`):
//! placement modifiers, block state providers, predicates, configured features,
//! biome feature lists, and the multi-chunk `WorldGenRegion` model.

pub mod block_updates;
pub mod direction;
pub mod features;
pub mod level_view;
pub mod meta;
pub mod pipeline;
pub mod placement;
pub mod predicates;
pub mod providers;
pub mod region;
pub mod state_provider;
