# qexed_chat_console

MIT 内置扩展插件（`id = "qexed.chat.console"`，`runtime = "static"`），作为 `qexed_chat` 的扩展随 `qexed_server` 注册。

## 效果

把游戏内聊天（`<name> text`）与系统消息（Fame / 广播 / `/say` 等）镜像到终端控制台，以原版普通系统消息格式经 `log::info!` 输出：

```text
System chat: <Alice> hello
System chat: Fame: +10
```

不使用 `[console]` 专用标签，不另造 `Available:` 列表，控制台与 RCON 共用同一命令分派器。

## 接线

- `HookRegistry::register_default_chat_hook`：默认兜底 chat hook，恒返回 `ChatOutcome::Continue`，不阻断游戏内广播或外部事件；第三方注册常规 chat hook 即顶替。
- `HookRegistry::register_play`：`PlayHooks::on_clientbound` 只读观察 `PACKET_SYSTEM_CHAT` 帧，恒返回 `true`，不修改/不丢弃/不增发游戏帧；与 chat hook 共享 120ms 去重窗口，避免多连接与多观测点双发。
- 核心 `PluginConfigRead` 事件推送 `<QEXED_CONFIG_ROOT>/plugins/qexed.chat.console/config/console.toml` 的规范化 JSON（`{"enabled":true,"prefix":"System chat: "}`），支持运行时禁用/启用；禁用插件也会由 `on_cleanup` 移除全部钩子。

## 遵守的约束

- 不依赖 `toml` / `toml_edit` / `qexed_toml`，配置走核心事件 + `serde_json`；
- 不使用 `println!` 系宏，仅 `log::*`；
- LF 行尾；无 commit/push。
