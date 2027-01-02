# qexed_block_behavior

方块**行为**插件化核心契约与宿主门面。仅定义同步、确定性的 ABI；**不接入生产路径**、不改动 `qexed_block` 静态状态表、不触碰运行中的服务器。

## 分层边界

| 层 | 归属 | 说明 |
|---|---|---|
| 静态方块状态表 | 核心 `qexed_block` | 26.4.1 / 协议 779，37,840 个 `block_state_id`、1,311 个 `BlockKind`，含硬度、发光、碰撞、掉落、红石导体等静态事实；**绝不让插件处理或修改** |
| 区块流式加载与卸载 | 核心 `PlayWorld` | 维度与坐标校验、世界高度边界、区块加载状态；插件仅拿到核心签发的 `BlockAddress` |
| 持久化 | 核心 | 区块与方块实体落盘/加载，插件不接触存储后端 |
| 权限与命令树 | 核心 | 命令解析与执行；插件只提出 `BehaviorAction::EmitCommand` 声明式请求 |
| 方块行为 | 插件（实现 `BlockBehavior`） | 红石、命令方块、酿造台等；按 `block_state_id` 路由，返回纯数据 `BehaviorOutcome` |

本 crate 对 `qexed_block` 的依赖**仅用于只读查询**：`STATE_COUNT` / `BLOCK_COUNT` 容量校验与 `static_facts(state_id)` 只读事实门面（`BlockContext::static_facts` 默认实现）；没有、也不提供任何修改静态表的入口。

## 4 crate 门面解耦

行为插件涉及 `block` / `item` / `entity` / `play_world` 时，**不横向依赖多个 crate**：宿主在 `PlayWorld` 实现一次 `BlockContext`，以 `&dyn BlockContext` 统一注入。

```
qexed_play_world (宿主)
  └─ impl BlockContext ──► &dyn BlockContext ──► Arc<dyn BlockBehavior>（插件）
                                                    │
                                        BehaviorOutcome { actions, schedule_ticks, handled }
                                                    ▼
                                        宿主按序执行 / 入队下一 tick
```

`BlockContext` 的最小受控能力：

| 能力 | API | 受控约束 |
|---|---|---|
| 状态读写 | `state_id` / `set_state_id` | 地址必须是核心签发的 `BlockAddress`；`state_id < STATE_COUNT`；不涉及静态表本身 |
| 方块实体 NBT | `block_entity_nbt` / `set_block_entity_nbt` | 不透明序列化字节 `&[u8]` / `Option<Vec<u8>>`，核心负责反序列化与持久化 |
| 物品栈 | `item_stack_bytes` / `deduct_item` | 只传 `ActorRef` + `ItemSlotRef` 不可变句柄和编码字节，不暴露内部 `ItemStack` |
| 红石计划刻 | `schedule_tick(ScheduledTick)` | 同步入宿主 tick 队列；不走异步/进程桥 |
| 音效/粒子/发帧 | `emit_output(OutputEvent)` | `Sound` / `Particles` / `Frame`，音量与音高为定点百分比保证确定性 |
| 静态事实（只读） | `static_facts(state_id)` | 委托 `qexed_block::meta`，无修改入口 |

## `BlockBehavior` 与 `BlockBehaviorRegistry`

- `BlockBehavior`：`on_placed` / `on_broken` / `on_neighbor_changed` / `on_use` / `on_scheduled_tick` / `on_random_tick` / `strong_power` / `weak_power`；全部默认空实现，只覆写关心的钩子。
- `BehaviorOutcome { actions, schedule_ticks, handled }`：纯数据、可重放、同步确定性，不依赖 tokio / IPC。
- 归属与顶替：
  - `DefaultBehavior` 为核心兜底；`CORE_PLUGIN_ID = "core"` 为插件保留名（拒绝注册）。
  - 每个 `state_id` 持有「顶替栈」（栈底 → 栈顶）；不同 `plugin_id` 注册同一 ID 即压栈顶替，同插件重复注册则原地替换自身旧条目。
  - `resolve` 取栈顶；`registered_owner` / `ownership_stack` 可查询归属。
  - `unregister_plugin(plugin_id)` 从所有栈移除该插件，返回受影响的升序 ID，并**自动恢复**下层插件或核心默认行为。
  - `register` 全量预校验（非空归属、非保留名、非空 ID 列表、ID 均 `< 37,840`），失败无副作用。
- 批量计划刻：`process_scheduled_ticks(&self, ctx, Vec<ScheduledTick>)`
  - 默认 `REDSTONE_TICK_BUDGET = 256`（每 tick 预算门禁），超预算返回 `BatchError::BudgetExceeded`；
  - 含越界 `state_id` 返回 `BatchError::InvalidStateId`，**原子拒绝**，不执行任何行为；
  - 按 `ScheduledTick` 字段声明顺序 `(tick, priority, sequence, address, state_id, payload)` 稳定排序，`sequence` 由宿主入队时赋予，注册表**不持有跨帧计数器**；
  - 种子由纯函数 `deterministic_seed(&tick)` 派生，无全局 RNG；
  - 注册表所有分发方法只取 `&self`，只持有配置（默认行为、归属栈、预算），**不持有跨帧可变全局状态**。

## 迁移示例

`src/examples.rs` 给出三个最小示例（用于说明迁移范式，不追求 26.4.1 全量玩法 parity）：

1. **红石线** `RedstoneWireBehavior`
   - 宿主按 `qexed_block` 静态表注入 `state_by_power: [u32; 16]`（只读）；`weak_power` 按状态反查强度，`strong_power = 0`。
   - `on_neighbor_changed` / `on_placed` 产生同步计划刻；`on_scheduled_tick` 按强度衰减 1，输出 `SetState` + `OutputEvent::Sound` + 下一跳 `ScheduledTick`。
   - 通过 `process_scheduled_ticks` 的确定性排序与 256/tick 预算门禁进入红石热路径。
2. **命令方块** `CommandBlockBehavior`
   - `on_placed` 写入默认命令方块实体 NBT（示例编码 `b'C' + UTF-8`，生产使用 `qexed_nbt`）。
   - `on_use` / `on_neighbor_changed` / `on_scheduled_tick` 读取 NBT 并返回 `BehaviorAction::EmitCommand`，由核心命令树与权限系统执行。
3. **酿造台** `BrewingStandBehavior`
   - `on_use` 写入最小 NBT（剩余 tick + `ActorRef` + `ItemSlotRef`）并产生计划刻。
   - `on_scheduled_tick` 每 tick 递减；完成时通过 `ctx.item_stack_bytes` / `ctx.deduct_item` 查询并原子扣减原料句柄，输出更新 NBT、`DropItem`（不透明物品栈字节）、粒子与音效。

## 同步与批量约束

- 所有钩子、门面与注册表方法均为同步函数；禁止 tokio、异步等待、进程桥与跨帧可变全局状态。
- 输出尽量表达为 `BehaviorOutcome` 的纯数据动作，由宿主按确定性顺序执行；需要即时读写的受控能力走 `&dyn BlockContext`。
- `OutputEvent` 使用定点整数（音量/音高百分比）而非浮点，保证 `Eq`/`Ord` 与重放一致。
- `BlockAddress` 不提供坐标偏移构造；邻块地址必须由核心校验后经事件传入。

## 接线点与限制

- **接线点（主会话后续完成）**：在 `crates/status/qexed_play_world` 实现 `BlockContext`（将 `&self` 映射到核心已校验的坐标/维度、区块状态、`qexed_nbt` 与 `qexed_item` 的不透明字节编解码、红石计划刻队列、音效/粒子/发帧通道），持有 `BlockBehaviorRegistry`，在放置/破坏/邻块更新/交互/计划刻/随机刻/红石取信号处调用注册表分发，并按 `BehaviorOutcome` 顺序执行动作。
- **本次限制**：仅交付契约、门面、注册表、三类最小示例与集成测试；**未修改任何现有文件、未接入生产路径、未 commit/push**。
- **配置合规**：插件如需配置，走核心事件与 `qexed_config` 1.0.0 冻结契约；本 crate 不依赖 `toml` / `toml_edit` / `qexed_toml`。
- 静态插件不使用 `println` 系宏（workspace `clippy::disallowed_macros = "deny"`）；LF 换行；MIT 许可。

## 验收

```bash
cargo test -p qexed_block_behavior --offline
cargo clippy -p qexed_block_behavior --all-targets --offline -- -D warnings
```

`tests/behavior_registry.rs` 共 12 项测试：按 ID 路由、默认兜底、顶替与卸载恢复、批量计划刻顺序确定性、超预算安全拒绝、静态状态表只读约束、红石/酿造台/命令方块最小行为、越界原子拒绝、`&self` 无跨帧状态、插件级卸载范围。
