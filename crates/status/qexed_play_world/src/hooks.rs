//! 将 [`PlayWorld`] 接入 [`PlayHooks`]（向后兼容的即时回复钩子）。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::BytesMut;
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use uuid::Uuid;

use crate::codec::{
    keep_alive_payload, player_info_update_payload, read_i64_be, read_string, split_inbound,
    write_string, PACKET_KEEP_ALIVE, PACKET_PLAYER_INFO_UPDATE, SERVERBOUND_KEEP_ALIVE,
};
use crate::world::{PlayWorld, ReplyFrames};

/// 客户端品牌通道（协议 779 `minecraft:brand`）。
pub const MINECRAFT_BRAND_CHANNEL: &str = "minecraft:brand";

/// 入站 `custom_payload` hook 的处理结论。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CustomPayloadOutcome {
    /// 不接管，继续调用后续 hook / 既有白名单与内置处理。
    #[default]
    Continue,
    /// 接管并短路后续 hook 与内置处理，不产生出站帧。
    Handled,
    /// 接管并短路，以同一通道回显给定载荷（调用方负责按通道线格式编码）。
    Reply(Vec<u8>),
    /// 接管并短路，直接返回一组出站帧（可跨通道）。
    Frames(ReplyFrames),
}

/// 入站 `custom_payload` hook 的上下文（含虚拟/真实玩家 UUID 与世界句柄）。
pub struct CustomPayloadContext<'a> {
    pub uuid: &'a Uuid,
    pub channel: &'a str,
    pub data: &'a [u8],
    pub world: &'a PlayWorld,
}

/// 入站 `custom_payload` hook 回调（`Send + Sync`，按确定性顺序调用）。
pub type CustomPayloadHook =
    Arc<dyn Fn(&CustomPayloadContext<'_>) -> CustomPayloadOutcome + Send + Sync>;

/// 编码 `minecraft:brand` 载荷：VarInt 长度前缀 UTF-8 品牌串。
pub fn encode_brand_payload(brand: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(brand.len() + 5);
    write_string(&mut out, brand);
    out
}

/// 解码 `minecraft:brand` 载荷；拒绝长度越界、非法 UTF-8、尾随字节与控制字符。
pub fn decode_brand_payload(data: &[u8]) -> Option<String> {
    let mut pos = 0;
    let brand = read_string(data, &mut pos)?;
    if pos != data.len() || brand.chars().any(char::is_control) || brand.chars().count() > 256 {
        return None;
    }
    Some(brand)
}

/// 779 KeepAlive 往返状态：发出 id 时记录时刻，收到客户端回包后计算 RTT 并回写延迟。
#[derive(Default)]
struct KeepAliveState {
    next_id: AtomicI64,
    pending: Mutex<HashMap<i64, Instant>>,
    last_rtt_ms: AtomicI64,
}

impl KeepAliveState {
    fn begin(&self) -> i64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(id, Instant::now());
            // 防止客户端断开后 pending 无限增长。
            if pending.len() > 32 {
                pending.retain(|_, sent| sent.elapsed() < Duration::from_secs(60));
            }
        }
        id
    }

    fn ack(&self, id: i64) -> Option<i32> {
        let sent = self.pending.lock().ok()?.remove(&id)?;
        let rtt = sent.elapsed().as_millis().min(i32::MAX as u128) as i32;
        self.last_rtt_ms.store(rtt as i64, Ordering::Relaxed);
        Some(rtt)
    }

    pub fn last_rtt_ms(&self) -> i64 {
        self.last_rtt_ms.load(Ordering::Relaxed)
    }
}

/// 经 `qexed_translate` 投影到 779 权威基准、可使用原生 Play 世界的客户端协议。
///
/// - 779（26.4.1）：直通 779 权威层；
/// - 778（26.4）：由 `qexed_hand` 注册默认链，按 779 表收发；
/// - 764..=777（1.20.2..26.3）：`ProtocolStepLegacy` 把客户端帧升级为 779 权威语义、
///   把 779 权威出站帧投影回客户端协议；`PlayWorldHooks` 看到的始终是 779 帧。
pub const TRANSLATED_NATIVE_PROTOCOLS: std::ops::RangeInclusive<i32> = 764..=779;

/// 客户端协议是否经转译链使用 779 原生 Play 世界。
pub fn supports_native_world(protocol: i32) -> bool {
    TRANSLATED_NATIVE_PROTOCOLS.contains(&protocol)
}

/// 779 原生 Play 世界钩子；对经转译链映射到 779 的协议（764..=779）生效，
/// 其余旧协议保持原基线零回归。
#[derive(Clone)]
pub struct PlayWorldHooks {
    world: std::sync::Arc<PlayWorld>,
    keep_alive: Arc<KeepAliveState>,
    /// 上次下发给客户端的移动速度倍率（状态效果变化时增量同步 attributes）。
    last_speed_multiplier: Arc<Mutex<HashMap<uuid::Uuid, f32>>>,
    /// BGM 唯一发送闸门：同一玩家同一 3600-tick 窗口至多直发一帧背景音乐。
    bgm_gate: crate::sound::SharedBgmGate,
}

impl PlayWorldHooks {
    pub fn new(world: std::sync::Arc<PlayWorld>) -> Self {
        Self {
            world,
            keep_alive: Arc::new(KeepAliveState::default()),
            last_speed_multiplier: Arc::new(Mutex::new(HashMap::new())),
            bgm_gate: crate::sound::shared_bgm_gate(),
        }
    }

    pub fn world(&self) -> &Arc<PlayWorld> {
        &self.world
    }

    /// 最近一次 KeepAlive 往返延迟（毫秒）；未收到回包时为 0。
    pub fn last_rtt_ms(&self) -> i64 {
        self.keep_alive.last_rtt_ms()
    }
}

impl PlayHooks for PlayWorldHooks {
    fn on_play_enter(
        &self,
        protocol: i32,
        profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        if supports_native_world(protocol) {
            // 重连/新 Play 会话：重置 BGM 闸门，允许新连接从 tick=0 重新开始周期。
            self.bgm_gate
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .reset(&profile.uuid);
            baseline.extend(self.world.air_sync_frame(&profile.uuid));
            // 26.4.1 (779) 配方书新增 `recipe_book_add` 专属布局；旧协议经转译投影不兼容，仅 779 发送。
            if protocol == 779 {
                baseline.extend(crate::crafting::declare_recipes_frames());
            }
            baseline.extend(
                self.world.spawn_frames_with_properties_for(
                    &profile.uuid,
                    &profile.username,
                    &profile.properties,
                ),
            );
        }
    }

    /// 后台地形线程产出就绪后按 tick 批量下发，避免入服与移动被地形生成阻塞。
    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(40))
    }

    fn on_tick(
        &self,
        protocol: i32,
        tick: u64,
        profile: &GameProfile,
    ) -> ReplyFrames {
        if !supports_native_world(protocol) {
            return Vec::new();
        }
        let mut out = self.world.on_tick_for(&profile.uuid, tick);
        // 背景音乐：每 3600 tick 播放一首原版主世界曲目（Source=MUSIC）。
        let pos = self
            .world
            .session_snapshot(&profile.uuid)
            .map(|s| s.position)
            .unwrap_or((8.5, 64.0, 8.5));
        let seed = profile.uuid.as_u128() as i64;
        // BGM 唯一发送路径：经闸门直发本玩家，绝不广播（同窗口重复驱动被闸门吞掉）。
        if let Some(bgm) = self
            .bgm_gate
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .frame_for(&profile.uuid, tick, pos, seed)
        {
            out.push(bgm);
        }
        // 速度/缓慢药水：变化时才发 update_attributes（26.4 movement_speed=26，基础 0.1）。
        let mult = self.world.movement_speed_multiplier(&profile.uuid);
        let mut last = self
            .last_speed_multiplier
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = last.get(&profile.uuid).copied();
        if prev != Some(mult) {
            last.insert(profile.uuid, mult);
            drop(last);
            out.push((
                crate::codec::PACKET_UPDATE_ATTRIBUTES,
                crate::codec::update_attributes_payload(
                    self.world.player_entity_id(&profile.uuid),
                    &[(26, 0.1 * f64::from(mult))],
                ),
            ));
        }
        // 40ms/tick：进服 5s 后首次 keepalive，之后每 15s 一次，用于存活检测与 ping 测量。
        if tick == 125 || (tick > 125 && (tick - 125).is_multiple_of(375)) {
            let id = self.keep_alive.begin();
            out.push((PACKET_KEEP_ALIVE, keep_alive_payload(id)));
        }
        out
    }

    fn on_serverbound_reply(
        &self,
        protocol: i32,
        profile: &GameProfile,
        frame: &mut BytesMut,
    ) -> ReplyFrames {
        if !supports_native_world(protocol) {
            return Vec::new();
        }
        let mut out = self.world.handle_inbound_for(&profile.uuid, frame);
        if let Some((id, payload)) = split_inbound(frame) {
            if id == SERVERBOUND_KEEP_ALIVE {
                let mut pos = 0;
                if let Some(ack_id) = read_i64_be(payload, &mut pos)
                    && let Some(rtt) = self.keep_alive.ack(ack_id)
                {
                    let mut uuid = [0_u8; 16];
                    uuid.copy_from_slice(profile.uuid.as_bytes());
                    out.push((
                        PACKET_PLAYER_INFO_UPDATE,
                        player_info_update_payload(&uuid, &profile.username, &profile.properties, rtt),
                    ));
                }
            }
            let sound_pos = self
                .world
                .session_snapshot(&profile.uuid)
                .map(|s| s.position)
                .unwrap_or((8.5, 64.0, 8.5));
            if let Some(sfx) = crate::sound::inbound_sound(
                id,
                payload,
                sound_pos,
                profile.uuid.as_u128() as i64,
            ) {
                out.push(sfx);
            }
        }
        out
    }

    fn on_play_exit_profile(&self, protocol: i32, profile: &GameProfile) {
        if supports_native_world(protocol) {
            self.world.on_exit(&profile.uuid);
        }
    }

    fn pending_work(&self) -> bool {
        self.world.pending_count() > 0 || self.world.ready_len() > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::write_varint;

    #[test]
    fn player_info_latency_payload_matches_official_action_order() {
        let uuid = [0x11_u8; 16];
        let payload = crate::codec::player_info_latency_payload(&uuid, "QexedProbe", 42);
        let mut pos = 0;
        assert_eq!(payload[pos], 25); // writeFixedBitSet(8) -> 1 byte
        pos += 1;
        assert_eq!(crate::codec::read_varint(&payload, &mut pos), Some(1));
        assert_eq!(&payload[pos..pos + 16], &uuid);
        pos += 16;
        let name_len = crate::codec::read_varint(&payload, &mut pos).unwrap() as usize;
        assert_eq!(&payload[pos..pos + name_len], b"QexedProbe");
        pos += name_len;
        assert_eq!(crate::codec::read_varint(&payload, &mut pos), Some(0));
        assert_eq!(payload[pos], 1);
        pos += 1;
        assert_eq!(crate::codec::read_varint(&payload, &mut pos), Some(42));
    }

    #[test]
    fn translated_protocols_use_native_world() {
        for protocol in [764, 772, 777, 778, 779] {
            assert!(supports_native_world(protocol), "{protocol}");
        }
        for protocol in [4, 47, 340, 763, 780] {
            assert!(!supports_native_world(protocol), "{protocol}");
        }
        assert_eq!(*TRANSLATED_NATIVE_PROTOCOLS.start(), 764);
        assert_eq!(*TRANSLATED_NATIVE_PROTOCOLS.end(), 779);
    }

    #[test]
    fn keep_alive_state_tracks_roundtrip() {
        let state = KeepAliveState::default();
        let id = state.begin();
        assert_eq!(state.last_rtt_ms(), 0);
        assert_eq!(state.ack(id), Some(0));
        assert_eq!(state.ack(id), None);

        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_KEEP_ALIVE);
        frame.extend_from_slice(&keep_alive_payload(id));
        let binding = BytesMut::from(frame.as_slice());
        let (got_id, payload) = split_inbound(&binding).unwrap();
        assert_eq!(got_id, SERVERBOUND_KEEP_ALIVE);
        assert_eq!(read_i64_be(payload, &mut 0), Some(id));
    }
}
