#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""gen_entity_packets.py — 从 26.4.1 官方映射字节码数据化生成实体包 crate 的静态表。

用法::

    python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py
    python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --apply
    python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --check

纯标准库、只读官方 jar 与 ``entity_types.tsv``，重复运行幂等（LF 换行）。
``--check`` 逐字节比较生成物与磁盘内容，有漂移时 exit 1。

权威输入：
    crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar
        - GamePacketTypes.<clinit>                 (minecraft:<id> 包名)
        - 6 个实体包类的 <init>(...ByteBuf) / <clinit> STREAM_CODEC
        - PositionMoveRotation.<clinit>            (teleport 子布局)
        - EntityDataSerializers.<clinit>           (44 个序列化器注册顺序与 codec)
        - EntityDataSerializers$1/$2/$3            (特化 codec)
    crates/status/qexed_play_world/data/779/entity_types.tsv
        - 163 个实体注册表 ID 与键名（779 = 协议版本）
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

from classfile import ClassFile, Instr  # noqa: E402

ROOT = Path(__file__).resolve().parents[4]
CRATE = Path(__file__).resolve().parents[1]
JAR = ROOT / "crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar"
ENTITY_TSV = ROOT / "crates/status/qexed_play_world/data/779/entity_types.tsv"
DATA_DIR = CRATE / "data/779"
GEN_DIR = CRATE / "src/generated/779"

GAME_VERSION = "26.4.1"
PROTOCOL = 779
JAR_REL = JAR.relative_to(ROOT).as_posix()
TSV_REL = ENTITY_TSV.relative_to(ROOT).as_posix()

HEADER = (
    "// GENERATED FILE — DO NOT EDIT.\n"
    "// Regenerate with: python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --apply\n"
    f"// Sources: 779 entity registry + joined-{GAME_VERSION}.jar (protocol {PROTOCOL}).\n"
)

# (jar internal class, direction, minecraft:<id>, Java simple name, Rust struct name)
PACKET_SPECS: tuple[tuple[str, str, str, str, str], ...] = (
    ("net/minecraft/network/protocol/game/ClientboundAddEntityPacket", "clientbound", "add_entity", "ClientboundAddEntityPacket", "AddEntityPacket"),
    ("net/minecraft/network/protocol/game/ClientboundSetEntityDataPacket", "clientbound", "set_entity_data", "ClientboundSetEntityDataPacket", "SetEntityDataPacket"),
    ("net/minecraft/network/protocol/game/ClientboundRemoveEntitiesPacket", "clientbound", "remove_entities", "ClientboundRemoveEntitiesPacket", "RemoveEntitiesPacket"),
    ("net/minecraft/network/protocol/game/ClientboundTeleportEntityPacket", "clientbound", "teleport_entity", "ClientboundTeleportEntityPacket", "TeleportEntityPacket"),
    ("net/minecraft/network/protocol/game/ClientboundSetEntityMotionPacket", "clientbound", "set_entity_motion", "ClientboundSetEntityMotionPacket", "SetEntityMotionPacket"),
    ("net/minecraft/network/protocol/game/ServerboundInteractPacket", "serverbound", "interact", "ServerboundInteractPacket", "InteractPacket"),
)

PRIMITIVES: dict[str, dict[str, str]] = {
    "varint": {"encoding": "LEB128 signed i32, max 5 bytes", "rust_type": "i32"},
    "varlong": {"encoding": "LEB128 signed i64, max 10 bytes", "rust_type": "i64"},
    "i8": {"encoding": "1 byte signed", "rust_type": "i8"},
    "u8": {"encoding": "1 byte unsigned", "rust_type": "u8"},
    "i32_be": {"encoding": "4 bytes big-endian i32", "rust_type": "i32"},
    "f32_be": {"encoding": "4 bytes IEEE-754 big-endian f32", "rust_type": "f32"},
    "f64_be": {"encoding": "8 bytes IEEE-754 big-endian f64", "rust_type": "f64"},
    "bool": {"encoding": "1 byte 0/1", "rust_type": "bool"},
    "uuid": {"encoding": "16 raw bytes", "rust_type": "[u8; 16]"},
    "string_utf8": {"encoding": "VarInt byte length + UTF-8 bytes", "rust_type": "String"},
    "lp_vec3": {"encoding": "LpVec3 quantized 1 / 6 / 6+VarInt bytes", "rust_type": "LpVec3"},
    "vec3_f64": {"encoding": "3 × f64_be (Vec3.STREAM_CODEC)", "rust_type": "Vec3f64"},
    "varint_entity_type": {"encoding": "VarInt EntityType registry id", "rust_type": "i32"},
    "varint_hand": {"encoding": "VarInt InteractionHand ordinal (0=MAIN_HAND, 1=OFF_HAND)", "rust_type": "u8"},
    "i32_relative_flags": {"encoding": "4 bytes big-endian Relative bitmask (0..=0x1FF)", "rust_type": "u32"},
    "varint_list": {"encoding": "VarInt count + count × VarInt", "rust_type": "Vec<i32>"},
    "metadata_entries": {"encoding": "repeated (slot: u8, serializer: VarInt, value) terminated by 0xFF", "rust_type": "Vec<MetadataEntry>"},
}

# Constant-pool (owner, field) -> canonical wire rule.
# Every entry below is verified against the jar's <clinit> bytecode at generation time.
CODEC_FIELD_RULES: dict[tuple[str, str], str] = {
    ("net/minecraft/network/codec/ByteBufCodecs", "BYTE"): "i8",
    ("net/minecraft/network/codec/ByteBufCodecs", "VAR_INT"): "varint",
    ("net/minecraft/network/codec/ByteBufCodecs", "VAR_LONG"): "varlong",
    ("net/minecraft/network/codec/ByteBufCodecs", "FLOAT"): "f32_be",
    ("net/minecraft/network/codec/ByteBufCodecs", "INT"): "i32_be",
    ("net/minecraft/network/codec/ByteBufCodecs", "BOOL"): "bool",
    ("net/minecraft/network/codec/ByteBufCodecs", "STRING_UTF8"): "string_utf8",
    ("net/minecraft/network/codec/ByteBufCodecs", "VECTOR3F"): "vec3_f32_be",
    ("net/minecraft/network/codec/ByteBufCodecs", "QUATERNIONF"): "quat_f32_be",
    ("net/minecraft/network/codec/ByteBufCodecs", "LONG"): "i64_be",
    ("net/minecraft/network/codec/ByteBufCodecs", "DOUBLE"): "f64_be",
    ("net/minecraft/network/codec/ByteBufCodecs", "SHORT"): "i16_be",
    ("net/minecraft/world/phys/Vec3", "STREAM_CODEC"): "vec3_f64",
    ("net/minecraft/world/phys/Vec3", "LP_STREAM_CODEC"): "lp_vec3",
    ("net/minecraft/world/entity/PositionMoveRotation", "STREAM_CODEC"): "position_move_rotation",
    ("net/minecraft/world/entity/Relative", "SET_STREAM_CODEC"): "i32_relative_flags",
    ("net/minecraft/world/InteractionHand", "STREAM_CODEC"): "varint_hand",
    ("net/minecraft/core/registries/Registries", "ENTITY_TYPE"): "varint_entity_type",
    ("net/minecraft/network/chat/ComponentSerialization", "TRUSTED_STREAM_CODEC"): "component_json",
    ("net/minecraft/network/chat/ComponentSerialization", "TRUSTED_OPTIONAL_STREAM_CODEC"): "optional_component_json",
    ("net/minecraft/world/item/ItemStack", "OPTIONAL_STREAM_CODEC"): "item_stack",
    ("net/minecraft/world/level/block/Block", "BLOCK_STATE_REGISTRY_STREAM_CODEC"): "registry_varint",
    ("net/minecraft/core/particles/ParticleTypes", "STREAM_CODEC"): "particle",
    ("net/minecraft/core/Rotations", "STREAM_CODEC"): "rotations",
    ("net/minecraft/core/BlockPos", "STREAM_CODEC"): "packed_block_pos_i64_be",
    ("net/minecraft/core/Direction", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/core/GlobalPos", "STREAM_CODEC"): "dimension_and_block_pos",
    ("net/minecraft/world/entity/npc/villager/VillagerData", "STREAM_CODEC"): "villager_data",
    ("net/minecraft/world/entity/Pose", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/entity/HumanoidArm", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/item/DyeColor", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/entity/animal/armadillo/Armadillo$ArmadilloState", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/entity/animal/sniffer/Sniffer$State", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/level/block/WeatheringCopper$WeatherState", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/entity/animal/golem/CopperGolemState", "STREAM_CODEC"): "enum_varint",
    ("net/minecraft/world/item/component/ResolvableProfile", "STREAM_CODEC"): "resolvable_profile",
}

# Holder<T> registry codec refs (VarInt registry id) derived from class name.
HOLDER_STREAM_CODECS: dict[tuple[str, str], str] = {
    ("net/minecraft/world/entity/animal/feline/CatVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/feline/CatSoundVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/cow/CowVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/cow/CowSoundVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/wolf/WolfVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/wolf/WolfSoundVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/frog/FrogVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/pig/PigVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/pig/PigSoundVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/chicken/ChickenVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/chicken/ChickenSoundVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/animal/nautilus/ZombieNautilusVariant", "STREAM_CODEC"): "holder_registry_varint",
    ("net/minecraft/world/entity/decoration/painting/PaintingVariant", "STREAM_CODEC"): "holder_registry_varint",
}

# Serializer ID -> Rust MetadataValue variant (validated by Rust tests against generated JSON).
SERIALIZER_RUST_VARIANTS: dict[str, str] = {
    "i8": "Byte(i8)",
    "varint": "Int(i32)",
    "varlong": "Long(i64)",
    "f32_be": "Float(f32)",
    "string_utf8": "String(String)",
    "component_json": "Component(String)",
    "optional_component_json": "OptionalComponent(Option<String>)",
    "item_stack": "Raw",
    "bool": "Boolean(bool)",
    "rotations": "Rotations(f32, f32, f32)",
    "packed_block_pos_i64_be": "BlockPos(i64)",
    "optional_block_pos": "OptionalBlockPos(Option<i64>)",
    "enum_varint": "EnumVarint(u8)",
    "optional_entity_reference_varint": "OptionalLivingEntityReference(Option<i32>)",
    "registry_varint": "BlockState(i32)",
    "optional_block_state_varint": "OptionalBlockState(Option<i32>)",
    "particle": "Raw",
    "particles": "Raw",
    "villager_data": "VillagerData { villager_type: i32, profession: i32, level: i32 }",
    "optional_unsigned_int_varint": "OptionalUnsignedInt(Option<u32>)",
    "holder_registry_varint": "RegistryHolder(i32)",
    "optional_global_pos": "OptionalGlobalPos(Option<(String, i64)>)",
    "vec3_f32_be": "Vector3(f32, f32, f32)",
    "quat_f32_be": "Quaternion(f32, f32, f32, f32)",
    "resolvable_profile": "Raw",
}

# Java field name -> Rust struct field name (packet layout keeps java_field verbatim).
FIELD_RENAMES: dict[str, str] = {
    "id": "entity_id",
    "type": "entity_type_id",
}


def snake_case(name: str) -> str:
    return FIELD_RENAMES.get(name, re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower())


def cp_getstatic(instr: Instr, cf: ClassFile) -> tuple[str, str] | None:
    if instr.op != 0xB2:  # getstatic
        return None
    owner, name, _desc = cf.memberref(instr.arg)
    return owner, name


def cp_putstatic(instr: Instr, cf: ClassFile) -> tuple[str, str] | None:
    if instr.op != 0xB3:  # putstatic
        return None
    owner, name, _desc = cf.memberref(instr.arg)
    return owner, name


def cp_putfield(instr: Instr, cf: ClassFile) -> tuple[str, str] | None:
    if instr.op != 0xB5:  # putfield
        return None
    owner, name, _desc = cf.memberref(instr.arg)
    return owner, name


def cp_invoke(instr: Instr, cf: ClassFile) -> tuple[str, str, str] | None:
    if instr.op not in (0xB6, 0xB7, 0xB8, 0xB9):
        return None
    idx = instr.arg[0] if isinstance(instr.arg, tuple) else instr.arg
    return cf.memberref(idx)


def lambda_target(cf: ClassFile, invokedynamic_index: int) -> str | None:
    """Return the lambda method name for an invokedynamic constant-pool entry."""
    if isinstance(invokedynamic_index, tuple):
        invokedynamic_index = invokedynamic_index[0]
    tag, (bootstrap_idx, _nat) = cf.cp[invokedynamic_index]
    if tag != 18:
        return None
    bm = cf.bootstrap_methods[bootstrap_idx]
    _tag, (handle_kind, method_idx) = cf.cp[bm.method_ref]
    _owner, name, _desc = cf.memberref(method_idx)
    if name != "metafactory":
        return None
    for arg_idx in bm.args:
        a_tag, a_val = cf.cp[arg_idx]
        if a_tag == 15:  # MethodHandle
            _hkind, ref_idx = a_val
            _cls, mname, _mdesc = cf.memberref(ref_idx)
            return mname
    return None


def lambda_record_accessor(cf: ClassFile, invokedynamic_index: int, record_class: str) -> str | None:
    """Extract `Record.component()` from an extractor lambda body or its name."""
    lam_name = lambda_target(cf, invokedynamic_index)
    if lam_name is None:
        return None
    if cf.field(lam_name) is not None:
        return lam_name
    lam = cf.method_by_name(lam_name)
    if lam is None or lam.code is None:
        return None
    for ins in lam.code.instrs:
        mref = cp_invoke(ins, cf)
        if mref and mref[0] == record_class and mref[1] != "<init>":
            return mref[1]
        if ins.op == 0xB4:  # getfield
            owner, name, _desc = cf.memberref(ins.arg)
            if owner == record_class:
                return name
    return None


def read_packet_ids(jar: zipfile.ZipFile, classes: dict[str, ClassFile]) -> dict[str, str]:
    """Map GamePacketTypes.<CONST> -> minecraft:<id> from <clinit> bytecode."""
    gpt = classes["net/minecraft/network/protocol/game/GamePacketTypes"]
    clinit = gpt.method("<clinit>", "()V")
    assert clinit and clinit.code
    out: dict[str, str] = {}
    pending_name: str | None = None
    expect_putstatic = False
    for ins in clinit.code.instrs:
        if ins.op in (0x12, 0x13):  # ldc / ldc_w
            tag, idx = gpt.cp[ins.arg]
            if tag == 8:
                pending_name = gpt.utf8(idx)
        elif ins.op == 0xB8:  # invokestatic
            mref = cp_invoke(ins, gpt)
            if mref and mref[1] in ("createClientbound", "createServerbound") and pending_name:
                expect_putstatic = True
        elif ins.op == 0xB3 and expect_putstatic:  # putstatic
            ref = cp_putstatic(ins, gpt)
            if ref:
                out[ref[1]] = f"minecraft:{pending_name}"
            pending_name = None
            expect_putstatic = False
    return out


def packet_id_for(clazz: ClassFile, packet_ids: dict[str, str]) -> str:
    type_method = clazz.method("type", "()Lnet/minecraft/network/protocol/PacketType;")
    assert type_method and type_method.code
    for ins in type_method.code.instrs:
        ref = cp_getstatic(ins, clazz)
        if ref and ref[0] == "net/minecraft/network/protocol/game/GamePacketTypes":
            if ref[1] not in packet_ids:
                raise RuntimeError(f"missing packet id for {ref[1]}")
            return packet_ids[ref[1]]
    raise RuntimeError(f"cannot resolve packet id for {clazz.this_class}")


def decode_init_fields(clazz: ClassFile) -> list[dict[str, str]]:
    """Extract ordered fields from the ByteBuf constructor and canonical record constructor."""
    decode_ctor = None
    canonical_ctor = None
    for m in clazz.methods:
        if m.name != "<init>" or m.code is None:
            continue
        if "ByteBuf" in m.descriptor:
            decode_ctor = m
        else:
            canonical_ctor = m
    if decode_ctor is None:
        raise RuntimeError(f"no ByteBuf constructor in {clazz.this_class}")

    read_to_wire = {
        "readVarInt": "varint",
        "readUUID": "uuid",
        "readDouble": "f64_be",
        "readFloat": "f32_be",
        "readByte": "u8",
        "readUnsignedByte": "u8",
        "readBoolean": "bool",
        "readLong": "i64_be",
        "readInt": "i32_be",
        "readUtf": "string_utf8",
        "unpack": "metadata_entries",
    }
    wires: list[str] = []
    pending_codec: str | None = None
    for ins in decode_ctor.code.instrs:
        ref = cp_getstatic(ins, clazz)
        if ref and ref in CODEC_FIELD_RULES:
            pending_codec = CODEC_FIELD_RULES[ref]
        mref = cp_invoke(ins, clazz)
        if mref and mref[0] == clazz.this_class and mref[1] == "unpack":
            wires.append(read_to_wire["unpack"])
            pending_codec = None
        elif mref and mref[1] == "decode" and "StreamCodec" in mref[0]:
            if pending_codec is None:
                raise RuntimeError("StreamCodec.decode without codec ref")
            wires.append(pending_codec)
            pending_codec = None
        elif mref and mref[1] in read_to_wire and "ByteBuf" in mref[0]:
            wires.append(read_to_wire[mref[1]])
            pending_codec = None

    put_fields: list[str] = []
    for ins in decode_ctor.code.instrs:
        put = cp_putfield(ins, clazz)
        if put and put[0] == clazz.this_class:
            if not wires:
                raise RuntimeError(f"unknown wire read for field {put[1]}")
            put_fields.append(put[1])
    if not put_fields:
        if canonical_ctor is None or canonical_ctor.code is None:
            raise RuntimeError(f"no canonical constructor in {clazz.this_class}")
        for ins in canonical_ctor.code.instrs:
            put = cp_putfield(ins, clazz)
            if put and put[0] == clazz.this_class:
                put_fields.append(put[1])
    if len(put_fields) != len(wires):
        raise RuntimeError(
            f"field/wire count mismatch in {clazz.this_class}: "
            f"{len(put_fields)} fields vs {len(wires)} reads"
        )
    return [
        {"java_field": field, "name": snake_case(field), "wire": wire}
        for field, wire in zip(put_fields, wires)
    ]


def composite_fields(clazz: ClassFile) -> list[dict[str, str]]:
    """Extract ordered (component, codec) pairs from a record's StreamCodec.composite."""
    clinit = clazz.method("<clinit>", "()V")
    assert clinit and clinit.code
    instrs = clinit.code.instrs
    codecs: list[str] = []
    components: list[str] = []
    # Only inspect the segment after the initial static codec definitions, up to STREAM_CODEC.
    for idx, ins in enumerate(instrs):
        ref = cp_putstatic(ins, clazz)
        if ref and ref[1] == "STREAM_CODEC":
            end = idx
            break
    else:
        raise RuntimeError(f"no STREAM_CODEC in {clazz.this_class} <clinit>")
    start = 0
    for idx in range(end):
        ref = cp_putstatic(instrs[idx], clazz)
        if ref and ref[0] == clazz.this_class and ref[1] != "STREAM_CODEC":
            start = idx + 1
    for ins in instrs[start:end]:
        ref = cp_getstatic(ins, clazz)
        if ref and ref[1] in ("VAR_INT", "BOOL", "FLOAT", "DOUBLE", "INT", "LONG", "BYTE"):
            codecs.append(CODEC_FIELD_RULES[ref])
        elif ref in CODEC_FIELD_RULES:
            codecs.append(CODEC_FIELD_RULES[ref])
        elif ref and ref[1].endswith("_STREAM_CODEC"):
            # Static local codec built earlier in <clinit> (e.g. ID_LIST_STREAM_CODEC).
            local = resolve_local_codec(clazz, instrs, ref[1])
            codecs.append(local)
        elif ins.op == 0xBA:  # invokedynamic
            comp = lambda_record_accessor(clazz, ins.arg, clazz.this_class)
            if comp:
                components.append(comp)
    if len(codecs) != len(components) or not codecs:
        raise RuntimeError(
            f"composite codec/component mismatch in {clazz.this_class}: "
            f"{len(codecs)} codecs vs {len(components)} components"
        )
    return [
        {"java_field": comp, "name": snake_case(comp), "wire": wire}
        for comp, wire in zip(components, codecs)
    ]


def resolve_local_codec(clazz: ClassFile, instrs: tuple[Instr, ...], field_name: str) -> str:
    """Resolve a static helper codec built inside the same <clinit>."""
    put_idx = None
    for idx, ins in enumerate(instrs):
        ref = cp_putstatic(ins, clazz)
        if ref and ref[1] == field_name:
            put_idx = idx
            break
    if put_idx is None:
        raise RuntimeError(f"missing local codec {field_name} in {clazz.this_class}")
    seg = instrs[:put_idx]
    refs = [cp_getstatic(i, clazz) for i in seg if cp_getstatic(i, clazz)]
    for ref in refs:
        if ref == ("net/minecraft/network/codec/ByteBufCodecs", "VAR_INT"):
            # ByteBufCodecs.collection(VAR_INT)
            if any(i.op == 0xB8 and "collection" in str(cp_invoke(i, clazz)) for i in seg):
                return "varint_list"
    raise RuntimeError(f"unrecognized local codec {field_name} in {clazz.this_class}")


def extract_packet_layouts(
    jar: zipfile.ZipFile, classes: dict[str, ClassFile]
) -> list[dict[str, object]]:
    packet_ids = read_packet_ids(jar, classes)
    pmr = classes["net/minecraft/world/entity/PositionMoveRotation"]
    pmr_fields = composite_fields(pmr)
    pmr_expected = [
        ("position", "vec3_f64"),
        ("deltaMovement", "vec3_f64"),
        ("yRot", "f32_be"),
        ("xRot", "f32_be"),
    ]
    if [(f["java_field"], f["wire"]) for f in pmr_fields] != pmr_expected:
        raise RuntimeError(f"PositionMoveRotation.STREAM_CODEC layout drift: {pmr_fields}")

    packets: list[dict[str, object]] = []
    for internal, direction, expected_id, java_name, rust_name in PACKET_SPECS:
        clazz = classes[internal]
        actual_id = packet_id_for(clazz, packet_ids)
        if actual_id != f"minecraft:{expected_id}":
            raise RuntimeError(f"packet id drift for {java_name}: {actual_id}")
        decode_ctor = any(
            m.name == "<init>" and "ByteBuf" in m.descriptor
            for m in clazz.methods
        )
        fields = decode_init_fields(clazz) if decode_ctor else composite_fields(clazz)
        expanded: list[dict[str, str]] = []
        for f in fields:
            if f["wire"] == "position_move_rotation":
                expanded.extend(pmr_fields)
            else:
                expanded.append(f)
        for index, f in enumerate(expanded):
            f["index"] = index
            f["rust_type"] = PRIMITIVES[f["wire"]]["rust_type"]
        packets.append(
            {
                "packet_id": actual_id,
                "direction": direction,
                "java_class": f"{internal.replace('/', '.')}",
                "java_simple_name": java_name,
                "rust_struct": rust_name,
                "fields": expanded,
            }
        )
    return packets


def load_entity_types() -> list[dict[str, object]]:
    entries: list[dict[str, object]] = []
    for line in ENTITY_TSV.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        raw_id, key = line.split("\t", 1)
        entries.append({"id": int(raw_id), "key": key})
    for expected, entry in enumerate(entries):
        if entry["id"] != expected:
            raise RuntimeError(f"entity_types.tsv id drift at line {expected}")
    return entries


def extract_serializers(classes: dict[str, ClassFile]) -> list[dict[str, object]]:
    ed = classes["net/minecraft/network/syncher/EntityDataSerializers"]
    clinit = ed.method("<clinit>", "()V")
    assert clinit and clinit.code
    instrs = clinit.code.instrs
    # Collect the codec expression for each `putstatic EntityDataSerializers.<FIELD>`.
    codec_exprs: dict[str, list[tuple[str, str]]] = {}
    for idx, ins in enumerate(instrs):
        ref = cp_putstatic(ins, ed)
        if not ref or ref[0] != ed.this_class:
            continue
        segment_start = 0
        for back in range(idx - 1, -1, -1):
            prev = cp_putstatic(instrs[back], ed)
            if prev and prev[0] == ed.this_class:
                segment_start = back + 1
                break
        refs: list[tuple[str, str]] = []
        ops: list[str] = []
        for cur in instrs[segment_start:idx]:
            getstatic = cp_getstatic(cur, ed)
            if getstatic:
                refs.append(getstatic)
            elif cur.op == 0xBB:  # new EntityDataSerializers$N
                refs.append((ed.class_name(cur.arg), "<new>"))
            elif cur.op == 0xB8:  # invokestatic codec factory
                mref = cp_invoke(cur, ed)
                if mref and mref[1] in ("streamCodec", "list", "collection"):
                    refs.append((mref[0], mref[1]))
            elif cur.op == 0xBA:  # invokedynamic codec operation
                lam = lambda_target(ed, cur.arg[0])
                if lam:
                    ops.append(lam)
        codec_exprs[ref[1]] = (refs, ops)

    registered: list[str] = []
    for ins in instrs:
        mref = cp_invoke(ins, ed)
        if not mref or mref[1] != "registerSerializer":
            continue
        # The preceding getstatic pushes the serializer field onto the stack.
        for back in range(instrs.index(ins) - 1, -1, -1):
            ref = cp_getstatic(instrs[back], ed)
            if ref and ref[0] == ed.this_class:
                registered.append(ref[1])
                break
        else:
            raise RuntimeError("registerSerializer without preceding getstatic")

    out: list[dict[str, object]] = []
    for sid, field in enumerate(registered):
        expr = codec_exprs.get(field)
        if not expr:
            raise RuntimeError(f"no codec expression for serializer {field}")
        refs, ops = expr
        encoding, rust_repr, note = resolve_serializer_codec(classes, field, refs, ops)
        if rust_repr.startswith("Raw"):
            rust_variant = "Raw"
        else:
            rust_variant = rust_repr
        out.append(
            {
                "id": sid,
                "java_field": field,
                "codec_ref": refs[-1][0] + "." + refs[-1][1],
                "value_encoding": encoding,
                "rust_variant": rust_variant,
                "note": note,
            }
        )
    return out


def resolve_serializer_codec(
    classes: dict[str, ClassFile], field: str, refs: list[tuple[str, str]], ops: list[str]
) -> tuple[str, str, str]:
    """Map a serializer's codec bytecode refs to a canonical value encoding."""
    rule: str | None = None
    note = ""

    # Anonymous inner classes: $1 delegates codec(), $2/$3 implement StreamCodec directly.
    for owner, _name in refs:
        if owner.startswith("net/minecraft/network/syncher/EntityDataSerializers$"):
            inner = classes[owner]
            codec_method = inner.method("codec", "()Lnet/minecraft/network/codec/StreamCodec;")
            if codec_method and codec_method.code:
                inner_refs = [cp_getstatic(i, inner) for i in codec_method.code.instrs]
                inner_refs = [r for r in inner_refs if r]
                if owner.endswith("$1"):
                    if ("net/minecraft/world/item/ItemStack", "OPTIONAL_STREAM_CODEC") not in inner_refs:
                        raise RuntimeError("EntityDataSerializers$1 codec drift")
                    return "item_stack", SERIALIZER_RUST_VARIANTS["item_stack"], "ItemStack.OPTIONAL_STREAM_CODEC；含组件补丁，需注册表感知编码器"
            elif inner.method("decode", "(Lio/netty/buffer/ByteBuf;)Ljava/lang/Object;"):
                ops = [i.op for i in inner.method_by_name("decode").code.instrs]
                if owner.endswith("$2"):
                    if 0xB8 not in ops:  # VarInt.read
                        raise RuntimeError("EntityDataSerializers$2 decode drift")
                    return "optional_block_state_varint", SERIALIZER_RUST_VARIANTS["optional_block_state_varint"], "VarInt 0 表示空，否则为方块状态注册表 ID"
                if owner.endswith("$3"):
                    if 0xB8 not in ops:
                        raise RuntimeError("EntityDataSerializers$3 decode drift")
                    return "optional_unsigned_int_varint", SERIALIZER_RUST_VARIANTS["optional_unsigned_int_varint"], "VarInt 0 表示空，否则为值 + 1"
                raise RuntimeError(f"unknown EntityDataSerializers inner class {owner}")

    for ref in refs:
        if ref in CODEC_FIELD_RULES:
            rule = CODEC_FIELD_RULES[ref]
        elif ref in HOLDER_STREAM_CODECS:
            rule = HOLDER_STREAM_CODECS[ref]
        elif ref[1] == "OPTIONAL_BLOCK_STATE_CODEC":
            rule = "optional_block_state_varint"
        elif ref[1] == "OPTIONAL_UNSIGNED_INT_CODEC":
            rule = "optional_unsigned_int_varint"
        elif ref[1] == "streamCodec" and ref[0] == "net/minecraft/world/entity/EntityReference":
            rule = "entity_reference_varint"

    # Optional apply (BlockPos / GlobalPos / EntityReference) or list() applied to codec.
    is_optional = "optional" in ops
    if rule == "packed_block_pos_i64_be" and is_optional:
        rule = "optional_block_pos"
    elif rule == "dimension_and_block_pos" and is_optional:
        rule = "optional_global_pos"
    elif rule == "entity_reference_varint" and is_optional:
        rule = "optional_entity_reference_varint"
    elif rule == "particle" and ("list" in ops or ("net/minecraft/network/codec/ByteBufCodecs", "list") in refs):
        rule = "particles"

    if rule is None or rule not in SERIALIZER_RUST_VARIANTS:
        raise RuntimeError(f"cannot resolve serializer {field} from refs {refs}")
    return rule, SERIALIZER_RUST_VARIANTS[rule], note


def render_packets_rs(packets: list[dict[str, object]]) -> str:
    out = [HEADER, "#![allow(clippy::large_const_arrays)]\n"]
    out.append("/// 779 (26.4.1) entity packet field layouts extracted from official bytecode.\n")
    out.append("pub const PROTOCOL_VERSION: u16 = 779;\n")
    out.append("pub const GAME_VERSION: &str = \"26.4.1\";\n")
    for pkt in packets:
        const_name = re.sub(r"(?<!^)(?=[A-Z])", "_", str(pkt["rust_struct"])).upper()
        out.append(f"pub const {const_name}_ID: &str = \"{pkt['packet_id']}\";\n")
        out.append(f"pub const {const_name}_FIELD_COUNT: usize = {len(pkt['fields'])};\n")
        out.append(
            f"pub const {const_name}_FIELDS: [PacketField; {len(pkt['fields'])}] = [\n"
        )
        for f in pkt["fields"]:
            out.append(
                f"    PacketField {{ index: {f['index']}, java_field: \"{f['java_field']}\", "
                f"name: \"{f['name']}\", wire: \"{f['wire']}\", rust_type: \"{f['rust_type']}\" }},\n"
            )
        out.append("];\n\n")
    out.append(
        "#[derive(Clone, Copy, PartialEq, Eq, Debug)]\n"
        "pub struct PacketField {\n"
        "    pub index: usize,\n"
        "    pub java_field: &'static str,\n"
        "    pub name: &'static str,\n"
        "    pub wire: &'static str,\n"
        "    pub rust_type: &'static str,\n"
        "}\n"
    )
    return "".join(out)


def render_serializers_rs(serializers: list[dict[str, object]]) -> str:
    out = [HEADER, "#![allow(clippy::large_const_arrays)]\n"]
    out.append("/// 44 `EntityDataSerializers.bootstrap()` entries in official registration order.\n")
    out.append(f"pub const SERIALIZER_COUNT: usize = {len(serializers)};\n")
    out.append("pub const SERIALIZERS: [DataSerializerDef; SERIALIZER_COUNT] = [\n")
    for ser in serializers:
        java_field = str(ser["java_field"])
        rust_enum = java_field.upper()
        out.append(
            f"    DataSerializerDef {{ id: {ser['id']}, java_field: \"{java_field}\", "
            f"constant: \"EntityDataSerializerKind::{rust_enum}\", "
            f"codec_ref: \"{ser['codec_ref']}\", "
            f"value_encoding: \"{ser['value_encoding']}\", "
            f"rust_variant: \"{ser['rust_variant']}\" }},\n"
        )
    out.append("];\n\n")
    out.append(
        "#[derive(Clone, Copy, PartialEq, Eq, Debug)]\n"
        "pub struct DataSerializerDef {\n"
        "    pub id: u8,\n"
        "    pub java_field: &'static str,\n"
        "    pub constant: &'static str,\n"
        "    pub codec_ref: &'static str,\n"
        "    pub value_encoding: &'static str,\n"
        "    pub rust_variant: &'static str,\n"
        "}\n"
    )
    return "".join(out)


def render_entity_types_rs(entities: list[dict[str, object]]) -> str:
    out = [HEADER, "#![allow(clippy::large_const_arrays)]\n"]
    out.append("/// 779 entity registry keys in network id order (from entity_types.tsv).\n")
    out.append(f"pub const ENTITY_TYPE_COUNT: usize = {len(entities)};\n")
    out.append("pub const ENTITY_TYPE_KEYS: [&str; ENTITY_TYPE_COUNT] = [\n")
    for i in range(0, len(entities), 4):
        chunk = entities[i : i + 4]
        out.append("    " + ", ".join(f"\"{e['key']}\"" for e in chunk) + ",\n")
    out.append("];\n")
    return "".join(out)


def generate() -> dict[Path, str]:
    with zipfile.ZipFile(JAR, "r") as jar:
        wanted = {
            "net/minecraft/network/protocol/game/GamePacketTypes",
            "net/minecraft/world/entity/PositionMoveRotation",
            "net/minecraft/network/syncher/EntityDataSerializers",
        }
        wanted.update(spec[0] for spec in PACKET_SPECS)
        for name in jar.namelist():
            cls_name = name[:-6] if name.endswith(".class") else None
            if cls_name and (
                cls_name in wanted
                or cls_name.startswith("net/minecraft/network/syncher/EntityDataSerializers$")
            ):
                wanted.add(cls_name)
        classes = {
            name: ClassFile(jar.read(name + ".class"))
            for name in sorted(wanted)
            if name + ".class" in jar.namelist()
        }
        packets = extract_packet_layouts(jar, classes)
        serializers = extract_serializers(classes)

    entities = load_entity_types()
    if len(serializers) != 44:
        raise RuntimeError(f"expected 44 serializers, got {len(serializers)}")
    if [s["id"] for s in serializers] != list(range(44)):
        raise RuntimeError("serializer ids are not sequential")

    packets_json = {
        "protocol": PROTOCOL,
        "game_version": GAME_VERSION,
        "source_jar": JAR_REL,
        "entity_registry": TSV_REL,
        "entity_type_count": len(entities),
        "primitive_encoding": PRIMITIVES,
        "packets": packets,
    }
    serializers_json = {
        "protocol": PROTOCOL,
        "game_version": GAME_VERSION,
        "source_class": "net.minecraft.network.syncher.EntityDataSerializers",
        "method": "<clinit> -> registerSerializer (bootstrap order)",
        "serializer_count": len(serializers),
        "serializers": serializers,
    }
    return {
        DATA_DIR / "entity_packets.json": json.dumps(packets_json, indent=2, ensure_ascii=False) + "\n",
        DATA_DIR / "entity_data_serializers.json": json.dumps(serializers_json, indent=2, ensure_ascii=False) + "\n",
        GEN_DIR / "packets.rs": render_packets_rs(packets),
        GEN_DIR / "serializers.rs": render_serializers_rs(serializers),
        GEN_DIR / "entity_types.rs": render_entity_types_rs(entities),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="write generated artifacts")
    parser.add_argument("--check", action="store_true", help="fail on generation drift")
    args = parser.parse_args()
    if args.apply and args.check:
        parser.error("--apply and --check are mutually exclusive")

    artifacts = generate()
    if args.check:
        drifted = []
        for path, expected in artifacts.items():
            actual = path.read_text(encoding="utf-8") if path.exists() else None
            if actual != expected:
                drifted.append(path.relative_to(ROOT).as_posix())
        if drifted:
            sys.stdout.write("DRIFT: " + ", ".join(drifted) + "\n")
            return 1
        sys.stdout.write(
            f"OK: {len(artifacts)} generated artifacts match jar bytecode "
            f"({len(PACKET_SPECS)} packets, 44 serializers, {len(load_entity_types())} entity types)\n"
        )
        return 0

    if args.apply:
        for path, content in artifacts.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content.replace("\r\n", "\n").encode("utf-8"))
        sys.stdout.write(f"APPLIED: {len(artifacts)} generated artifacts\n")
        return 0

    for path, content in artifacts.items():
        sys.stdout.write(f"{path.relative_to(ROOT).as_posix()}: {len(content)} bytes\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
