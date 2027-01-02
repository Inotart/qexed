# `qexed_time`（默认内置时间插件，MIT）

- 插件 ID：`qexed.time`
- 运行时：`runtime = "static"`
- 清单：`crates/plugin/qexed_time/plugin.toml`（经 `include_str!` 内嵌，声明服务 `qexed:time`）
- 配置名：`time`（核心经 `PluginConfigRead` 推送规范化 JSON；本插件不使用任何 TOML 库）

本插件把游戏时间模型、779 `ClientboundSetTimePacket` 编解码与 `/time` 指令封装为可独立测试、可被第三方顶替的内置 MIT 插件。无核心配置事件时保持原版默认语义（`game_time = 0`、`tick_rate = 1.0`、`doDaylightCycle = true`）。

---

## 1. 原版依据

| 依据 | 对应实现 |
| --- | --- |
| `joined-26.4.1.jar`：`net.minecraft.commands.Commands#time` / `TimeCommand`、`ServerLevel#setDayTime` / `advanceTime`、`ClientboundSetTimePacket.STREAM_CODEC` | `command.rs` 子命令与文案、`clock.rs` 的 `set`/`add`/`tick`、`codec.rs` 779 帧 |
| `crates/status/qexed_play_world/src/commands.rs:728,839-861,1271-1272` | `day=1000` / `noon=6000` / `night=13000` / `midnight=18000`，兼容 `morning`/`sunset`/`sunrise` 与原始 tick |
| `crates/status/qexed_play_world/src/world/external_commands.rs:605-624`、`src/world/session.rs:455-466`、`src/codec.rs:529-547` | `set_time_payload(ticks, Some((0, ticks, 0.0, 1.0)))`；clock holder id = 0、`ClockNetworkState(totalTicks, partialTick, rate)` |
| Minecraft Wiki [Daylight cycle](https://minecraft.wiki/w/Daylight_cycle)、[Time command](https://minecraft.wiki/w/Commands/time) | `day_time = game_time % 24000`、`day = game_time / 24000`；`doDaylightCycle` 仅门控自然推进 |
| 顶替语义参考 `qexed_brand` / `qexed_permission` | 默认兜底 → 第三方按优先级顶替 → `on_cleanup` 自动恢复 |

### 时间模型（`src/clock.rs`）

- `game_time`：世界总 tick（单调，等价于 `LevelData#gameTime` / `/time query game`）。
- `day_time`：`game_time.rem_euclid(24000)`（`0..=23999`，等价于 `/time query daytime`）。
- `day`：`game_time.div_euclid(24000)`（等价于 `/time query day`）。
- `set`：保持 `day` 不变，只把 `day_time` 置为目标值，即 `game_time = day * 24000 + day_time`；
  因此 `/time set day` 在第 3 天会把时间设为 `3 * 24000 + 1000`，不会把天数重置为 0。
- `add`：在 `game_time` 上累加 delta（允许负数跨天，下限夹取到 0），自然同步 `day_time` 与 `day`。
- `tick()` / `advance(delta)`：受 `advance_time`（gamerule `doDaylightCycle`）门控；
  指令与服务发起的 `set`/`add` 即使 `doDaylightCycle=false` 仍然生效（与原版一致）。
- `tick_rate`：26.4.1 `ClockNetworkState.rate`，默认 `1.0`；配置非有限/非正回退 `1.0`，上限 `100.0`；
  `doDaylightCycle=false` 时下发 `rate = 0.0`。

---

## 2. 指令契约（`src/command.rs`）

注册到 `CoreSdk::register_server_command` 的命令名为 `time`：

```text
/time set <day|noon|night|midnight|ticks> | add <ticks> | query [day|daytime|game]
```

| 子命令 | 语义 | 响应文本（原版 `commands.time.*`） |
| --- | --- | --- |
| `set <preset\|ticks>` | 保持天数、设置 `day_time`（tick 按 `rem_euclid(24000)` 归一） | `Set the time to <day_time>` |
| `add <delta>` | 在 `game_time` 上累加（可负） | `Added <delta> to the time` |
| `query [day\|daytime\|game]` | 默认 `daytime`；无参数维持既有 `/time query` 口径 | `The time is <value>` |
| 其他 / 缺参 | 不修改时间 | 返回 `USAGE` 字符串 |

`ServerCommand::with_arg_candidates(command::arg_candidates)` 提供 Tab 候选：
- 一级：`set`、`add`、`query`；
- `set` 二级：`day`、`noon`、`night`、`midnight`；
- `query` 二级：`day`、`daytime`、`game`；
- `add` 二级：无候选（数值由客户端输入）。

---

## 3. 779 帧契约（`src/codec.rs`）

`SetTimePacket` 为纯函数编解码（不依赖线格式 crate、不访问网络）：

```text
i64 game_time                       # 8 字节大端
VarInt clock_updates                # 条目数（0..=32）
for each:
    VarInt clock_holder             # overworld = 0
    VarLong total_ticks
    f32 partial_tick (BE bits)
    f32 rate (BE bits)
```

- `world_clock: Option<WorldClockState>` 为第一条（通常主世界）时钟更新；
  `additional_clocks: Vec<WorldClockState>` 保留其余更新，支持多时钟帧无损往返。
- 与 `qexed_play_world::codec::set_time_payload` 对齐的 779 基准字节：
  - `game_time=1000, clock=Some((0, 1000, 0.25, 1.0))` → `00000000000003e80100e8073e8000003f800000`
  - `game_time=6000, clock=None` → `000000000000177000`（与 `golden_779.tsv` 中 `ClientboundSetTimePacket(6000L, Map.of())` 一致）
- 截断、VarInt/VarLong 越界、条目数越界或尾随字节均返回 `None`，不 panic。

---

## 4. 服务契约（`src/hook.rs`）

内核服务类型 `qexed_time::hook::TimeService`（清单服务名 `qexed:time`）：

- 查询：`snapshot()`、`query(TimeQuery)`、`packet()`、`clock()`、`active()`、`active_provider()`；
- 修改：`set(TimePreset)`、`add(i64)`、`tick()`、`advance(i64)`、`set_game_time(i64)`、`set_tick_rate(f32)`、`set_advance_time(bool)`、`execute(TimeAction)`；
- 订阅：`subscribe(listener)` / `subscribe_fn(|before, after| ...)` → `TimeListenerId`；`unsubscribe(id)` / `clear_listeners()`；
  监听器签名 `Fn(TimeSnapshot, TimeSnapshot)`（变化前、变化后），仅在状态实际变化时于锁外回调，可安全重入服务。
- 顶替：`TimeHook { snapshot, execute, query(默认) }`；
  `register_default` 注册默认兜底（`qexed.time`），第三方用 `register` / `register_with_priority(priority)` / `TimeService::install(ctx, hook)`
  注册常规 hook 即短路顶替（数值越大越优先，同优先级后注册优先）；`remove_plugin` / `unregister` / `on_cleanup` 后默认兜底自动恢复。
  即使全部 hook 被移除，仍有内核级 `DefaultTimeHook` 兜底，服务永不为空。

```rust
use qexed_time::clock::{TimePreset, TimeQuery};
use qexed_time::hook::{TimeHook, TimeService};

// 第三方插件在 on_register 中顶替 /time 语义：
TimeService::install(ctx, std::sync::Arc::new(MyTimeHook))?;
```

### 配置（`src/config.rs`）

核心 `PluginConfigRead` 中 `name = "time"`、`content` 为规范化 JSON（全部字段可省略）：

| 字段 | 默认 | 语义 |
| --- | --- | --- |
| `game_time` | `0` | 初始总 tick，**仅当配置值 > 0 时在 `on_register` 应用**（`0` 表示不覆盖宿主注入的时钟）；运行期热更新不会重置当前世界时间 |
| `tick_rate` | `1.0` | 779 时钟 `rate`；非有限/非正回退 `1.0`，上限 `100.0` |
| `advance_time` | `true` | gamerule `doDaylightCycle`；`false` 时自然 tick 冻结、下发 `rate = 0.0` |

解析失败或核心读取报错时 `log::warn!` 并保留先前配置；`PluginConfigSave` 可请求核心持久化。`qexed_config::Config` 1.0.0 仅实现 `PATH` / `NAME` 元数据，不读盘、不依赖 TOML 库。

---

## 5. 主会话接线点（本 crate 不修改现有文件）

由主会话统一完成以下替换/接线：

1. `crates/plugin/qexed_server/Cargo.toml` 增加 `qexed_time = { path = "../qexed_time" }`（或 workspace 依赖），
   `src/main.rs` 在 `StaticLoader` 中 `loader.register_builtin(QexedTimePlugin::manifest(), || Box::new(QexedTimePlugin::new()))?;`
   （与 `QexedPermissionPlugin` 同处内置插件注册段；`PluginManager` 已自动提供 `CoreSdk`）。
2. `crates/status/qexed_play_world/src/commands.rs`：把 `"time"` 分支（839-861 行）及 `help_lines()`（728 行）的 `/time` 入口委托给
   `qexed_time::command::parse_args` / `qexed_time::TimeService`，或由宿主把 `TimeService` 注入 PlayWorld 后统一转发；
   保留现有 `Command::TimeSet` / `TimeAdd` / `TimeQuery` 作为过渡桥时，注意 `TimeSet` 由 `rem_euclid` 改为保持天数的 `set` 语义。
3. `crates/status/qexed_play_world/src/world/external_commands.rs:605-624`：`TimeSet` / `TimeAdd` / `TimeQuery` 的响应文案与
   `PACKET_SET_TIME` 载荷改为来自 `TimeService::execute` 与 `TimeService::packet()`，使指令、监听器与 779 帧共用同一权威时钟；
   `src/world/session.rs:455-466` 的 25-tick 同步与 `src/world/streaming.rs:148-150` 的入服初始帧同样改用 `TimeService::packet()`。
4. gamerule `doDaylightCycle` 变更时同步 `TimeService::set_advance_time(...)`（`src/rules.rs` 的 `doDaylightCycle` 项）。

---

## 6. 限制与注意事项

- 本 crate **不直接读写** `time.toml` 或任何存档；配置文件 I/O、TOML 解析与持久化由核心独占，插件仅经事件消费/请求 JSON。
- 本插件提供的是**权威时钟模型**与命令/帧编解码，不直接接管 `PlayWorld` 的 tick 循环或网络连接；实际广播需主会话按第 5 节接线。
- `ServerCommand` 注册的是控制台/RCON 文本命令；游戏内 `ServerboundChatCommand` 与 `PACKET_COMMAND_TREE` 仍需主会话通过 `commands.rs` 桥接。
- 帧编解码按 779 口径实现，`world_clock` 为 `Option<WorldClockState>`（首条更新），多时钟帧通过 `additional_clocks` 保留；
  旧协议投影仍由 `qexed_translate` 负责。
- 不使用 `println!` / `print!` / `eprintln!` / `eprint!` 系宏（workspace `clippy::disallowed_macros = "deny"`），诊断使用 `log::*`；全文件 LF。

---

## 7. 验收命令

```bash
cargo test -p qexed_time --offline
cargo clippy -p qexed_time --all-targets --offline -- -D warnings
```
