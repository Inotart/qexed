// 由 qexed_test_world_editer 生成的结构 `redstone_clock`。
// 零外部依赖，可直接 include! 到 qexed_block_test 等测试 crate。

pub const BLOCKS: &[((i32, i32, i32), &str)] = &[
    ((0, 0, 0), "minecraft:stone"),
    ((1, 0, 0), "minecraft:stone"),
    ((0, 0, 1), "minecraft:stone"),
    ((1, 0, 1), "minecraft:stone"),
    ((0, 1, 0), "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"),
    ((1, 1, 0), "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]"),
    ((0, 1, 1), "minecraft:repeater[delay=1,facing=south,locked=false,powered=false]"),
    ((1, 1, 1), "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]"),
];

pub fn apply(mut set_block: impl FnMut(i32, i32, i32, &str)) {
    set_block(0, 0, 0, "minecraft:stone");
    set_block(1, 0, 0, "minecraft:stone");
    set_block(0, 0, 1, "minecraft:stone");
    set_block(1, 0, 1, "minecraft:stone");
    set_block(0, 1, 0, "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]");
    set_block(1, 1, 0, "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]");
    set_block(0, 1, 1, "minecraft:repeater[delay=1,facing=south,locked=false,powered=false]");
    set_block(1, 1, 1, "minecraft:repeater[delay=1,facing=north,locked=false,powered=false]");
}
