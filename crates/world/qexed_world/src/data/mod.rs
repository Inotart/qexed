//! Vanilla data pack loading.
//!
//! A data root is a directory that contains the vanilla data pack layout:
//!
//! ```text
//! <root>/data/minecraft/worldgen/<registry>/**.json
//! <root>/data/minecraft/tags/<registry>/**.json
//! <root>/data/minecraft/dimension_type/*.json
//! <root>/reports/block_states.json
//! ```
//!
//! `assets/vanilla` inside this crate is exactly such a root, generated from
//! the official Minecraft 26.4.1 server jar (see `tools/build_assets.py`).

pub mod blocks;
pub mod facts_bridge;
pub mod qexed_bridge;
pub mod tags;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use crate::error::{WorldError, WorldResult};
pub use blocks::{BlockInfo, BlockStateDesc, BlockStates};
pub use tags::Tags;

/// Worldgen registries loaded from `data/minecraft/worldgen/<kind>`.
pub const WORLDSGEN_KINDS: &[&str] = &[
    "biome",
    "block_state_provider",
    "carver",
    "density_function",
    "feature",
    "flat_level_generator_preset",
    "material_condition",
    "material_rule",
    "multi_noise_biome_source_parameter_list",
    "noise",
    "noise_settings",
    "placed_feature",
    "processor_list",
    "structure",
    "structure_set",
    "template_pool",
    "world_preset",
];

#[derive(Debug, Clone)]
pub struct VanillaData {
    pub root: PathBuf,
    pub blocks: BlockStates,
    pub block_tags: Tags,
    pub fluid_tags: Tags,
    pub biome_tags: Tags,
    pub structure_tags: Tags,
    /// kind -> (id -> raw JSON)
    registries: BTreeMap<String, BTreeMap<String, Value>>,
}

impl VanillaData {
    /// Loads a vanilla data root from disk.
    pub fn load(root: impl AsRef<Path>) -> WorldResult<Arc<Self>> {
        let root = root.as_ref().to_path_buf();
        let mc = root.join("data").join("minecraft");
        if !mc.is_dir() {
            return Err(WorldError::Data(format!(
                "data root `{}` does not contain data/minecraft",
                root.display()
            )));
        }

        let blocks_json = std::fs::read_to_string(root.join("reports").join("block_states.json"))
            .map_err(|e| {
            WorldError::Data(format!(
                "missing reports/block_states.json under {}: {e}",
                root.display()
            ))
        })?;
        let mut blocks = BlockStates::load(&blocks_json)?;
        if let Ok(phys) = std::fs::read_to_string(root.join("reports").join("block_physics.json")) {
            blocks.load_physics_json(&phys)?;
        }
        if let Ok(cls) = std::fs::read_to_string(root.join("reports").join("block_classes.json")) {
            blocks.load_classes_json(&cls)?;
        }

        // Phase-0 gate: when the loaded data root is the bundled 779 registry,
        // force-align it with the generated `qexed_block` tables. Custom data
        // roots of other versions keep their own JSON truth and skip this.
        #[cfg(debug_assertions)]
        if blocks.max_state_id as usize + 1 == qexed_bridge::STATE_COUNT
            && let Err(report) = qexed_bridge::verify_registry_alignment(&blocks)
        {
            panic!("qexed_block <-> qexed_world registry misalignment:\n{report}");
        }

        let block_tags = Tags::load_dir(&mc.join("tags").join("block"))?;
        let fluid_tags = Tags::load_dir(&mc.join("tags").join("fluid"))?;
        let biome_tags = Tags::load_dir(&mc.join("tags").join("worldgen").join("biome"))?;
        let structure_tags = Tags::load_dir(&mc.join("tags").join("worldgen").join("structure"))?;

        let mut registries = BTreeMap::new();
        for kind in WORLDSGEN_KINDS {
            let dir = mc.join("worldgen").join(kind);
            let mut map = BTreeMap::new();
            if dir.is_dir() {
                collect_json(&dir, &dir, "minecraft", &mut map)?;
            }
            registries.insert((*kind).to_string(), map);
        }
        // dimension_type lives at data/minecraft/dimension_type
        let dim_dir = mc.join("dimension_type");
        let mut dims = BTreeMap::new();
        if dim_dir.is_dir() {
            collect_json(&dim_dir, &dim_dir, "minecraft", &mut dims)?;
        }
        registries.insert("dimension_type".to_string(), dims);

        Ok(Arc::new(Self {
            root,
            blocks,
            block_tags,
            fluid_tags,
            biome_tags,
            structure_tags,
            registries,
        }))
    }

    /// Loads the data pack bundled with the crate (`assets/vanilla`).
    pub fn bundled() -> WorldResult<Arc<Self>> {
        if let Ok(root) = std::env::var("QEXED_WORLD_DATA") {
            return Self::load(root);
        }
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("vanilla");
        if manifest.is_dir() {
            return Self::load(manifest);
        }
        Self::load(PathBuf::from("assets").join("vanilla"))
    }

    pub fn raw(&self, kind: &str, id: &str) -> Option<&Value> {
        self.registries.get(kind).and_then(|m| m.get(id))
    }

    pub fn require_raw(&self, kind: &str, id: &str) -> WorldResult<&Value> {
        self.raw(kind, id).ok_or_else(|| WorldError::UnknownEntry {
            kind: kind.to_string(),
            id: id.to_string(),
        })
    }

    pub fn ids(&self, kind: &str) -> Vec<&str> {
        self.registries
            .get(kind)
            .map(|m| m.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    pub fn count(&self, kind: &str) -> usize {
        self.registries.get(kind).map(|m| m.len()).unwrap_or(0)
    }

    /// Returns a deep copy with `sea_level` overridden in a `noise_settings` entry.
    pub fn clone_for_selfcheck(&self) -> WorldResult<Self> {
        Ok(self.clone())
    }

    pub fn set_sea_level(&mut self, dimension: &str, level: i64) {
        let id = if dimension.contains(':') {
            dimension.to_string()
        } else {
            format!("minecraft:{dimension}")
        };
        if let Some(raw) = self
            .registries
            .get_mut("noise_settings")
            .and_then(|m| m.get_mut(&id))
            && let Some(obj) = raw.as_object_mut()
        {
            obj.insert("sea_level".into(), Value::from(level));
        }
    }
}

fn collect_json(
    base: &Path,
    dir: &Path,
    namespace: &str,
    out: &mut BTreeMap<String, Value>,
) -> WorldResult<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_json(base, &path, namespace, out)?;
        } else if path.extension().is_some_and(|e| e == "json") {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .with_extension("")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            let id = format!("{namespace}:{rel}");
            let text = std::fs::read_to_string(&path)?;
            let value: Value = serde_json::from_str(&text)
                .map_err(|e| WorldError::Data(format!("parse {}: {e}", path.display())))?;
            out.insert(id, value);
        }
    }
    Ok(())
}
