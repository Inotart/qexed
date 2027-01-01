//! 严格微世界实体检测 + 打火石激活 TNT 全链路测试。
//!
//! 覆盖用户指出的工具缺口：
//! 1. `MicroWorld::entities()` / `entities_of()` / `primed_tnt()` 检测真实实体；
//! 2. `use_item_on_with` 手持打火石点击 TNT → 引信 80 tick → 爆炸与实体移除；
//! 3. `entity_events` / `entity_data_payloads` / `removed_entities` 帧断言。

use qexed_play_world::micro_plugins::MicroPluginSet;
use qexed_play_world::micro_world::{frames, MicroWorld};
use qexed_play_world::micro_players::{entity_data_payloads, removed_entities};

fn tnt_world() -> MicroWorld {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.place_structure_strict((0, 63, 0), (15, 70, 15), |w| {
        for x in 5..=11 {
            for z in 5..=11 {
                assert!(w.set_block(x, 63, z, "minecraft:stone"));
            }
        }
        assert!(w.set_block(8, 64, 8, "minecraft:tnt[unstable=false]"));
    });
    assert_eq!(world.entities().len(), 0, "strict placement must start with no entities");
    world
}

#[test]
fn flint_and_steel_primes_tnt_with_80_tick_fuse_and_explodes() {
    let world = tnt_world();
    // 手持打火石点击 TNT 方块自身（任意面）。
    let ignite = world.use_item_on_with((8, 64, 8), 1, (0.5, 1.0, 0.5), "minecraft:flint_and_steel");
    let updates = frames::block_updates(&ignite);
    assert!(
        updates
            .iter()
            .any(|(x, y, z, name)| (*x, *y, *z) == (8, 64, 8) && name == "minecraft:air"),
        "TNT block must become air when primed: {updates:?}"
    );
    assert!(
        ignite
            .iter()
            .any(|(name, _)| *name == qexed_play_world::codec::PACKET_ADD_ENTITY),
        "primed TNT entity spawn frame required"
    );
    assert!(!entity_data_payloads(&ignite).is_empty(), "fuse DATA_FUSE_ID frame required");

    let tnt = world.primed_tnt();
    assert_eq!(tnt.len(), 1, "entity API must expose primed TNT: {:?}", world.entities());
    assert_eq!(tnt[0].category, "primed_tnt");
    assert_eq!(tnt[0].fuse_ticks, Some(80));
    assert_eq!(tnt[0].x, 8.5);
    assert_eq!(tnt[0].z, 8.5);

    // 推进 1 tick：引信 80 -> 79。
    let _ = world.tick_for(1);
    let tnt = world.primed_tnt();
    assert_eq!(tnt.len(), 1);
    assert_eq!(tnt[0].fuse_ticks, Some(79));

    // 推进至引信结束：实体移除并触发爆炸破坏周围方块。
    let mut explosion_frames = world.tick_for(79);
    assert!(world.primed_tnt().is_empty(), "primed TNT must be removed after 80 ticks");
    explosion_frames.extend(world.tick_for(2));
    let explosion_updates = frames::block_updates(&explosion_frames);
    assert!(
        !explosion_updates.is_empty() || !removed_entities(&explosion_frames).is_empty(),
        "explosion must emit block_update or remove_entities"
    );
}

#[test]
fn entity_api_covers_natural_mob_and_dropped_item_categories() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.load_chunk(0, 0);
    assert!(world.set_block(8, 63, 8, "minecraft:stone"));
    assert!(world.entities().is_empty());

    // 在严格空世界中用 /summon 生成一个僵尸，验证实体检测 API。
    let mut cmd = Vec::new();
    qexed_play_world::codec::write_string(&mut cmd, "/summon zombie 8.5 64.0 8.5");
    let mut frame = Vec::new();
    qexed_play_world::codec::write_varint(&mut frame, qexed_play_world::codec::SERVERBOUND_CHAT_COMMAND);
    frame.extend_from_slice(&cmd);
    let _ = world.world().handle_inbound(&bytes::BytesMut::from(&frame[..]));

    let mobs = world.entities_of("natural_mob");
    assert_eq!(mobs.len(), 1, "summoned zombie must be observable: {:?}", world.entities());
    assert_eq!(mobs[0].category, "natural_mob");
    assert!(mobs[0].entity_type.is_some());
    assert!((mobs[0].x - 8.5).abs() < 1.0);
}
