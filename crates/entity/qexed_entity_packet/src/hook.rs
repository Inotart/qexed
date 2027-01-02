//! Data-driven `entity_type_id` routing hook for entity packet layouts.
//!
//! Built-in definitions come from `data/779/*` (via `qexed_entity` facts) and
//! cover the 163 vanilla entity types. Third-party hooks register JSON
//! definitions declaring entity type ID, metadata slots, serializers and
//! initial values, take priority over built-ins for their IDs, and restore
//! built-in routing when unregistered — without touching the packet codec core.
//!
//! # Example (data-driven redstone-related custom entity)
//!
//! Redstone dust/wire/repeaters are **blocks**, not entities; the example below
//! only demonstrates that the hook can add a hypothetical custom entity whose
//! metadata is declared entirely in JSON:
//!
//! ```json
//! {
//!   "entity_type_id": 9001,
//!   "key": "qexed:redstone_probe_orb",
//!   "add_data": 0,
//!   "metadata_slots": [
//!     { "slot": 8, "serializer": 8, "name": "powered" },
//!     { "slot": 9, "serializer": 1, "name": "signal_strength" }
//!   ],
//!   "initial_values": [
//!     { "slot": 8, "serializer": 8, "value": false },
//!     { "slot": 9, "serializer": 1, "value": 15 }
//!   ]
//! }
//! ```

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use qexed_entity::{
    generated::registry::EntityKind,
    metadata::{ENTITY_BASE_SLOTS, slots_for},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    codec::{
        AddEntityPacket, MetadataEntry, MetadataValue, SetEntityDataPacket, encode_metadata_entries,
        encode_metadata_entry,
    },
    error::{EntityPacketError, HookError},
    generated::{ENTITY_TYPE_COUNT, ENTITY_TYPE_KEYS, SERIALIZERS},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum HookSource {
    BuiltIn,
    Hook,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookMetadataSlot {
    pub slot: u8,
    pub serializer: u8,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HookInitialValue {
    pub slot: u8,
    pub serializer: u8,
    pub value: Value,
}

/// JSON-declared entity type packet layout and initial metadata values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HookEntityDefinition {
    pub entity_type_id: i32,
    pub key: String,
    #[serde(default)]
    pub metadata_slots: Vec<HookMetadataSlot>,
    #[serde(default)]
    pub initial_values: Vec<HookInitialValue>,
    #[serde(default)]
    pub add_data: i32,
}

impl HookEntityDefinition {
    pub fn validate(&self) -> Result<(), HookError> {
        if self.entity_type_id < 0 {
            return Err(HookError::InvalidEntityTypeId(self.entity_type_id));
        }
        if self.key.is_empty() {
            return Err(HookError::InvalidJson("empty entity key".into()));
        }
        let mut seen = [false; 255];
        for slot_def in &self.metadata_slots {
            check_slot_serializer(slot_def.slot, slot_def.serializer)?;
            if seen[usize::from(slot_def.slot)] {
                return Err(HookError::DuplicateSlot(slot_def.slot));
            }
            seen[usize::from(slot_def.slot)] = true;
        }
        for initial in &self.initial_values {
            check_slot_serializer(initial.slot, initial.serializer)?;
            let declared = self
                .metadata_slots
                .iter()
                .find(|s| s.slot == initial.slot)
                .ok_or(HookError::InvalidSlot(initial.slot))?;
            if declared.serializer != initial.serializer {
                return Err(HookError::SerializerMismatch {
                    slot: initial.slot,
                    expected: declared.serializer,
                    found: initial.serializer,
                });
            }
            let _ = json_to_metadata_value(initial.slot, initial.serializer, &initial.value)?;
        }
        Ok(())
    }

    /// Validate and convert the declared initial values into typed metadata entries.
    pub fn initial_metadata_entries(&self) -> Result<Vec<MetadataEntry>, HookError> {
        self.validate()?;
        self.initial_values
            .iter()
            .map(|v| {
                Ok(MetadataEntry::new(
                    v.slot,
                    v.serializer,
                    json_to_metadata_value(v.slot, v.serializer, &v.value)?,
                ))
            })
            .collect()
    }
}

/// Resolved entity layout: either built-in 779 data or a hook override.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedEntityType {
    pub entity_type_id: i32,
    pub key: String,
    pub metadata_slots: Vec<HookMetadataSlot>,
    pub initial_values: Vec<HookInitialValue>,
    pub add_data: i32,
    pub source: HookSource,
}

/// Implemented by hosts that want to register data-driven entity extensions.
pub trait EntityPacketHook: Send + Sync {
    /// Stable identifier used by [`EntityPacketHookRegistry::unregister`].
    fn name(&self) -> &'static str;

    /// JSON document: either one [`HookEntityDefinition`], an array of them,
    /// or `{ "definitions": [ ... ] }`.
    fn definitions_json(&self) -> &str;

    /// Called after decoding an `AddEntity` packet routed to one of this hook's IDs.
    fn on_add_entity(&self, _packet: &AddEntityPacket) -> Result<(), HookError> {
        Ok(())
    }

    /// Broadcast callback for `SetEntityData` packets (the packet itself carries
    /// no entity type ID, so routing to a specific type is done by the host).
    fn on_set_entity_data(&self, _packet: &SetEntityDataPacket) -> Result<(), HookError> {
        Ok(())
    }
}

/// Parse a JSON hook definition document into validated definitions.
pub fn parse_hook_definitions(json: &str) -> Result<Vec<HookEntityDefinition>, HookError> {
    let parsed: Value = serde_json::from_str(json)
        .map_err(|err| HookError::InvalidJson(err.to_string()))?;
    let values: Vec<Value> = match parsed {
        Value::Array(items) => items,
        Value::Object(map) => match map.get("definitions") {
            Some(Value::Array(items)) => items.clone(),
            Some(_) => return Err(HookError::InvalidJson("definitions must be an array".into())),
            None => vec![Value::Object(map)],
        },
        _ => return Err(HookError::InvalidJson("expected object or array".into())),
    };
    if values.is_empty() {
        return Err(HookError::EmptyDefinitions);
    }
    let definitions: Vec<HookEntityDefinition> = values
        .into_iter()
        .map(|v| serde_json::from_value(v).map_err(|e| HookError::InvalidJson(e.to_string())))
        .collect::<Result<_, _>>()?;
    for def in &definitions {
        def.validate()?;
    }
    Ok(definitions)
}

fn check_slot_serializer(slot: u8, serializer: u8) -> Result<(), HookError> {
    if slot > 254 {
        return Err(HookError::InvalidSlot(slot));
    }
    if usize::from(serializer) >= SERIALIZERS.len() {
        return Err(HookError::InvalidSerializerId(i32::from(serializer)));
    }
    Ok(())
}

fn json_int(v: &Value, slot: u8, encoding: &str) -> Result<i64, HookError> {
    v.as_i64().ok_or_else(|| HookError::InvalidInitialValue {
        slot,
        reason: format!("expected integer for {encoding}"),
    })
}

fn json_float(v: &Value, slot: u8) -> Result<f32, HookError> {
    v.as_f64()
        .map(|f| f as f32)
        .ok_or_else(|| HookError::InvalidInitialValue {
            slot,
            reason: "expected number".into(),
        })
}

fn json_array(v: &Value, slot: u8, len: usize) -> Result<&Vec<Value>, HookError> {
    let arr = v.as_array().ok_or_else(|| HookError::InvalidInitialValue {
        slot,
        reason: "expected array".into(),
    })?;
    if arr.len() != len {
        return Err(HookError::InvalidInitialValue {
            slot,
            reason: format!("expected {len} elements, got {}", arr.len()),
        });
    }
    Ok(arr)
}

fn json_to_metadata_value(
    slot: u8,
    serializer: u8,
    value: &Value,
) -> Result<MetadataValue, HookError> {
    let encoding = SERIALIZERS[usize::from(serializer)].value_encoding;
    let err = |reason: &str| HookError::InvalidInitialValue {
        slot,
        reason: reason.into(),
    };
    let value = match encoding {
        "i8" => MetadataValue::Byte(i8::try_from(json_int(value, slot, encoding)?).map_err(|_| err("i8 overflow"))?),
        "varint" => MetadataValue::Int(i32::try_from(json_int(value, slot, encoding)?).map_err(|_| err("varint overflow"))?),
        "varlong" => MetadataValue::Long(json_int(value, slot, encoding)?),
        "f32_be" => MetadataValue::Float(json_float(value, slot)?),
        "string_utf8" => MetadataValue::String(value.as_str().ok_or_else(|| err("expected string"))?.into()),
        "component_json" => MetadataValue::Component(value.as_str().ok_or_else(|| err("expected JSON string"))?.into()),
        "optional_component_json" => MetadataValue::OptionalComponent(match value {
            Value::Null => None,
            _ => Some(value.as_str().ok_or_else(|| err("expected JSON string"))?.into()),
        }),
        "bool" => MetadataValue::Boolean(value.as_bool().ok_or_else(|| err("expected bool"))?),
        "rotations" => {
            let arr = json_array(value, slot, 3)?;
            MetadataValue::Rotations(
                json_float(&arr[0], slot)?,
                json_float(&arr[1], slot)?,
                json_float(&arr[2], slot)?,
            )
        }
        "packed_block_pos_i64_be" => MetadataValue::BlockPos(json_int(value, slot, encoding)?),
        "optional_block_pos" => MetadataValue::OptionalBlockPos(match value {
            Value::Null => None,
            _ => Some(json_int(value, slot, encoding)?),
        }),
        "optional_entity_reference_varint" => {
            MetadataValue::OptionalLivingEntityReference(match value {
                Value::Null => None,
                _ => Some(i32::try_from(json_int(value, slot, encoding)?).map_err(|_| err("varint overflow"))?),
            })
        }
        "registry_varint" => MetadataValue::BlockState(i32::try_from(json_int(value, slot, encoding)?).map_err(|_| err("registry varint overflow"))?),
        "optional_block_state_varint" => MetadataValue::OptionalBlockState(match value {
            Value::Null => None,
            _ => {
                let id = i32::try_from(json_int(value, slot, encoding)?).map_err(|_| err("varint overflow"))?;
                if id <= 0 {
                    return Err(err("block state id must be positive"));
                }
                Some(id)
            }
        }),
        "villager_data" => {
            let arr = json_array(value, slot, 3)?;
            MetadataValue::VillagerData {
                villager_type: i32::try_from(json_int(&arr[0], slot, encoding)?).map_err(|_| err("varint overflow"))?,
                profession: i32::try_from(json_int(&arr[1], slot, encoding)?).map_err(|_| err("varint overflow"))?,
                level: i32::try_from(json_int(&arr[2], slot, encoding)?).map_err(|_| err("varint overflow"))?,
            }
        }
        "optional_unsigned_int_varint" => MetadataValue::OptionalUnsignedInt(match value {
            Value::Null => None,
            _ => {
                let id = u32::try_from(json_int(value, slot, encoding)?).map_err(|_| err("u32 overflow"))?;
                if i64::from(id) + 1 > i64::from(i32::MAX) {
                    return Err(err("optional unsigned int overflow"));
                }
                Some(id)
            }
        }),
        "holder_registry_varint" => MetadataValue::RegistryHolder(
            i32::try_from(json_int(value, slot, encoding)?).map_err(|_| err("varint overflow"))?,
        ),
        "optional_global_pos" => MetadataValue::OptionalGlobalPos(match value {
            Value::Null => None,
            _ => {
                let arr = json_array(value, slot, 2)?;
                Some((
                    arr[0].as_str().ok_or_else(|| err("expected dimension string"))?.into(),
                    json_int(&arr[1], slot, encoding)?,
                ))
            }
        }),
        "enum_varint" => {
            let id = json_int(value, slot, encoding)?;
            if !(0..=15).contains(&id) {
                return Err(err("enum varint out of range"));
            }
            MetadataValue::EnumVarint(id as u8)
        }
        "vec3_f32_be" => {
            let arr = json_array(value, slot, 3)?;
            MetadataValue::Vector3(
                json_float(&arr[0], slot)?,
                json_float(&arr[1], slot)?,
                json_float(&arr[2], slot)?,
            )
        }
        "quat_f32_be" => {
            let arr = json_array(value, slot, 4)?;
            MetadataValue::Quaternion(
                json_float(&arr[0], slot)?,
                json_float(&arr[1], slot)?,
                json_float(&arr[2], slot)?,
                json_float(&arr[3], slot)?,
            )
        }
        "item_stack" | "particle" | "particles" | "resolvable_profile" => {
            let arr = value.as_array().ok_or_else(|| err("expected byte array"))?;
            let bytes = arr
                .iter()
                .map(|b| u8::try_from(json_int(b, slot, encoding)?).map_err(|_| err("byte overflow")))
                .collect::<Result<Vec<_>, _>>()?;
            MetadataValue::Raw { bytes }
        }
        _ => return Err(HookError::InvalidSerializerId(i32::from(serializer))),
    };
    let entry = MetadataEntry::new(slot, serializer, value);
    entry.validate().map_err(|_| err("value does not match serializer encoding"))?;
    Ok(entry.value)
}

/// Built-in 779 definition resolved from `ENTITY_TYPE_KEYS` and `qexed_entity`.
pub fn builtin_definition(entity_type_id: i32) -> Option<ResolvedEntityType> {
    let key = ENTITY_TYPE_KEYS.get(usize::try_from(entity_type_id).ok()?)?.to_string();
    let metadata_slots = EntityKind::from_id(entity_type_id as u16)
        .map(|kind| {
            slots_for(kind)
                .iter()
                .map(|slot| HookMetadataSlot {
                    slot: slot.id as u8,
                    serializer: slot.serializer.id(),
                    name: slot.field.into(),
                })
                .collect()
        })
        .unwrap_or_else(|| {
            ENTITY_BASE_SLOTS
                .iter()
                .map(|slot| HookMetadataSlot {
                    slot: slot.id as u8,
                    serializer: slot.serializer.id(),
                    name: slot.field.into(),
                })
                .collect()
        });
    Some(ResolvedEntityType {
        entity_type_id,
        key,
        metadata_slots,
        initial_values: Vec::new(),
        add_data: 0,
        source: HookSource::BuiltIn,
    })
}

struct RegisteredHook {
    owner: Arc<dyn EntityPacketHook>,
    definition: HookEntityDefinition,
}

/// Thread-safe registry of data-driven entity packet hooks.
///
/// Hook definitions override built-in 779 routing by `entity_type_id` and are
/// removed by [`Self::unregister`], restoring built-in definitions.
#[derive(Default)]
pub struct EntityPacketHookRegistry {
    hooks: Mutex<HashMap<i32, RegisteredHook>>,
}

impl EntityPacketHookRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register all definitions carried by `hook`; returns the overridden IDs.
    pub fn register(&self, hook: Arc<dyn EntityPacketHook>) -> Result<Vec<i32>, HookError> {
        let definitions = parse_hook_definitions(hook.definitions_json())?;
        let mut guard = self.hooks.lock().map_err(|_| {
            HookError::InvalidJson("hook registry mutex poisoned".into())
        })?;
        let mut ids = Vec::new();
        for definition in definitions {
            let id = definition.entity_type_id;
            guard.insert(id, RegisteredHook {
                owner: Arc::clone(&hook),
                definition,
            });
            ids.push(id);
        }
        Ok(ids)
    }

    /// Remove all definitions owned by `name`, restoring built-in routing.
    pub fn unregister(&self, name: &str) -> Result<Vec<i32>, HookError> {
        let mut guard = self.hooks.lock().map_err(|_| {
            HookError::InvalidJson("hook registry mutex poisoned".into())
        })?;
        let mut ids: Vec<i32> = guard
            .iter()
            .filter(|(_, entry)| entry.owner.name() == name)
            .map(|(&id, _)| id)
            .collect();
        if ids.is_empty() {
            return Err(HookError::NotRegistered(name.into()));
        }
        for id in &ids {
            guard.remove(id);
        }
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn is_registered(&self, entity_type_id: i32) -> bool {
        self.hooks
            .lock()
            .is_ok_and(|guard| guard.contains_key(&entity_type_id))
    }

    /// Resolve by `entity_type_id`: hook definitions take priority over built-ins.
    pub fn resolve(&self, entity_type_id: i32) -> Option<ResolvedEntityType> {
        if let Ok(guard) = self.hooks.lock()
            && let Some(entry) = guard.get(&entity_type_id)
        {
            let d = &entry.definition;
            return Some(ResolvedEntityType {
                entity_type_id: d.entity_type_id,
                key: d.key.clone(),
                metadata_slots: d.metadata_slots.clone(),
                initial_values: d.initial_values.clone(),
                add_data: d.add_data,
                source: HookSource::Hook,
            });
        }
        builtin_definition(entity_type_id)
    }

    /// Encode the registered hook's initial metadata entries (with `0xFF`).
    pub fn encode_initial_metadata(&self, entity_type_id: i32) -> Result<Vec<u8>, HookError> {
        let resolved = self.resolve(entity_type_id).ok_or(HookError::InvalidEntityTypeId(entity_type_id))?;
        if resolved.source != HookSource::Hook {
            return Ok(vec![crate::codec::METADATA_EOF]);
        }
        let entries = resolved
            .initial_values
            .iter()
            .map(|v| {
                Ok(MetadataEntry::new(
                    v.slot,
                    v.serializer,
                    json_to_metadata_value(v.slot, v.serializer, &v.value)?,
                ))
            })
            .collect::<Result<Vec<_>, HookError>>()?;
        encode_metadata_entries(&entries).map_err(|_| {
            HookError::InvalidJson("initial metadata failed validation".into())
        })
    }

    /// Prepare an `AddEntityPacket` for a routed type (filling hook `add_data`)
    /// and invoke the owning hook's `on_add_entity` callback.
    pub fn notify_add_entity(
        &self,
        packet: &AddEntityPacket,
    ) -> Result<(), EntityPacketError> {
        let resolved = self.resolve(packet.entity_type_id).ok_or(
            EntityPacketError::InvalidEntityTypeId(packet.entity_type_id),
        )?;
        if resolved.source != HookSource::Hook {
            return Ok(());
        }
        let guard = self.hooks.lock().map_err(|_| {
            HookError::InvalidJson("hook registry mutex poisoned".into())
        })?;
        if let Some(entry) = guard.get(&packet.entity_type_id) {
            entry.owner.on_add_entity(packet)?;
        }
        Ok(())
    }

    /// Broadcast `SetEntityData` to distinct registered hooks in name order.
    pub fn notify_set_entity_data(
        &self,
        packet: &SetEntityDataPacket,
    ) -> Result<(), EntityPacketError> {
        let guard = self.hooks.lock().map_err(|_| {
            HookError::InvalidJson("hook registry mutex poisoned".into())
        })?;
        let mut hooks: Vec<&Arc<dyn EntityPacketHook>> = guard.values().map(|e| &e.owner).collect();
        hooks.sort_by_key(|h| h.name());
        hooks.dedup_by_key(|h| h.name());
        for hook in hooks {
            hook.on_set_entity_data(packet)?;
        }
        Ok(())
    }

    /// Convenience helper to encode one JSON-declared initial value entry.
    pub fn encode_initial_entry(initial: &HookInitialValue) -> Result<Vec<u8>, HookError> {
        let value = json_to_metadata_value(initial.slot, initial.serializer, &initial.value)?;
        let entry = MetadataEntry::new(initial.slot, initial.serializer, value);
        let mut out = Vec::new();
        let mut w = qexed_packet::PacketWriter::new(&mut out);
        encode_metadata_entry(&mut w, &entry)
            .map_err(|e| HookError::InvalidJson(e.to_string()))?;
        Ok(out)
    }
}

/// Number of built-in entity type IDs (163 in protocol 779).
pub const fn builtin_entity_type_count() -> usize {
    ENTITY_TYPE_COUNT
}
