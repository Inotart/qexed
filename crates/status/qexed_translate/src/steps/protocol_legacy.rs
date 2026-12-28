//! 764..=777 各客户端协议 ↔ 779（26.4.1）权威基准的通用投影跳。
//!
//! 每客户端协议在相邻段 `(protocol, protocol + 1)` 挂一个 `ProtocolStepLegacy`，
//! 其余 52 跳为 `IdentityStep`。转发方向（Clientbound）本跳是链上最后一跳，
//! 消费 779 权威帧并按目标协议快照/线布局投影；升级方向（Serverbound）本跳是
//! 链上第一跳，消费客户端帧并升级为 779 语义。
//!
//! 权威数据来源：`qexed_translate/data/<protocol>/{registries.json,tags.json}`，
//! 通过 `include_str!` 静态嵌入，运行期不读磁盘。764/765 有 Configuration 阶段但
//! 无 `select_known_packs`、`registry_data` 为单帧匿名 NBT compound；
//! 766..=777 与 779 同为 `select_known_packs` + N 帧 `registry_data` 线格式。

use std::sync::OnceLock;

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};

use crate::chain::TranslationChain;
use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;
use crate::step::ProtocolStep;

use super::wire::{
    WireCursor, write_bool, write_i32, write_i64, write_string, write_varint,
};

/// Configuration Clientbound 中 779 独有 / 旧协议布局不兼容、需丢弃的包。
pub const DROP_CONFIGURATION_CLIENTBOUND: &[&str] = &[
    "minecraft:post_effects",
    "minecraft:code_of_conduct",
    "minecraft:commands",
    "minecraft:transfer",
    "minecraft:show_dialog",
    "minecraft:clear_dialog",
];

/// Play Clientbound 中 779 独有的 11 个包，772 无对应 ID。
pub const DROP_PLAY_CLIENTBOUND: &[&str] = &[
    "minecraft:add_entity_motion",
    "minecraft:debug/block_value",
    "minecraft:debug/chunk_value",
    "minecraft:debug/entity_value",
    "minecraft:debug/event",
    "minecraft:add_transient_block",
    "minecraft:game_rule_values",
    "minecraft:game_test_highlight_pos",
    "minecraft:low_disk_space_warning",
    "minecraft:post_effects",
    "minecraft:swing_animation",
];

/// Play Serverbound 中旧协议无法忠实升级到 779 的包。
pub const DROP_PLAY_SERVERBOUND: &[&str] = &["minecraft:swing"];

/// 779 `level_chunk_with_light` 的 `chunkData` 字节数组上限（与客户端
/// `ClientboundLevelChunkPacketData` 的 2 MiB 限制一致）。
pub(crate) const MAX_CHUNK_DATA_LEN: i32 = 2_097_152;
/// 单层光照数据字节数上限（`ClientboundLightUpdatePacketData` 固定 2048）。
pub(crate) const MAX_LIGHT_DATA_LEN: i32 = 2_048;
/// NBT 载荷最大嵌套深度，防止畸形帧递归过深。
const MAX_NBT_DEPTH: u32 = 512;

pub(crate) fn read_byte_array<'a>(
    reader: &mut WireCursor<'a>,
    max_len: i32,
    what: &str,
) -> Result<&'a [u8], TranslateError> {
    let len = reader.read_varint()?;
    if !(0..=max_len).contains(&len) {
        return Err(TranslateError::FrameDecode(format!(
            "{what} 长度非法: {len}"
        )));
    }
    reader.read_bytes(len as usize)
}

pub(crate) fn skip_byte_array(
    reader: &mut WireCursor<'_>,
    max_len: i32,
    what: &str,
) -> Result<(), TranslateError> {
    read_byte_array(reader, max_len, what).map(|_| ())
}

fn skip_nbt_string(reader: &mut WireCursor<'_>) -> Result<(), TranslateError> {
    let len = reader.read_bytes(2)?;
    let len = u16::from_be_bytes([len[0], len[1]]) as usize;
    reader.read_bytes(len)?;
    Ok(())
}

fn skip_nbt_compound(reader: &mut WireCursor<'_>, depth: u32) -> Result<(), TranslateError> {
    loop {
        let tag = reader.read_u8()?;
        if tag == 0 {
            return Ok(());
        }
        skip_nbt_string(reader)?; // 字段名
        skip_nbt_payload(reader, tag, depth + 1)?;
    }
}

fn skip_nbt_payload(
    reader: &mut WireCursor<'_>,
    tag: u8,
    depth: u32,
) -> Result<(), TranslateError> {
    if depth > MAX_NBT_DEPTH {
        return Err(TranslateError::FrameDecode("NBT 嵌套过深".into()));
    }
    match tag {
        0 => Ok(()),
        1 | 5 => {
            reader.read_bytes(1)?;
            Ok(())
        }
        2 => {
            reader.read_bytes(2)?;
            Ok(())
        }
        3 => {
            reader.read_bytes(4)?;
            Ok(())
        }
        4 | 6 => {
            reader.read_bytes(8)?;
            Ok(())
        }
        7 => {
            let len = reader.read_i32()?;
            if len < 0 {
                return Err(TranslateError::FrameDecode(format!("NBT ByteArray 长度非法: {len}")));
            }
            reader.read_bytes(len as usize)?;
            Ok(())
        }
        8 => skip_nbt_string(reader),
        9 => {
            let element = reader.read_u8()?;
            let len = reader.read_i32()?;
            if !(0..=1_048_576).contains(&len) {
                return Err(TranslateError::FrameDecode(format!("NBT List 长度非法: {len}")));
            }
            for _ in 0..len {
                skip_nbt_payload(reader, element, depth + 1)?;
            }
            Ok(())
        }
        10 => skip_nbt_compound(reader, depth),
        11 => {
            let len = reader.read_i32()?;
            if len < 0 {
                return Err(TranslateError::FrameDecode(format!("NBT IntArray 长度非法: {len}")));
            }
            reader.read_bytes(len as usize * 4)?;
            Ok(())
        }
        12 => {
            let len = reader.read_i32()?;
            if len < 0 {
                return Err(TranslateError::FrameDecode(format!("NBT LongArray 长度非法: {len}")));
            }
            reader.read_bytes(len as usize * 8)?;
            Ok(())
        }
        other => Err(TranslateError::FrameDecode(format!(
            "未知 NBT 标签类型: {other:#04x}"
        ))),
    }
}

/// 区块 `BlockEntityInfo` 末尾的可选 NBT（`FriendlyByteBuf.readNbt`）：
/// 首字节 0 表示空，否则为无根名 compound。
pub(crate) fn skip_optional_block_entity_nbt(reader: &mut WireCursor<'_>) -> Result<(), TranslateError> {
    let tag = reader.read_u8()?;
    if tag == 0 {
        return Ok(());
    }
    if tag != 0x0a {
        return Err(TranslateError::FrameDecode(format!(
            "block entity 根 NBT 非 compound: {tag:#04x}"
        )));
    }
    skip_nbt_compound(reader, 1)
}

/// 779 `ByteBufCodecs.BIT_SET`（VarInt 字节数 + 小端 `BitSet.toByteArray()`）→
/// 26.1/26.2 `FriendlyByteBuf.readBitSet` 能读的 `long[]`（`BitSet.valueOf(long[])`：
/// VarInt long 数 + 每个 long 大端 8 字节，按 `toLongArray()` 去掉尾部零 word）。
pub(crate) fn write_light_bit_set_as_long_array(
    reader: &mut WireCursor<'_>,
    out: &mut BytesMut,
    what: &str,
) -> Result<(), TranslateError> {
    let bytes = read_byte_array(reader, 1_024, what)?;
    let mut words = Vec::with_capacity(bytes.len().div_ceil(8));
    for chunk in bytes.chunks(8) {
        let mut raw = [0_u8; 8];
        raw[..chunk.len()].copy_from_slice(chunk);
        words.push(u64::from_le_bytes(raw));
    }
    while words.last() == Some(&0) {
        words.pop();
    }
    write_varint(out, words.len() as i32);
    for word in words {
        out.extend_from_slice(&word.to_be_bytes());
    }
    Ok(())
}

const PACK_VERSION_779: &str = "26.4.1";
const DEBUG_SUBSCRIPTION_REQUEST_779: &str = "minecraft:debug_subscription_request";
const REGISTRY_DIMENSION: &str = "minecraft:dimension";

/// 本跳支持的客户端协议集合（764..=777，权威快照全部已落盘）。
pub const LEGACY_PROTOCOLS: &[i32] = &[
    764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774, 775, 776, 777,
];

/// 779 基准 Configuration CB `select_known_packs` 的 `minecraft:core` 版本串。
/// 764/765 无 `select_known_packs` 包，此处仅作版本表完整性标注。
pub const fn pack_version_for_protocol(protocol: i32) -> &'static str {
    match protocol {
        764 => "1.20.2",
        765 => "1.20.3",
        766 => "1.20.5",
        767 => "1.21",
        768 => "1.21.2",
        769 => "1.21.4",
        770 => "1.21.5",
        771 => "1.21.6",
        772 => "1.21.7",
        773 => "1.21.9",
        774 => "1.21.11",
        775 => "26.1",
        776 => "26.2",
        777 => "26.3",
        _ => "",
    }
}

/// Play CB `minecraft:login` 的目标字段集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoginLayout {
    /// 764/765 平铺布局（worldType/worldName 平铺、无 SpawnInfo 结构、无 seaLevel/onlineMode）。
    pub flat_world: bool,
    /// 含 `seed: i64 BE` 与 `isDebug: bool`（766..=777，764/765 平铺另计）。
    pub seed_and_debug: bool,
    /// 含 `seaLevel: VarInt`（768..=779）。
    pub sea_level: bool,
    /// 顶层含 `onlineMode: bool`（776..=779）。
    pub online_mode: bool,
    /// `previousGameType` 为 Optional<GameType>（777..=779）；否则非 Optional u8。
    pub optional_previous_game_type: bool,
}

pub(crate) const fn login_layout_for_protocol(protocol: i32) -> LoginLayout {
    match protocol {
        764..=765 => LoginLayout {
            flat_world: true,
            seed_and_debug: false,
            sea_level: false,
            online_mode: false,
            optional_previous_game_type: false,
        },
        766..=767 => LoginLayout {
            flat_world: false,
            seed_and_debug: true,
            sea_level: false,
            online_mode: false,
            optional_previous_game_type: false,
        },
        768..=775 => LoginLayout {
            flat_world: false,
            seed_and_debug: true,
            sea_level: true,
            online_mode: false,
            optional_previous_game_type: false,
        },
        776 => LoginLayout {
            flat_world: false,
            seed_and_debug: true,
            sea_level: true,
            online_mode: true,
            optional_previous_game_type: false,
        },
        777 => LoginLayout {
            flat_world: false,
            seed_and_debug: true,
            sea_level: true,
            online_mode: true,
            optional_previous_game_type: true,
        },
        // 778/779 与 779 基准同布局，直通。
        _ => LoginLayout {
            flat_world: false,
            seed_and_debug: false,
            sea_level: true,
            online_mode: true,
            optional_previous_game_type: true,
        },
    }
}

macro_rules! static_json {
    ($path:expr) => {{
        static DOC: OnceLock<serde_json::Value> = OnceLock::new();
        DOC.get_or_init(|| {
            serde_json::from_str($path).expect("bundled legacy snapshot JSON must be valid")
        })
    }};
}

/// 按客户端协议取静态嵌入的权威动态注册表快照。
pub fn registries_doc(protocol: i32) -> &'static serde_json::Value {
    match protocol {
        764 => static_json!(include_str!("../../data/764/registries.json")),
        765 => static_json!(include_str!("../../data/765/registries.json")),
        766 => static_json!(include_str!("../../data/766/registries.json")),
        767 => static_json!(include_str!("../../data/767/registries.json")),
        768 => static_json!(include_str!("../../data/768/registries.json")),
        769 => static_json!(include_str!("../../data/769/registries.json")),
        770 => static_json!(include_str!("../../data/770/registries.json")),
        771 => static_json!(include_str!("../../data/771/registries.json")),
        772 => static_json!(include_str!("../../data/772/registries.json")),
        773 => static_json!(include_str!("../../data/773/registries.json")),
        774 => static_json!(include_str!("../../data/774/registries.json")),
        775 => static_json!(include_str!("../../data/775/registries.json")),
        776 => static_json!(include_str!("../../data/776/registries.json")),
        777 => static_json!(include_str!("../../data/777/registries.json")),
        other => panic!("unsupported legacy protocol snapshot: {other}"),
    }
}

/// 按客户端协议取静态嵌入的权威 tags 快照。
pub fn tags_doc(protocol: i32) -> &'static serde_json::Value {
    match protocol {
        764 => static_json!(include_str!("../../data/764/tags.json")),
        765 => static_json!(include_str!("../../data/765/tags.json")),
        766 => static_json!(include_str!("../../data/766/tags.json")),
        767 => static_json!(include_str!("../../data/767/tags.json")),
        768 => static_json!(include_str!("../../data/768/tags.json")),
        769 => static_json!(include_str!("../../data/769/tags.json")),
        770 => static_json!(include_str!("../../data/770/tags.json")),
        771 => static_json!(include_str!("../../data/771/tags.json")),
        772 => static_json!(include_str!("../../data/772/tags.json")),
        773 => static_json!(include_str!("../../data/773/tags.json")),
        774 => static_json!(include_str!("../../data/774/tags.json")),
        775 => static_json!(include_str!("../../data/775/tags.json")),
        776 => static_json!(include_str!("../../data/776/tags.json")),
        777 => static_json!(include_str!("../../data/777/tags.json")),
        other => panic!("unsupported legacy protocol tags: {other}"),
    }
}

fn hex_decode(hex: &str) -> Result<Vec<u8>, TranslateError> {
    if !hex.len().is_multiple_of(2) {
        return Err(TranslateError::FrameDecode(format!("NBT hex 长度为奇数: {}", hex.len())));
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| {
                TranslateError::FrameDecode(format!("NBT hex 非法字节: {e}"))
            })
        })
        .collect()
}

fn write_nbt_string(out: &mut BytesMut, text: &str) -> Result<(), TranslateError> {
    let raw = text.as_bytes();
    let len = u16::try_from(raw.len())
        .map_err(|_| TranslateError::FrameDecode(format!("NBT 字符串过长: {}", raw.len())))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(raw);
    Ok(())
}

/// 按客户端协议参数化的 779 ↔ 目标协议真实投影跳。
///
/// `from_version = protocol`、`to_version = protocol + 1`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolStepLegacy {
    client_protocol: i32,
}

impl ProtocolStepLegacy {
    pub fn new(client_protocol: i32) -> Self {
        assert!(
            LEGACY_PROTOCOLS.contains(&client_protocol),
            "ProtocolStepLegacy 不支持协议 {client_protocol}（需 764..=777 且已落盘权威快照）"
        );
        Self { client_protocol }
    }

    /// 772 兼容构造。
    pub fn for_772() -> Self {
        Self::new(772)
    }

    pub fn client_protocol(&self) -> i32 {
        self.client_protocol
    }

    pub fn pack_version(&self) -> &'static str {
        pack_version_for_protocol(self.client_protocol)
    }

    /// 构造一条默认 53 跳并把 `(protocol, protocol + 1)` 替换为真实本跳。
    pub fn chain(&self) -> TranslationChain {
        let mut chain = TranslationChain::with_default_identity_chain();
        chain.replace_step(
            self.client_protocol,
            self.client_protocol + 1,
            *self,
        );
        chain
    }

    /// 供 `qexed_hand` 注册使用的链构造器：跳过 `(protocol, protocol + 1)` 默认直通跳
    /// 并注册真实本跳，其余 52 跳保持 `IdentityStep`。
    pub fn chain_excluding_for(protocol: i32) -> TranslationChain {
        let step = Self::new(protocol);
        TranslationChain::builder()
            .with_default_identity_chain_excluding(&[(protocol, protocol + 1)])
            .step(step)
            .build()
    }

    /// 用 779 独有槽位承载目标独有 `minecraft:dimension`（779 无该帧）。
    ///
    /// 772 沿用既有 `minecraft:pig_sound_variant` 槽（快照含 dimension 条目）；
    /// 766..=771 / 773..=776 用 `minecraft:block_sound_set`（全段 779 独有）承载空条目帧；
    /// 777 无 `missing_registries`，无需别名。
    pub fn registry_alias_slot(&self) -> Option<&'static str> {
        match self.client_protocol {
            766..=771 | 773..=776 => Some("minecraft:block_sound_set"),
            772 => Some("minecraft:pig_sound_variant"),
            _ => None,
        }
    }

    /// `registry_data` 权威快照投影：无状态、纯函数、按 `registry_id` 确定性映射。
    ///
    /// 目标与 779 共有的注册表 1:1 用目标快照重编码；779 独有帧中由
    /// [`Self::registry_alias_slot`] 指定的一帧映射为 `minecraft:dimension`
    /// （目标快照有条目则用其条目，缺条目则输出空条目帧，不伪造 NBT）；
    /// 其余 779 独有帧 `packet.skip()`。帧顺序无关。
    pub fn project_registry_data(
        &self,
        packet: &mut TranslatedPacket,
        _ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        let registry_id = {
            let mut reader = WireCursor::new(&packet.payload);
            reader.read_string()?
        };
        let doc = registries_doc(self.client_protocol);
        let registries = doc["registries"]
            .as_object()
            .ok_or_else(|| TranslateError::FrameDecode("目标 registries 不是对象".into()))?;

        let (target_id, entries_value): (&str, Option<&serde_json::Value>) =
            if let Some((key, entries)) = registries.get_key_value(&registry_id) {
                (key.as_str(), Some(entries))
            } else if self.registry_alias_slot() == Some(registry_id.as_str()) {
                (REGISTRY_DIMENSION, registries.get(REGISTRY_DIMENSION))
            } else {
                packet.skip();
                return Ok(());
            };
        let list: &[serde_json::Value] = match entries_value {
            Some(value) => value.as_array().ok_or_else(|| {
                TranslateError::FrameDecode(format!(
                    "{} 注册表 {} 条目不是数组",
                    self.client_protocol, registry_id
                ))
            })?,
            None => &[],
        };

        // 779 基准帧的 include_full 对整帧所有条目一致，仅需读首条目的 has_nbt 标志。
        let has_nbt = {
            let mut reader = WireCursor::new(&packet.payload);
            let _ = reader.read_string()?;
            let count = reader.read_varint()?;
            if !(0..=4096).contains(&count) {
                return Err(TranslateError::FrameDecode(format!(
                    "registry_data {registry_id} 条目数非法: {count}"
                )));
            }
            if count == 0 {
                false
            } else {
                let _first_entry_id = reader.read_string()?;
                match reader.read_u8()? {
                    0 => false,
                    1 => true,
                    flag => {
                        return Err(TranslateError::FrameDecode(format!(
                            "registry_data {registry_id} has_nbt 非法: {flag:#04x}"
                        )))
                    }
                }
            }
        };

        let mut out = BytesMut::with_capacity(packet.payload.len());
        write_string(&mut out, target_id);
        write_varint(&mut out, list.len() as i32);
        for item in list {
            let pair = item.as_array().ok_or_else(|| {
                TranslateError::FrameDecode(format!(
                    "{} 注册表 {} 条目不是二元组",
                    self.client_protocol, registry_id
                ))
            })?;
            let entry_id = pair
                .first()
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    TranslateError::FrameDecode(format!(
                        "{} 注册表 {} entry_id 非法",
                        self.client_protocol, registry_id
                    ))
                })?;
            let nbt_hex = pair
                .get(1)
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    TranslateError::FrameDecode(format!(
                        "{} 注册表 {} nbt_hex 非法",
                        self.client_protocol, registry_id
                    ))
                })?;
            write_string(&mut out, entry_id);
            if has_nbt {
                out.extend_from_slice(&[1]);
                out.extend_from_slice(&hex_decode(nbt_hex)?);
            } else {
                out.extend_from_slice(&[0]);
            }
        }
        packet.payload = out;
        Ok(())
    }

    /// 764/765 `registry_data`：单帧匿名 NBT compound（CB ID=5）。
    ///
    /// 线格式（wiki.vg 1.20.2/1.20.3 Registry Data，与客户端
    /// `DynamicRegistriesS2CPacket` 的 `anonymousNbt` 一致）：
    /// 根 `TAG_Compound` 直接以注册表 id 为字段名，每个值 compound 含
    /// `type: TAG_String(registry_id)` 与 `value: TAG_List<TAG_Compound>`，
    /// 每条 entry 含 `name: TAG_String`、`id: TAG_Int`（快照顺序下标）、
    /// `element: TAG_Compound`（快照 `nbt_hex` 全量 NBT）。
    ///
    /// 纯函数、无状态、不依赖帧顺序：接收一帧 779 `registry_data` 权威帧即可
    /// 输出目标协议全部 19 个动态注册表 / 927 条全量 NBT；输入帧仅用于触发投影。
    pub fn project_registry_data_nbt(
        &self,
        packet: &mut TranslatedPacket,
        _ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        let doc = registries_doc(self.client_protocol);
        let registries = doc["registries"]
            .as_object()
            .ok_or_else(|| TranslateError::FrameDecode("目标 registries 不是对象".into()))?;
        let mut out = BytesMut::with_capacity(
            doc["full_nbt_bytes"].as_u64().unwrap_or(0) as usize + 16 * 1024,
        );
        out.extend_from_slice(&[0x0a]); // 根匿名 TAG_Compound
        for (registry_id, entries) in registries {
            let list = entries.as_array().ok_or_else(|| {
                TranslateError::FrameDecode(format!(
                    "{} 注册表 {} 条目不是数组",
                    self.client_protocol, registry_id
                ))
            })?;
            // 注册表 compound 字段：注册表 id → { type, value }
            out.extend_from_slice(&[0x0a]);
            write_nbt_string(&mut out, registry_id)?;
            out.extend_from_slice(&[0x08]); // "type": TAG_String
            write_nbt_string(&mut out, "type")?;
            write_nbt_string(&mut out, registry_id)?;
            out.extend_from_slice(&[0x09]); // "value": TAG_List<TAG_Compound>
            write_nbt_string(&mut out, "value")?;
            out.extend_from_slice(&[0x0a]);
            out.extend_from_slice(&(list.len() as i32).to_be_bytes());
            for (index, item) in list.iter().enumerate() {
                let pair = item.as_array().ok_or_else(|| {
                    TranslateError::FrameDecode(format!(
                        "{} 注册表 {} 条目不是二元组",
                        self.client_protocol, registry_id
                    ))
                })?;
                let entry_id = pair
                    .first()
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| {
                        TranslateError::FrameDecode(format!(
                            "{} 注册表 {} entry_id 非法",
                            self.client_protocol, registry_id
                        ))
                    })?;
                let nbt_hex = pair
                    .get(1)
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| {
                        TranslateError::FrameDecode(format!(
                            "{} 注册表 {} nbt_hex 非法",
                            self.client_protocol, registry_id
                        ))
                    })?;
                let element = hex_decode(nbt_hex)?;
                let element_tag = *element.first().ok_or_else(|| {
                    TranslateError::FrameDecode(format!(
                        "{} 注册表 {} 条目 {} element 为空",
                        self.client_protocol, registry_id, entry_id
                    ))
                })?;
                if element_tag == 0x00 {
                    return Err(TranslateError::FrameDecode(format!(
                        "{} 注册表 {} 条目 {} element 标签非法",
                        self.client_protocol, registry_id, entry_id
                    )));
                }
                // List 中的匿名 compound：TAG_Compound + 空字段名 + 字段 + TAG_End。
                out.extend_from_slice(&[0x0a, 0x00, 0x00]);
                out.extend_from_slice(&[0x08]); // "name": TAG_String
                write_nbt_string(&mut out, "name")?;
                write_nbt_string(&mut out, entry_id)?;
                out.extend_from_slice(&[0x03]); // "id": TAG_Int
                write_nbt_string(&mut out, "id")?;
                out.extend_from_slice(&(index as i32).to_be_bytes());
                out.extend_from_slice(&[element_tag]); // "element": 保留快照原始匿名 NBT 根标签
                write_nbt_string(&mut out, "element")?;
                out.extend_from_slice(&element[1..]);
                out.extend_from_slice(&[0x00]); // 结束 entry compound
            }
            out.extend_from_slice(&[0x00]); // 结束注册表 compound
        }
        out.extend_from_slice(&[0x00]); // 结束根 compound
        packet.payload = out;
        Ok(())
    }

    /// `update_tags` 权威快照投影：整帧替换为目标协议 `tags.json` 的线格式。
    pub fn project_update_tags(
        &self,
        packet: &mut TranslatedPacket,
        _ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        let groups = tags_doc(self.client_protocol)["registries"]
            .as_object()
            .ok_or_else(|| TranslateError::FrameDecode("目标 tags.registries 不是对象".into()))?;
        let mut out = BytesMut::new();
        write_varint(&mut out, groups.len() as i32);
        for (registry, tags) in groups {
            let list = tags.as_array().ok_or_else(|| {
                TranslateError::FrameDecode(format!("tags {registry} 不是数组"))
            })?;
            write_string(&mut out, registry);
            write_varint(&mut out, list.len() as i32);
            for tag in list {
                let pair = tag.as_array().ok_or_else(|| {
                    TranslateError::FrameDecode(format!("tags {registry} 条目不是二元组"))
                })?;
                let name = pair
                    .first()
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| {
                        TranslateError::FrameDecode(format!("tags {registry} 名称非法"))
                    })?;
                let ids = pair.get(1).and_then(serde_json::Value::as_array).ok_or_else(|| {
                    TranslateError::FrameDecode(format!("tags {registry}/{name} IDs 不是数组"))
                })?;
                write_string(&mut out, name);
                write_varint(&mut out, ids.len() as i32);
                for id in ids {
                    let value = id
                        .as_i64()
                        .ok_or_else(|| TranslateError::FrameDecode("tag id 不是整数".into()))?;
                    write_varint(&mut out, value as i32);
                }
            }
        }
        packet.payload = out;
        Ok(())
    }

    fn drop_packet(packet: &mut TranslatedPacket, ctx: &mut TranslationContext) {
        packet.skip();
        ctx.stats.record_dropped();
    }

    /// `select_known_packs`：完整 VarInt/String 解析后改写 core pack 版本串。
    fn rewrite_select_known_packs(
        &self,
        packet: &mut TranslatedPacket,
        from_version: &str,
        to_version: &str,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let count = reader.read_varint()?;
        if !(0..=64).contains(&count) {
            return Err(TranslateError::FrameDecode(format!(
                "select_known_packs 包数量非法: {count}"
            )));
        }
        let mut packs = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let namespace = reader.read_string()?;
            let id = reader.read_string()?;
            let version = reader.read_string()?;
            packs.push((namespace, id, version));
        }
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(packet.payload.len());
        write_varint(&mut out, count);
        for (namespace, id, version) in packs {
            let version = if version == from_version {
                to_version.to_string()
            } else {
                version
            };
            write_string(&mut out, &namespace);
            write_string(&mut out, &id);
            write_string(&mut out, &version);
        }
        packet.payload = out;
        Ok(())
    }

    /// Play `minecraft:login`：按字段语义解析 779 61B 并重编码为目标协议布局。
    ///
    /// 不用固定偏移；目标字段集合由 [`login_layout_for_protocol`] 给出：
    /// 764/765=86B 平铺（worldType/worldName 平铺、无 SpawnInfo/seaLevel/onlineMode）、
    /// 766..=767=68B（seed/isDebug、无 seaLevel/onlineMode）、768..=775=69B（+seaLevel）、
    /// 776=70B（+onlineMode、previousGameType 非 Optional）、
    /// 777=70B（previousGameType Optional），778/779=61B 直通。
    pub fn project_login(&self, packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let layout = login_layout_for_protocol(self.client_protocol);
        if layout.flat_world {
            return self.project_login_flat(packet);
        }
        if !layout.seed_and_debug {
            return Ok(()); // 778/779 直通
        }
        let mut reader = WireCursor::new(&packet.payload);
        let player_id = reader.read_i32()?;
        let hardcore = reader.read_bool()?;
        let levels_count = reader.read_varint()?;
        if !(0..=64).contains(&levels_count) {
            return Err(TranslateError::FrameDecode(format!(
                "login levels 数量非法: {levels_count}"
            )));
        }
        let mut levels = Vec::with_capacity(levels_count as usize);
        for _ in 0..levels_count {
            levels.push(reader.read_string()?);
        }
        let max_players = reader.read_varint()?;
        let chunk_radius = reader.read_varint()?;
        let simulation_distance = reader.read_varint()?;
        let reduced_debug_info = reader.read_bool()?;
        let show_death_screen = reader.read_bool()?;
        let do_limited_crafting = reader.read_bool()?;

        let dimension_type = reader.read_varint()?;
        let dimension = reader.read_string()?;
        let game_type = reader.read_varint()?;
        let previous_game_type = reader.read_varint()?;
        if !layout.optional_previous_game_type && !(0..=255).contains(&previous_game_type) {
            return Err(TranslateError::FrameDecode(format!(
                "login previousGameType 越界: {previous_game_type}"
            )));
        }
        let is_flat = reader.read_bool()?;
        let has_last_death = reader.read_bool()?;
        let last_death = if has_last_death {
            Some((reader.read_string()?, reader.read_i64()?))
        } else {
            None
        };
        let portal_cooldown = reader.read_varint()?;
        let sea_level = reader.read_varint()?;
        let online_mode = reader.read_bool()?;
        let enforces_secure_chat = reader.read_bool()?;
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(packet.payload.len() + 9);
        write_i32(&mut out, player_id);
        write_bool(&mut out, hardcore);
        write_varint(&mut out, levels_count);
        for level in &levels {
            write_string(&mut out, level);
        }
        write_varint(&mut out, max_players);
        write_varint(&mut out, chunk_radius);
        write_varint(&mut out, simulation_distance);
        write_bool(&mut out, reduced_debug_info);
        write_bool(&mut out, show_death_screen);
        write_bool(&mut out, do_limited_crafting);
        write_varint(&mut out, dimension_type);
        write_string(&mut out, &dimension);
        write_i64(&mut out, 0); // 目标独有 seed
        write_varint(&mut out, game_type);
        if layout.optional_previous_game_type {
            write_varint(&mut out, previous_game_type);
        } else {
            out.extend_from_slice(&[previous_game_type as u8]);
        }
        write_bool(&mut out, false); // 目标独有 isDebug
        write_bool(&mut out, is_flat);
        write_bool(&mut out, last_death.is_some());
        if let Some((death_dimension, death_pos)) = last_death {
            write_string(&mut out, &death_dimension);
            write_i64(&mut out, death_pos);
        }
        write_varint(&mut out, portal_cooldown);
        if layout.sea_level {
            write_varint(&mut out, sea_level);
        }
        if layout.online_mode {
            write_bool(&mut out, online_mode);
        }
        write_bool(&mut out, enforces_secure_chat);
        packet.payload = out;
        Ok(())
    }

    /// 764/765 Play `minecraft:login` 平铺 86B 布局（按字段语义解析 779 61B 重建）。
    ///
    /// 无 `dimensionCodec` / `SpawnInfo` / `seaLevel` / `onlineMode` /
    /// `enforcesSecureChat`；`worldType` 与 `worldName` 均取 779 的 `dimension`，
    /// `hashedSeed=0`、`gameMode=u8(779.gameType)`、
    /// `previousGameMode=i8(779.previousGameType 空→0)`、`isDebug=false`。
    fn project_login_flat(&self, packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let player_id = reader.read_i32()?;
        let hardcore = reader.read_bool()?;
        let levels_count = reader.read_varint()?;
        if !(0..=64).contains(&levels_count) {
            return Err(TranslateError::FrameDecode(format!(
                "login levels 数量非法: {levels_count}"
            )));
        }
        let mut levels = Vec::with_capacity(levels_count as usize);
        for _ in 0..levels_count {
            levels.push(reader.read_string()?);
        }
        let max_players = reader.read_varint()?;
        let chunk_radius = reader.read_varint()?;
        let simulation_distance = reader.read_varint()?;
        let reduced_debug_info = reader.read_bool()?;
        let show_death_screen = reader.read_bool()?;
        let do_limited_crafting = reader.read_bool()?;

        let _dimension_type = reader.read_varint()?;
        let dimension = reader.read_string()?;
        let game_type = reader.read_varint()?;
        let previous_game_type = reader.read_varint()?;
        if !(-128..=127).contains(&previous_game_type) {
            return Err(TranslateError::FrameDecode(format!(
                "login previousGameMode 越界: {previous_game_type}"
            )));
        }
        let is_flat = reader.read_bool()?;
        let has_last_death = reader.read_bool()?;
        let last_death = if has_last_death {
            Some((reader.read_string()?, reader.read_i64()?))
        } else {
            None
        };
        let portal_cooldown = reader.read_varint()?;
        let _sea_level = reader.read_varint()?;
        let _online_mode = reader.read_bool()?;
        let _enforces_secure_chat = reader.read_bool()?;
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(packet.payload.len() + 32);
        write_i32(&mut out, player_id);
        write_bool(&mut out, hardcore);
        write_varint(&mut out, levels_count);
        for level in &levels {
            write_string(&mut out, level);
        }
        write_varint(&mut out, max_players);
        write_varint(&mut out, chunk_radius);
        write_varint(&mut out, simulation_distance);
        write_bool(&mut out, reduced_debug_info);
        write_bool(&mut out, show_death_screen);
        write_bool(&mut out, do_limited_crafting);
        write_string(&mut out, &dimension); // worldType
        write_string(&mut out, &dimension); // worldName
        write_i64(&mut out, 0); // hashedSeed
        out.extend_from_slice(&[game_type as u8]); // gameMode: u8
        out.extend_from_slice(&[previous_game_type as i8 as u8]); // previousGameMode: i8
        write_bool(&mut out, false); // isDebug
        write_bool(&mut out, is_flat);
        write_bool(&mut out, last_death.is_some());
        if let Some((death_dimension, death_pos)) = last_death {
            write_string(&mut out, &death_dimension);
            write_i64(&mut out, death_pos);
        }
        write_varint(&mut out, portal_cooldown);
        packet.payload = out;
        Ok(())
    }

    /// 767..=772 `debug_sample_subscription` → 779 `debug_subscription_request`。
    fn rewrite_debug_sample_subscription(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let subscription_type = reader.read_varint()?;
        reader.ensure_consumed()?;
        let mapped = ctx
            .mappings
            .map_chain(772, 779, "debug_subscription", subscription_type)
            .unwrap_or(subscription_type);
        let mut out = BytesMut::with_capacity(2);
        write_varint(&mut out, 1);
        write_varint(&mut out, mapped);
        packet.payload = out;
        packet.name = DEBUG_SUBSCRIPTION_REQUEST_779.to_string();
        Ok(())
    }

    /// Play `minecraft:level_chunk_with_light` / `minecraft:light_update` 光照掩码投影。
    ///
    /// 779 起 `ClientboundLightUpdatePacketData` 的 4 个 `BitSet` 掩码用
    /// `ByteBufCodecs.BIT_SET`（VarInt 字节数 + 小端字节数组）；26.1/26.2（≤776）
    /// 客户端按 `FriendlyByteBuf.readBitSet` → `readLongArray`（VarInt long 数 +
    /// 大端 i64）读取。其余字段（区块数据、heightmaps、blockEntities、光照数组
    /// 列表）在 775..=779 同形，解析校验后原样保留。
    fn project_light_data_masks(
        &self,
        packet: &mut TranslatedPacket,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        match packet.name.as_str() {
            "minecraft:level_chunk_with_light" => {
                let _x = reader.read_i32()?;
                let _z = reader.read_i32()?;
                let heightmaps = reader.read_varint()?;
                if !(0..=64).contains(&heightmaps) {
                    return Err(TranslateError::FrameDecode(format!(
                        "level_chunk_with_light heightmaps 数量非法: {heightmaps}"
                    )));
                }
                for _ in 0..heightmaps {
                    let _kind = reader.read_varint()?;
                    let long_count = reader.read_varint()?;
                    if !(0..=4_096).contains(&long_count) {
                        return Err(TranslateError::FrameDecode(format!(
                            "level_chunk_with_light heightmap 长度非法: {long_count}"
                        )));
                    }
                    reader.read_bytes(long_count as usize * 8)?;
                }
                skip_byte_array(
                    &mut reader,
                    MAX_CHUNK_DATA_LEN,
                    "level_chunk_with_light chunkData",
                )?;
                let block_entities = reader.read_varint()?;
                if !(0..=65_536).contains(&block_entities) {
                    return Err(TranslateError::FrameDecode(format!(
                        "level_chunk_with_light blockEntities 数量非法: {block_entities}"
                    )));
                }
                for _ in 0..block_entities {
                    let _packed_xz = reader.read_u8()?;
                    let _y = reader.read_bytes(2)?;
                    let _kind = reader.read_varint()?;
                    skip_optional_block_entity_nbt(&mut reader)?;
                }
            }
            "minecraft:light_update" => {
                let _chunk_x = reader.read_varint()?;
                let _chunk_z = reader.read_varint()?;
            }
            other => {
                return Err(TranslateError::FrameDecode(format!(
                    "非光照包不应进入掩码投影: {other}"
                )));
            }
        }
        let prefix_len = reader.position();
        let mut out = BytesMut::with_capacity(packet.payload.len());
        out.extend_from_slice(&packet.payload[..prefix_len]);
        for what in ["skyYMask", "blockYMask", "emptySkyYMask", "emptyBlockYMask"] {
            write_light_bit_set_as_long_array(&mut reader, &mut out, what)?;
        }
        let tail_start = reader.position();
        for what in ["skyUpdates", "blockUpdates"] {
            let count = reader.read_varint()?;
            if !(0..=4_096).contains(&count) {
                return Err(TranslateError::FrameDecode(format!(
                    "{what} 数量非法: {count}"
                )));
            }
            for _ in 0..count {
                skip_byte_array(&mut reader, MAX_LIGHT_DATA_LEN, what)?;
            }
        }
        reader.ensure_consumed()?;
        out.extend_from_slice(&packet.payload[tail_start..]);
        packet.payload = out;
        Ok(())
    }

    fn should_drop_clientbound(&self, stage: Stage, name: &str) -> bool {
        match stage {
            Stage::Configuration if DROP_CONFIGURATION_CLIENTBOUND.contains(&name) => true,
            Stage::Play if DROP_PLAY_CLIENTBOUND.contains(&name) => true,
            _ => protocol_id_of_packet(
                self.client_protocol as u32,
                stage,
                Direction::Clientbound,
                name,
            )
            .is_none(),
        }
    }
}

impl ProtocolStep for ProtocolStepLegacy {
    fn from_version(&self) -> i32 {
        self.client_protocol
    }

    fn to_version(&self) -> i32 {
        self.client_protocol + 1
    }

    fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != self.client_protocol || packet.direction != Direction::Clientbound {
            return Ok(());
        }
        let name = packet.name.as_str();
        match (packet.stage, name) {
            (Stage::Configuration, "minecraft:select_known_packs") if self.client_protocol >= 766 => {
                return self.rewrite_select_known_packs(packet, PACK_VERSION_779, self.pack_version());
            }
            (Stage::Configuration, "minecraft:registry_data") if self.client_protocol <= 765 => {
                return self.project_registry_data_nbt(packet, ctx);
            }
            (Stage::Configuration, "minecraft:registry_data") => {
                return self.project_registry_data(packet, ctx);
            }
            (Stage::Configuration, "minecraft:update_tags") => {
                return self.project_update_tags(packet, ctx);
            }
            (Stage::Play, "minecraft:login") => return self.project_login(packet),
            _ => {}
        }
        if self.should_drop_clientbound(packet.stage, name) {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        if packet.stage == Stage::Play {
            if name == "minecraft:light_update" && self.client_protocol <= 776 {
                return self.project_light_data_masks(packet);
            }
            if super::legacy_play::project_play_clientbound(packet, ctx)? {
                return Ok(());
            }
        }
        Ok(())
    }

    fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != self.client_protocol || packet.direction != Direction::Serverbound {
            return Ok(());
        }
        let name = packet.name.as_str();
        match (packet.stage, name) {
            (Stage::Configuration, "minecraft:select_known_packs") if self.client_protocol >= 766 => {
                return self.rewrite_select_known_packs(
                    packet,
                    self.pack_version(),
                    PACK_VERSION_779,
                );
            }
            (Stage::Play, "minecraft:debug_sample_subscription") if self.client_protocol <= 772 => {
                return self.rewrite_debug_sample_subscription(packet, ctx);
            }
            _ => {}
        }
        if DROP_PLAY_SERVERBOUND.contains(&name)
            || protocol_id_of_packet(779, packet.stage, Direction::Serverbound, name).is_none()
        {
            Self::drop_packet(packet, ctx);
        }
        Ok(())
    }
}
