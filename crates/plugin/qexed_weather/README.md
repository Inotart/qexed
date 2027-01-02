# qexed_weather

默认内建 MIT 天气插件（`id = "qexed.weather"`、`runtime = "static"`、`services = ["qexed:weather_service"]`）。

把天气状态机、协议 779 天气同步帧与 `/weather` 指令从 `qexed_play_world` 抽出为可替换服务，保持 26.4.1 原版周期与强度口径，并提供默认兜底 → 第三方按优先级顶替 → `on_cleanup` 自动恢复的语义。

## 原版依据（`joined-26.4.1.jar` 实测）

| 项 | 26.4.1 真实实现 |
|---|---|
| 天气状态持久化 | `net.minecraft.world.level.saveddata.WeatherData`：`clear_weather_time`、`rain_time`、`thunder_time`、`raining`、`thundering` |
| 周期常量 | `net.minecraft.server.level.ServerLevel`：`RAIN_DELAY = UniformInt.of(12000, 180000)`、`RAIN_DURATION = UniformInt.of(12000, 24000)`、`THUNDER_DELAY = UniformInt.of(12000, 180000)`、`THUNDER_DURATION = UniformInt.of(3600, 15600)` |
| 周期与插值 | `ServerLevel#advanceWeatherCycle`：每 tick 倒计时；`rainLevel`/`thunderLevel` 每 tick ±`0.01f`，clamp 到 `[0, 1]`；游戏规则 `ADVANCE_WEATHER`（`doWeatherCycle`） |
| 指令 | `net.minecraft.server.commands.WeatherCommand`：`weather clear|rain|thunder [duration]`，`TimeArgument.time(1)`，缺省时长分别采样 `RAIN_DELAY` / `RAIN_DURATION` / `THUNDER_DURATION`；`MinecraftServer#setWeatherParameters(int,int,boolean,boolean)` |
| 响应文本 | `assets/minecraft/lang/en_us.json`：`commands.weather.set.clear` = `Set the weather to clear`；`.rain` = `Set the weather to rain`；`.thunder` = `Set the weather to rain and thunder` |
| **真实 779 天气包** | **`net.minecraft.network.protocol.game.ClientboundGameEventPacket`**（`minecraft:game_event`，协议 779 客户端包 id `40`）。**26.4.1 jar 中不存在 `ClientboundSetWeatherPacket`** |

`ClientboundGameEventPacket.STREAM_CODEC` 线格式：`event:u8` + `param:f32 BE`（共 5 字节载荷，含 VarInt 包 id 共 6 字节）。天气相关 `Type.id`：

- `1` `START_RAINING`（客户端 `ClientPacketListener#handleGameEvent` 调 `setRainLevel(0.0F)`）
- `2` `STOP_RAINING`（26.4.1 字节码调 `setRainLevel(1.0F)`，**语义倒置**）
- `7` `RAIN_LEVEL_CHANGE`（`ClientLevel#setRainLevel(param)`）
- `8` `THUNDER_LEVEL_CHANGE`（`ClientLevel#setThunderLevel(param)`）

因 `STOP_RAINING` 在 26.4.1 会将客户端雨强置为 `1.0`，本插件在 `Clear` 时按 `STOP_RAINING` → `RAIN_LEVEL_CHANGE(0.0)` → `THUNDER_LEVEL_CHANGE(0.0)` 顺序发送，确保最终雨强严格为 `0`（`clear` 立即停雨）。`src/codec.rs` 严格拒绝截断、尾随字节、未知事件 id、NaN/Inf/越界强度及非 0 的 START/STOP 参数。

## 模块与接口契约

- `src/weather.rs`：`Weather::{Clear,Rain,Thunder}`、`from_name`（含别名 `sun`/`storm`）、`WeatherRng`（固定种子 SplitMix64，确定性 `UniformInt` 采样）、`WeatherState::set_weather(kind, ticks, rng)` 返回 `WeatherTransition { frames, state }`、`tick(rng)` 推进倒计时与强度插值、`frames_for_join()`；`WeatherHost` 为维度准入与生物群系降雪条件宿主接口（默认 `DefaultWeatherHost` 不假定降雪群系）。
- `src/codec.rs`：`WeatherEvent` / `WeatherFrame` 严格实现 `ClientboundGameEventPacket.STREAM_CODEC` 编解码与 779 VarInt 包帧。
- `src/command.rs`：`parse_weather_args` 兼容裸整数秒（×20 tick，与既有 `qexed_play_world` 一致）与原版 `t`/`s`/`d` 后缀；`response_text` 返回原版英文响应；`weather_arg_candidates` 提供 `clear|rain|thunder` Tab 候选。
- `src/service.rs`：`WeatherHook` trait（`snapshot` / `set_weather` / `tick` / `frames_for_join` / `clear_immediately`）、`WeatherService`（内置服务，与配置句柄联动）、`WeatherRegistry`（默认兜底 + `priority` 顶替，数值越大越优先、同优先级后注册优先）与待广播帧队列 `drain_frames()`。
- `src/config.rs`：`WeatherConfig` 经 `qexed_kernel::PluginConfigRead` 定向推送 JSON；`qexed_config` 1.0.0 仅冻结元数据 `PATH = "config"`、`NAME = "weather"`。本 crate **不依赖 `toml` / `toml_edit` / `qexed_toml`**，不直接读写配置文件，不使用 `println` 系宏（诊断用 `log::*`）。

| 配置字段 | 默认 | 语义 |
|---|---|---|
| `do_weather_cycle` | `true` | 对应原版 `doWeatherCycle` 游戏规则 |
| `natural_cycle` | `true` | 是否允许插件自然切换天气（关闭后 `/weather` 仍生效） |
| `thunder_chance_pct` | `25` | 自然转雷暴概率，收敛到 `0..=100` |
| `seed` | `2641` | 自然天气固定种子，保证测试可复现 |

## 插件生命周期与顶替

`QexedWeatherPlugin::on_register`：

1. 经 `ctx.provide` 发布 `WeatherRegistry` 与 `WeatherService`；
2. 以 `register_default("qexed.weather", DefaultWeatherHook)` 注册兜底；
3. 订阅核心 `PluginConfigRead` 热更新配置；
4. 通过 `CoreSdk::register_server_command` 注册 `weather`（`.with_usage`、`with_arg_candidates`）；
5. `ctx.on_cleanup` 退订配置、注销命令、移除默认注册、清空待广播帧并 `service.reset()`。

第三方插件顶替示例：

```rust
use std::sync::Arc;
use qexed_weather::{WeatherHook, register_weather_hook_with_priority};

// 在第三方插件 on_register 中：
register_weather_hook_with_priority(ctx, 10, Arc::new(MyWeatherHook))?;
```

卸载时自动 `unregister(&plugin_id)`，恢复次高优先级或内置默认。

## 主会话接线点

本 crate 不修改任何现有文件，主会话统一接线：

1. `crates/plugin/qexed_server/src/main.rs`：把 `qexed_weather::QexedWeatherPlugin` 加入内建静态插件列表；
2. `crates/status/qexed_play_world/src/commands.rs`（`/weather` 解析与 Tab 补全，约 172-173、643-645、1082-1100 行）与 `src/world/external_commands.rs`（`set_weather_for`，约 1095 行）：将 `/weather` 入口委派给 `WeatherRegistry` / `WeatherService`；
3. 每 tick 调用 `registry.tick()`（或 `service.tick()`），把返回的 `WeatherTransition::encode_frames()` 广播给在线玩家，玩家入服时下发 `frames_for_join()`；
4. 命令执行后调用 `registry.drain_frames()` 广播待发送帧。

## 限制

- 不实现降水粒子生成、雷电实体与雷击伤害（仅天气状态机、强度与 779 同步帧）；
- 自然切换在 `Weather::Thunder` 到期时简化为 `Weather::Clear`（26.4.1 `WeatherData` 的 `rain_time`/`thunder_time` 相互独立，本状态机以单一 `remaining_ticks` 表示当前天气）；
- 生物群系降雪形态由宿主通过 `WeatherHost` 提供，默认实现始终返回 `false`；
- 尚未在主会话中接线，需主会话验证真实 5 服与客户端表现。

## 验证

```bash
cargo test -p qexed_weather --offline
cargo clippy -p qexed_weather --all-targets --offline -- -D warnings
```
