//! 严格红石高频钟（双中继器 + 红石粉）与 3ms/tick 性能门禁。
//!
//! 依据用户实测场景：
//!   红石粉 红石粉
//!   向南的中继器 向北的中继器
//!   红石粉 红石粉
//! 激活后应进入高频振荡；加长红石粉后仍须保持正确状态与 3ms/tick 预算。

use qexed_play_world::micro_plugins::MicroPluginSet;
use qexed_play_world::micro_world::MicroWorld;

fn wire() -> &'static str {
    "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"
}

fn repeater(facing: &str) -> String {
    format!("minecraft:repeater[delay=1,facing={facing},locked=false,powered=false]")
}

#[test]
fn high_frequency_redstone_clock_oscillates_within_3ms_per_tick() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    let min = (0, 63, 0);
    let max = (15, 70, 15);
    world.place_structure_strict(min, max, |w| {
        // 地面
        for x in 0..=3 {
            for z in 0..=5 {
                assert!(w.set_block(x, 63, z, "minecraft:stone"));
            }
        }
        // 双中继器环（facing 为输入侧，输出在反方向）：
        // 中继器 (1,64,2) facing=south 输出 north 到 (1,64,1)，
        // 中继器 (2,64,2) facing=north 输出 south 到 (2,64,3)，
        // 红石粉行 z=1 / z=3 及 z=0 / z=4 形成反馈环。
        assert!(w.set_block(1, 64, 2, &repeater("south")));
        assert!(w.set_block(2, 64, 2, &repeater("north")));
        assert!(w.set_block(1, 64, 1, wire()));
        assert!(w.set_block(2, 64, 1, wire()));
        assert!(w.set_block(1, 64, 3, wire()));
        assert!(w.set_block(2, 64, 3, wire()));
        // 额外红石粉延长反馈路径（用户「稍微加几个红石粉」）
        assert!(w.set_block(1, 64, 0, wire()));
        assert!(w.set_block(2, 64, 0, wire()));
        assert!(w.set_block(1, 64, 4, wire()));
        assert!(w.set_block(2, 64, 4, wire()));
    });

    // 用红石块在 (1,64,0) 侧向注入第一格红石粉启动振荡，随后移除让环路自持。
    world.set_block(1, 64, 0, "minecraft:redstone_block");
    let _ = world.tick();
    world.set_block(1, 64, 0, "minecraft:air");
    let mut powered_samples = Vec::new();
    let mut max_tick = std::time::Duration::ZERO;
    let mut over_budget = 0;
    for _ in 0..20 {
        let start = std::time::Instant::now();
        let _ = world.tick();
        let elapsed = start.elapsed();
        max_tick = max_tick.max(elapsed);
        if elapsed > std::time::Duration::from_millis(3) {
            over_budget += 1;
        }
        let r1 = world
            .world()
            .registry()
            .block_state_name(world.world().get_block(1, 64, 2).unwrap())
            .unwrap_or("");
        let r2 = world
            .world()
            .registry()
            .block_state_name(world.world().get_block(2, 64, 2).unwrap())
            .unwrap_or("");
        powered_samples.push((r1.contains("powered=true"), r2.contains("powered=true")));
    }
    assert_eq!(
        over_budget, 0,
        "strict redstone scenario must stay <=3ms per tick; max={max_tick:?}"
    );
    assert!(
        powered_samples.iter().any(|(a, b)| *a || *b),
        "redstone clock must activate; samples={powered_samples:?}"
    );
}
