#!/usr/bin/env python3
"""生成 qexed_protocol 全量数据包「编解码字节一致性」round-trip 测试。

策略（与 gen_packets.py 解耦，不修改任何包定义）：
- 复用 gen_packets.py 的数据模型（Generator / build_all）拿到每个组合的字段声明。
- 对 305 个 (name, stage, direction) 组合，按「字段签名」求出每个组合可达的全部
  distinct 布局（等价类），每类选一个代表版本 → 用版本别名构造具体实例。
- 每个实例：serialize → bytes1 → 同布局 Default deserialize → serialize → bytes2，
  断言 bytes1 == bytes2，并断言 deserialize 恰好消费完全部字节（remaining == 0）。
- 所有字段填入「特征值」（非零 / 多字节 / 非 ASCII / 多元素 / Some / 负数），
  而不是全 Default 零值；opaque 整包填非零字节；empty 断言行长度为 0。

输出：tests/codec_roundtrip_generated.rs（只由本脚本写入，不覆盖手写测试文件）。
用法：
  python tools/gen_codec_tests.py               # 只打印覆盖统计
  python tools/gen_codec_tests.py --apply        # 写入生成文件
  python tools/gen_codec_tests.py --check        # 对比磁盘；有漂移 exit 1
  python tools/gen_codec_tests.py --report-json p.json
  python tools/gen_codec_tests.py --repo-root R --data-dir D --md-source Z --out O
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve()
sys.path.insert(0, str(HERE.parent))
import gen_packets as gp  # noqa: E402  (pure stdlib, 导入无副作用)


# ── 每个字段类型的「特征值」Rust 表达式 ────────────────────────────────────
# 目标：非零 / 多字节 / 非 ASCII / 多元素 / Some / 负数；且保证 byte 级 round-trip 稳定。
CHAR = {
    "String": '"中文abc".to_string()',
    "VarInt": "VarInt(300)",
    "VarLong": "VarLong(-1234567890123)",
    "bool": "true",
    "i8": "-5i8",
    "i16": "-1234i16",
    "i32": "-123456i32",
    "i64": "-1234567890123i64",
    "u8": "200u8",
    "u16": "60000u16",
    "u32": "4000000000u32",
    "uuid::Uuid": "Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10)",
    "ByteArray": "ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF])",
    "ShortByteArray": "ShortByteArray(vec![0x01, 0x02, 0x03])",
    "RestBuffer": "RestBuffer(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x7F])",
    "OptionalVarInt": "OptionalVarInt(Some(VarInt(300)))",
    "OptionalNbt": "OptionalNbt(Some(Tag::Int(-42)))",
    "AnyNbt": "Tag::Int(-42)",
    "GameProfile": (
        'GameProfile { uuid: Uuid::from_u128(0x00112233445566778899aabbccddeeff), '
        'username: "测试玩家".to_string(), '
        'properties: vec![ProfileProperty { name: "k".to_string(), '
        'value: "v".to_string(), signature: Some("sig".to_string()) }] }'
    ),
    "Position": "Position { x: 100, y: 200, z: 300 }",
    "LegacyPosition": "LegacyPosition { x: 100, y: 200, z: 300 }",
    "Option<AnyNbt>": "Some(Tag::Int(-42))",
    "Option<ByteArray>": "Some(ByteArray(vec![0x01, 0x02, 0x03]))",
    "GlobalPos": 'GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } }',
    "Option<GlobalPos>": 'Some(GlobalPos { dimension_name: "minecraft:the_nether".to_string(), location: Position { x: 10, y: 64, z: -20 } })',
    "PositionIbi": "PositionIbi { x: 100, y: 64, z: -300 }",
    "PositionIsi": "PositionIsi { x: 100, y: 64, z: -300 }",
    "Vec<KnownPack>": 'vec![KnownPack { namespace: "minecraft".to_string(), id: "core".to_string(), version: "26.4.1".to_string() }]',
    "Vec<ReportDetail>": 'vec![ReportDetail { key: "reason".to_string(), value: "中文详情".to_string() }]',
    "Vec<RegistryDataEntry>": 'vec![RegistryDataEntry { key: "minecraft:dimension_type".to_string(), value: Some(Tag::Int(-3)) }]',
    "Vec<TagEntry>": 'vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }]',
    "Vec<TagGroup>": 'vec![TagGroup { tag_type: "minecraft:block".to_string(), tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }] }]',
    "Vec<SuggestionMatch>": 'vec![SuggestionMatch { match_text: "say".to_string(), tooltip: Some("提示".to_string()) }]',
    "Vec<SuggestionMatchNbt>": 'vec![SuggestionMatchNbt { match_text: "say".to_string(), tooltip: Some(Tag::Int(-3)) }]',
    "Vec<WorldClockUpdate>": "vec![WorldClockUpdate { id: VarInt(300), total_ticks: VarLong(-1234567890123), partial_tick: 1.5, rate: -0.25 }]",
    "Vec<MinecartMoveStep>": "vec![MinecartMoveStep { position: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, velocity: Vec3f64 { x: 0.5, y: 0.25, z: -0.75 }, yaw: -5i8, pitch: 12i8, weight: 2.0 }]",
    "Vec<ChunkBiomeEntry>": "vec![ChunkBiomeEntry { position: PackedChunkPos { z: -7, x: 9 }, data: ByteArray(vec![0x01, 0x02, 0x03]) }]",
    "Vec<LegacyStatEntry>": 'vec![LegacyStatEntry { name: "minecraft:jump".to_string(), value: VarInt(300) }]',
    "Vec<StatEntry>": "vec![StatEntry { category_id: VarInt(1), statistic_id: VarInt(300), value: VarInt(-7) }]",
    "CompressedNbt": "CompressedNbt(vec![0x1F, 0x8B, 0x08, 0x00, 0xAA])",
    "KnownPack": 'KnownPack { namespace: "minecraft".to_string(), id: "core".to_string(), version: "26.4.1".to_string() }',
    "ReportDetail": 'ReportDetail { key: "reason".to_string(), value: "中文详情".to_string() }',
    "RegistryDataEntry": 'RegistryDataEntry { key: "minecraft:dimension_type".to_string(), value: Some(Tag::Int(-3)) }',
    "TagEntry": 'TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }',
    "TagGroup": 'TagGroup { tag_type: "minecraft:block".to_string(), tags: vec![TagEntry { tag_name: "minecraft:logs".to_string(), entries: vec![VarInt(1), VarInt(300)] }] }',
    "SuggestionMatch": 'SuggestionMatch { match_text: "say".to_string(), tooltip: Some("提示".to_string()) }',
    "SuggestionMatchNbt": 'SuggestionMatchNbt { match_text: "say".to_string(), tooltip: Some(Tag::String("提示".into())) }',
    "WorldClockUpdate": "WorldClockUpdate { id: VarInt(300), total_ticks: VarLong(-1234567890123), partial_tick: 1.5, rate: -0.25 }",
    "MinecartMoveStep": "MinecartMoveStep { position: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, velocity: Vec3f64 { x: 0.5, y: 0.25, z: -0.75 }, yaw: -5i8, pitch: 12i8, weight: 2.0 }",
    "ChunkBiomeEntry": "ChunkBiomeEntry { position: PackedChunkPos { z: -7, x: 9 }, data: ByteArray(vec![0x01, 0x02, 0x03]) }",
    "RecipeBookSetting": "RecipeBookSetting { open: true, filtering: false }",
    "TestInstanceBlockData": 'TestInstanceBlockData { test: Some("qexed:test".to_string()), size: Vec3i { x: VarInt(1), y: VarInt(2), z: VarInt(3) }, rotation: VarInt(2), ignore_entities: true, status: VarInt(1), error_message: Some(Tag::String("err".into())) }',
    "LegacyStatEntry": 'LegacyStatEntry { name: "minecraft:jump".to_string(), value: VarInt(300) }',
    "StatEntry": "StatEntry { category_id: VarInt(1), statistic_id: VarInt(300), value: VarInt(-7) }",
    "ServerLink": 'ServerLink { known_type: None, unknown_type: Some(Tag::String("custom".into())), link: "https://qexed.example".to_string() }',
    "Vec<ServerLink>": 'vec![ServerLink { known_type: Some(VarInt(3)), unknown_type: None, link: "https://example.com".to_string() }, ServerLink { known_type: None, unknown_type: Some(Tag::Int(-7)), link: "https://qexed.example".to_string() }]',
    "AddEntityObjectData": "AddEntityObjectData { data: 42, velocity: Some(Vec3i16 { x: -1, y: 2, z: -3 }) }",
    "I8PrefixedVec<i32>": "I8PrefixedVec(vec![-1i32, 123456, 0])",
    "Option<ChatSignature>": (
        "Some(ChatSignature { timestamp: -1234, "
        "public_key: ByteArray(vec![0x01]), signature: ByteArray(vec![0x02]) })"
    ),
    "Option<LegacyPosition>": "Some(LegacyPosition { x: 1, y: 2, z: 3 })",
    "Option<RestBuffer>": "Some(RestBuffer(vec![0xDE, 0xAD]))",
    "Option<String>": 'Some("中文opt".to_string())',
    "Option<VarInt>": "Some(VarInt(300))",
    "Option<Vec3f64>": "Some(Vec3f64 { x: 1.5, y: -2.5, z: 3.5 })",
    "Option<Vec3i>": "Some(Vec3i { x: VarInt(300), y: VarInt(-1), z: VarInt(7) })",
    "Option<uuid::Uuid>": "Some(Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10))",
    "StringMap": (
        'StringMap(vec![("k".to_string(), "v".to_string()), '
        '("中文".to_string(), "值".to_string())])'
    ),
    "Vec2f": "Vec2f { x: 1.5, y: -2.5 }",
    "Vec3f64": "Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }",
    "Vec3i32": "Vec3i32 { x: -1, y: 2, z: -3 }",
    "Vec3i": "Vec3i { x: VarInt(300), y: VarInt(-1), z: VarInt(7) }",
    "Vec<GameRule>": 'vec![GameRule { name: "rule".to_string(), value: "true".to_string() }]',
    "Vec<GameRuleById>": (
        'vec![GameRuleById { rule_id: VarInt(300), value: "true".to_string() }]'
    ),
    "Vec<GameRuleByKey>": (
        'vec![GameRuleByKey { rule_key: "key".to_string(), value: "true".to_string() }]'
    ),
    "Vec<String>": 'vec!["a".to_string(), "中文".to_string()]',
    "Vec<VarInt>": "vec![VarInt(300), VarInt(-1), VarInt(0)]",
    "Vec<Vec<u8>>": "vec![vec![1u8, 2, 3], vec![0xDE, 0xAD]]",
    "Vec<i64>": "vec![-1i64, 123456789]",
    "Vec<u8>": "vec![0xDEu8, 0xAD, 0xBE, 0xEF]",
    "Vec<AnyNbt>": "vec![Tag::Int(-42)]",
    "Vec<VarLong>": "vec![VarLong(-1234567890123)]",
    "Option<Vec<u8>>": "Some(vec![0xDEu8, 0xAD, 0xBE, 0xEF])",
    "u64": "4000000000u64",
    "Vec<uuid::Uuid>": (
        "vec![Uuid::from_u128(0x0102030405060708090a0b0c0d0e0f10), "
        "Uuid::from_u128(0xffffffffffffffffffffffffffffffff)]"
    ),
    "[u8; 32]": "[0xABu8; 32]",
    "f32": "1.5f32",
    "f64": "-3.25f64",
    "Either<LegacyVerifyToken, LegacySignature>": (
        "Either::Left(LegacyVerifyToken { verify_token: ByteArray(vec![0x01, 0x02, 0x03]) })"
    ),
    "GameRule": 'GameRule { name: "rule".to_string(), value: "true".to_string() }',
    "GameRuleById": "GameRuleById { rule_id: VarInt(300), value: \"true\".to_string() }",
    "GameRuleByKey": "GameRuleByKey { rule_key: \"key\".to_string(), value: \"true\".to_string() }",
    "ChatSignature": (
        "ChatSignature { timestamp: -1234, public_key: ByteArray(vec![0x01]), "
        "signature: ByteArray(vec![0x02]) }"
    ),
    "LegacyVerifyToken": "LegacyVerifyToken { verify_token: ByteArray(vec![0x01, 0x02]) }",
    "LegacySignature": (
        "LegacySignature { salt: -42, message_signature: ByteArray(vec![0x03, 0x04]) }"
    ),
    "LowPrecisionVector": "LowPrecisionVector(vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x9A])",
    "Vec3f": "Vec3f { x: 1.5, y: -2.5, z: 3.5 }",
    "Vec4f": "Vec4f { x: 1.5, y: -2.5, z: 3.5, w: -4.5 }",
    "Vec3i16": "Vec3i16 { x: -1, y: 2, z: -3 }",
    "PackedChunkPos": "PackedChunkPos { z: -7, x: 9 }",
    "Bitset": "Bitset::default()",
    "LengthPrefixed<OptionalNbt, 65536>": "LengthPrefixed { value: OptionalNbt(Some(Tag::Int(-42))) }",
    "MoveEntityDelta": (
        "MoveEntityDelta { on_ground: true, linear: Vec3i16 { x: -1, y: 2, z: -3 }, "
        "steps: vec![VecDeltaStep { tick_offset: VarInt(300), delta: Vec3i16 { x: 10, y: -20, z: 30 } }] }"
    ),
    "MoveEntityDelta779": (
        "MoveEntityDelta779 { on_ground: true, start_immediately: true, "
        "linear: Vec3i16 { x: -1, y: 2, z: -3 }, "
        "steps: vec![VecDeltaStep { tick_offset: VarInt(300), delta: Vec3i16 { x: 10, y: -20, z: 30 } }] }"
    ),
    "PositionPath": (
        "PositionPath { path_type: VarInt(1), linear: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, "
        "steps: vec![PositionStep { position: Vec3f64 { x: 4.5, y: -5.5, z: 6.5 }, tick_offset: VarInt(300) }] }"
    ),
    "PositionPath779": (
        "PositionPath779 { path_type: VarInt(1), linear: Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }, "
        "steps: vec![PositionStep { position: Vec3f64 { x: 4.5, y: -5.5, z: 6.5 }, tick_offset: VarInt(300) }], "
        "start_immediately: true }"
    ),
    "OptionalVec3f64": "OptionalVec3f64(Some(Vec3f64 { x: 1.5, y: -2.5, z: 3.5 }))",
}


def rust_snake(name):
    """与宏 expand.rs::snake 一致：大写字符（i>0）前插下划线。"""
    out = []
    for i, c in enumerate(name):
        if c.isupper() and i > 0:
            out.append("_")
        out.append(c.lower())
    return "".join(out)


HEADER = """//! 由 `tools/gen_codec_tests.py --apply` 生成，请勿手工编辑。
//! 全量数据包编解码字节一致性测试（round-trip）：
//!   serialize → bytes1 → 同布局 Default deserialize → serialize → bytes2 → assert bytes1 == bytes2，
//!   并断言 deserialize 恰好消费完全部字节（remaining == 0）。
//! 每个字段填特征值（非零 / 多字节 / 非 ASCII / 多元素 / Some / 负数），opaque 填非零字节，empty 断言零长度。
//! 覆盖 305 个 (name, stage, direction) 组合的全部 distinct 布局（以版本别名触发）。
#![allow(non_camel_case_types, unused_imports)]

use bytes::{Buf as _, Bytes, BytesMut};
use qexed_nbt::Tag;
use qexed_packet::net_types::{
    AnyNbt, ByteArray, Bitset, Either, GameProfile, LengthPrefixed, OptionalNbt, OptionalVarInt,
    Position, ProfileProperty, RestBuffer, VarInt, VarLong,
};
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};
use qexed_protocol::net_md_generated::*;
use qexed_protocol::net_extra::{
    ChatSignature, ChunkBiomeEntry, CompressedNbt, GameRule, GameRuleById, GameRuleByKey,
    GlobalPos, I8PrefixedVec, KnownPack, LegacyPosition, LegacySignature, LegacyStatEntry,
    LegacyVerifyToken, LowPrecisionVector, MinecartMoveStep, MoveEntityDelta, MoveEntityDelta779,
    OptionalVec3f64, PackedChunkPos, PositionIbi, PositionIsi, PositionPath, PositionPath779,
    PositionStep, RecipeBookSetting, RegistryDataEntry, ReportDetail, ServerLink,
    ShortByteArray, StatEntry, StringMap, SuggestionMatch, SuggestionMatchNbt, TagEntry,
    TagGroup, TestInstanceBlockData, Vec2f, Vec3f, Vec3f64, Vec3i, Vec3i16, Vec3i32, Vec4f,
    VecDeltaStep, WorldClockUpdate, AddEntityObjectData,
};
use uuid::Uuid;

fn encode<T: PacketCodec>(v: &T) -> Vec<u8> {
    let mut buf = BytesMut::new();
    {
        let mut w = PacketWriter::new(&mut buf);
        w.serialize(v).unwrap();
    }
    buf.to_vec()
}

fn decode<T: PacketCodec>(bytes: &[u8]) -> T {
    let mut cur = Bytes::copy_from_slice(bytes);
    let value = {
        let mut r = PacketReader::new(&mut cur);
        r.deserialize::<T>().unwrap()
    };
    assert_eq!(cur.remaining(), 0, "decoder must consume all bytes (left {})", cur.remaining());
    value
}

/// 核心断言：serialize → deserialize → serialize 字节完全一致。
fn assert_roundtrip<T: PacketCodec>(label: &str, v: &T) {
    let b1 = encode(v);
    let decoded: T = decode(&b1);
    let b2 = encode(&decoded);
    assert_eq!(
        b1, b2,
        "{}: decode→encode byte mismatch (wire {} bytes: {:02X?})",
        label,
        b1.len(),
        &b1[..b1.len().min(48)],
    );
}

"""


def build_model(repo_root, data_dir, md_source):
    md = gp.MdSource(zip_path=md_source)
    gen = gp.Generator(repo_root, data_dir, md)
    if gen.errors:
        raise SystemExit("gen_packets 数据校验失败: %r" % gen.errors[:5])
    structs_by_module, order = gp.build_all(gen)
    if gen.errors:
        raise SystemExit("gen_packets 声明校验失败: %r" % gen.errors[:5])
    combo_struct = {}
    for module, structs in structs_by_module.items():
        for s in structs:
            for (st, d) in s.combos:
                key = (s.packet_name, st, d)
                combo_struct[key] = (module, s)
    return gen, structs_by_module, order, combo_struct


def active_fields(s, st, d, vi):
    """与宏 field_active 一致：版本 idx 命中 + stage/dir 收窄。"""
    out = []
    for dd in s.decls:
        if dd["start"] <= vi <= dd["end"] and \
           (not dd["stages"] or st in dd["stages"]) and \
           (not dd["dirs"] or d in dd["dirs"]):
            out.append((dd["name"], dd["ty"]))
    return out


def distinct_layouts(gen, s, st, d):
    """返回 [(代表版本 str, [(field_name, ty), ...]), ...]，按代表版本轴序。"""
    key = (s.packet_name, st, d)
    vidx = gen.combo_vidx[key]
    classes = {}
    order_seen = []
    for vi in vidx:
        fields = active_fields(s, st, d, vi) if s.tier != "opaque" else [("payload", "RestBuffer")]
        sig = tuple(fields)
        if sig not in classes:
            classes[sig] = (gen.axis_str[vi], fields)
            order_seen.append(sig)
    return [classes[sig] for sig in order_seen]


def char_expr(ty, warned):
    if ty in CHAR:
        return CHAR[ty]
    # md_codegen 生成类型的容器包装（Vec<Md...> / Option<Md...>）：元素用自洽的 Default。
    if ty.startswith("Vec<") and "Md" in ty:
        return "vec![Default::default()]"
    if ty.startswith("Option<") and "Md" in ty:
        return "Some(Default::default())"
    if ty.startswith("MdDynamic<"):
        return "Default::default()"
    if ty.startswith("Box<"):
        return "Box::default()"
    warned.add(ty)
    return "Default::default()"


def render(repo_root, data_dir, md_source):
    gen, structs_by_module, order, combo_struct = build_model(repo_root, data_dir, md_source)
    # md_codegen 生成的条件分支类型统一用 Default::default()：所有条件字段与 switch 变体
    # 保持自洽（None 分支），特征值/精确字段往返由 tests/opaque_typing.rs 等专用测试覆盖。
    for md_ty in gen.mdgen.defs:
        CHAR.setdefault(md_ty, "Default::default()")
    warned = set()
    lines = [HEADER]
    layout_count = 0
    combo_count = 0
    char_types = set()
    representative_versions = []
    layouts_by_combo = {}

    for key in sorted(order):
        name, st, d = key
        module, s = combo_struct[key]
        alias_prefix = s.name  # versioned! 生成的 struct 名
        st_p = gp.STAGE_PASCAL[st]
        d_p = gp.DIR_PASCAL[d]
        layouts = distinct_layouts(gen, s, st, d)
        layouts_by_combo["%s/%s/%s" % key] = len(layouts)
        combo_count += 1
        mod = gp.module_of(name)
        fn = "roundtrip_%s_%s_%s" % (mod, st, d)

        # 完整性证明：用宏生成的 *_layout() 判别 API，断言「代表版本命中的布局变体集合」
        # 等于「该组合所有版本命中的布局变体集合」——即没有遗漏任何 distinct 布局。
        fn_layout = "%s_layout" % rust_snake(s.name)
        all_versions = [gen.axis_str[vi] for vi in gen.combo_vidx[key]]
        rep_versions = [ver for ver, _ in layouts]
        cov_fn = "coverage_%s_%s_%s" % (mod, st, d)
        lines.append("#[test]")
        lines.append("fn %s() {" % cov_fn)
        lines.append("    // %s / %s / %s：证明代表版本覆盖全部 distinct 布局（宏运行时判别）" % (name, st, d))
        lines.append("    use qexed_protocol::packets::%s::%s;" % (mod, fn_layout))
        lines.append("    let all: std::collections::BTreeSet<String> = [")
        for v in all_versions:
            lines.append('        "%s",' % v)
        lines.append("    ].iter().map(|v| format!(\"{:?}\", %s(v, \"%s\", \"%s\").unwrap())).collect();" % (fn_layout, st, d))
        lines.append("    let reps: std::collections::BTreeSet<String> = [")
        for v in rep_versions:
            lines.append('        "%s",' % v)
        lines.append("    ].iter().map(|v| format!(\"{:?}\", %s(v, \"%s\", \"%s\").unwrap())).collect();" % (fn_layout, st, d))
        lines.append(
            "    assert_eq!(all, reps, \"%s/%s/%s: 代表版本未覆盖全部 distinct 布局\");" % (name, st, d)
        )
        lines.append("}")
        lines.append("")

        lines.append("#[test]")
        lines.append("fn %s() {" % fn)
        lines.append(
            "    // %s / %s / %s, tier=%s, distinct layouts=%d"
            % (name, st, d, s.tier, len(layouts))
        )
        for li, (ver, fields) in enumerate(layouts):
            suf = ver.replace(".", "_")
            alias = "%s%s%s%s" % (alias_prefix, suf, st_p, d_p)
            typ = "qexed_protocol::packets::%s::%s" % (gp.module_of(name), alias)
            label = "%s/%s/%s @%s" % (name, st, d, ver)
            lines.append("    { // layout #%d @ %s" % (li + 1, ver))
            lines.append("        type P = %s;" % typ)
            if fields:
                lines.append("        let v = P {")
                for fname, ty in fields:
                    expr = char_expr(ty, warned)
                    char_types.add(ty)
                    lines.append("            %s: %s," % (fname, expr))
                lines.append("        };")
            else:
                lines.append("        let v = P {};")
            # empty 包额外断言零长度（tier=empty）
            if s.tier == "empty":
                lines.append(
                    "        assert_eq!(encode(&v).len(), 0, \"%s: empty packet must be 0 bytes\");" % label
                )
            lines.append("        assert_roundtrip(\"%s\", &v);" % label)
            lines.append("    }")
            layout_count += 1
            representative_versions.append({"combo": "%s/%s/%s" % key, "layout": li + 1, "version": ver})
        lines.append("}")
        lines.append("")

    text = "\n".join(lines)
    report = {
        "combos": combo_count,
        "layouts_covered": layout_count,
        "distinct_field_types_used": sorted(char_types),
        "fallback_to_default_types": sorted(warned),
        "layouts_by_combo": layouts_by_combo,
        "representative_versions": representative_versions,
        "sha256": hashlib.sha256(text.encode("utf-8")).hexdigest(),
    }
    return text, report


def main(argv=None):
    here = HERE
    default_proto = here.parent.parent  # crates/protocol/qexed_protocol
    default_repo = default_proto.parent.parent.parent
    ap = argparse.ArgumentParser(description="Generate codec round-trip tests for qexed_protocol.")
    ap.add_argument("--repo-root", default=str(default_repo))
    ap.add_argument("--data-dir", default=None)
    ap.add_argument("--md-source", default=None)
    ap.add_argument("--out", default=None, help="生成文件路径（默认 tests/codec_roundtrip_generated.rs）")
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--report-json", default=None)
    args = ap.parse_args(argv)

    repo = Path(args.repo_root)
    data_dir = Path(args.data_dir) if args.data_dir else repo / "crates/data_analysis/qexed_packet_id_table/data"
    md_source = Path(args.md_source) if args.md_source else here.parent / "md_data.zip"
    out = Path(args.out) if args.out else default_proto / "tests" / "codec_roundtrip_generated.rs"

    text, report = render(repo, data_dir, md_source)

    print("=== gen_codec_tests ===")
    print("组合总数: %d" % report["combos"])
    print("覆盖 distinct 布局数: %d" % report["layouts_covered"])
    print("特征值覆盖字段类型数: %d" % len(report["distinct_field_types_used"]))
    print("回退 Default 的类型: %s" % (report["fallback_to_default_types"] or "无"))
    print("sha256: %s" % report["sha256"])

    if args.report_json:
        Path(args.report_json).write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")

    if args.check:
        if not out.is_file():
            print("漂移: 生成文件不存在: %s" % out)
            return 1
        disk = out.read_text(encoding="utf-8")
        if disk != text:
            print("漂移: %s 与生成结果不一致（--apply 写入）" % out)
            return 1
        print("OK (--check): 生成文件与生成结果一致，无漂移。")
        return 0

    if args.apply:
        out.parent.mkdir(parents=True, exist_ok=True)
        # newline="" 避免 Windows 上 \n → \r\n 翻译，保证文件 sha256 与生成文本一致。
        with out.open("w", encoding="utf-8", newline="") as fh:
            fh.write(text)
        print("已写入 %s（%d 行）。" % (out, len(text.splitlines())))
    else:
        print("（未写入；用 --apply 写入，--check 检查漂移）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
