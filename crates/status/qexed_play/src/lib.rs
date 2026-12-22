//! qexed_play：Configuration 完成后的最小 Play 交接入口。
//!
//! 发出 Play 阶段第一包 `minecraft:login`（Join Game），随后保持连接直到客户端断开或超时。
//! 帧按 779 权威协议表构造后经 `PacketSink::send_raw` 发出，778 客户端由注册在
//! `ConnectionState` 上的转译器按 Play 表转换；779 直通。
//!
//! 注意：此处为最小有效负载（不含区块/实体/世界数据），真实原版客户端可离开
//! 配置加载界面，但无法完整进入可游玩世界；完整 Play 世界与 764..777 Play 转译
//! 属于后续阶段工作。

use bytes::BytesMut;
use qexed_network::error::TcpConnectError;
use qexed_network::{Direction, PacketSink, PacketStream, Stage};
use qexed_packet::net_types::GameProfile;
use qexed_packet_id_table::protocol_id_of_packet;
use qexed_status::ServerSettings;
use tokio::io::{AsyncRead, AsyncWrite};

const BASELINE_PROTOCOL: i32 = 779;
const OVERWORLD: &str = "minecraft:overworld";

/// Play 阶段错误。
#[derive(Debug, thiserror::Error)]
pub enum PlayError {
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
    #[error("missing 779 Play packet id for {0}")]
    MissingPacketId(String),
}

fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut value = value as u32;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn write_string(buf: &mut Vec<u8>, text: &str) {
    write_varint(buf, text.len() as i32);
    buf.extend_from_slice(text.as_bytes());
}

/// 构造 779 Play `minecraft:login` 的最小有效负载。
///
/// 字段顺序按 26.4.1.jar `ClientboundLoginPacket.STREAM_CODEC` 与
/// `CommonPlayerSpawnInfo.STREAM_CODEC` 的反编译结果（26.1 md 旧布局中的
/// `hashed_seed` 与 `is_debug` 已移除，尾部新增 `online_mode`）。
/// `online_mode` 固定为 1：26.4.1 客户端按包内 bool 解析该字段，离线服务端填 1 亦合法，
/// 且与真机验证的 61 字节序列一致。
pub fn minimal_login_payload(max_players: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&1_i32.to_be_bytes()); // playerId (INT)
    out.push(0); // hardcore (BOOL)
    write_varint(&mut out, 1); // levels count
    write_string(&mut out, OVERWORLD); // levels[0] = "minecraft:overworld"
    write_varint(&mut out, max_players.min(i32::MAX as u32) as i32); // maxPlayers (VAR_INT)
    write_varint(&mut out, 10); // chunkRadius (VAR_INT)
    write_varint(&mut out, 10); // simulationDistance (VAR_INT)
    out.push(0); // reducedDebugInfo (BOOL)
    out.push(1); // showDeathScreen (BOOL)
    out.push(0); // doLimitedCrafting (BOOL)
    // CommonPlayerSpawnInfo.STREAM_CODEC
    write_varint(&mut out, 0); // dimensionType = 0 (overworld, DimensionType registry ID)
    write_string(&mut out, OVERWORLD); // dimension = "minecraft:overworld"
    out.push(1); // gameType = creative (enum VarInt)
    out.push(0); // previousGameType = 空 (OPTIONAL_VAR_INT 0)
    out.push(0); // isFlat (BOOL)
    out.push(0); // lastDeathLocation = 空 (BOOL 0)
    write_varint(&mut out, 0); // portalCooldown (VAR_INT)
    write_varint(&mut out, 63); // seaLevel (VAR_INT)
    out.push(1); // onlineMode (BOOL)
    out.push(0); // enforcesSecureChat (BOOL)
    out
}

fn frame_of(name: &str, payload: &[u8]) -> Result<BytesMut, PlayError> {
    let id = protocol_id_of_packet(
        BASELINE_PROTOCOL as u32,
        Stage::Play,
        Direction::Clientbound,
        name,
    )
    .ok_or_else(|| PlayError::MissingPacketId(name.to_string()))?;
    let mut frame = BytesMut::with_capacity(qexed_network::varint_len(id) + payload.len());
    qexed_network::write_varint(id, &mut frame);
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// 进入 Play：发出第一包后保持连接，直到客户端断开或 `settings.io_timeout` 空闲超时。
pub async fn handle_play<R, W>(
    packets: &mut PacketStream<R>,
    sink: &mut PacketSink<W>,
    profile: &GameProfile,
    protocol: i32,
    settings: &ServerSettings,
) -> Result<(), PlayError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let _ = (profile, protocol);
    let login = frame_of("minecraft:login", &minimal_login_payload(settings.max_players))?;
    sink.send_raw(login).await?;
    sink.flush().await?;

    loop {
        match tokio::time::timeout(settings.io_timeout, packets.read_packet()).await {
            Err(_) => return Ok(()),
            Ok(Ok(None)) => return Ok(()),
            Ok(Err(_)) => return Ok(()),
            Ok(Ok(Some(_frame))) => {
                // 尚未实现 Play 业务包处理；保持连接直至客户端断开或超时。
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26.4.1 `ClientboundLoginPacket.STREAM_CODEC` 逐字段解码游标。
    struct Cursor<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Cursor<'a> {
        fn new(bytes: &'a [u8]) -> Self {
            Self { bytes, pos: 0 }
        }

        fn take(&mut self, n: usize) -> &'a [u8] {
            let end = self.pos + n;
            assert!(
                end <= self.bytes.len(),
                "truncated at {} (need {} bytes)",
                self.pos,
                n
            );
            let slice = &self.bytes[self.pos..end];
            self.pos = end;
            slice
        }

        fn u8(&mut self) -> u8 {
            self.take(1)[0]
        }

        fn bool(&mut self) -> bool {
            match self.u8() {
                0 => false,
                1 => true,
                b => panic!("invalid bool byte {b:#x} at {}", self.pos - 1),
            }
        }

        fn i32_be(&mut self) -> i32 {
            i32::from_be_bytes(self.take(4).try_into().unwrap())
        }

        fn varint(&mut self) -> i32 {
            let mut value: u32 = 0;
            for i in 0..5 {
                let b = self.u8();
                value |= ((b & 0x7f) as u32) << (i * 7);
                if b & 0x80 == 0 {
                    return value as i32;
                }
            }
            panic!("varint too long");
        }

        fn string(&mut self) -> String {
            let len = self.varint() as usize;
            String::from_utf8(self.take(len).to_vec()).unwrap()
        }

        fn remaining(&self) -> usize {
            self.bytes.len() - self.pos
        }
    }

    /// 诊断报告给出的 26.4.1 真机期望 61 字节（max_players=20）。
    const EXPECTED_26_4_1_LOGIN: &[u8] = &[
        0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61,
        0x66, 0x74, 0x3a, 0x6f, 0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x14, 0x0a,
        0x0a, 0x00, 0x01, 0x00, 0x00, 0x13, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66,
        0x74, 0x3a, 0x6f, 0x76, 0x65, 0x72, 0x77, 0x6f, 0x72, 0x6c, 0x64, 0x01, 0x00, 0x00,
        0x00, 0x00, 0x3f, 0x01, 0x00,
    ];

    #[test]
    fn minimal_login_payload_has_expected_shape() {
        let payload = minimal_login_payload(20);
        assert_eq!(payload.len(), 61, "26.4.1 login payload must be 61 bytes");
        assert_eq!(&payload[..4], &1_i32.to_be_bytes());
        assert_eq!(payload[4], 0);
        assert_eq!(payload[5], 1); // one world name
        assert!(payload
            .windows(OVERWORLD.len())
            .any(|w| w == OVERWORLD.as_bytes()));
        assert_eq!(
            &payload[payload.len() - 8..],
            &[1, 0, 0, 0, 0, 0x3f, 1, 0][..]
        );
        let frame = frame_of("minecraft:login", &payload).unwrap();
        let (id, header_len) = qexed_network::split_packet_id(&frame).unwrap();
        assert_eq!(
            id,
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, "minecraft:login")
                .unwrap()
        );
        assert_eq!(&frame[header_len..], &payload[..]);
    }

    #[test]
    fn minimal_login_payload_matches_26_4_1_stream_codec() {
        let payload = minimal_login_payload(20);
        assert_eq!(payload.len(), 61);
        assert_eq!(&payload[..], EXPECTED_26_4_1_LOGIN);

        let mut cur = Cursor::new(&payload);
        // ClientboundLoginPacket.STREAM_CODEC
        assert_eq!(cur.i32_be(), 1); // 1. playerId (INT)
        assert!(!cur.bool()); // 2. hardcore (BOOL)
        assert_eq!(cur.varint(), 1); // 3. levels count
        assert_eq!(cur.string(), OVERWORLD); // levels[0]
        assert_eq!(cur.varint(), 20); // 4. maxPlayers (VAR_INT)
        assert_eq!(cur.varint(), 10); // 5. chunkRadius (VAR_INT)
        assert_eq!(cur.varint(), 10); // 6. simulationDistance (VAR_INT)
        assert!(!cur.bool()); // 7. reducedDebugInfo (BOOL)
        assert!(cur.bool()); // 8. showDeathScreen (BOOL)
        assert!(!cur.bool()); // 9. doLimitedCrafting (BOOL)
        // 10. CommonPlayerSpawnInfo.STREAM_CODEC
        assert_eq!(cur.varint(), 0); // 10.1 dimensionType (holderRegistry ID)
        assert_eq!(cur.string(), OVERWORLD); // 10.2 dimension
        assert_eq!(cur.varint(), 1); // 10.3 gameType (creative)
        assert_eq!(cur.varint(), 0); // 10.4 previousGameType (OPTIONAL_VAR_INT 空)
        assert!(!cur.bool()); // 10.5 isFlat (BOOL)
        assert!(!cur.bool()); // 10.6 lastDeathLocation (BOOL 0 = 空)
        assert_eq!(cur.varint(), 0); // 10.7 portalCooldown (VAR_INT)
        assert_eq!(cur.varint(), 63); // 10.8 seaLevel (VAR_INT)
        assert!(cur.bool()); // 11. onlineMode (BOOL)
        assert!(!cur.bool()); // 12. enforcesSecureChat (BOOL)
        assert_eq!(
            cur.remaining(),
            0,
            "26.4.1 ClientboundLoginPacket must consume all 61 bytes"
        );
    }
}
