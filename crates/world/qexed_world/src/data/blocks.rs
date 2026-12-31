//! Block state registry built from the official `reports/block_states.json`.
//!
//! Every vanilla block state has a global numeric id (0..37840 for 26.4.1).  The
//! generator works with those ids (like vanilla `BlockState`s) and converts
//! between ids, canonical state keys (`minecraft:oak_log[axis=y]`) and the
//! palette entries used by chunk NBT.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use crate::error::{WorldError, WorldResult};

/// Canonical description of one block state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockStateDesc {
    pub name: String,
    /// Properties sorted by key.
    pub props: Vec<(String, String)>,
}

impl BlockStateDesc {
    pub fn canonical_key(&self) -> String {
        canonical_key(&self.name, &self.props)
    }
}

pub fn canonical_key(name: &str, props: &[(String, String)]) -> String {
    if props.is_empty() {
        name.to_string()
    } else {
        let mut out = String::with_capacity(name.len() + props.len() * 12);
        out.push_str(name);
        out.push('[');
        let mut sorted: Vec<&(String, String)> = props.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (i, (k, v)) in sorted.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(k);
            out.push('=');
            out.push_str(v);
        }
        out.push(']');
        out
    }
}

#[derive(Debug, Default, Clone)]
pub struct BlockInfo {
    pub default: u32,
    pub properties: Vec<(String, Vec<String>)>,
    pub states: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct BlockStates {
    by_key: HashMap<String, u32>,
    by_id: Vec<Option<BlockStateDesc>>,
    default_by_name: HashMap<String, u32>,
    pub blocks: HashMap<String, BlockInfo>,
    pub max_state_id: u32,
    /// Vanilla physics flags per global state id (exported by `tools/ExportBlockPhysics.java`):
    /// bit0 isSolid, bit1 canBeReplaced, bit2 liquid, bit3 isAir, bit4 collisionFullBlock,
    /// bits 5..=10 faceSturdy for DOWN, UP, NORTH, SOUTH, WEST, EAST.
    pub flags: Vec<u32>,
    /// Block name -> simple Java class name (exported by `tools/DumpBlockClasses.java`).
    classes: HashMap<String, String>,
}

impl BlockStates {
    pub fn load(json: &str) -> WorldResult<Self> {
        let value: Value = serde_json::from_str(json)
            .map_err(|e| WorldError::Data(format!("block_states: {e}")))?;
        let blocks_obj = value
            .get("blocks")
            .and_then(Value::as_object)
            .ok_or_else(|| WorldError::Data("block_states: missing blocks".into()))?;
        let max_state_id = value
            .get("max_state_id")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32;
        let mut by_key = HashMap::with_capacity(40_000);
        let mut by_id: Vec<Option<BlockStateDesc>> = vec![None; max_state_id as usize + 1];
        let mut default_by_name = HashMap::with_capacity(1400);
        let mut blocks = HashMap::with_capacity(1400);

        for (name, blk) in blocks_obj {
            let default = blk.get("default").and_then(Value::as_u64).unwrap_or(0) as u32;
            let mut properties = Vec::new();
            if let Some(props) = blk.get("properties").and_then(Value::as_object) {
                for (k, v) in props {
                    let values: Vec<String> = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    properties.push((k.clone(), values));
                }
                properties.sort_by(|a, b| a.0.cmp(&b.0));
            }
            let mut states = Vec::new();
            if let Some(list) = blk.get("states").and_then(Value::as_array) {
                for st in list {
                    let Some(id) = st.get(0).and_then(Value::as_u64).map(|v| v as u32) else {
                        continue;
                    };
                    states.push(id);
                    let mut props: Vec<(String, String)> = Vec::new();
                    if let Some(obj) = st.get(1).and_then(Value::as_object) {
                        for (k, v) in obj {
                            if let Some(s) = v.as_str() {
                                props.push((k.clone(), s.to_string()));
                            }
                        }
                        props.sort_by(|a, b| a.0.cmp(&b.0));
                    }
                    let desc = BlockStateDesc {
                        name: name.clone(),
                        props: props.clone(),
                    };
                    by_key.insert(desc.canonical_key(), id);
                    if (id as usize) < by_id.len() {
                        by_id[id as usize] = Some(desc);
                    }
                }
            }
            default_by_name.insert(name.clone(), default);
            blocks.insert(
                name.clone(),
                BlockInfo {
                    default,
                    properties,
                    states,
                },
            );
        }

        Ok(Self {
            by_key,
            by_id,
            default_by_name,
            blocks,
            max_state_id,
            flags: Vec::new(),
            classes: HashMap::new(),
        })
    }

    pub fn load_physics_json(&mut self, json: &str) -> WorldResult<()> {
        let v: Value = serde_json::from_str(json)
            .map_err(|e| WorldError::Data(format!("block_physics: {e}")))?;
        self.flags = v
            .get("flags")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_u64)
                    .map(|n| n as u32)
                    .collect()
            })
            .unwrap_or_default();
        Ok(())
    }

    pub fn load_classes_json(&mut self, json: &str) -> WorldResult<()> {
        let v: Value = serde_json::from_str(json)
            .map_err(|e| WorldError::Data(format!("block_classes: {e}")))?;
        if let Some(obj) = v.as_object() {
            for (name, cls) in obj {
                if let Some(c) = cls.as_str() {
                    let simple = c.rsplit('.').next().unwrap_or(c).to_string();
                    self.classes.insert(name.clone(), simple);
                }
            }
        }
        Ok(())
    }

    /// Simple Java block class name for a state's block (e.g. `TallGrassBlock`).
    pub fn class_name(&self, id: u32) -> &str {
        self.classes
            .get(self.name(id))
            .map(String::as_str)
            .unwrap_or("Block")
    }

    /// Declared properties of the block (name -> allowed values).
    pub fn block_properties(&self, name: &str) -> &[(String, Vec<String>)] {
        self.blocks
            .get(name)
            .map(|b| b.properties.as_slice())
            .unwrap_or(&[])
    }

    #[inline]
    pub fn phys_flag(&self, id: u32, bit: u32) -> bool {
        self.flags
            .get(id as usize)
            .is_some_and(|f| (f & (1u32 << bit)) != 0)
    }

    /// Vanilla `BlockState.isSolid()`.
    #[inline]
    pub fn is_solid(&self, id: u32) -> bool {
        self.phys_flag(id, 0)
    }

    /// Vanilla `BlockState.canBeReplaced()`.
    #[inline]
    pub fn can_be_replaced(&self, id: u32) -> bool {
        self.phys_flag(id, 1)
    }

    /// Non-empty fluid state (water, lava, waterlogged).
    #[inline]
    pub fn is_liquid(&self, id: u32) -> bool {
        self.phys_flag(id, 2)
    }

    #[inline]
    pub fn collision_full_block(&self, id: u32) -> bool {
        self.phys_flag(id, 4)
    }

    /// `isFaceSturdy` for direction index (`0=down,1=up,2=north,3=south,4=west,5=east`).
    #[inline]
    pub fn is_face_sturdy(&self, id: u32, dir_index: usize) -> bool {
        self.phys_flag(id, 5 + dir_index as u32)
    }

    pub fn prop_str(&self, id: u32, key: &str) -> Option<&str> {
        self.props(id)
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn prop_bool(&self, id: u32, key: &str) -> Option<bool> {
        self.prop_str(id, key).map(|s| s == "true")
    }

    pub fn default_state(&self, name: &str) -> Option<u32> {
        self.default_by_name.get(name).copied()
    }

    /// Looks up a state by name + property pairs. Returns the default state when
    /// the property combination does not exist (vanilla falls back similarly when
    /// a state property is irrelevant), and `None` for unknown blocks.
    pub fn state(&self, name: &str, props: &[(&str, &str)]) -> Option<u32> {
        if props.is_empty() {
            return self.default_state(name);
        }
        let owned: Vec<(String, String)> = props
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        let key = canonical_key(name, &owned);
        if let Some(id) = self.by_key.get(&key) {
            return Some(*id);
        }
        // Fill unspecified properties from the block's default state so partial
        // property maps (e.g. sparse `properties` in NBT) also resolve.
        let info = self.blocks.get(name)?;
        let default_desc = self.desc(info.default);
        let mut merged: Vec<(String, String)> = Vec::new();
        for (pk, _) in &info.properties {
            if let Some((_, v)) = owned.iter().find(|(k, _)| k == pk) {
                merged.push((pk.clone(), v.clone()));
            } else if let Some(dd) = default_desc
                && let Some((_, dv)) = dd.props.iter().find(|(dk, _)| dk == pk)
            {
                merged.push((pk.clone(), dv.clone()));
            }
        }
        merged.sort_by(|a, b| a.0.cmp(&b.0));
        let merged_key = canonical_key(name, &merged);
        if let Some(id) = self.by_key.get(&merged_key) {
            return Some(*id);
        }

        // Fall back to default state for the block.
        Some(info.default)
    }

    /// Parses a block state string like `minecraft:stone` or
    /// `minecraft:oak_log[axis=y]`, falling back to the default state.
    pub fn state_from_string(&self, s: &str) -> Option<u32> {
        let (name, props) = if let Some(br) = s.find('[') {
            let name = &s[..br];
            let inside = s[br + 1..].trim_end_matches(']');
            let pairs: Vec<(&str, &str)> = inside
                .split(',')
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let mut it = p.splitn(2, '=');
                    (it.next().unwrap_or(""), it.next().unwrap_or(""))
                })
                .collect();
            (name, pairs)
        } else {
            (s, Vec::new())
        };
        self.state(name, &props)
    }

    pub fn with_property(&self, id: u32, key: &str, value: &str) -> u32 {
        let Some(desc) = self.desc(id) else {
            return id;
        };
        let mut props: Vec<(String, String)> = desc
            .props
            .iter()
            .filter(|(k, _)| k != key)
            .cloned()
            .collect();
        props.push((key.to_string(), value.to_string()));
        self.state(
            &desc.name,
            &props
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect::<Vec<_>>(),
        )
        .unwrap_or(id)
    }

    pub fn desc(&self, id: u32) -> Option<&BlockStateDesc> {
        self.by_id.get(id as usize).and_then(|o| o.as_ref())
    }

    pub fn name(&self, id: u32) -> &str {
        self.desc(id)
            .map(|d| d.name.as_str())
            .unwrap_or("minecraft:air")
    }

    pub fn props(&self, id: u32) -> &[(String, String)] {
        self.desc(id).map(|d| d.props.as_slice()).unwrap_or(&[])
    }

    pub fn is_air(&self, id: u32) -> bool {
        // Phase 0: delegate to the `qexed_block` TAG_AIR bitset for registry
        // ids (equivalence is enforced by `qexed_bridge::verify_registry_alignment`
        // in tests and on debug loads); out-of-registry ids supplied by hooks
        // keep the original string semantics (`name()` falls back to air).
        if (id as usize) < crate::data::qexed_bridge::STATE_COUNT {
            crate::data::qexed_bridge::is_air_state(id)
        } else {
            matches!(
                self.name(id),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        }
    }

    pub fn is(&self, id: u32, name: &str) -> bool {
        self.name(id) == name
    }

    /// Canonical state id for `name`, panicking (with a clear message) when the
    /// vanilla data does not define it. Used for states referenced by JSON data.
    pub fn require_default(&self, name: &str) -> u32 {
        self.default_state(name)
            .unwrap_or_else(|| panic!("unknown vanilla block state: {name}"))
    }
}

/// Shared handle used across generators.
pub type SharedBlockStates = Arc<BlockStates>;
