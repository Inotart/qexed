//! Standalone, strongly typed item layer for Minecraft 26.4.1 (protocol 779).
//!
//! - [`generated`] is 100% produced by `tools/gen_items.py --apply` (DO NOT EDIT).
//! - [`components`] and [`stack`] are hand-written strongly typed component/stack
//!   state. There are no string-keyed component maps or property concatenation.
//! - [`behavior`] is hand-written and holds the extension points (stack merge,
//!   durability, tool speed/damage, food settlement, armor stats, enchantment
//!   modifiers). The generator never writes that directory.
//! - No business crate is linked or referenced.

pub mod behavior;
pub mod components;
pub mod generated;
pub mod stack;

pub use behavior::*;
pub use components::*;
pub use generated::*;
pub use stack::ItemStack;
