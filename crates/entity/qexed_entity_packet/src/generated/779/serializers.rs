// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --apply
// Sources: 779 entity registry + joined-26.4.1.jar (protocol 779).
#![allow(clippy::large_const_arrays)]
/// 44 `EntityDataSerializers.bootstrap()` entries in official registration order.
pub const SERIALIZER_COUNT: usize = 44;
pub const SERIALIZERS: [DataSerializerDef; SERIALIZER_COUNT] = [
    DataSerializerDef { id: 0, java_field: "BYTE", constant: "EntityDataSerializerKind::BYTE", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.BYTE", value_encoding: "i8", rust_variant: "Byte(i8)" },
    DataSerializerDef { id: 1, java_field: "INT", constant: "EntityDataSerializerKind::INT", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.VAR_INT", value_encoding: "varint", rust_variant: "Int(i32)" },
    DataSerializerDef { id: 2, java_field: "LONG", constant: "EntityDataSerializerKind::LONG", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.VAR_LONG", value_encoding: "varlong", rust_variant: "Long(i64)" },
    DataSerializerDef { id: 3, java_field: "FLOAT", constant: "EntityDataSerializerKind::FLOAT", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.FLOAT", value_encoding: "f32_be", rust_variant: "Float(f32)" },
    DataSerializerDef { id: 4, java_field: "STRING", constant: "EntityDataSerializerKind::STRING", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.STRING_UTF8", value_encoding: "string_utf8", rust_variant: "String(String)" },
    DataSerializerDef { id: 5, java_field: "COMPONENT", constant: "EntityDataSerializerKind::COMPONENT", codec_ref: "net/minecraft/network/chat/ComponentSerialization.TRUSTED_STREAM_CODEC", value_encoding: "component_json", rust_variant: "Component(String)" },
    DataSerializerDef { id: 6, java_field: "OPTIONAL_COMPONENT", constant: "EntityDataSerializerKind::OPTIONAL_COMPONENT", codec_ref: "net/minecraft/network/chat/ComponentSerialization.TRUSTED_OPTIONAL_STREAM_CODEC", value_encoding: "optional_component_json", rust_variant: "OptionalComponent(Option<String>)" },
    DataSerializerDef { id: 7, java_field: "ITEM_STACK", constant: "EntityDataSerializerKind::ITEM_STACK", codec_ref: "net/minecraft/network/syncher/EntityDataSerializers$1.<new>", value_encoding: "item_stack", rust_variant: "Raw" },
    DataSerializerDef { id: 8, java_field: "BOOLEAN", constant: "EntityDataSerializerKind::BOOLEAN", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.BOOL", value_encoding: "bool", rust_variant: "Boolean(bool)" },
    DataSerializerDef { id: 9, java_field: "ROTATIONS", constant: "EntityDataSerializerKind::ROTATIONS", codec_ref: "net/minecraft/core/Rotations.STREAM_CODEC", value_encoding: "rotations", rust_variant: "Rotations(f32, f32, f32)" },
    DataSerializerDef { id: 10, java_field: "BLOCK_POS", constant: "EntityDataSerializerKind::BLOCK_POS", codec_ref: "net/minecraft/core/BlockPos.STREAM_CODEC", value_encoding: "packed_block_pos_i64_be", rust_variant: "BlockPos(i64)" },
    DataSerializerDef { id: 11, java_field: "OPTIONAL_BLOCK_POS", constant: "EntityDataSerializerKind::OPTIONAL_BLOCK_POS", codec_ref: "net/minecraft/core/BlockPos.STREAM_CODEC", value_encoding: "optional_block_pos", rust_variant: "OptionalBlockPos(Option<i64>)" },
    DataSerializerDef { id: 12, java_field: "DIRECTION", constant: "EntityDataSerializerKind::DIRECTION", codec_ref: "net/minecraft/core/Direction.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 13, java_field: "OPTIONAL_LIVING_ENTITY_REFERENCE", constant: "EntityDataSerializerKind::OPTIONAL_LIVING_ENTITY_REFERENCE", codec_ref: "net/minecraft/world/entity/EntityReference.streamCodec", value_encoding: "optional_entity_reference_varint", rust_variant: "OptionalLivingEntityReference(Option<i32>)" },
    DataSerializerDef { id: 14, java_field: "BLOCK_STATE", constant: "EntityDataSerializerKind::BLOCK_STATE", codec_ref: "net/minecraft/world/level/block/Block.BLOCK_STATE_REGISTRY_STREAM_CODEC", value_encoding: "registry_varint", rust_variant: "BlockState(i32)" },
    DataSerializerDef { id: 15, java_field: "OPTIONAL_BLOCK_STATE", constant: "EntityDataSerializerKind::OPTIONAL_BLOCK_STATE", codec_ref: "net/minecraft/network/syncher/EntityDataSerializers.OPTIONAL_BLOCK_STATE_CODEC", value_encoding: "optional_block_state_varint", rust_variant: "OptionalBlockState(Option<i32>)" },
    DataSerializerDef { id: 16, java_field: "PARTICLE", constant: "EntityDataSerializerKind::PARTICLE", codec_ref: "net/minecraft/core/particles/ParticleTypes.STREAM_CODEC", value_encoding: "particle", rust_variant: "Raw" },
    DataSerializerDef { id: 17, java_field: "PARTICLES", constant: "EntityDataSerializerKind::PARTICLES", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.list", value_encoding: "particles", rust_variant: "Raw" },
    DataSerializerDef { id: 18, java_field: "VILLAGER_DATA", constant: "EntityDataSerializerKind::VILLAGER_DATA", codec_ref: "net/minecraft/world/entity/npc/villager/VillagerData.STREAM_CODEC", value_encoding: "villager_data", rust_variant: "VillagerData { villager_type: i32, profession: i32, level: i32 }" },
    DataSerializerDef { id: 19, java_field: "OPTIONAL_UNSIGNED_INT", constant: "EntityDataSerializerKind::OPTIONAL_UNSIGNED_INT", codec_ref: "net/minecraft/network/syncher/EntityDataSerializers.OPTIONAL_UNSIGNED_INT_CODEC", value_encoding: "optional_unsigned_int_varint", rust_variant: "OptionalUnsignedInt(Option<u32>)" },
    DataSerializerDef { id: 20, java_field: "POSE", constant: "EntityDataSerializerKind::POSE", codec_ref: "net/minecraft/world/entity/Pose.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 21, java_field: "CAT_VARIANT", constant: "EntityDataSerializerKind::CAT_VARIANT", codec_ref: "net/minecraft/world/entity/animal/feline/CatVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 22, java_field: "CAT_SOUND_VARIANT", constant: "EntityDataSerializerKind::CAT_SOUND_VARIANT", codec_ref: "net/minecraft/world/entity/animal/feline/CatSoundVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 23, java_field: "COW_VARIANT", constant: "EntityDataSerializerKind::COW_VARIANT", codec_ref: "net/minecraft/world/entity/animal/cow/CowVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 24, java_field: "COW_SOUND_VARIANT", constant: "EntityDataSerializerKind::COW_SOUND_VARIANT", codec_ref: "net/minecraft/world/entity/animal/cow/CowSoundVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 25, java_field: "WOLF_VARIANT", constant: "EntityDataSerializerKind::WOLF_VARIANT", codec_ref: "net/minecraft/world/entity/animal/wolf/WolfVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 26, java_field: "WOLF_SOUND_VARIANT", constant: "EntityDataSerializerKind::WOLF_SOUND_VARIANT", codec_ref: "net/minecraft/world/entity/animal/wolf/WolfSoundVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 27, java_field: "FROG_VARIANT", constant: "EntityDataSerializerKind::FROG_VARIANT", codec_ref: "net/minecraft/world/entity/animal/frog/FrogVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 28, java_field: "PIG_VARIANT", constant: "EntityDataSerializerKind::PIG_VARIANT", codec_ref: "net/minecraft/world/entity/animal/pig/PigVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 29, java_field: "PIG_SOUND_VARIANT", constant: "EntityDataSerializerKind::PIG_SOUND_VARIANT", codec_ref: "net/minecraft/world/entity/animal/pig/PigSoundVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 30, java_field: "CHICKEN_VARIANT", constant: "EntityDataSerializerKind::CHICKEN_VARIANT", codec_ref: "net/minecraft/world/entity/animal/chicken/ChickenVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 31, java_field: "CHICKEN_SOUND_VARIANT", constant: "EntityDataSerializerKind::CHICKEN_SOUND_VARIANT", codec_ref: "net/minecraft/world/entity/animal/chicken/ChickenSoundVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 32, java_field: "ZOMBIE_NAUTILUS_VARIANT", constant: "EntityDataSerializerKind::ZOMBIE_NAUTILUS_VARIANT", codec_ref: "net/minecraft/world/entity/animal/nautilus/ZombieNautilusVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 33, java_field: "OPTIONAL_GLOBAL_POS", constant: "EntityDataSerializerKind::OPTIONAL_GLOBAL_POS", codec_ref: "net/minecraft/core/GlobalPos.STREAM_CODEC", value_encoding: "optional_global_pos", rust_variant: "OptionalGlobalPos(Option<(String, i64)>)" },
    DataSerializerDef { id: 34, java_field: "PAINTING_VARIANT", constant: "EntityDataSerializerKind::PAINTING_VARIANT", codec_ref: "net/minecraft/world/entity/decoration/painting/PaintingVariant.STREAM_CODEC", value_encoding: "holder_registry_varint", rust_variant: "RegistryHolder(i32)" },
    DataSerializerDef { id: 35, java_field: "SNIFFER_STATE", constant: "EntityDataSerializerKind::SNIFFER_STATE", codec_ref: "net/minecraft/world/entity/animal/sniffer/Sniffer$State.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 36, java_field: "ARMADILLO_STATE", constant: "EntityDataSerializerKind::ARMADILLO_STATE", codec_ref: "net/minecraft/world/entity/animal/armadillo/Armadillo$ArmadilloState.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 37, java_field: "COPPER_GOLEM_STATE", constant: "EntityDataSerializerKind::COPPER_GOLEM_STATE", codec_ref: "net/minecraft/world/entity/animal/golem/CopperGolemState.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 38, java_field: "WEATHERING_COPPER_STATE", constant: "EntityDataSerializerKind::WEATHERING_COPPER_STATE", codec_ref: "net/minecraft/world/level/block/WeatheringCopper$WeatherState.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 39, java_field: "VECTOR3", constant: "EntityDataSerializerKind::VECTOR3", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.VECTOR3F", value_encoding: "vec3_f32_be", rust_variant: "Vector3(f32, f32, f32)" },
    DataSerializerDef { id: 40, java_field: "QUATERNION", constant: "EntityDataSerializerKind::QUATERNION", codec_ref: "net/minecraft/network/codec/ByteBufCodecs.QUATERNIONF", value_encoding: "quat_f32_be", rust_variant: "Quaternion(f32, f32, f32, f32)" },
    DataSerializerDef { id: 41, java_field: "RESOLVABLE_PROFILE", constant: "EntityDataSerializerKind::RESOLVABLE_PROFILE", codec_ref: "net/minecraft/world/item/component/ResolvableProfile.STREAM_CODEC", value_encoding: "resolvable_profile", rust_variant: "Raw" },
    DataSerializerDef { id: 42, java_field: "HUMANOID_ARM", constant: "EntityDataSerializerKind::HUMANOID_ARM", codec_ref: "net/minecraft/world/entity/HumanoidArm.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
    DataSerializerDef { id: 43, java_field: "DYE_COLOR", constant: "EntityDataSerializerKind::DYE_COLOR", codec_ref: "net/minecraft/world/item/DyeColor.STREAM_CODEC", value_encoding: "enum_varint", rust_variant: "EnumVarint(u8)" },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DataSerializerDef {
    pub id: u8,
    pub java_field: &'static str,
    pub constant: &'static str,
    pub codec_ref: &'static str,
    pub value_encoding: &'static str,
    pub rust_variant: &'static str,
}
