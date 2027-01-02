//! 真实客户端实测回归：上下叠放 TNT 先激活下方再激活上方，下方爆炸应把上方
//! 引燃 TNT 实体向上推飞（26.4.1 `ServerExplosion#hurtEntities` → `pushFromExplosion`）。

use qexed_play_world::micro_plugins::MicroPluginSet;
use qexed_play_world::micro_world::MicroWorld;

fn stacked_tnt_world() -> MicroWorld {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.place_structure_strict((0, 63, 0), (15, 70, 15), |w| {
        for x in 5..=11 {
            for z in 5..=11 {
                assert!(w.set_block(x, 63, z, "minecraft:stone"));
            }
        }
        assert!(w.set_block(8, 64, 8, "minecraft:tnt[unstable=false]"));
        assert!(w.set_block(8, 65, 8, "minecraft:tnt[unstable=false]"));
    });
    world
}

fn upper_tnt_id(world: &MicroWorld) -> i32 {
    world
        .primed_tnt()
        .into_iter()
        .find(|tnt| (tnt.y - 65.5).abs() < 0.001)
        .expect("upper primed TNT entity must exist")
        .entity_id
}

#[test]
fn lower_tnt_explosion_pushes_upper_primed_tnt_upward() {
    let world = stacked_tnt_world();
    // 先激活下方 TNT，临近引爆前再激活上方 TNT（上方实体仍位于下方爆炸中心之上）。
    let lower = world.use_item_on_with((8, 64, 8), 1, (0.5, 1.0, 0.5), "minecraft:flint_and_steel");
    assert!(lower
        .iter()
        .any(|(name, _)| *name == qexed_play_world::codec::PACKET_ADD_ENTITY));
    world.tick_for(78);
    let upper = world.use_item_on_with((8, 65, 8), 1, (0.5, 1.0, 0.5), "minecraft:flint_and_steel");
    assert!(upper
        .iter()
        .any(|(name, _)| *name == qexed_play_world::codec::PACKET_ADD_ENTITY));
    assert_eq!(world.primed_tnt().len(), 2);
    let upper_id = upper_tnt_id(&world);
    assert_eq!(
        world.world().primed_tnt_vertical_velocity_for_tests(upper_id),
        Some(0.0)
    );

    // 下方引信 2 -> 1 tick，尚未爆炸；上方只受 1 tick 重力/阻力，仍高于爆炸中心。
    world.tick_for(1);
    let upper_before = world
        .primed_tnt()
        .into_iter()
        .find(|tnt| tnt.entity_id == upper_id)
        .expect("upper primed TNT must still be alive before lower detonation");
    assert_eq!(upper_before.fuse_ticks, Some(79));
    assert!(upper_before.y > 65.4);

    // 下一 tick 下方引爆：上方获得原版归一化差异向量 * (1 - dist / (radius * 2)) 的
    // 向上冲量（竖直叠放时约 +0.86 格/tick，减去自由落体初速后仍显著向上）。
    world.tick_for(1);
    let vy = world
        .world()
        .primed_tnt_vertical_velocity_for_tests(upper_id)
        .expect("upper primed TNT must survive lower detonation");
    assert!(vy > 0.5, "upper TNT must receive upward impulse, got vy={vy}");
    let y_at_blast = world
        .primed_tnt()
        .into_iter()
        .find(|tnt| tnt.entity_id == upper_id)
        .expect("upper primed TNT must exist right after blast")
        .y;
    assert!(y_at_blast > 65.3);
    assert!(
        world
            .world()
            .primed_tnt_vertical_velocity_for_tests(upper_id)
            .unwrap()
            > 0.0
    );

    // 后续 tick：重力 0.04 与空气阻力 0.98 尚未抵消冲量，中心 Y 持续上升。
    let mut ys = Vec::new();
    world.tick_for_with(5, |_, _| {
        ys.push(
            world
                .primed_tnt()
                .into_iter()
                .find(|tnt| tnt.entity_id == upper_id)
                .map(|tnt| tnt.y)
                .expect("upper primed TNT must remain alive during ascent"),
        );
    });
    assert_eq!(ys.len(), 5);
    assert!(
        ys.iter().all(|y| *y > y_at_blast),
        "center Y must rise after upward knockback: y_at_blast={y_at_blast}, ys={ys:?}"
    );
    assert!(
        ys.windows(2).all(|w| w[1] > w[0]),
        "center Y must increase monotonically during ascent: {ys:?}"
    );
    assert!(
        world
            .world()
            .primed_tnt_vertical_velocity_for_tests(upper_id)
            .unwrap()
            > 0.0
    );
}
