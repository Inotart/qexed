//! `VanillaWorldPlugin` 集成测试：经 `PluginManager` 加载、默认原版地形、引擎替换/回退与钩子。

use std::sync::Arc;

use qexed_kernel::{
    ChunkSource, EngineMode, KernelError, Plugin, PluginContext, PluginManifest, PluginId,
};
use qexed_nbt::to_vec_canonical;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_sdk_core::CoreSdk;
use qexed_world::chunk::Chunk;
use qexed_world::chunk::nbt::{
    chunk_to_nbt, decode_chunk_biomes, decode_chunk_blocks, decode_chunk_heightmaps,
};
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::error::WorldResult;
use qexed_world::{ChunkGenerationHook, World};
use qexed_world_plugin::{DEFAULT_DIMENSION, DEFAULT_PRESET, DEFAULT_SEED, VanillaChunkSource, VanillaWorldPlugin, WorldConfig};

fn test_root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_world_plugin_{}_{}",
        name,
        std::process::id()
    ))
}

fn default_manager() -> PluginManager {
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(test_root("manager"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&test_root("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    manager
}

fn tag_int(tag: &qexed_nbt::Tag, key: &str) -> i32 {
    match tag {
        qexed_nbt::Tag::Compound(map) => match map.get(key) {
            Some(qexed_nbt::Tag::Int(value)) => *value,
            other => panic!("{key} is not Int: {other:?}"),
        },
        other => panic!("root is not Compound: {other:?}"),
    }
}

fn tag_string(tag: &qexed_nbt::Tag, key: &str) -> String {
    match tag {
        qexed_nbt::Tag::Compound(map) => match map.get(key) {
            Some(qexed_nbt::Tag::String(value)) => value.to_string(),
            other => panic!("{key} is not String: {other:?}"),
        },
        other => panic!("root is not Compound: {other:?}"),
    }
}

fn direct_vanilla_nbt() -> Vec<u8> {
    direct_vanilla_nbt_in(DEFAULT_DIMENSION)
}

fn direct_vanilla_nbt_in(dimension: &str) -> Vec<u8> {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
    let mut world = World::new(&data, &parsed, DEFAULT_SEED, DEFAULT_PRESET, dimension)
        .expect("world");
    let chunk = world.generate_chunk(0, 0).expect("chunk");
    to_vec_canonical("", &chunk_to_nbt(&data, &chunk)).expect("nbt bytes")
}

/// 完整装饰管线基准（`World::generate_chunks`，5×5 邻域特征装饰），
/// 对应 `VanillaChunkSource::generate_chunk_in` / `generate_chunks_in`。
fn direct_vanilla_decorated_nbt_in(dimension: &str) -> Vec<u8> {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("density functions");
    let mut world = World::new(&data, &parsed, DEFAULT_SEED, DEFAULT_PRESET, dimension)
        .expect("world");
    let chunks = world.generate_chunks(&[(0, 0)]).expect("decorated chunks");
    assert_eq!(chunks.len(), 1);
    to_vec_canonical("", &chunk_to_nbt(&data, &chunks[0])).expect("nbt bytes")
}

#[test]
fn default_vanilla_world_plugin_provides_chunk_source_and_vanilla_terrain() {
    let mut manager = default_manager();
    let core = manager.core();

    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    let registered: Arc<dyn ChunkSource> = manager
        .shared()
        .services()
        .require::<dyn ChunkSource>()
        .expect("ChunkSource service");
    let bytes = core.generate_chunk(0, 0).expect("vanilla chunk");
    assert_eq!(bytes, registered.generate_chunk(0, 0).expect("service chunk"));
    assert_eq!(bytes, direct_vanilla_nbt(), "default engine must be exact vanilla terrain");

    let nbt = VanillaChunkSource::decode_chunk_nbt(&bytes).expect("decode NBT");
    assert_eq!(tag_int(&nbt, "DataVersion"), 5141);
    assert_eq!(tag_int(&nbt, "xPos"), 0);
    assert_eq!(tag_int(&nbt, "zPos"), 0);
    assert_eq!(tag_string(&nbt, "status"), "minecraft:full");

    // 生成的地形不是全空气。
    let data = VanillaData::bundled().expect("bundled data");
    let blocks = decode_chunk_blocks(&data, &nbt, -64, 384).expect("decode blocks");
    assert!(blocks.iter().any(|&state| state != 0), "terrain must contain non-air blocks");

    manager.shutdown();
    assert!(core.generate_chunk(0, 0).is_err(), "cleanup must restore NoopChunkSource");
}

struct FakeChunkSource;

impl ChunkSource for FakeChunkSource {
    fn generate_chunk(&self, _x: i32, _z: i32) -> Result<Vec<u8>, String> {
        Ok(b"optimized-chunk".to_vec())
    }
}

struct FakeChunkPlugin;

impl Plugin for FakeChunkPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let id = ctx.id().clone();
        let core = ctx.require::<CoreSdk>()?;
        core.switch_chunk(&id, Arc::new(FakeChunkSource), EngineMode::Optimized);
        let cleanup_id = id;
        let cleanup_core = core;
        ctx.on_cleanup(move || {
            cleanup_core.remove_plugin(&cleanup_id);
        });
        Ok(())
    }
}

fn fake_manifest() -> PluginManifest {
    PluginManifest::parse_toml(
        r#"
id = "acme.fast_chunk"
version = "0.1.0"
api = "0.1"
runtime = "static"

[dependencies]
"qexed.world.vanilla" = "^0.1"
"#,
    )
    .expect("valid fake manifest")
}

#[test]
fn chunk_engine_switch_and_remove_plugin_falls_back_to_vanilla() {
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("valid manifest");
    loader
        .register_builtin(fake_manifest(), || Box::new(FakeChunkPlugin))
        .expect("valid manifest");
    let mut manager = PluginManager::new(test_root("switch"));
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&test_root("plugins_switch")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    assert!(report.is_enabled("acme.fast_chunk"));

    let core = manager.core();
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    assert_eq!(core.generate_chunk(0, 0).unwrap(), b"optimized-chunk");
    assert_eq!(core.chunk_fallback().generate_chunk(0, 0).unwrap(), direct_vanilla_nbt());

    // 禁用替换插件后自动回退到原版地形。
    manager
        .host_mut()
        .disable(&PluginId::new("acme.fast_chunk"))
        .expect("disable optimizer");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(core.chunk_fallback_activations(), 1);
    assert_eq!(core.generate_chunk(0, 0).unwrap(), direct_vanilla_nbt());

    manager.shutdown();
}

#[test]
fn vanilla_chunk_source_generates_all_three_vanilla_dimensions() {
    let source = VanillaChunkSource::new(WorldConfig::default());
    let worlds = source.worlds();
    let dimensions: Vec<&str> = worlds.iter().map(|world| world.dimension.as_str()).collect();
    assert_eq!(
        dimensions,
        ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"]
    );
    assert_eq!(
        (worlds[0].min_y, worlds[0].height, worlds[0].sea_level),
        (-64, 384, 63)
    );
    assert_eq!(
        (worlds[1].min_y, worlds[1].height, worlds[1].sea_level),
        (0, 256, 32)
    );
    assert_eq!(
        (worlds[2].min_y, worlds[2].height, worlds[2].sea_level),
        (0, 256, 0)
    );
    assert!(source.supports_dimension("the_nether"));
    assert!(source.supports_dimension("minecraft:the_end"));
    assert!(source.supports_dimension("acme:arena"));
    assert!(source.supports_dimension("qexed:xiangqi_lobby"));
    assert!(!source.supports_dimension("invalid"));

    // 旧接口 generate_chunk 仍使用配置的默认维度（主世界）。
    assert_eq!(
        source.generate_chunk(0, 0).expect("default dimension chunk"),
        direct_vanilla_nbt_in("minecraft:overworld")
    );

    // 下界 / 末地：按请求维度生成，短名规范化，且与完整装饰管线的 World 生成逐字节一致。
    for (requested, canonical, min_y, height) in [
        ("the_nether", "minecraft:the_nether", 0i32, 256i32),
        ("minecraft:the_end", "minecraft:the_end", 0, 256),
    ] {
        let bytes = source
            .generate_chunk_in(requested, 0, 0)
            .expect("dimension chunk");
        assert_eq!(bytes, direct_vanilla_decorated_nbt_in(canonical));
        let nbt = VanillaChunkSource::decode_chunk_nbt(&bytes).expect("decode NBT");
        assert_eq!(tag_int(&nbt, "DataVersion"), 5141);
        assert_eq!(tag_int(&nbt, "xPos"), 0);
        assert_eq!(tag_int(&nbt, "zPos"), 0);
        assert_eq!(tag_string(&nbt, "status"), "minecraft:full");
        let data = source.vanilla_data().expect("vanilla data");
        let blocks = decode_chunk_blocks(data, &nbt, min_y, height).expect("decode blocks");
        assert!(
            blocks.iter().any(|&state| state != 0),
            "{canonical} must contain non-air blocks"
        );
    }

    // 批量生成同样按维度路由，且与完整装饰管线逐字节一致。
    let batch = source
        .generate_chunks_in("minecraft:the_nether", &[(0, 0)])
        .expect("batch nether chunks");
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0], direct_vanilla_decorated_nbt_in("minecraft:the_nether"));
    let batch_nbt = VanillaChunkSource::decode_chunk_nbt(&batch[0]).expect("decode batch NBT");
    assert_eq!(tag_int(&batch_nbt, "DataVersion"), 5141);
    assert_eq!(tag_string(&batch_nbt, "status"), "minecraft:full");

    // 自定义维度（未在原版数据包注册）生成纯空气 void 区块 NBT，而非 Overworld 地形；
    // 26.4.1 合法 NBT，且按请求维度键隔离缓存（不构造 `World` 实例）。
    let overworld = source
        .generate_chunk_in("minecraft:overworld", 0, 0)
        .expect("overworld chunk");
    assert_eq!(
        overworld,
        direct_vanilla_decorated_nbt_in("minecraft:overworld")
    );
    let data = source.vanilla_data().expect("vanilla data");
    for (dimension, cx, cz) in [("acme:arena", 0, 0), ("qexed:xiangqi_lobby", 1, -2)] {
        let bytes = source
            .generate_chunk_in(dimension, cx, cz)
            .expect("custom void chunk");
        assert_ne!(bytes, overworld, "{dimension} must not fall back to overworld terrain");
        let nbt = VanillaChunkSource::decode_chunk_nbt(&bytes).expect("decode void NBT");
        assert_eq!(tag_int(&nbt, "DataVersion"), 5141);
        assert_eq!(tag_int(&nbt, "xPos"), cx);
        assert_eq!(tag_int(&nbt, "zPos"), cz);
        assert_eq!(tag_string(&nbt, "status"), "minecraft:full");
        let blocks = decode_chunk_blocks(data, &nbt, -64, 384).expect("decode void blocks");
        assert!(
            blocks.iter().all(|&state| state == 0),
            "{dimension} sections must be all air"
        );
        let biomes = decode_chunk_biomes(&nbt, -64, 384).expect("decode void biomes");
        assert!(
            biomes.iter().all(|name| name == "minecraft:plains"),
            "{dimension} biomes must be plains"
        );
        let heightmaps = decode_chunk_heightmaps(&nbt, 384).expect("decode void heightmaps");
        for (name, values) in heightmaps {
            assert!(
                values.iter().all(|&v| v == 0),
                "{dimension} heightmap {name} must be all zero"
            );
        }
    }
    // 批量生成自定义维度同样返回 void 区块，顺序与请求一致。
    let batch = source
        .generate_chunks_in("acme:arena", &[(2, 3), (4, 5)])
        .expect("batch void chunks");
    assert_eq!(batch.len(), 2);
    for (bytes, (cx, cz)) in batch.iter().zip([(2, 3), (4, 5)]) {
        let nbt = VanillaChunkSource::decode_chunk_nbt(bytes).expect("decode batch void NBT");
        assert_eq!(tag_int(&nbt, "xPos"), cx);
        assert_eq!(tag_int(&nbt, "zPos"), cz);
        let blocks = decode_chunk_blocks(data, &nbt, -64, 384).expect("decode batch void blocks");
        assert!(blocks.iter().all(|&state| state == 0));
    }
    // 非法短名仍报错，不得生成 void 区块。
    assert!(source.generate_chunk_in("invalid", 0, 0).is_err());
    let cached = source.cached_dimensions();
    assert!(cached.contains(&"minecraft:overworld".to_string()));
    assert!(cached.contains(&"acme:arena".to_string()));
    assert!(cached.contains(&"qexed:xiangqi_lobby".to_string()));
    let _ = source.generate_chunk_in("acme:arena", 1, 0).expect("cached custom dimension");
    assert_eq!(source.cached_dimensions(), cached);
}

struct EditHook;

impl ChunkGenerationHook for EditHook {
    fn on_chunk_generated(
        &self,
        _chunk_x: i32,
        _chunk_z: i32,
        chunk: &mut Chunk,
    ) -> WorldResult<()> {
        chunk.set_block(0, 64, 0, 42);
        Ok(())
    }
}

#[test]
fn chunk_generation_hook_edits_vanilla_terrain_and_clear_restores() {
    let plugin = VanillaWorldPlugin::with_config(WorldConfig::default());
    let source = plugin.source();
    let baseline = source.generate_chunk(0, 0).expect("baseline chunk");
    let data = source.vanilla_data().expect("vanilla data");

    source.set_hook(Arc::new(EditHook));
    let hooked = source.generate_chunk(0, 0).expect("hooked chunk");
    assert_ne!(hooked, baseline);
    let hooked_nbt = VanillaChunkSource::decode_chunk_nbt(&hooked).expect("decode hooked");
    let hooked_blocks = decode_chunk_blocks(data, &hooked_nbt, -64, 384).expect("decode blocks");
    assert_eq!(hooked_blocks[(64 + 64) * 256], 42);

    source.clear_hook();
    assert_eq!(source.generate_chunk(0, 0).expect("restored chunk"), baseline);
}

/// 最小核心 WASM 模块：把当前维度 id 经宿主导入写回区块输出，
/// 用于验证内核态 WASM 插件的引擎切换、维度传递与清理回退。
fn dimension_echo_wasm_module() -> Vec<u8> {
    fn uleb(mut value: usize, out: &mut Vec<u8>) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }
    fn section(id: u8, body: &[u8], out: &mut Vec<u8>) {
        out.push(id);
        uleb(body.len(), out);
        out.extend_from_slice(body);
    }
    fn name(text: &str, out: &mut Vec<u8>) {
        uleb(text.len(), out);
        out.extend_from_slice(text.as_bytes());
    }

    let mut out = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

    let mut types = Vec::new();
    uleb(1, &mut types);
    types.extend_from_slice(&[0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f]); // (i32, i32) -> i32
    section(1, &types, &mut out);

    let mut imports = Vec::new();
    uleb(2, &mut imports);
    name("qexed", &mut imports);
    name("host_chunk_output_write", &mut imports);
    imports.extend_from_slice(&[0x00, 0x00]);
    name("qexed", &mut imports);
    name("host_dimension_copy", &mut imports);
    imports.extend_from_slice(&[0x00, 0x00]);
    section(2, &imports, &mut out);

    let mut funcs = Vec::new();
    uleb(1, &mut funcs);
    funcs.push(0x00);
    section(3, &funcs, &mut out);

    section(5, &[0x01, 0x00, 0x01], &mut out); // 1 页内存

    let mut exports = Vec::new();
    uleb(2, &mut exports);
    name("memory", &mut exports);
    exports.extend_from_slice(&[0x02, 0x00]);
    name("qexed_generate_chunk", &mut exports);
    exports.extend_from_slice(&[0x00, 0x02]); // 2 个导入函数之后的首个本地函数
    section(7, &exports, &mut out);

    let mut body = vec![0x01, 0x01, 0x7f]; // 1 个 i32 局部变量
    body.extend_from_slice(&[0x41, 0x00, 0x41, 0xc0, 0x00, 0x10, 0x01, 0x21, 0x00]); // local0 = host_dimension_copy(0, 64)
    body.extend_from_slice(&[0x41, 0x00, 0x20, 0x00, 0x10, 0x00, 0x1a]); // host_chunk_output_write(0, local0)
    body.extend_from_slice(&[0x41, 0x00, 0x0b]); // return 0

    let mut codes = Vec::new();
    uleb(1, &mut codes);
    uleb(body.len(), &mut codes);
    codes.extend_from_slice(&body);
    section(10, &codes, &mut out);

    out
}

#[test]
fn wasm_plugin_in_plugins_dir_switches_engine_and_falls_back_to_vanilla() {
    let base = test_root("wasm_plugin");
    let plugins = base.join("plugins");
    let plugin_dir = plugins.join("qexed-pumpkin-worldgen");
    std::fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    std::fs::write(plugin_dir.join("plugin.wasm"), dimension_echo_wasm_module())
        .expect("write wasm plugin module");
    std::fs::write(
        plugin_dir.join("plugin.toml"),
        r#"
id = "test.external.worldgen"
version = "0.1.0"
api = "0.1"
runtime = "wasm"
entry = "plugin.wasm"

[dependencies]
"qexed.world.vanilla" = "^0.1"
"#,
    )
    .expect("write wasm plugin manifest");

    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::with_config(WorldConfig::default()))
        })
        .expect("valid manifest");
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    assert!(report.is_enabled(VanillaWorldPlugin::ID));
    assert!(report.is_enabled("test.external.worldgen"));

    let core = manager.core();
    assert_eq!(core.chunk_mode(), EngineMode::Optimized);
    let bytes = core.generate_chunk(0, 0).expect("generate chunk through wasm plugin");
    assert_eq!(bytes, b"minecraft:overworld", "default dimension must reach the wasm plugin");

    // 多世界：generate_chunk_in 把维度带给内核态 WASM 插件，返回对应维度输出。
    let nether = core
        .generate_chunk_in("minecraft:the_nether", 0, 0)
        .expect("generate nether chunk through wasm plugin");
    assert_eq!(nether, b"minecraft:the_nether", "requested dimension must reach the wasm plugin");
    assert_ne!(nether, bytes);

    // 内核态 WASM 插件未声明世界时，CoreSdk::worlds 回退到原版维度声明。
    let worlds: Vec<String> = core.worlds().into_iter().map(|w| w.dimension).collect();
    assert!(worlds.contains(&"minecraft:the_nether".to_string()));
    assert!(worlds.contains(&"minecraft:the_end".to_string()));

    manager
        .host_mut()
        .disable(&PluginId::new("test.external.worldgen"))
        .expect("disable wasm plugin");
    assert_eq!(core.chunk_mode(), EngineMode::Compatibility);
    assert_eq!(core.chunk_fallback_activations(), 1);
    let fallback = core.generate_chunk(0, 0).expect("fallback vanilla chunk");
    assert_eq!(fallback, direct_vanilla_nbt(), "disable must restore exact vanilla terrain");

    manager.shutdown();
    let _ = std::fs::remove_dir_all(&base);
}
