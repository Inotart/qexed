//! `PlayWorld` 的 `.mca` 读取接入 `CoreSdk` 单主服务 `Arc<dyn ChunkReader>` 接线测试。
//!
//! 验证：
//! - 默认无服务时走 Anvil `.mca` 直接读取路径；
//! - 提供 `qexed.chunk_reader` 的插件（或显式服务替换）可顶替磁盘读取；
//! - 主插件禁用/卸载或服务移除后自动回滚到 Anvil `.mca`；
//! - 读取器报错时回退默认路径，不破坏区块加载链。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use qexed_chunk_reader::{
    AnvilChunkReader, ChunkReader, ChunkReaderError, ChunkReaderPlugin, INTERFACE, PLUGIN_ID,
    manifest,
};
use qexed_kernel::{PluginHost, ServiceRegistry};
use qexed_play_world::codec::chunk_index;
use qexed_play_world::{ChunkData, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;

const DIMENSION: &str = "qexed_test:arena";
const CX: i32 = 3;
const CZ: i32 = -2;
const LOCAL_X: i32 = 5;
const LOCAL_Y: i32 = 70;
const LOCAL_Z: i32 = 7;
const DISK_BLOCK: u32 = 11;
const FAKE_BLOCK: u32 = 97;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_root(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qexed_chunk_reader_wiring_{label}_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

fn encoded_chunk(block: u32) -> Vec<u8> {
    let registry = Registry::get();
    let mut chunk = ChunkData::void(CX, CZ, registry);
    assert!(chunk.set_block(LOCAL_X, LOCAL_Y, LOCAL_Z, block));
    chunk.to_nbt_bytes(registry).expect("encode chunk NBT")
}

fn seed_disk_chunk(save: &Path, nbt: &[u8]) {
    let dir = qexed_play_env::dimension::region_dir(save, DIMENSION);
    let region = qexed_world::region::region_path(&dir, CX, CZ);
    qexed_world::region::write_chunk(&region, CX.rem_euclid(32), CZ.rem_euclid(32), nbt)
        .expect("seed .mca chunk");
}

fn loaded_block(world: &PlayWorld) -> Option<u32> {
    world.chunk_in(DIMENSION, CX, CZ).expect("chunk_in");
    let snapshot = world.strict_chunk_snapshot_for_tests(DIMENSION, CX, CZ)?;
    snapshot
        .states
        .get(chunk_index(LOCAL_X, LOCAL_Y, LOCAL_Z)?)
        .copied()
}

fn fresh_world(core: &CoreSdk, save: &Path) -> Arc<PlayWorld> {
    PlayWorld::with_save_dir(core.clone(), 0, Some(save.to_path_buf()))
}

struct FakeChunkReader {
    payload: Option<Vec<u8>>,
    fail: bool,
    calls: AtomicUsize,
    last: Mutex<Option<(String, i32, i32)>>,
}

impl FakeChunkReader {
    fn new(payload: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            payload: Some(payload),
            fail: false,
            calls: AtomicUsize::new(0),
            last: Mutex::new(None),
        })
    }

    fn failing() -> Arc<Self> {
        Arc::new(Self {
            payload: None,
            fail: true,
            calls: AtomicUsize::new(0),
            last: Mutex::new(None),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn last(&self) -> Option<(String, i32, i32)> {
        self.last
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

impl ChunkReader for FakeChunkReader {
    fn read_chunk(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
    ) -> Result<Option<Vec<u8>>, ChunkReaderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.last.lock().unwrap_or_else(|err| err.into_inner()) =
            Some((dimension.to_string(), cx, cz));
        if self.fail {
            return Err(ChunkReaderError::Region("injected reader failure".into()));
        }
        Ok(self.payload.clone())
    }

    fn region_path(
        &self,
        _dimension: &str,
        _cx: i32,
        _cz: i32,
    ) -> Result<PathBuf, ChunkReaderError> {
        Ok(PathBuf::from("fake-region.mca"))
    }
}

#[test]
fn provider_plugin_overrides_mca_and_rollback_on_disable() {
    let manifest = manifest().expect("default reader manifest is valid");
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.provided_interfaces(), &[INTERFACE.to_string()]);

    let root = temp_root("plugin");
    let save = root.join("world");
    seed_disk_chunk(&save, &encoded_chunk(DISK_BLOCK));

    let mut host = PluginHost::new(&root);
    let core = CoreSdk::new();
    core.bind_chunk_reader_services(host.shared().services().clone());

    // 无主提供者服务：回退直接 Anvil .mca 路径。
    assert!(core.chunk_reader().is_none());
    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(DISK_BLOCK));

    let fake = FakeChunkReader::new(encoded_chunk(FAKE_BLOCK));
    let plugin_id = host
        .add_plugin(
            manifest,
            Box::new(ChunkReaderPlugin::with_reader(fake.clone())),
        )
        .expect("add reader plugin");
    host.enable(&plugin_id).expect("enable reader plugin");
    assert!(core.chunk_reader().is_some());
    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(FAKE_BLOCK));
    assert_eq!(fake.calls(), 1);
    assert_eq!(
        fake.last(),
        Some((DIMENSION.to_string(), CX, CZ)),
        "reader must receive normalized dimension and chunk coords"
    );

    // 主插件禁用：内核回滚服务，PlayWorld 自动回到默认 Anvil .mca 读取。
    host.disable(&plugin_id).expect("disable reader plugin");
    assert!(core.chunk_reader().is_none());
    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(DISK_BLOCK));
    assert_eq!(fake.calls(), 1, "disabled reader must no longer be called");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn explicit_service_replacement_and_removal_fall_back_to_anvil() {
    let root = temp_root("replace");
    let save = root.join("world");
    seed_disk_chunk(&save, &encoded_chunk(DISK_BLOCK));

    let services = ServiceRegistry::new();
    let core = CoreSdk::new();
    core.bind_chunk_reader_services(services.clone());

    let anvil: Arc<dyn ChunkReader> = Arc::new(AnvilChunkReader::new(&save).expect("anvil reader"));
    assert!(services.provide::<dyn ChunkReader>(anvil).is_ok());
    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(DISK_BLOCK));

    let fake = FakeChunkReader::new(encoded_chunk(FAKE_BLOCK));
    let old = services.provide_or_replace::<dyn ChunkReader>(fake.clone());
    assert!(old.is_some(), "anvil service replaced");
    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(FAKE_BLOCK));
    assert_eq!(fake.calls(), 1);

    assert!(services.remove::<dyn ChunkReader>().is_some());
    assert!(core.chunk_reader().is_none());
    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(DISK_BLOCK));
    assert_eq!(fake.calls(), 1, "removed reader must no longer be called");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn reader_error_falls_back_to_direct_mca_path() {
    let root = temp_root("error");
    let save = root.join("world");
    seed_disk_chunk(&save, &encoded_chunk(DISK_BLOCK));

    let services = ServiceRegistry::new();
    let core = CoreSdk::new();
    core.bind_chunk_reader_services(services.clone());
    let fake = FakeChunkReader::failing();
    services
        .provide::<dyn ChunkReader>(fake.clone())
        .expect("provide failing reader");

    assert_eq!(loaded_block(&fresh_world(&core, &save)), Some(DISK_BLOCK));
    assert_eq!(fake.calls(), 1, "failing reader was attempted once");

    let _ = std::fs::remove_dir_all(&root);
}
