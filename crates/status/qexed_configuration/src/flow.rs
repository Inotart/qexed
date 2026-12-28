//! 779（26.4.1）基准 Configuration 流程。
//!
//! 权威数据来自 `data/779/{registries.json,tags.json}`（由 `tools/extract_registry.py`
//! 从 Mojang `server-26.4.1.jar` 离线抽取，34 项动态注册表 601 条 + 16 组 tags）。
//!
//! 线格式（全部帧按 779 Clientbound 包名查表构造；764..=778 客户端由
//! `qexed_translate` 的 Configuration 阶段钩子按目标表转换，779 直通）：
//! 1. `minecraft:custom_payload`("minecraft:brand", String("qexed"))；
//! 2. `minecraft:update_enabled_features`(["minecraft:vanilla"])；
//! 3. `minecraft:select_known_packs`([minecraft:core/26.4.1])（766..=779；764/765 无此包，跳过）；
//! 4. 宽容循环等待客户端 `select_known_packs`（15s KeepAlive / 30s 无活动 / 60s 总超时；
//!    764/765 无此包，跳过）；
//! 5. `minecraft:registry_data`：764/765 为单帧匿名 NBT compound（ID 5，由转译器按
//!    目标快照投影 19 注册表 / 927 条全量 NBT）；766..=779 为 N × String(id) +
//!    VarInt(count) + count×(String(entry_id) + bool(has_nbt) + [0x0A + 匿名 NBT Compound])；
//!    客户端选中 minecraft:core 时只发 entry_id（bool=false）；
//! 6. `minecraft:update_tags`：VarInt(groups) + group×(String(registry) + VarInt(tags)
//!    + tag×(String(name) + VarInt(ids) + ids×VarInt))；
//! 7. `minecraft:finish_configuration`（空包），宽容循环等待客户端 ack（60s 超时，
//!    跳过 custom_payload("minecraft:mod_list") 等旁路包）。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use bytes::BytesMut;
use qexed_network::{Direction, PacketSink, PacketStream, Stage};
use qexed_packet::codec::string::write_str;
use qexed_packet::error::PacketError;
use qexed_packet::net_types::{GameProfile, VarInt};
use qexed_packet::{PacketCodec as _, PacketReader, PacketWriter};
use qexed_packet_id_table::{packet_name_of_id, protocol_id_of_packet};
use qexed_status::ServerSettings;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::hooks::{ConfigurationHooks, NoopConfigurationHooks};
use crate::{ConfigurationError, kick_player_baseline};

const BASELINE_PROTOCOL: i32 = 779;
const MC_VERSION: &str = "26.4.1";
const SELECT_KNOWN_PACKS_TIMEOUT: Duration = Duration::from_secs(60);
const FINISH_CONFIG_TIMEOUT: Duration = Duration::from_secs(60);
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(15);
const KEEP_ALIVE_ACK_TIMEOUT: Duration = Duration::from_secs(30);

enum FrameRead {
    Packet(i32, Vec<u8>),
    Timeout,
    Eof,
}

fn registries_doc() -> &'static serde_json::Value {
    static DOC: OnceLock<serde_json::Value> = OnceLock::new();
    DOC.get_or_init(|| {
        serde_json::from_str(include_str!("../data/779/registries.json"))
            .expect("bundled 779 registries.json must be valid")
    })
}

fn tags_doc() -> &'static serde_json::Value {
    static DOC: OnceLock<serde_json::Value> = OnceLock::new();
    DOC.get_or_init(|| {
        serde_json::from_str(include_str!("../data/779/tags.json"))
            .expect("bundled 779 tags.json must be valid")
    })
}

/// VarInt 编码；委托 `qexed_packet::codec::var::VarInt`。
fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let _ = VarInt(value).serialize(&mut PacketWriter::new(buf));
}

/// 协议字符串（VarInt 长度 + UTF-8）；委托 `qexed_packet::codec::string::write_str`。
fn write_string(buf: &mut Vec<u8>, text: &str) {
    let mut writer = PacketWriter::new(buf);
    let _ = write_str(&mut writer, text);
}

/// VarInt 解码；委托 `qexed_packet::codec::var::VarInt`。
fn read_varint(payload: &[u8], cursor: &mut usize) -> Result<i32, ConfigurationError> {
    let mut rest = payload
        .get(*cursor..)
        .filter(|rest| !rest.is_empty())
        .ok_or_else(|| ConfigurationError::InvalidData("truncated VarInt".into()))?;
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    match reader.deserialize::<VarInt>() {
        Ok(value) => {
            *cursor += before - rest.len();
            Ok(value.0)
        }
        Err(PacketError::IncompletePacket) => {
            Err(ConfigurationError::InvalidData("truncated VarInt".into()))
        }
        Err(_) => Err(ConfigurationError::InvalidData("VarInt too long".into())),
    }
}

/// 协议字符串解码；委托 `qexed_packet::codec::string::String`。
fn read_string(payload: &[u8], cursor: &mut usize) -> Result<String, ConfigurationError> {
    let mut rest = payload
        .get(*cursor..)
        .ok_or_else(|| ConfigurationError::InvalidData("truncated string".into()))?;
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    match reader.deserialize::<String>() {
        Ok(text) => {
            *cursor += before - rest.len();
            Ok(text)
        }
        Err(PacketError::IncompletePacket) => {
            Err(ConfigurationError::InvalidData("truncated string".into()))
        }
        Err(err) => Err(ConfigurationError::InvalidData(format!(
            "invalid string: {err}"
        ))),
    }
}

fn hex_decode(hex: &str) -> Result<Vec<u8>, ConfigurationError> {
    if !hex.len().is_multiple_of(2) {
        return Err(ConfigurationError::InvalidData("odd hex length".into()));
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .map_err(|e| ConfigurationError::InvalidData(format!("invalid hex: {e}")))
        })
        .collect()
}

fn serverbound_name(id: i32) -> Option<&'static str> {
    packet_name_of_id(
        BASELINE_PROTOCOL as u32,
        Stage::Configuration,
        Direction::Serverbound,
        id,
    )
}

/// 按 779 包名构造完整帧（VarInt(id) + payload），供 `PacketSink::send_raw` 发送。
///
/// 不依赖 `sink.packet_id()`，避免 778 客户端注册 translator 后按 778 查表再被转译器
/// 当成 779 帧二次翻译。
pub(crate) fn frame_of(
    name: &str,
    payload: &[u8],
) -> Result<BytesMut, ConfigurationError> {
    let id = protocol_id_of_packet(
        BASELINE_PROTOCOL as u32,
        Stage::Configuration,
        Direction::Clientbound,
        name,
    )
    .ok_or_else(|| ConfigurationError::InvalidData(format!("missing 779 packet {name}")))?;
    let mut frame = BytesMut::with_capacity(qexed_network::varint_len(id) + payload.len());
    qexed_network::write_varint(id, &mut frame);
    frame.extend_from_slice(payload);
    Ok(frame)
}

async fn send_frame<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    name: &str,
    mut payload: Vec<u8>,
    hooks: &dyn ConfigurationHooks,
) -> Result<(), ConfigurationError> {
    hooks.on_outbound_frame(name, &mut payload);
    sink.send_raw(frame_of(name, &payload)?).await?;
    Ok(())
}

async fn read_frame<R: AsyncRead + Unpin>(
    packets: &mut PacketStream<R>,
    timeout: Duration,
) -> Result<FrameRead, ConfigurationError> {
    match tokio::time::timeout(timeout, packets.read_packet()).await {
        Err(_) => Ok(FrameRead::Timeout),
        Ok(Ok(None)) => Ok(FrameRead::Eof),
        Ok(Err(err)) => Err(err.into()),
        Ok(Ok(Some(frame))) => {
            let (id, header_len) = qexed_network::split_packet_id(&frame).map_err(|_| {
                ConfigurationError::InvalidData("invalid packet id VarInt".into())
            })?;
            Ok(FrameRead::Packet(id, frame[header_len..].to_vec()))
        }
    }
}

fn parse_known_packs(payload: &[u8]) -> Result<Vec<(String, String, String)>, ConfigurationError> {
    let mut cursor = 0_usize;
    let count = read_varint(payload, &mut cursor)?;
    if !(0..=64).contains(&count) {
        return Err(ConfigurationError::InvalidData("invalid known_packs count".into()));
    }
    let mut packs = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let namespace = read_string(payload, &mut cursor)?;
        let id = read_string(payload, &mut cursor)?;
        let version = read_string(payload, &mut cursor)?;
        packs.push((namespace, id, version));
    }
    Ok(packs)
}

fn accepts_core(packs: &[(String, String, String)]) -> bool {
    packs
        .iter()
        .any(|(ns, id, ver)| ns == "minecraft" && id == "core" && ver == MC_VERSION)
}

fn registry_data_payload(
    registry_id: &str,
    entries: &serde_json::Value,
    include_full: bool,
) -> Result<Vec<u8>, ConfigurationError> {
    let list = entries
        .as_array()
        .ok_or_else(|| ConfigurationError::InvalidData(format!("{registry_id}: entries not array")))?;
    let mut out = Vec::new();
    write_string(&mut out, registry_id);
    write_varint(&mut out, list.len() as i32);
    for item in list {
        let pair = item.as_array().ok_or_else(|| {
            ConfigurationError::InvalidData(format!("{registry_id}: entry not pair"))
        })?;
        if pair.len() != 2 {
            return Err(ConfigurationError::InvalidData(format!(
                "{registry_id}: entry pair length {}",
                pair.len()
            )));
        }
        let entry_id = pair[0].as_str().ok_or_else(|| {
            ConfigurationError::InvalidData(format!("{registry_id}: entry_id not string"))
        })?;
        let nbt_hex = pair[1].as_str().ok_or_else(|| {
            ConfigurationError::InvalidData(format!("{registry_id}: nbt_hex not string"))
        })?;
        write_string(&mut out, entry_id);
        if include_full {
            out.push(1);
            out.extend_from_slice(&hex_decode(nbt_hex)?);
        } else {
            out.push(0);
        }
    }
    Ok(out)
}

fn tags_payload() -> Result<Vec<u8>, ConfigurationError> {
    let groups = tags_doc()["registries"]
        .as_object()
        .ok_or_else(|| ConfigurationError::InvalidData("tags.registries not object".into()))?;
    let mut out = Vec::new();
    write_varint(&mut out, groups.len() as i32);
    for (registry, tags) in groups {
        let list = tags.as_array().ok_or_else(|| {
            ConfigurationError::InvalidData(format!("tags {registry}: not array"))
        })?;
        write_string(&mut out, registry);
        write_varint(&mut out, list.len() as i32);
        for tag in list {
            let pair = tag.as_array().ok_or_else(|| {
                ConfigurationError::InvalidData(format!("tags {registry}: tag not pair"))
            })?;
            let name = pair[0].as_str().ok_or_else(|| {
                ConfigurationError::InvalidData(format!("tags {registry}: name not string"))
            })?;
            let ids = pair[1].as_array().ok_or_else(|| {
                ConfigurationError::InvalidData(format!("tags {registry}/{name}: ids not array"))
            })?;
            write_string(&mut out, name);
            write_varint(&mut out, ids.len() as i32);
            for id in ids {
                let value = id
                    .as_i64()
                    .ok_or_else(|| ConfigurationError::InvalidData("tag id not integer".into()))?;
                write_varint(&mut out, value as i32);
            }
        }
    }
    Ok(out)
}

async fn wait_known_packs<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    hooks: &dyn ConfigurationHooks,
) -> Result<bool, ConfigurationError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let deadline = Instant::now() + SELECT_KNOWN_PACKS_TIMEOUT;
    let mut last_activity = Instant::now();
    let mut next_keep_alive = Instant::now() + KEEP_ALIVE_INTERVAL;
    let mut keep_alive_id = 0_i64;

    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(ConfigurationError::Timeout("client select_known_packs"));
        }
        if now.duration_since(last_activity) >= KEEP_ALIVE_ACK_TIMEOUT {
            return Err(ConfigurationError::Timeout("client select_known_packs keepalive"));
        }
        let wait = (deadline - now).min(next_keep_alive.saturating_duration_since(now));
        match read_frame(packets, wait).await? {
            FrameRead::Eof => return Err(ConfigurationError::Closed("client select_known_packs")),
            FrameRead::Timeout => {}
            FrameRead::Packet(id, payload) => {
                last_activity = Instant::now();
                let name = serverbound_name(id);
                if let Some(name) = name {
                    hooks.on_inbound_frame(name, &payload);
                }
                if name == Some("minecraft:select_known_packs") {
                    return Ok(accepts_core(&parse_known_packs(&payload)?));
                }
                // 旁路包（client_information / keep_alive / pong / custom_payload 等）跳过。
            }
        }
        if Instant::now() >= next_keep_alive {
            let mut ka = Vec::with_capacity(8);
            ka.extend_from_slice(&keep_alive_id.to_be_bytes());
            send_frame(sink, "minecraft:keep_alive", ka, hooks).await?;
            sink.flush().await?;
            keep_alive_id = keep_alive_id.wrapping_add(1);
            next_keep_alive = Instant::now() + KEEP_ALIVE_INTERVAL;
        }
    }
}

async fn wait_finish_configuration<R: AsyncRead + Unpin>(
    packets: &mut PacketStream<R>,
    hooks: &dyn ConfigurationHooks,
) -> Result<(), ConfigurationError> {
    // 宽容循环：客户端可能先发 custom_payload("minecraft:mod_list") 等旁路包，跳过直到 ack。
    let deadline = Instant::now() + FINISH_CONFIG_TIMEOUT;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(ConfigurationError::Timeout("client finish_configuration"));
        }
        match read_frame(packets, deadline - now).await? {
            FrameRead::Eof => return Err(ConfigurationError::Closed("client finish_configuration")),
            FrameRead::Timeout => return Err(ConfigurationError::Timeout("client finish_configuration")),
            FrameRead::Packet(id, payload) => {
                let name = serverbound_name(id);
                if let Some(name) = name {
                    hooks.on_inbound_frame(name, &payload);
                }
                if name == Some("minecraft:finish_configuration") {
                    return Ok(());
                }
            }
        }
    }
}

async fn configuration_inner<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    hooks: &dyn ConfigurationHooks,
) -> Result<(), ConfigurationError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    // 1) brand
    let mut brand = Vec::new();
    write_string(&mut brand, "minecraft:brand");
    write_string(&mut brand, hooks.server_brand().as_ref());
    send_frame(sink, "minecraft:custom_payload", brand, hooks).await?;

    // 2) update_enabled_features
    let mut features = Vec::new();
    write_varint(&mut features, 1);
    write_string(&mut features, "minecraft:vanilla");
    send_frame(sink, "minecraft:update_enabled_features", features, hooks).await?;

    // 764/765 有 Configuration 阶段，但无 select_known_packs 包，且 registry_data
    // 为单帧匿名 NBT compound；此时跳过步骤 3/4，步骤 5 发一帧 779 权威触发帧，
    // 由转译器按目标快照无状态投影为完整 NBT compound（ID 5）。
    let protocol = sink.effective_protocol()? as i32;
    let nbt_registry_data = protocol <= 765;

    let include_full = if nbt_registry_data {
        // 3+4) 764/765 无 known_packs 协商，不发送 select_known_packs、不等待回应。
        true
    } else {
        // 3) select_known_packs（服务端声明 minecraft:core/26.4.1）
        let mut known = Vec::new();
        write_varint(&mut known, 1);
        write_string(&mut known, "minecraft");
        write_string(&mut known, "core");
        write_string(&mut known, MC_VERSION);
        send_frame(sink, "minecraft:select_known_packs", known, hooks).await?;
        sink.flush().await?;

        // 4) 客户端 known_packs 协商
        let accepts_core_pack = wait_known_packs(packets, sink, hooks).await?;
        !accepts_core_pack
    };

    // 5) registry_data：764/765 为单帧匿名 NBT compound（由转译器从目标快照投影）；
    //    766..=779 为 N 帧（条数与顺序完全跟随 data/779/registries.json，
    //    按 entry_id 字母序 = 客户端 protocol_id）
    if nbt_registry_data {
        send_frame(sink, "minecraft:registry_data", Vec::new(), hooks).await?;
    } else {
        let registries = registries_doc()["registries"]
            .as_object()
            .ok_or_else(|| ConfigurationError::InvalidData("registries not object".into()))?;
        for (registry_id, entries) in registries {
            let payload = registry_data_payload(registry_id, entries, include_full)?;
            send_frame(sink, "minecraft:registry_data", payload, hooks).await?;
        }
    }

    // 6) update_tags（含强制注入的 damage_type/is_fire）
    send_frame(sink, "minecraft:update_tags", tags_payload()?, hooks).await?;

    // 7) finish_configuration + 等客户端 ack
    send_frame(sink, "minecraft:finish_configuration", Vec::new(), hooks).await?;
    sink.flush().await?;
    wait_finish_configuration(packets, hooks).await
}

/// 779 基准 Configuration 全流程；成功后连接保持、交由上层移交 Play。
///
/// `settings` / `profile` 保留给后续 Play 交接扩展；当前 779 单份注册表流程不依赖它们。
/// 任意错误路径尽力发送 `minecraft:disconnect` 并关闭写侧。
pub async fn handle_configuration<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    profile: &GameProfile,
) -> Result<(), ConfigurationError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    handle_configuration_with_hooks(
        packets,
        sink,
        settings,
        profile,
        &NoopConfigurationHooks,
    )
    .await
}

/// 带插件钩子的 [`handle_configuration`]。
///
/// 钩子可改写服务器品牌、改写/观测 779 权威语义的出站与入站 Configuration 帧；
/// 传入 [`NoopConfigurationHooks`] 时与 [`handle_configuration`] 行为完全一致。
pub async fn handle_configuration_with_hooks<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    settings: &ServerSettings,
    profile: &GameProfile,
    hooks: &dyn ConfigurationHooks,
) -> Result<(), ConfigurationError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let _ = (settings, profile);
    let result = configuration_inner(packets, sink, hooks).await;
    if result.is_err() {
        // 以 779 权威帧发送，避免 778 客户端注册 translator 后先按 778 查 ID 再二次转译。
        let _ = kick_player_baseline(sink, "configuration failed").await;
        let _ = sink.flush().await;
        let _ = sink.shutdown().await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_779_data_has_all_26_4_registries_and_required_tags() {
        let regs = registries_doc()["registries"].as_object().unwrap();
        assert_eq!(regs.len(), 34);
        assert_eq!(registries_doc()["entry_count"].as_i64(), Some(601));
        for required in [
            "minecraft:dimension_type",
            "minecraft:worldgen/biome",
            "minecraft:damage_type",
            "minecraft:chat_type",
            "minecraft:enchantment",
            "minecraft:dialog",
            // 26.4 新增的 6 个动态注册表（v6 28 项清单的差集）
            "minecraft:block_sound_set",
            "minecraft:dispense_behavior",
            "minecraft:decorated_pot_pattern",
            "minecraft:block_transformer",
            "minecraft:sulfur_cube_archetype",
            "minecraft:worldgen/block_state_provider",
        ] {
            assert!(!regs[required].as_array().unwrap().is_empty(), "{required}");
        }
        let dispense = regs["minecraft:dispense_behavior"].as_array().unwrap();
        assert!(dispense.iter().any(|pair| pair[0] == "minecraft:default"));
        assert_eq!(dispense.len(), 27);
        assert_eq!(regs["minecraft:block_sound_set"].as_array().unwrap().len(), 138);

        let tags = tags_doc()["registries"].as_object().unwrap();
        assert_eq!(tags.len(), 16);
        let fire = tags["minecraft:damage_type"].as_array().unwrap();
        assert!(fire
            .iter()
            .any(|t| t[0] == "minecraft:is_fire" && !t[1].as_array().unwrap().is_empty()));
        let sound_tags = tags["minecraft:block_sound_set"].as_array().unwrap();
        assert!(sound_tags.iter().any(|t| t[0] == "minecraft:sounds_wooden"));
    }

    #[test]
    fn known_packs_and_wire_payloads_roundtrip() {
        let mut packs = Vec::new();
        write_varint(&mut packs, 1);
        write_string(&mut packs, "minecraft");
        write_string(&mut packs, "core");
        write_string(&mut packs, MC_VERSION);
        let parsed = parse_known_packs(&packs).unwrap();
        assert_eq!(parsed.len(), 1);
        assert!(accepts_core(&parsed));

        let entries = &registries_doc()["registries"]["minecraft:dimension_type"];
        let payload = registry_data_payload("minecraft:dimension_type", entries, false).unwrap();
        let mut cursor = 0;
        assert_eq!(read_string(&payload, &mut cursor).unwrap(), "minecraft:dimension_type");
        assert_eq!(read_varint(&payload, &mut cursor).unwrap(), 4);
        for _ in 0..4 {
            let _ = read_string(&payload, &mut cursor).unwrap();
            assert_eq!(payload[cursor], 0);
            cursor += 1;
        }
        assert_eq!(cursor, payload.len());

        let full = registry_data_payload("minecraft:dimension_type", entries, true).unwrap();
        assert!(full.len() > payload.len());
        assert!(!tags_payload().unwrap().is_empty());
    }

    #[test]
    fn frame_of_uses_779_configuration_table() {
        let frame = frame_of("minecraft:finish_configuration", &[]).unwrap();
        let (id, header_len) = qexed_network::split_packet_id(&frame).unwrap();
        assert_eq!(
            id,
            protocol_id_of_packet(779, Stage::Configuration, Direction::Clientbound,
                "minecraft:finish_configuration")
                .unwrap()
        );
        assert_eq!(header_len, frame.len());
    }

    #[test]
    fn tags_doc_and_payload_bind_26_4_dialog_tags() {
        use std::collections::HashMap;

        let dialog = tags_doc()["registries"]["minecraft:dialog"]
            .as_array()
            .expect("minecraft:dialog tag group must exist");
        let dialog_ids: HashMap<&str, i32> = registries_doc()["registries"]["minecraft:dialog"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(idx, pair)| (pair[0].as_str().unwrap(), idx as i32))
            .collect();
        assert_eq!(dialog.len(), 2);
        for required in ["minecraft:pause_screen_additions", "minecraft:quick_actions"] {
            let entry = dialog
                .iter()
                .find(|pair| pair[0] == required)
                .unwrap_or_else(|| panic!("missing dialog tag {required}"));
            let ids = entry[1].as_array().unwrap();
            for id in ids {
                let id = id.as_i64().unwrap() as i32;
                assert!((0..dialog_ids.len() as i32).contains(&id), "{required}: id {id} out of range");
            }
        }

        // 校验 update_tags 线格式实际携带这两个 tag（含空 entries 的绑定）。
        let payload = tags_payload().unwrap();
        let mut cursor = 0;
        let groups = read_varint(&payload, &mut cursor).unwrap();
        let mut found = Vec::new();
        for _ in 0..groups {
            let registry = read_string(&payload, &mut cursor).unwrap();
            let tags = read_varint(&payload, &mut cursor).unwrap();
            for _ in 0..tags {
                let name = read_string(&payload, &mut cursor).unwrap();
                let count = read_varint(&payload, &mut cursor).unwrap();
                for _ in 0..count {
                    let _ = read_varint(&payload, &mut cursor).unwrap();
                }
                if registry == "minecraft:dialog" {
                    found.push(name);
                }
            }
        }
        assert_eq!(cursor, payload.len());
        assert!(found.contains(&"minecraft:pause_screen_additions".to_string()));
        assert!(found.contains(&"minecraft:quick_actions".to_string()));
    }
}
