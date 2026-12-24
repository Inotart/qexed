//! `ChunkGenerationHook` 测试：钩子可改写区块，无钩子/清除钩子时恢复默认生成。

use std::sync::{Arc, Mutex};

use qexed_world::chunk::Chunk;
use qexed_world::data::VanillaData;
use qexed_world::density::ParsedDensityFunctions;
use qexed_world::error::WorldResult;
use qexed_world::{ChunkGenerationHook, NoopChunkGenerationHook, World};

#[derive(Default)]
struct EditHook {
    generated: Mutex<Vec<(i32, i32)>>,
    decorated: Mutex<Vec<(i32, i32)>>,
}

impl ChunkGenerationHook for EditHook {
    fn on_chunk_generated(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        chunk: &mut Chunk,
    ) -> WorldResult<()> {
        self.generated.lock().unwrap().push((chunk_x, chunk_z));
        chunk.set_block(0, 64, 0, 42);
        Ok(())
    }

    fn on_chunk_decorated(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        _chunk: &mut Chunk,
    ) -> WorldResult<()> {
        self.decorated.lock().unwrap().push((chunk_x, chunk_z));
        Ok(())
    }
}

#[test]
fn chunk_generation_hook_edits_and_clear_restores_default() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parse density functions");
    let mut world = World::new(
        &data,
        &parsed,
        12345,
        "minecraft:normal",
        "minecraft:overworld",
    )
    .expect("world");

    // 默认无钩子。
    let baseline = world.generate_chunk(0, 0).expect("baseline chunk");
    let baseline_state = baseline.get_block(0, 64, 0);
    assert!(world.hook.is_none());

    // 安装钩子：地形生成后被改写。
    let hook = Arc::new(EditHook::default());
    world.set_hook(hook.clone());
    let hooked = world.generate_chunk(0, 0).expect("hooked chunk");
    assert_eq!(hooked.get_block(0, 64, 0), 42);
    assert_eq!(*hook.generated.lock().unwrap(), vec![(0, 0)]);
    assert_ne!(baseline_state, 42, "test block must differ from baseline");

    // 清除钩子后恢复默认生成。
    world.clear_hook();
    assert!(world.hook.is_none());
    let restored = world.generate_chunk(0, 0).expect("restored chunk");
    assert_eq!(restored.get_block(0, 64, 0), baseline_state);

    // Noop 钩子与无钩子等价（直接验证类型可用）。
    world.set_hook(Arc::new(NoopChunkGenerationHook));
    assert!(world.hook.is_some());
}
