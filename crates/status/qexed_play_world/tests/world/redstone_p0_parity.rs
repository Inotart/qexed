//! 26.4.1 红石 P0 语义回归（玻璃导体 / 弱充能 / 火把 2 tick 与 60 tick 8 次烧毁 /
//! 中继器 delay×2 游戏刻 / 爬坡上方导体阻断），依据 `joined-26.4.1.jar` `javap -c -p` 字节码。

use qexed_play_world::micro_plugins::MicroPluginSet;
use qexed_play_world::micro_world::MicroWorld;
use qexed_play_world::redstone;

fn world() -> MicroWorld {
    MicroWorld::with_plugins(MicroPluginSet::all())
}

fn state_name(world: &MicroWorld, x: i32, y: i32, z: i32) -> String {
    let id = world.world().get_block(x, y, z).expect("block");
    world
        .world()
        .registry()
        .block_state_name(id)
        .unwrap_or("")
        .to_string()
}

fn prop(world: &MicroWorld, x: i32, y: i32, z: i32, key: &str) -> String {
    let name = state_name(world, x, y, z);
    let (_, props) = redstone::parse_state_name(&name);
    props.get(key).copied().unwrap_or("").to_string()
}

fn wire(power: u8) -> String {
    format!("minecraft:redstone_wire[east=none,north=none,power={power},south=none,west=none]")
}

#[test]
fn glass_and_transparent_full_cubes_are_redstone_conductors() {
    // 26.4.1 `Blocks.GLASS` 4100–4119 / `TINTED_GLASS` 27997–28016 均使用默认
    // `isCollisionShapeFullBlock` 谓词（Properties invokedynamic #5），是红石导体；
    // OBSERVER 20519–20524、TARGET 25817–25843 同；非完整碰撞方块不是导体。
    assert!(redstone::is_redstone_conductor("minecraft:glass"));
    assert!(redstone::is_redstone_conductor("minecraft:tinted_glass"));
    assert!(redstone::is_redstone_conductor("minecraft:observer"));
    assert!(redstone::is_redstone_conductor("minecraft:target"));
    assert!(redstone::is_redstone_conductor("minecraft:stone"));
    assert!(!redstone::is_redstone_conductor("minecraft:farmland"));
    assert!(!redstone::is_redstone_conductor("minecraft:composter"));
    assert!(!redstone::is_redstone_conductor("minecraft:lectern"));
    assert!(!redstone::is_redstone_conductor("minecraft:bell"));
    assert!(!redstone::is_redstone_conductor("minecraft:cake"));
    assert_eq!(redstone::repeater_delay_game_ticks(&[("delay", "2")].into_iter().collect()), 4);
}

#[test]
fn glass_conducts_dust_weak_charge_and_switches_torch_below() {
    // 玻璃上方的通电红石粉通过玻璃弱充能，熄灭玻璃侧面附着的墙挂红石火把
    // （落地火把只检测其下方支撑方块，故用墙挂火把检测玻璃侧面弱充能）。
    let w = world();
    assert!(w.set_block(5, 65, 5, "minecraft:glass"));
    assert!(w.set_block(5, 66, 5, &wire(0)));
    assert!(w.set_block(4, 66, 5, "minecraft:redstone_block"));
    assert!(w.set_block(5, 65, 6, "minecraft:redstone_wall_torch[facing=south,lit=true]"));

    w.tick();
    assert_eq!(prop(&w, 5, 66, 5, "power"), "15");
    assert_eq!(prop(&w, 5, 65, 6, "lit"), "true");
    w.ticks(3);
    assert_eq!(
        prop(&w, 5, 65, 6, "lit"),
        "false",
        "glass weakly charged by dust above must turn off attached wall torch"
    );
    // 移除电源与红石粉后，玻璃不再弱充能，火把经计划刻重新点亮。
    assert!(w.set_block(4, 66, 5, "minecraft:air"));
    assert!(w.set_block(5, 66, 5, "minecraft:air"));
    w.ticks(4);
    assert_eq!(prop(&w, 5, 65, 6, "lit"), "true");
}

#[test]
fn dust_weakly_charges_conductor_without_powering_neighboring_dust() {
    // 26.4.1 `RedstoneWireBlock.getBlockSignal`（697–710）在粉求值期 shouldSignal=false，
    // 因此导体弱充能可激活侧面火把/机构，但**不能**驱动相邻红石粉。
    let w = world();
    assert!(w.set_block(5, 64, 5, "minecraft:stone"));
    assert!(w.set_block(5, 65, 5, &wire(0)));
    assert!(w.set_block(4, 65, 5, "minecraft:redstone_block"));
    assert!(w.set_block(6, 64, 5, &wire(0)));
    // 目标粉正上方放导体以阻断从 (5,65,5) 的合法爬坡绕行，孤立检验弱充能语义。
    assert!(w.set_block(6, 65, 5, "minecraft:stone"));
    assert!(w.set_block(5, 64, 6, "minecraft:redstone_wall_torch[facing=south,lit=true]"));

    w.ticks(3);
    assert_eq!(prop(&w, 5, 65, 5, "power"), "15");
    assert_eq!(prop(&w, 6, 64, 5, "power"), "0", "weak charge must not power adjacent dust");
    assert_eq!(
        prop(&w, 5, 64, 6, "lit"),
        "false",
        "weak charge on conductor must switch attached wall torch"
    );
}

#[test]
fn torch_has_two_tick_delay_and_burns_out_after_eight_extinguishes() {
    // 26.4.1 `RedstoneTorchBlock`：TOGGLE_DELAY=2，RECENT_TOGGLE_TIMER=60，
    // MAX_RECENT_TOGGLES=8，RESTART_DELAY=160；烧毁时 levelEvent 1502。
    let w = world();
    assert!(w.set_block(5, 64, 5, "minecraft:stone"));
    assert!(w.set_block(5, 65, 5, "minecraft:redstone_torch[lit=true]"));
    w.tick();
    assert_eq!(prop(&w, 5, 65, 5, "lit"), "true");

    let mut burnout_frames = Vec::new();
    for cycle in 0..8 {
        assert!(w.set_block(4, 64, 5, "minecraft:redstone_block"));
        // MicroWorld::set_block 仅入队；首个 tick 发现火把状态不一致后调度 +2 计划刻。
        w.tick();
        assert_eq!(
            prop(&w, 5, 65, 5, "lit"),
            "true",
            "torch must not flip on the same tick (cycle {cycle})"
        );
        w.tick();
        assert_eq!(
            prop(&w, 5, 65, 5, "lit"),
            "true",
            "2-tick delay not yet elapsed (cycle {cycle})"
        );
        let frames = w.tick();
        assert_eq!(prop(&w, 5, 65, 5, "lit"), "false", "2-tick extinguish (cycle {cycle})");
        if cycle == 7 {
            burnout_frames = frames;
        }
        assert!(w.set_block(4, 64, 5, "minecraft:air"));
        w.ticks(3);
        if cycle < 7 {
            assert_eq!(prop(&w, 5, 65, 5, "lit"), "true", "2-tick relight (cycle {cycle})");
        }
    }
    assert_eq!(
        prop(&w, 5, 65, 5, "lit"),
        "false",
        "8 extinguishes within 60 ticks must burn out the torch"
    );
    assert!(
        burnout_frames.iter().any(|(name, payload)| {
            *name == "minecraft:level_event" && payload.len() >= 4 && payload[..4] == 1502_i32.to_be_bytes()
        }),
        "burnout must emit levelEvent 1502 (smoke)"
    );

    // 160 tick 复燃计划刻到期前仍熄灭，到期后重新点亮。
    w.ticks(100);
    assert_eq!(prop(&w, 5, 65, 5, "lit"), "false");
    w.ticks(60);
    assert_eq!(prop(&w, 5, 65, 5, "lit"), "true");
}

#[test]
fn repeater_delay_setting_is_multiplied_by_two_game_ticks() {
    // 26.4.1 `RepeaterBlock.getDelay`（58–67）= DELAY * 2；delay=2 → 4 游戏刻。
    let w = world();
    assert!(w.set_block(2, 64, 5, "minecraft:lever[face=floor,facing=north,powered=true]"));
    assert!(w.set_block(3, 64, 5, &wire(0)));
    assert!(w.set_block(4, 64, 5, "minecraft:repeater[delay=2,facing=west,locked=false,powered=false]"));
    assert!(w.set_block(5, 64, 5, &wire(0)));
    assert!(w.set_block(6, 64, 5, "minecraft:redstone_lamp[lit=false]"));

    w.tick(); // 第 1 tick：输入到达，调度到 +4
    assert_eq!(prop(&w, 3, 64, 5, "power"), "15");
    assert_eq!(prop(&w, 4, 64, 5, "powered"), "false");
    w.ticks(3); // 第 2..4 tick：4 游戏刻未到
    assert_eq!(prop(&w, 4, 64, 5, "powered"), "false");
    w.tick(); // 第 5 tick：4 游戏刻到期
    assert_eq!(prop(&w, 4, 64, 5, "powered"), "true");
    w.tick(); // 第 6 tick：下游得电
    assert_eq!(prop(&w, 5, 64, 5, "power"), "15");
    assert_eq!(prop(&w, 6, 64, 5, "lit"), "true");
}

#[test]
fn climbing_wire_signal_blocked_by_conductor_above_current_wire() {
    // 26.4.1 `RedstoneWireEvaluator.getIncomingWireSignal`（61–96）：
    // 邻格为导体时要求 `!level.getBlockState(pos.above()).isRedstoneConductor`，
    // 即检查**当前粉正上方** `(x,y+1,z)`；原实现误查 `(nx,y+1,nz)`。
    let w = world();
    assert!(w.set_block(5, 63, 5, "minecraft:stone"));
    assert!(w.set_block(6, 63, 5, "minecraft:stone"));
    assert!(w.set_block(5, 64, 5, &wire(0))); // 目标粉
    assert!(w.set_block(6, 64, 5, "minecraft:stone")); // 导体邻格
    assert!(w.set_block(6, 65, 5, &wire(0))); // 上坡粉
    assert!(w.set_block(7, 65, 5, "minecraft:redstone_block")); // 给上坡粉供能
    assert!(w.set_block(5, 65, 5, "minecraft:stone")); // 当前粉正上方导体 → 阻断爬坡

    w.ticks(3);
    assert_eq!(prop(&w, 6, 65, 5, "power"), "15");
    assert_eq!(prop(&w, 5, 64, 5, "power"), "0", "conductor above current dust blocks climb");

    assert!(w.set_block(5, 65, 5, "minecraft:air"));
    w.ticks(3);
    assert_eq!(
        prop(&w, 5, 64, 5, "power"),
        "14",
        "removing blocking conductor allows climb with -1 attenuation"
    );
}
