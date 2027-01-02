//! Data-driven 26.4.1 (protocol 779) entity packet layouts, strict codecs and hook registry.
//!
//! All field layouts and serializer IDs are generated from the official
//! `joined-26.4.1.jar` bytecode and `entity_types.tsv` by
//! `tools/gen_entity_packets.py`; see `README.md` for regeneration commands.
//!
//! Scope: six entity packets (`add_entity`, `set_entity_data`, `remove_entities`,
//! `teleport_entity`, `set_entity_motion`, `interact`) and the 44
//! `EntityDataSerializers.bootstrap()` entries. No entity AI or physics.

pub mod codec;
pub mod error;
pub mod generated;
pub mod hook;

pub use codec::{
    AddEntityPacket, InteractPacket, LpVec3, METADATA_EOF, MAX_METADATA_SLOT, MAX_RELATIVE_FLAGS,
    MetadataEntry, MetadataValue, RemoveEntitiesPacket, SetEntityDataPacket, SetEntityMotionPacket,
    TeleportEntityPacket, Vec3f64, decode_add_entity, decode_add_entity_with_hooks,
    decode_interact, decode_metadata_entries, decode_metadata_entry, decode_remove_entities,
    decode_set_entity_data, decode_set_entity_motion, decode_teleport_entity, encode_add_entity,
    encode_interact, encode_metadata_entries, encode_metadata_entry, encode_remove_entities,
    encode_set_entity_data, encode_set_entity_motion, encode_teleport_entity,
    validate_entity_type_id, zero_lp_vec3,
};
pub use error::{EntityPacketError, HookError};
pub use hook::{
    EntityPacketHook, EntityPacketHookRegistry, HookEntityDefinition, HookInitialValue,
    HookMetadataSlot, HookSource, ResolvedEntityType, builtin_definition,
    builtin_entity_type_count, parse_hook_definitions,
};
