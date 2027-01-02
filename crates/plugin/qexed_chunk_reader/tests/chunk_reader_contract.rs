//! 默认区块读取插件契约测试：默认读取、缺失块、非法路径/维度拒绝、`provides` 清单解析。

use std::path::PathBuf;
use std::sync::Arc;

use qexed_chunk_reader::{
    AnvilChunkReader, ChunkReader, ChunkReaderError, INTERFACE, MANIFEST_TOML, PLUGIN_ID, manifest,
};
use qexed_kernel::{PluginHost, PluginRuntime};
use qexed_play_env::dimension::{OVERWORLD, THE_NETHER};
use qexed_world::region::{write_chunk, write_chunk_legacy};

fn temp_save(label: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "qexed_chunk_reader_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&base).unwrap();
    base
}

#[test]
fn manifest_declares_default_reader_static_and_provides_interface() {
    let parsed = manifest().expect("embedded plugin.toml");
    assert_eq!(parsed.id, PLUGIN_ID);
    assert_eq!(parsed.runtime, PluginRuntime::Static);
    assert_eq!(parsed.provided_interfaces(), &[INTERFACE.to_string()]);
    assert!(MANIFEST_TOML.contains("provides = [\"qexed.chunk_reader\"]"));
}

#[test]
fn reads_persisted_anvil_chunks_by_dimension_and_coordinates() {
    let save = temp_save("read");
    let reader = AnvilChunkReader::new(&save).unwrap();

    // 主世界 (cx=2, cz=-1) → r.0.-1.mca, local (2, 31)
    let overworld_region = reader.region_path(OVERWORLD, 2, -1).unwrap();
    assert_eq!(overworld_region, save.join("region").join("r.0.-1.mca"));
    write_chunk(&overworld_region, 2, 31, b"overworld-nbt").unwrap();
    assert_eq!(
        reader.read_chunk(OVERWORLD, 2, -1).unwrap(),
        Some(b"overworld-nbt".to_vec())
    );
    assert!(reader.exists(OVERWORLD, 2, -1).unwrap());

    // 下界使用 DIM-1/region，并与主世界坐标空间隔离。
    let nether_region = reader.region_path("nether", 2, -1).unwrap();
    assert_eq!(
        nether_region,
        save.join("DIM-1").join("region").join("r.0.-1.mca")
    );
    write_chunk_legacy(&nether_region, 2, 31, b"nether-nbt").unwrap();
    assert_eq!(
        reader.read_chunk(THE_NETHER, 2, -1).unwrap(),
        Some(b"nether-nbt".to_vec())
    );

    let _ = std::fs::remove_dir_all(&save);
}

#[test]
fn missing_chunk_returns_none_and_exists_false() {
    let save = temp_save("missing");
    let reader = AnvilChunkReader::new(&save).unwrap();
    assert_eq!(reader.read_chunk(OVERWORLD, 0, 0).unwrap(), None);
    assert!(!reader.exists(OVERWORLD, 0, 0).unwrap());
    let _ = std::fs::remove_dir_all(&save);
}

#[test]
fn invalid_dimensions_and_paths_are_rejected() {
    let save = temp_save("invalid");
    let reader = AnvilChunkReader::new(&save).unwrap();
    for bad_dim in [
        "",
        "   ",
        "minecraft:",
        "../escape",
        "acme:../../escape",
        "acme:bad\\path",
        "a\0b",
    ] {
        assert!(
            matches!(
                reader.read_chunk(bad_dim, 0, 0),
                Err(ChunkReaderError::InvalidDimension(_))
            ),
            "expected invalid dimension for `{bad_dim}`"
        );
        assert!(reader.region_path(bad_dim, 0, 0).is_err());
    }
    for bad_root in ["", "   ", "world/\0root", "world/../escape"] {
        assert!(
            matches!(
                AnvilChunkReader::new(PathBuf::from(bad_root)),
                Err(ChunkReaderError::InvalidSaveRoot(_))
            ),
            "expected invalid save root for `{bad_root}`"
        );
    }
    let _ = std::fs::remove_dir_all(&save);
}

#[test]
fn default_plugin_registers_chunk_reader_service() {
    let save = temp_save("plugin");
    let manifest = manifest().unwrap();
    let id = qexed_kernel::PluginId::new(manifest.id.clone());
    let reader = Arc::new(AnvilChunkReader::new(save.join("world")).unwrap());
    let mut host = PluginHost::new(&save);
    host.add_plugin(
        manifest,
        Box::new(qexed_chunk_reader::ChunkReaderPlugin::with_reader(reader)),
    )
    .unwrap();
    host.enable(&id).unwrap();
    let service = host
        .shared()
        .services()
        .require::<dyn ChunkReader>()
        .expect("ChunkReader service registered");
    assert_eq!(
        service.region_path(OVERWORLD, 0, 0).unwrap(),
        save.join("world").join("region").join("r.0.0.mca")
    );
    assert_eq!(service.read_chunk(OVERWORLD, 0, 0).unwrap(), None);
    let _ = std::fs::remove_dir_all(&save);
}
