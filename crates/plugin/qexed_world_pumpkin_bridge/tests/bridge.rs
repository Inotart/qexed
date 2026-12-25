//! `qexed_world_pumpkin_bridge` 集成测试：
//! 协议编码、插件切换/回退生命周期，以及（需 `QEXED_PUMPKIN_WORLDGEN_BIN`）
//! 真实 GPL 服务输出与 `qexed_play_world` 的 NBT/协议兼容性。

use std::io::Cursor;

use qexed_kernel::{ChunkSource, EngineMode, PluginId};
use qexed_play_world::{ChunkData, Registry};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::{VanillaWorldPlugin, WorldConfig};
use qexed_world_pumpkin_bridge::{
    BridgeConfig, DEFAULT_DIMENSION, DEFAULT_SEED, MAX_FRAME_BYTES, PROTOCOL_VERSION,
    PumpkinBridgeChunkSource, PumpkinWorldgenBridgePlugin, decode_response,
    encode_generate_request, encode_ping_request, encode_shutdown_request, read_frame, write_frame,
};

fn test_root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_world_pumpkin_bridge_{}_{}",
        name,
        std::process::id()
    ))
}

#[test]
fn protocol_requests_and_responses_match_documented_layout() {
    let ping = encode_ping_request(7);
    assert_eq!(ping, vec![PROTOCOL_VERSION, 7, 0, 0, 0, 1]);

    let shutdown = encode_shutdown_request(8);
    assert_eq!(shutdown, vec![PROTOCOL_VERSION, 8, 0, 0, 0, 3]);

    let generate = encode_generate_request(9, -2, "minecraft:overworld", -3, 16);
    assert_eq!(generate[0], PROTOCOL_VERSION);
    assert_eq!(
        u32::from_le_bytes([generate[1], generate[2], generate[3], generate[4]]),
        9
    );
    assert_eq!(generate[5], 2);
    assert_eq!(i64::from_le_bytes(generate[6..14].try_into().unwrap()), -2);
    let len = usize::from(u16::from_le_bytes([generate[14], generate[15]]));
    assert_eq!(&generate[16..16 + len], b"minecraft:overworld");
    let tail = &generate[16 + len..];
    assert_eq!(i32::from_le_bytes(tail[0..4].try_into().unwrap()), -3);
    assert_eq!(i32::from_le_bytes(tail[4..8].try_into().unwrap()), 16);
    assert_eq!(tail.len(), 8);

    let response = [PROTOCOL_VERSION, 9, 0, 0, 0, 0, b'o', b'k'];
    let decoded = decode_response(&response).expect("decode response");
    assert_eq!(decoded.seq, 9);
    assert!(decoded.is_ok());
    assert_eq!(decoded.body, b"ok");

    let error = [PROTOCOL_VERSION, 1, 0, 0, 0, 1, b'b', b'a', b'd'];
    let decoded = decode_response(&error).expect("decode error response");
    assert!(!decoded.is_ok());
    assert_eq!(decoded.body, b"bad");

    let mut bad_version = response;
    bad_version[0] = 99;
    assert!(decode_response(&bad_version).is_err());
    assert!(decode_response(&[1, 2, 3]).is_err());
}

#[test]
fn frames_round_trip_and_reject_oversized_length() {
    let mut buffer = Vec::new();
    write_frame(&mut buffer, b"hello").expect("write frame");
    write_frame(&mut buffer, b"world").expect("write frame");
    let mut cursor = Cursor::new(buffer);
    assert_eq!(read_frame(&mut cursor).unwrap().unwrap(), b"hello");
    assert_eq!(read_frame(&mut cursor).unwrap().unwrap(), b"world");
    assert!(read_frame(&mut cursor).unwrap().is_none());

    let oversized = ((MAX_FRAME_BYTES as u32) + 1).to_le_bytes();
    let mut cursor = Cursor::new(oversized.to_vec());
    assert!(read_frame(&mut cursor).is_err());
}

#[test]
fn bridge_plugin_switches_engine_and_cleanup_falls_back_to_vanilla() {
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("vanilla manifest");
    loader
        .register_builtin(PumpkinWorldgenBridgePlugin::manifest(), || {
            Box::new(PumpkinWorldgenBridgePlugin::new(BridgeConfig::new(
                test_root("missing_binary").join("qexed-pumpkin-worldgen.exe"),
                DEFAULT_SEED,
                DEFAULT_DIMENSION,
            )))
        })
        .expect("bridge manifest");
    let mut manager = PluginManager::new(test_root("manager"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&test_root("plugins")).clone();
    assert!(
        !report.has_errors(),
        "unexpected failures: {:?}",
        report.failures
    );
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    assert!(report.is_enabled(PumpkinWorldgenBridgePlugin::ID));

    let core = manager.core();
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    // 二进制不存在：调用失败但不影响插件已切换状态，也不会 panic。
    assert!(core.generate_chunk(0, 0).is_err());

    manager
        .host_mut()
        .disable(&PluginId::new(PumpkinWorldgenBridgePlugin::ID))
        .expect("disable bridge plugin");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(core.chunk_fallback_activations(), 1);
    let bytes = core.generate_chunk(0, 0).expect("fallback vanilla chunk");
    assert!(
        !bytes.is_empty(),
        "fallback vanilla chunk must not be empty"
    );

    manager.shutdown();
}

#[test]
fn manifest_is_valid_and_depends_on_vanilla() {
    let manifest = PumpkinWorldgenBridgePlugin::manifest();
    assert_eq!(manifest.id, "qexed.world.pumpkin_bridge");
    assert!(manifest.dependencies.contains_key(VanillaWorldPlugin::ID));
    manifest.validate().expect("valid bridge manifest");
}

#[test]
fn real_binary_chunk_is_compatible_with_play_world_decoder() {
    let Ok(binary) = std::env::var("QEXED_PUMPKIN_WORLDGEN_BIN") else {
        return;
    };
    let dimension = std::env::var("QEXED_PUMPKIN_WORLDGEN_DIMENSION")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_DIMENSION.to_string());
    let source = PumpkinBridgeChunkSource::new(BridgeConfig::new(binary, DEFAULT_SEED, dimension));
    source.ping().expect("ping pumpkin worldgen service");
    let nbt = source
        .generate_chunk(0, 0)
        .expect("generate chunk via pumpkin worldgen service");
    source.shutdown();

    let registry = Registry::get();
    let chunk = ChunkData::from_nbt(&nbt, registry).expect("qexed_play_world decode pumpkin NBT");
    assert_eq!(chunk.x, 0);
    assert_eq!(chunk.z, 0);
    assert!(
        chunk.blocks.iter().any(|&state| state != 0),
        "generated chunk must contain non-air blocks"
    );
    assert!(
        chunk.heightmaps[1].len() == 37
            && chunk.heightmaps[4].len() == 37
            && chunk.heightmaps[5].len() == 37,
        "expected 384-height heightmaps of 37 longs, got {} / {} / {}",
        chunk.heightmaps[1].len(),
        chunk.heightmaps[4].len(),
        chunk.heightmaps[5].len()
    );
    let payload = chunk.level_chunk_with_light_payload();
    assert!(
        payload.len() > 1024,
        "wire chunk payload unexpectedly small"
    );
}

#[test]
fn real_binary_through_plugin_manager_switches_engine_and_falls_back() {
    let Some(config) = BridgeConfig::from_env() else {
        return;
    };
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("vanilla manifest");
    let factory_config = config.clone();
    loader
        .register_builtin(PumpkinWorldgenBridgePlugin::manifest(), move || {
            Box::new(PumpkinWorldgenBridgePlugin::new(factory_config.clone()))
        })
        .expect("bridge manifest");
    let mut manager = PluginManager::new(test_root("real_manager"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&test_root("real_plugins")).clone();
    assert!(
        !report.has_errors(),
        "unexpected failures: {:?}",
        report.failures
    );
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    assert!(report.is_enabled(PumpkinWorldgenBridgePlugin::ID));

    let core = manager.core();
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    let bytes = core
        .generate_chunk(0, 0)
        .expect("generate chunk through bridge plugin");
    let chunk = ChunkData::from_nbt(&bytes, Registry::get()).expect("decode bridged chunk NBT");
    assert!(chunk.blocks.iter().any(|&state| state != 0));

    manager
        .host_mut()
        .disable(&PluginId::new(PumpkinWorldgenBridgePlugin::ID))
        .expect("disable bridge plugin");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(core.chunk_fallback_activations(), 1);
    assert!(
        !core
            .generate_chunk(0, 0)
            .expect("fallback vanilla")
            .is_empty(),
        "fallback vanilla chunk must not be empty"
    );
    manager.shutdown();
}
