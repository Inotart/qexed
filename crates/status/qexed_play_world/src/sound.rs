//! 26.4.1 音效与背景音乐：基于官方 `ClientboundSoundPacket` 的 direct Holder 编码。
//!
//! 放在 `PlayWorldHooks` 层（真实客户端路径），避免影响 `PlayWorld` 核心压测门禁。

use crate::codec::{sound_payload, PACKET_SOUND};
use crate::world::ReplyFrames;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// `SoundSource` 枚举（官方 26.4.1，VarInt）。
pub const SOURCE_MUSIC: i32 = 1;
pub const SOURCE_BLOCK: i32 = 4;
pub const SOURCE_PLAYER: i32 = 7;
pub const SOURCE_AMBIENT: i32 = 8;
pub const SOURCE_UI: i32 = 10;

/// 26.4.1 `JukeboxSongPlayer.play` / `stop` 的 level event 类型：
/// `1010` 的 `data` 为 `jukebox_song` 注册表 ID；`1011` 的 `data` 为 0。
pub const EVENT_JUKEBOX_PLAY: i32 = 1010;
pub const EVENT_JUKEBOX_STOP_PLAY: i32 = 1011;

/// 唱片机播放/停止的 `minecraft:level_event` 帧（非全局事件）。
pub fn jukebox_play_frame(pos: (i32, i32, i32), song_id: i32) -> (&'static str, Vec<u8>) {
    (
        crate::codec::PACKET_LEVEL_EVENT,
        crate::codec::level_event_payload(EVENT_JUKEBOX_PLAY, pos, song_id, false),
    )
}

pub fn jukebox_stop_frame(pos: (i32, i32, i32)) -> (&'static str, Vec<u8>) {
    (
        crate::codec::PACKET_LEVEL_EVENT,
        crate::codec::level_event_payload(EVENT_JUKEBOX_STOP_PLAY, pos, 0, false),
    )
}

/// 主世界背景音乐曲目（原版 26.4.1 `soundevent` 注册表资源名）。
const OVERWORLD_MUSIC: &[&str] = &[
    "minecraft:music.overworld.meadow",
    "minecraft:music.overworld.forest",
    "minecraft:music.overworld.cherry_grove",
    "minecraft:music.overworld.swamp",
    "minecraft:music.overworld.desert",
    "minecraft:music.overworld.taiga",
];

/// 生成一个客户端可播放的音效帧。
pub fn sound_frame(
    name: &str,
    source: i32,
    position: (f64, f64, f64),
    volume: f32,
    pitch: f32,
    seed: i64,
) -> (&'static str, Vec<u8>) {
    (PACKET_SOUND, sound_payload(name, None, source, position, volume, pitch, seed))
}

/// 按入站动作包 ID 映射原版音效（仅真实客户端路径调用）。
pub fn inbound_sound(
    id: i32,
    payload: &[u8],
    position: (f64, f64, f64),
    seed: i64,
) -> Option<(&'static str, Vec<u8>)> {
    let sound = match id {
        // PlayerAction：0=开始挖掘、1=取消、2=完成挖掘、4/5=丢弃物品
        crate::codec::SERVERBOUND_PLAYER_ACTION => {
            let mut idx = 0;
            let action = crate::codec::read_varint(payload, &mut idx).unwrap_or(-1);
            match action {
                0 | 1 => ("minecraft:block.stone.hit", SOURCE_BLOCK, 0.5, 0.9),
                2 => ("minecraft:block.stone.break", SOURCE_BLOCK, 0.8, 1.0),
                4 | 5 => ("minecraft:entity.item.throw", SOURCE_PLAYER, 0.6, 1.0),
                _ => return None,
            }
        }
        // UseItemOn 由 PlayWorld 在交互路径按原版播放对应音效（门/活板门/栅栏门/容器等），
        // 这里禁止无条件补发 stone.place，否则开门/拉杆/开箱会叠播错误石头放置音；
        // 方块放置音由 interact.rs 在放置成功后按方块材质精确发送一次。
        // Attack：攻击实体音效由 PlayWorld 按原版 Player.attack 精确生成
        // （strong/weak/crit/sweep/knockback），此处不再无条件补发 strong 以免重复。
        // ContainerClick：界面点击
        crate::codec::SERVERBOUND_CONTAINER_CLICK => ("minecraft:ui.button.click", SOURCE_UI, 0.5, 1.0),
        _ => return None,
    };
    Some(sound_frame(sound.0, sound.1, position, sound.2, sound.3, seed))
}

/// 方块的放置音效（按方块材质族选择原版 sound event；未覆盖族回退石头）。
pub fn block_place_sound(block_state_name: &str) -> &'static str {
    let base = block_state_name
        .split('[')
        .next()
        .unwrap_or(block_state_name)
        .strip_prefix("minecraft:")
        .unwrap_or(block_state_name);
    let wood_family = [
        "_planks",
        "_log",
        "_wood",
        "_fence",
        "_fence_gate",
        "_sign",
        "_button",
        "_pressure_plate",
        "_chest",
        "_barrel",
        "_lectern",
        "_crafting_table",
        "_bookshelf",
        "_ladder",
        "_note_block",
        "_jukebox",
        "_composter",
        "_beehive",
        "_scaffolding",
    ];
    let is_wood_door = (base.ends_with("_door") || base.ends_with("_trapdoor"))
        && !base.starts_with("iron_")
        && !base.starts_with("copper_")
        && !base.contains("_copper_");
    let wood_prefixes = [
        "oak_",
        "spruce_",
        "birch_",
        "jungle_",
        "acacia_",
        "dark_oak_",
        "mangrove_",
        "cherry_",
        "bamboo_",
        "crimson_",
        "warped_",
        "pale_oak_",
    ];
    let wood_shaped = (base.ends_with("_stairs") || base.ends_with("_slab"))
        && wood_prefixes.iter().any(|prefix| base.starts_with(prefix));
    if wood_family.iter().any(|suffix| base.ends_with(suffix)) || is_wood_door || wood_shaped {
        return "minecraft:block.wood.place";
    }
    if base.contains("glass") || base.ends_with("_pane") {
        "minecraft:block.glass.place"
    } else if base.contains("wool") || base.ends_with("_carpet") || base.ends_with("_bed") {
        "minecraft:block.wool.place"
    } else if base.contains("gravel") {
        "minecraft:block.gravel.place"
    } else if base.contains("sand") && !base.contains("soul_sand") {
        "minecraft:block.sand.place"
    } else if base.contains("grass") || base == "moss_block" || base == "moss_carpet" {
        "minecraft:block.grass.place"
    } else if base == "dirt" || base.ends_with("_dirt") || base == "clay" || base == "soul_soil" {
        "minecraft:block.gravel.place"
    } else if base.contains("snow") {
        "minecraft:block.snow.place"
    } else if base.contains("copper") {
        "minecraft:block.copper.place"
    } else if base.starts_with("iron_") || base == "anvil" || base.ends_with("_anvil") {
        "minecraft:block.metal.place"
    } else if base.starts_with("nether_") {
        "minecraft:block.nether_bricks.place"
    } else if base.ends_with("_stairs") || base.ends_with("_slab") {
        // 木/石楼梯台阶：木族上方已提前匹配；石质统一走石头系。
        "minecraft:block.stone.place"
    } else {
        "minecraft:block.stone.place"
    }
}

/// 背景音乐：每 3600 tick（90 秒 @ 40ms/tick）播放一首主世界曲目。
pub fn tick_bgm(tick: u64, position: (f64, f64, f64), seed: i64) -> Option<(&'static str, Vec<u8>)> {
    if tick == 0 || !tick.is_multiple_of(3600) {
        return None;
    }
    let index = ((tick / 3600) as usize + (seed as usize)) % OVERWORLD_MUSIC.len();
    Some(sound_frame(
        OVERWORLD_MUSIC[index],
        SOURCE_MUSIC,
        position,
        0.6,
        1.0,
        seed,
    ))
}

/// 背景音乐唯一发送闸门：同一玩家在同一 3600-tick 窗口至多放行一帧 BGM。
///
/// `on_tick` 只看 `(tick % 3600)` 本身不带状态；若同一玩家的 tick 驱动出现
/// 双驱动/重入（同一 tick 值执行两次，或两个驱动各自的 tick 计数落在同一窗口），
/// BGM 帧会被追加两份造成客户端叠音。闸门按 uuid 记录最近已发放的窗口序号
/// （`tick / 3600`），同窗口第二次调用直接返回 None，保证每客户端至多一份。
/// BGM 仅经 [`BgmGate`] 直发本玩家，绝不进入广播队列。
#[derive(Default)]
pub struct BgmGate {
    last_window: HashMap<uuid::Uuid, u64>,
}

impl BgmGate {
    /// 玩家进入新 Play 会话时重置（重连后该连接 tick 从 0 重新计数）。
    pub fn reset(&mut self, uuid: &uuid::Uuid) {
        self.last_window.remove(uuid);
    }

    /// 返回本 tick 该玩家应直发的 BGM 帧；同窗口第二次调用返回 None。
    pub fn frame_for(
        &mut self,
        uuid: &uuid::Uuid,
        tick: u64,
        position: (f64, f64, f64),
        seed: i64,
    ) -> Option<(&'static str, Vec<u8>)> {
        if tick == 0 || !tick.is_multiple_of(3600) {
            return None;
        }
        let window = tick / 3600;
        if self.last_window.get(uuid).is_some_and(|&w| w >= window) {
            return None;
        }
        self.last_window.insert(*uuid, window);
        tick_bgm(tick, position, seed)
    }
}

/// 共享 BGM 闸门句柄（`PlayWorldHooks` 各克隆共享同一份状态）。
pub type SharedBgmGate = Arc<Mutex<BgmGate>>;

/// 新建共享闸门。
pub fn shared_bgm_gate() -> SharedBgmGate {
    Arc::new(Mutex::new(BgmGate::default()))
}

/// 将音效帧加入回复列表。
pub fn push_sound(frames: &mut ReplyFrames, frame: (&'static str, Vec<u8>)) {
    frames.push(frame);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::write_varint;

    #[test]
    fn sound_payload_matches_official_direct_holder_layout() {
        let frame = sound_frame("minecraft:block.stone.break", SOURCE_BLOCK, (8.0, 64.0, 8.0), 0.8, 1.0, 42);
        assert_eq!(frame.0, PACKET_SOUND);
        let p = &frame.1;
        let mut idx = 0;
        assert_eq!(crate::codec::read_varint(p, &mut idx), Some(0)); // DIRECT holder
        assert_eq!(
            crate::codec::read_string(p, &mut idx).as_deref(),
            Some("minecraft:block.stone.break")
        );
        assert_eq!(crate::codec::read_u8(p, &mut idx), Some(0)); // fixedRange = None
        assert_eq!(crate::codec::read_varint(p, &mut idx), Some(SOURCE_BLOCK));
        let read_i32 = |idx: &mut usize| {
            let v = i32::from_be_bytes(p[*idx..*idx + 4].try_into().unwrap());
            *idx += 4;
            Some(v)
        };
        assert_eq!(read_i32(&mut idx), Some(64)); // 8.0 * 8
        assert_eq!(read_i32(&mut idx), Some(512)); // 64.0 * 8
        assert_eq!(read_i32(&mut idx), Some(64));
        assert_eq!(p.len(), idx + 4 + 4 + 8);
    }

    #[test]
    fn inbound_action_emits_sound_and_bgm_triggers_periodically() {
        let mut body = Vec::new();
        write_varint(&mut body, 2);
        let sfx = inbound_sound(crate::codec::SERVERBOUND_PLAYER_ACTION, &body, (8.0, 64.0, 8.0), 1)
            .expect("finished digging should play sound");
        assert_eq!(sfx.0, PACKET_SOUND);
        assert!(tick_bgm(0, (8.0, 64.0, 8.0), 1).is_none());
        assert_eq!(
            tick_bgm(3600, (8.0, 64.0, 8.0), 1).map(|f| f.0),
            Some(PACKET_SOUND)
        );
    }
}
