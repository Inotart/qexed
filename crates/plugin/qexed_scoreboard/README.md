# qexed_scoreboard（MIT）

默认内建计分板插件（`id = "qexed.scoreboard"`、`runtime = "static"`），对应
`.opencode/docs/v4-lobby-gap-audit.md` 的 **E9（`SetSidebar`）最小扩展提案**。
依据 MC Wiki（Java Edition 26.4.1）：

- <https://minecraft.wiki/w/Scoreboard>（sidebar 最多显示 15 个最高分条目；objective 单字名；`sidebar.team.<color>` 显示槽）
- <https://minecraft.wiki/w/Commands/scoreboard>（objective 字符集 `A-Z a-z 0-9 - + . _`；32 位整数分数）

## 1. 范围与边界（如实标注）

本 crate 是**独立可编译、可测试的插件与纯函数协议库**，尚未接入运行中的服务端：

- **未接入 `qexed_play_world::codec`**：779 帧编解码以纯函数产出（`Frame { packet_id, payload }`），
  等待主会话把 4 类帧移入宿主 codec 并在 Play 会话出站阶段下发；
- **未接入 `HookRegistry` / `ExternalAction::SetSidebar` 派发**：`SetSidebar` / `ClearSidebar`
  动作构造器已就绪，等待主会话定义 E9 动作并在 `pw/world/external_meta.rs` 消费；
- **未同步 764..=777 旧协议投影**：新增 `set_objective` / `set_display_objective` /
  `set_score` / `reset_score` 帧必须同步加入 `translate/steps/legacy_play.rs::project_play_clientbound`
  白名单与投影器，否则旧版客户端可能解码失败；本 crate **没有**宣称已兼容 764..=777；
- **队伍仅模型范围**：`Team` / `TeamColor` / `TeamRule` 提供数据结构与校验，
  不生成 `ClientboundSetPlayerTeamPacket`；
- 行文本 ≤64 字符与 objective ≤16 字符是本插件/v4 风格保守约束（Vanilla 1.18 21w37a 起移除了命令侧硬长度上限，
  但 `FriendlyByteBuf.writeUtf` 仍有 32767 UTF-16 字符上限；侧栏只展示 15 行）。

## 2. 配置（核心独占 I/O 与解析）

`config/scoreboard.toml` 为默认配置模板，所有字段 `#[serde(default)]`：

```toml
enable = true
objective = "qexed_lobby"
title = "Qexed Lobby"
lines = [
    "Player: %player_name%",
    "Online: %online_players%/%max_players%",
    "",
    "Welcome to Qexed",
]
refresh_secs = 5
slot = "sidebar"

[extra_tokens]
# server = "lobby-1"
```

配置流转严格遵循核心配置门禁：

1. 核心独占 `<root>/plugins/qexed.scoreboard/config/scoreboard.toml` 的文件读写与 TOML 解析；
2. 核心把解析后的**规范化 JSON**通过 `qexed_kernel::config_events::PluginConfigRead`
   定向推送给 `qexed.scoreboard`；插件以 `ctx.subscribe_config_read` 订阅，仅用 `serde_json`
   消费结构化配置（不读文件、不解析 TOML、不直接依赖任何 TOML 解析/序列化库）；
3. 启动时 `on_register` 还可通过 `ctx.cached_config("scoreboard")` 预取核心缓存，并调用
   `ctx.request_config_read("scoreboard")` 主动请求一次推送；
4. 保存由 `qexed_scoreboard::save_config(ctx, &config)` 发布 `PluginConfigSave`（JSON），
   核心转换为 TOML 写盘并回发 `PluginConfigRead` 回执；
5. 非法 JSON、错误字段类型或越界值安全降级：保留上一次有效配置或内嵌默认，并记录 `log::warn!`。

`ScoreboardConfig` 实现了 `qexed_config` 1.0.0 的 `Config` trait 以声明路径/名称元数据
（`PATH = "plugins/qexed.scoreboard/config"`、`NAME = "scoreboard"`），不调用其文件读写方法。

### 原生占位符与自定义 token

渲染上下文 `PlaceholderContext` 使用 `qexed_plugin_api::NATIVE_PLACEHOLDER_DOCS` 的 9 个
原生 token（`%online_players%`、`%max_players%`、`%lobby_online_servers%`、
`%lobby_total_servers%`、`%lobby_servers%`、`%player_name%`、`%player_uuid%`、
`%player_language%`、`%player_dimension%`）及别名（`{online_servers}` / `{total_servers}` / `{servers}`）。
`[extra_tokens]` 仅补充 `%key%` 替换，不覆盖原生 token；未知 token 原样保留，且不做递归展开。
富文本 JSON 组件与 `§` 格式码经 `sanitize_rich_text` 安全降级为 ≤64 字符纯文本组件。

## 3. 可替换 hook 顶替与恢复语义

`ScoreboardHookRegistry` 通过 `PluginContext::provide` 暴露为服务 `qexed:scoreboard_hook`：

- `qexed.scoreboard` 以 `register_default(PLUGIN_ID, DefaultScoreboardHook)` 注册
  **默认/低优先级提供者**；
- 第三方插件实现 `ScoreboardHook`，在 `on_register` 中调用
  `ScoreboardHookRegistry::install(ctx, hook)`（或 `register` / `register_with_priority`）即顶替；
  优先级数值越大越优先，同优先级后注册优先，始终只选唯一主提供者；
- 第三方插件禁用/卸载时，`install` 自动挂接的 `on_cleanup` 注销该 hook，
  默认提供者**无需重启自动恢复**；
- 核心 `PluginConfigRead` 到达后共享配置句柄热更新，`DefaultScoreboardHook` 无需重注册即生效。

## 4. 26.4.1（779）帧编码依据

`javap -c -p -cp crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`
对官方 `STREAM_CODEC` 实机核对：

| 帧 | 779 id | 官方载荷顺序 |
|---|---:|---|
| `ClientboundSetObjectivePacket` | 109 | `writeUtf(name)` + `writeByte(method)`；method `0`/`2` 追加 `ComponentSerialization.TRUSTED_STREAM_CODEC` + `writeEnum(RenderType)`（VarInt ordinal：integer=0/hearts=1）+ `NumberFormatTypes.OPTIONAL_STREAM_CODEC`（无格式写 `0x00`）；method `1` 仅前两字段 |
| `ClientboundSetDisplayObjectivePacket` | 101 | `writeById(DisplaySlot.BY_ID)`（VarInt 0..=18，`sidebar=1`）+ `writeUtf(objectiveName)`（空串清槽） |
| `ClientboundSetScorePacket` | 113 | `STRING_UTF8(owner)` + `STRING_UTF8(objectiveName)` + `VAR_INT(score)` + `TRUSTED_OPTIONAL_STREAM_CODEC(display)` + `OPTIONAL_STREAM_CODEC(numberFormat)` |
| `ClientboundResetScorePacket` | 81 | `writeUtf(owner)` + `writeNullable(STRING_UTF8, objectiveName)` |

帧 id 取自仓库 `crates/protocol/qexed_protocol_test/tests/data/779/map_GameProtocols_CLIENTBOUND_TEMPLATE.tsv`。
`Component.literal(text)` 编码为匿名根 `TAG_String`（`0x08 + u16 BE 长度 + UTF-8`），
与 `qexed_play_world::codec::component_literal` 一致。所有编码器返回不含帧 id 的载荷，
`codec::frame(id, payload)` 负责前置 VarInt id；`decode_*` 严格校验尾随字节用于字节级测试。

侧栏行映射为稳定 owner `qexed_lobby_line_01`..`15` + `display` 组件，分数从 `N` 递减到 `1`，
按 Vanilla 降序展示，刷新直接覆写同一批条目，避免残留旧行；
`frames_with_line_owner` 提供 v4 风格的“行文本即 owner”兼容模式。

## 5. 待主会话接线（Host 侧）

1. `crates/status/qexed_play_world/src/codec.rs`：新增 `PACKET_SET_OBJECTIVE(109)`、
   `PACKET_SET_DISPLAY_OBJECTIVE(101)`、`PACKET_SET_SCORE(113)`、`PACKET_RESET_SCORE(81)` 的
   编解码函数（可复用本 crate `codec` 的字节口径）；
2. `crates/plugin/qexed_plugin_api/src/payload.rs`：按 E9 增加
   `ExternalAction::SetSidebar{objective,title,lines,viewer?}` / `ClearSidebar{objective}`；
3. `crates/status/qexed_play_world/src/world/external_meta.rs`：消费上述动作，经
   `ScoreboardHookRegistry::active()` 或事件桥把 `Frame` 列表写入玩家 `out`；
4. `HookRegistry` / `SetSidebar` 派发：把 `qexed.scoreboard` 的默认提供者接入
   `PlayerJoin` / 周期 tick（`refresh_secs`）刷新链；
5. `translate/steps/legacy_play.rs::project_play_clientbound`：同步 764..=777 投影；
6. 在隔离环境（非运行中 5 服）用 779 客户端验证实际侧栏显示与刷新。

## 6. 验证命令

```sh
cargo test -p qexed_scoreboard --offline
cargo clippy -p qexed_scoreboard --all-targets --offline -- -D warnings
```
