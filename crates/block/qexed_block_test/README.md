# qexed_block_test

`qexed_block` 行为集成测试 crate：在需要「世界视图」的环境下验证 1311 个方块的放置 / 支撑 / 形状 / 连接规则。

## 为什么是独立 crate

`qexed_block` 是零业务依赖的叶子 crate（`[dependencies]` 为空），而行为测试需要 `qexed_world` 提供真实区块视图。若把 `qexed_world` 加入 `qexed_block` 的 dev-dependencies，会与 `qexed_world → qexed_block` 构成依赖环，因此测试单独放在本 crate（`qexed_block_test → qexed_block + qexed_world`）。

## 测试内容

`tests/block_behavior_world.rs`：

- `MemWorld`：`HashMap` 实现的 `qexed_block::traits::BlockWorldView` 内存世界（纯逻辑，无 TCP / 无区块引擎）；
- 放置 API 断言：`state_for_placement` / `can_survive` / `update_shape`；
- 参考场景：地面放红石粉 (0,1,0) → 在 (0,1,1) 再放一粒 → 断言 (0,1,0) 连接状态更新为 `south=side` 且第二粒互连 `north=side`；同类规则覆盖栅栏、墙、玻璃板、楼梯等连接型方块。

## 运行

```bash
cargo test -p qexed_block_test --test block_behavior_world
```

三层测试金字塔（L1 纯逻辑 / L2 `micro_world` 无 TCP / L3 真实客户端 E2E）的完整说明见仓库根 `readme.md`「测试基础设施」一节。
