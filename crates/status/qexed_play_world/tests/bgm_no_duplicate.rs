//! BGM 双重播放回归测试：每个客户端在同一 3600-tick 窗口至多收到一帧
//! `music.overworld.*`（唯一发送路径 = `hooks.on_tick` 经 `BgmGate` 直发，绝不广播）。

use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::codec::{read_string, read_varint, PACKET_SOUND};
use qexed_play_world::sound::SOURCE_MUSIC;
use qexed_play_world::{PlayWorld, PlayWorldHooks};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;

fn test_root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("qexed_bgm_no_dup_{}_{}", name, std::process::id()))
}

fn manager_with_vanilla(name: &str) -> PluginManager {
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(test_root(name));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&test_root("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    manager
}

fn profile_of(seed: u8) -> GameProfile {
    GameProfile {
        uuid: uuid::Uuid::from_bytes([seed; 16]),
        username: format!("bgm{seed}"),
        properties: Vec::new(),
    }
}

/// 解码 779 `ClientboundSoundPacket`（DIRECT holder），
/// 返回 `(sound_event 名, source, volume, pitch)`。
fn decode_sound(payload: &[u8]) -> (String, i32, f32, f32) {
    let mut idx = 0;
    assert_eq!(read_varint(payload, &mut idx), Some(0), "DIRECT holder");
    let name = read_string(payload, &mut idx).expect("sound event name");
    let _fixed_range = payload[idx];
    idx += 1;
    let source = read_varint(payload, &mut idx).expect("source");
    idx += 12; // 三个 i32 定点坐标（x*8, y*8, z*8）
    let fixed: [u8; 4] = payload[idx..idx + 4].try_into().expect("volume");
    let volume = f32::from_bits(u32::from_be_bytes(fixed));
    idx += 4;
    let pd: [u8; 4] = payload[idx..idx + 4].try_into().expect("pitch");
    let pitch = f32::from_bits(u32::from_be_bytes(pd));
    (name, source, volume, pitch)
}

/// 统计一批帧里的 BGM 帧数量并校验其字段语义。
fn count_bgm_and_check(frames: &[(&'static str, Vec<u8>)], seed: i64) -> usize {
    let mut count = 0;
    for (name, payload) in frames {
        if *name != PACKET_SOUND {
            continue;
        }
        let (sound, source, volume, pitch) = decode_sound(payload);
        if !sound.starts_with("minecraft:music.overworld.") {
            continue;
        }
        count += 1;
        assert_eq!(source, SOURCE_MUSIC, "BGM source must be MUSIC: {sound}");
        assert_eq!(volume, 0.6, "BGM volume must stay vanilla 0.6: {sound}");
        assert_eq!(pitch, 1.0, "BGM pitch must stay vanilla 1.0: {sound}");
        // seed 语义：UUID 低 128 位截断值原样下发
        let got = i64::from_be_bytes(payload[payload.len() - 8..].try_into().unwrap());
        assert_eq!(got, seed, "BGM seed must match uuid-derived seed: {sound}");
    }
    count
}

#[test]
fn two_players_same_tick_each_receive_exactly_one_bgm() {
    let manager = manager_with_vanilla("two_players");
    let world = PlayWorld::with_spawn_radius(manager.core(), 0);
    let hooks = PlayWorldHooks::new(world.clone());
    let (a, b) = (profile_of(0x11), profile_of(0x22));

    for profile in [&a, &b] {
        let mut baseline = Vec::new();
        hooks.on_play_enter(779, profile, &mut baseline);
    }

    // 两个虚拟玩家同 tick（3600 倍数）各自触发：每客户端恰好 1 帧 BGM。
    let frames_a = hooks.on_tick(779, 3600, &a);
    let frames_b = hooks.on_tick(779, 3600, &b);
    assert_eq!(count_bgm_and_check(&frames_a, a.uuid.as_u128() as i64), 1);
    assert_eq!(count_bgm_and_check(&frames_b, b.uuid.as_u128() as i64), 1);
}

#[test]
fn duplicate_on_tick_same_window_emits_single_bgm() {
    let manager = manager_with_vanilla("dup_window");
    let world = PlayWorld::with_spawn_radius(manager.core(), 0);
    let hooks = PlayWorldHooks::new(world.clone());
    let profile = profile_of(0x33);
    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &profile, &mut baseline);

    // 同一 tick 值被驱动两次（双 tick 驱动/重入）：第二次必须被闸门吞掉。
    let first = hooks.on_tick(779, 3600, &profile);
    assert_eq!(count_bgm_and_check(&first, profile.uuid.as_u128() as i64), 1);
    let second = hooks.on_tick(779, 3600, &profile);
    assert_eq!(
        count_bgm_and_check(&second, profile.uuid.as_u128() as i64),
        0,
        "same window must never emit a second BGM frame"
    );
}

#[test]
fn continuous_ticks_emit_one_bgm_per_3600_without_duplicates() {
    let manager = manager_with_vanilla("continuous");
    let world = PlayWorld::with_spawn_radius(manager.core(), 0);
    let hooks = PlayWorldHooks::new(world.clone());
    let profile = profile_of(0x44);
    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &profile, &mut baseline);

    // 驱动两个完整周期（3600、7200），中间 tick 全部扫过：恰好 2 帧、无相邻重复。
    let mut total_bgm = 0;
    for tick in 1..=7500_u64 {
        let frames = hooks.on_tick(779, tick, &profile);
        total_bgm += count_bgm_and_check(&frames, profile.uuid.as_u128() as i64);
    }
    assert_eq!(total_bgm, 2, "exactly one BGM per 3600-tick window, none between");
}

#[test]
fn reconnect_resets_bgm_gate() {
    let manager = manager_with_vanilla("reconnect");
    let world = PlayWorld::with_spawn_radius(manager.core(), 0);
    let hooks = PlayWorldHooks::new(world.clone());
    let profile = profile_of(0x55);
    let seed = profile.uuid.as_u128() as i64;

    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &profile, &mut baseline);
    let first = hooks.on_tick(779, 3600, &profile);
    assert_eq!(count_bgm_and_check(&first, seed), 1);

    // 重连：on_play_enter 重置闸门，新连接 tick=0 起步，3600 处应再次放行。
    let mut baseline = Vec::new();
    hooks.on_play_enter(779, &profile, &mut baseline);
    let again = hooks.on_tick(779, 3600, &profile);
    assert_eq!(
        count_bgm_and_check(&again, seed),
        1,
        "fresh play session restarts the BGM cycle"
    );
}
