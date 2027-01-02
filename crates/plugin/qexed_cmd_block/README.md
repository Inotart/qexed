# qexed_cmd_block

内置 MIT 命令方块行为插件，`id = "qexed.cmd.block"`，`runtime = "static"`。
基于 `qexed_block_behavior` 契约实现 Minecraft Java **26.4.1 / 协议 779** 的
脉冲 / 循环 / 连锁三类命令方块行为；**只提交纯数据动作，不解析命令、不绕过权限与命令树**。

## 依据

| 依据 | 关键结论 |
|---|---|
| [MC Wiki — Command block](https://minecraft.wiki/w/Command_block) / [Commands](https://minecraft.wiki/w/Commands) | 脉冲（Impulse）、连锁（Chain）、循环（Repeating）三类；条件模式（Conditional）与连锁朝向；`SuccessCount` 驱动比较器输出；命令执行上下文与权限 |
| `javap -c -p -cp .../joined-26.4.1.jar net.minecraft.world.level.block.CommandBlock` | `FACING` / `CONDITIONAL` 状态属性；`neighborChanged → setPoweredAndUpdate`：仅 `Mode.REDSTONE` 且 `!auto` 时在红石上升沿 `markConditionMet()` 并 `scheduleTick(pos, this, 1)`；`tick`：`Mode.AUTO` 每 tick 自调度（`!isPowered() \|\| isAutomatic()`）；`execute → executeChain` 沿 `FACING` 传播，受 `MAX_COMMAND_SEQUENCE_LENGTH` 限制；`getAnalogOutputSignal` 返回 `SuccessCount` |
| `javap -c -p ... net.minecraft.world.level.block.entity.CommandBlockEntity` | `Mode::{REDSTONE, AUTO, SEQUENCE}` 由方块种类决定；NBT 字段 `powered` / `auto` / `conditionMet`；`markConditionMet()` 读取后方（`facing.getOpposite()`）命令方块 `SuccessCount > 0`；`isConditional()` 读方块状态 `CONDITIONAL` |
| `javap -c -p ... net.minecraft.world.level.BaseCommandBlock` | NBT 字段 `Command`（String）、`SuccessCount`（Int）、`TrackOutput`、`LastOutput` |
| `javap -c -p ... net.minecraft.world.level.gamerules.GameRules` | `max_command_sequence_length` 默认 `65536` |
| `crates/block/qexed_block/src/generated/779/registry.rs` `STATE_NAMES` | 36 个命令方块状态：脉冲 `12123..=12134`，循环 `17623..=17634`，连锁 `17635..=17646`；每类 `[conditional=true, facing×6][conditional=false, facing×6]`，`facing` 顺序与 `Direction` 枚举一致 |

## 行为覆盖范围

| 契约方法 | 实现 |
|---|---|
| `on_placed` | 写入默认不透明方块实体 NBT（`Command=""`、`SuccessCount=0`、`auto` 按类型、`powered=false`、`conditionMet=!conditional`）；循环方块 `auto=true` 时按 `setAutomatic` 调度首 tick |
| `on_broken` | 读取最终不透明 NBT 并以 `OutputEvent::Frame(FrameChannel::Custom)` 交还宿主（命令方块无生存掉落） |
| `on_neighbor_changed` | 脉冲：红石上升沿且 `!auto` 时写 `powered` 并调度 `tick + 1`（`priority = 2`）；循环/连锁按 `setPoweredAndUpdate` 不调度 |
| `on_scheduled_tick` | 读出 `Command` 经 `BehaviorAction::EmitCommand { source: CommandSource::CommandBlock(address) }` 提交；更新 `SuccessCount`；循环按 `!powered \|\| auto` 自调度；沿 `FACING` 输出连锁脉冲帧；条件失败或无命令时 `SuccessCount = 0` |
| `strong_power` / `weak_power` | 强信号恒 `0`（原版 `CommandBlock` 未覆写 `getStrongPower`）；弱信号 = `SuccessCount.clamp(0, 15)` |
| `on_use` | 空操作：GUI 与 `GameMasterBlock` 权限判定归核心 |

### 状态与 NBT 编解码

- `src/state.rs`：36 个 `block_state_id` 的纯函数解码（`CommandBlockKind`、`conditional`、`facing`、原版状态串）；测试逐项对照 `qexed_block::STATE_NAMES`。
- `src/nbt.rs`：`qexed_nbt::named::to_vec_canonical` 生成**逐字节确定性**的 Anvil 命名 NBT（`id`/`x`/`y`/`z`、`Command`、`SuccessCount`、`auto`、`powered`、`conditionMet`、`conditional`、`TrackOutput`），与 `PlayWorld::block_entity_nbt` 的 `to_vec("", &entity.to_nbt())` 同格式；`conditional` 为状态属性镜像，落盘以方块状态为准。
- `src/behavior.rs`：计划刻 `payload` 位布局：位 0 `TRIGGER_POWERED`，位 1 `TRIGGER_CONDITION_MET`，位 8..32 连锁深度。`ChainPulse` 帧（`FrameChannel::Effect`，`QCP1`）携带 `facing`、`condition_met`、`submitted`、`depth`，由宿主沿 `facing` 解析并校验下一块地址。
- 核心命令树执行后，宿主调用 `CommandBlockBehavior::record_execution_result(ctx, address, success)` 回写权威 `SuccessCount`；条件方块上游成功判定由 `mark_condition_met_from_upstream(ctx, address, upstream_success)` 写入 `conditionMet`。

## 顶替与配置

- `on_register` 从核心服务注册表取用 `SharedBehaviorRegistry`（即 `RwLock<BlockBehaviorRegistry>`，宿主以 `Arc<SharedBehaviorRegistry>` 提供并与 `PlayWorld` 共用），以 `qexed.cmd.block` 归属注册全部 36 个状态 ID；
- 第三方以其他 `plugin_id` 注册相同 ID 即顶替；`ctx.on_cleanup` 调用 `unregister_plugin("qexed.cmd.block")` 卸载恢复下层归属或核心默认行为；
- 配置经核心 `PluginConfigRead` 定向推送规范化 JSON（配置名 `qexed_cmd_block`，默认模板 `config/qexed_cmd_block.toml` 仅作文档/默认值参考）：

```json
{
  "enable_command_blocks": true,
  "max_commands_per_tick": 64,
  "max_chain_length": 65536,
  "auto_default": true
}
```

`max_commands_per_tick` 收敛到 `1..=256`（与 `REDSTONE_TICK_BUDGET` 对齐，仅统计当前 tick，tick 变化即重置）；`max_chain_length` 收敛到 `1..=65536`。非法 JSON 与错误事件 `log::warn!` 后保留当前配置。插件不依赖 `toml` / `toml_edit` / `qexed_toml`，`qexed_config` 1.0.0 冻结仅用于声明 schema 元数据；不使用 `println` 系宏。

## 接线点（待主会话验证）

1. **服务端注册（`qexed_server`）**：把 `QexedCmdBlockPlugin::manifest()` 与 `Box::new(QexedCmdBlockPlugin::new())` 加入内置静态插件集合，并在内核 `ServiceRegistry` 提供与 `PlayWorld` 共用的 `Arc<RwLock<BlockBehaviorRegistry>>`（`SharedBehaviorRegistry`）；由核心 `PluginConfigHost` 负责 `qexed.cmd.block` 的 `qexed_cmd_block.toml` 解析并发布 `PluginConfigRead`。
2. **PlayWorld 挂载**：`PlayWorld` 已有 `block_behavior_registry: RwLock<BlockBehaviorRegistry>` 与 `impl BlockContext`，需确保与上述共享句柄一致；并在 `block_entities::block_entity_type_for_id` 增加 `minecraft:command_block` 类型以支持命令方块实体 NBT 往返（本 crate 未修改 `qexed_play_world`）。
3. **命令执行闭环**：宿主消费 `PlayWorld::block_behavior_command_requests()` 中的 `EmitCommand` 请求，按核心权限与命令树执行，随后调用 `record_execution_result` 回写 `SuccessCount`，并解析 `ChainPulse` 帧沿 `facing` 驱动下一块连锁命令方块；邻块供电与红石信号强度以核心红石求值器为准。

## 限制

- **不实现命令解析、权限判定与命令树执行**：所有命令经 `EmitCommand` 声明式提交，玩家/实体权限、op 判定、命令反馈仍由核心决定。
- `BlockContext` 不提供坐标偏移构造，插件无法直接读取「后方方块」NBT：条件模式读取自身 NBT `conditionMet` 或计划刻 `TRIGGER_CONDITION_MET`，由宿主通过 `mark_condition_met_from_upstream` 与 `ChainPulse` 完成跨块桥接。
- 邻块红石供电在 `on_neighbor_changed` 中依据 `static_facts(neighbor_state_id).is_signal_source` 保守判定；精确红石线功率由核心红石求值器在计划刻 `payload` 中给出。
- 不触碰运行中的 5 服与用户游戏窗口；未 commit/push；未修改任何现有文件。

## 验收

```bash
cargo test -p qexed_cmd_block --offline
cargo clippy -p qexed_cmd_block --all-targets --offline -- -D warnings
```

`tests/command_block_behavior.rs`（12 项）+ `tests/plugin_lifecycle.rs`（3 项），覆盖：36 个状态 ID 与核心静态表一致性、三类触发条件、1 tick 调度、`auto` / 条件模式与成功计数、`EmitCommand` 内容与来源、红石强弱信号、NBT 往返与破坏读取、顶替与卸载恢复、禁用与预算上限、配置热更新与边界收敛、批量计划刻确定性与连锁深度上限、插件生命周期与清单。
