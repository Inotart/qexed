# qexed_furnace

默认内建 MIT 熔炼插件（`id = "qexed.smelting"`，`runtime = "static"`），负责普通熔炉 / 高炉 / 烟熏炉的烧制逻辑，并把稳定的操作契约留给未来的「物品传输插件」及其他第三方插件。

## 设计边界

- **共享契约在 `qexed_play_world::furnace`**：`SmeltingProvider`、`SmeltingRegistry`、`SmeltingOutcome`、`InsertResult`、`ExtractResult` 均定义在 `qexed_play_world`，避免插件 → 世界层的反向依赖。
- **26.4.1 零回归**：配方表、燃料时长、熔炼经验、`COOK_TIME_TICKS = 200`、高炉/烟熏炉 2 倍速以及 `OpenScreen`/`ContainerSetContent`/`ContainerSetData` 线格式仍由 `qexed_play_world::furnace` 单一持有；`DefaultSmeltingProvider` 直接委托这些函数，结果逐字节等价。
- **新规**：不依赖 `toml`/`toml_edit`/`qexed_toml`（仅通过 `PluginManifest::parse_toml` 读取内嵌清单）；未来配置一律经核心 `PluginConfigRead` 读取规范化 JSON；禁止 `println`/`eprintln` 等标准输出宏。

## `SmeltingProvider` 契约

| 方法 | 语义 |
|---|---|
| `recipe_for_input(kind, item_id) -> Option<SmeltingOutcome>` | 按炉型过滤的配方查询，返回 `{ result: ItemStack, cook_time, experience }` |
| `fuel_ticks(&ItemStack) -> i32` | 燃料刻数；不可燃为 0 |
| `experience_for_output(output_id) -> f32` | 取走产物时奖励的经验（应与 `SmeltingOutcome.experience` 对自定义产物保持一致） |
| `tick_furnace(kind, &mut FurnaceState) -> bool` | 推进指定炉型的 `Items`/`BurnTime`/`CookTime` 状态 1 tick，返回是否变化 |
| `insert_input(kind, &mut FurnaceState, ItemStack) -> InsertResult` | 投料槽插入，返回 `{ accepted, remainder }` |
| `insert_fuel(&mut FurnaceState, ItemStack) -> InsertResult` | 燃料槽插入，返回 `{ accepted, remainder }` |
| `extract_output(&mut FurnaceState, max_count) -> ExtractResult` | 产物槽抽取，返回 `{ taken, remainder }` |
| `open_frames(kind)` / `content_frame(...)` / `data_frames(...)` | 与现有协议帧逐字节兼容的下发帧 |

所有物品以 `ItemStack` 不透明句柄传递，不暴露协议字节，按槽位/数量明确返回实际转移量与剩余栈。

## 与未来「物品传输插件」联动

物品传输插件无需知道熔炉内部线格式，只需解析 provider 的转移报告：

```rust,ignore
use qexed_furnace::{FurnaceKind, FurnaceState, transfer_into_furnace, extract_output};
use qexed_play_world::ItemStack;

// 漏斗/管道向下方熔炉投递 1 个物品：先试输入槽，不可熔炼或满槽再试燃料槽
let report = transfer_into_furnace(FurnaceKind::BlastFurnace, &mut state, moving.clone());
let leftover = report.remainder; // 未装入部分继续留在漏斗或转投下一容器

// 从上方熔炉抽取产物（按数量，返回实际取出栈和槽内剩余栈）
let taken = extract_output(&mut state, 1).taken;
if !taken.is_empty() {
    // 放入目标容器
}

// 推进所有已注册熔炉：同一生效 provider 驱动 tick 与漏斗判定
let changed = qexed_furnace::tick_all(furnaces.iter_mut());
```

如需自定义转移策略（例如按标签匹配配方、限定每次最多转移 N 个），可以直接实现 `SmeltingProvider` 并按优先级注册（见下）。

## 顶替语义与优先级

1. `QexedFurnacePlugin::on_register` 经核心 `ctx.provide` 发布 `SmeltingRegistry` 与 `dyn SmeltingProvider`，并以 `DEFAULT_SMELTING_PRIORITY = 0` 注册 `DefaultSmeltingProvider` 作为兜底。
2. 第三方插件取得 `SmeltingRegistry`（`ctx.require::<SmeltingRegistry>()` 或 `SmeltingRegistry::global()`）后按 `plugin_id` + `priority` 注册自己的 provider：
   ```rust,ignore
   use std::sync::Arc;
   use qexed_play_world::furnace::{SmeltingRegistry, THIRD_PARTY_SMELTING_PRIORITY};

   SmeltingRegistry::global().register(
       "my.smelting",
       THIRD_PARTY_SMELTING_PRIORITY, // 100 > 默认 0
       Arc::new(MySmeltingProvider),
   );
   ```
3. `SmeltingRegistry::effective()` 按 `(priority, 注册序)` 取最高者：高优先级顶替低优先级；同优先级后注册者胜。`PlayWorld` 的烧制入口与 `qexed_furnace::api` 全部读取同一生效 provider。
4. 第三方卸载时调用 `SmeltingRegistry::unregister("my.smelting")` 即恢复到下一优先级的 provider；若所有 provider 均被移除（包括 `qexed.smelting` 自身卸载），`PlayWorld` 直接回退 `qexed_play_world::furnace` 的现有默认实现，零回归。
5. `QexedFurnacePlugin` 的 `on_cleanup` 负责调用 `registry.unregister("qexed.smelting")`；核心宿主同时回滚 `ctx.provide` 注册的服务。

## 测试与验证

```powershell
cargo test -p qexed_play_world --lib --test furnace_plugin -p qexed_furnace --offline --locked
cargo clippy -p qexed_play_world -p qexed_furnace --all-targets --offline --locked -- -D warnings
```
