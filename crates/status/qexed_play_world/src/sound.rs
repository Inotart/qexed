//! 26.4.1 音效与背景音乐：基于官方 `ClientboundSoundPacket` 的 direct Holder 编码。
//!
//! 放在 `PlayWorldHooks` 层（真实客户端路径），避免影响 `PlayWorld` 核心压测门禁。

use crate::codec::{sound_payload, PACKET_SOUND};
use crate::world::ReplyFrames;

/// `SoundSource` 枚举（官方 26.4.1，VarInt）。
pub const SOURCE_MUSIC: i32 = 1;
pub const SOURCE_BLOCK: i32 = 4;
pub const SOURCE_PLAYER: i32 = 7;
pub const SOURCE_AMBIENT: i32 = 8;
pub const SOURCE_UI: i32 = 10;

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
        // UseItemOn：放置/交互
        crate::codec::SERVERBOUND_USE_ITEM_ON => ("minecraft:block.stone.place", SOURCE_BLOCK, 0.7, 1.0),
        // Attack：攻击实体
        crate::codec::SERVERBOUND_ATTACK => ("minecraft:entity.player.attack.strong", SOURCE_PLAYER, 0.8, 1.0),
        // ContainerClick：界面点击
        crate::codec::SERVERBOUND_CONTAINER_CLICK => ("minecraft:ui.button.click", SOURCE_UI, 0.5, 1.0),
        _ => return None,
    };
    Some(sound_frame(sound.0, sound.1, position, sound.2, sound.3, seed))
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
