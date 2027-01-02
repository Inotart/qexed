# qexed_chat

默认内建 MIT 聊天插件（`id = "qexed.chat"`、`runtime = "static"`、`entry = "qexed_chat::QexedChatPlugin"`）。

## 职责

- 在 `Plugin::on_register` 中通过 `qexed_plugin::HookRegistry::register_default_chat_hook` 注册**默认/兜底** chat hook，实现服务端现有默认聊天语义：
  - `message.trim()`，空消息或超过 `256` 字符（26.4.1 `ByteBufCodecs.stringUtf8(256)`）丢弃；
  - 以 `PACKET_SYSTEM_CHAT`（`overlay = false`）广播 `<name> text`；
  - 默认签名策略 `AllowUnsigned`；
  - 无自定义格式时返回 `ChatOutcome::SignDecision`，由 `PlayWorld::handle_chat_for` 继续派发既有 `ExternalEvent::Chat` 短路与默认广播（外部桥接零回归）。
- `on_cleanup`（或 `HookRegistry::remove_plugin`）注销本插件全部 hook。

## 配置（核心独占解析）

插件不读配置文件、不依赖任何配置解析库；
核心读取 `<root>/plugins/qexed.chat/config/chat.toml` 后把规范化 JSON 经
`qexed_kernel::PluginConfigRead` 定向推送给 `qexed.chat`；插件仅用 `serde_json` 消费。
需要保存时可经 `PluginContext::send_config_save("chat", json)` 发布 `PluginConfigSave`，
由核心转换为配置格式并写盘，再回发 `PluginConfigRead` 回执。

| 字段 | 默认值 | 说明 |
|---|---|---|
| `format` | `"<{name}> {message}"` | 聊天行模板，须含 `{name}` 与 `{message}`；非默认模板时由 hook 返回 `ReplyFrames` 广播 |
| `max_length` | `256` | 单条消息字符上限，范围 `1..=256` |
| `rate_limit_per_10s` | `0` | 每 10 秒每玩家消息数上限；`0` 为不限速，最大 `200` |
| `sign_policy` | `"allow_unsigned"` | `require_valid` / `allow_unsigned` / `strip_signature` / `reject` |

非法 JSON 或越界字段保守降级（保留旧配置或回退字段默认值），绝不 panic。

## 第三方顶替与恢复

与 `qexed_brand` 一致：`PlayWorld` 上只要存在任意**常规**（非默认）chat hook，
`qexed.chat` 的默认兜底 hook 即被整体抑制（不叠加 `<name> text` 广播）。
第三方通过 `HookRegistry::register_chat_hook` / `register_chat_hook_with_priority`
或 `PlayWorld::register_chat_hook` 注册；卸载/禁用后 `HookRegistry::remove_plugin`
（或 `PlayWorld::unregister_chat_hook`）自动恢复默认兜底，无需重启。

hook 结果：`Continue`、`Handled`、`Modify(String)`、`SignDecision(SignPolicy)`、
`ReplyFrames(ReplyFrames)`；优先级数值越大越先调用，同优先级后注册优先。
`Modify` 的文本会交给后续 hook 与核心默认广播；`Handled` / `ReplyFrames` 短路默认广播与 `ExternalEvent::Chat`。

## 与 Mojang 26.4.1 聊天签名的边界（如实说明）

依据 `joined-26.4.1.jar`：`ServerboundChatPacket.STREAM_CODEC` 解码得到
`message: StringUtf8(256)`、`timeStamp`（`i64` epoch millis）、`salt`（`i64`）、
`Optional<MessageSignature>`（256 字节）与 `LastSeenMessages.Update`（VarInt `offset` +
20 bit `acknowledged` 位集 + `i8` `checksum`）。26.4.1 serverbound 包**不传输**
`previous_messages` 摘要列表，因此 `SignedChatInfo` 只包含实际解码到的字段，不臆造该列表。

hook **可以影响**的签名处理：

- `SignPolicy::Reject`：丢弃聊天，不派发外部事件、不广播；
- `SignPolicy::RequireValid`：要求存在 256 字节 `signature` 字段与可解析的 `last_seen` 更新，否则丢弃（**仅结构门禁，不做 RSA 验签**）；
- `SignPolicy::StripSignature`：在后续 hook 与下游派发前把 `ChatContext::signed` 置为 `None`；
- `SignPolicy::AllowUnsigned`：允许有/无签名（默认）。

**协议层限制（当前未实现，不宣称完整 26.4.1 安全聊天）**：

- 未实现 `ServerboundChatSessionUpdatePacket` / `RemoteChatSession` 公钥交换与
  `ChatTrustManager` 信任状态；
- 未对 `SignedMessageBody`（`content` + `timeStamp` + `salt` + `lastSeen`）执行 Mojang RSA 验签；
- 未实现 `LastSeenMessagesValidator` 的校验和链校验与 `LastSeenMessagesTracker`；
- 出站仍是 `ClientboundSystemChatPacket`（`<name> text`），不是原版的
  `ClientboundPlayerChatPacket` / `ClientboundPlayerChatHeaderPacket`，因此客户端不会显示
  Mojang「已签名/未签名/无签名」徽章，也不会做客户端侧 `ChatTrustManager` 裁决。

因此 `RequireValid` 仅表示「签名字段结构存在」，**不等价于 Mojang 加密签名校验**。

## 接线点（已接通，真实进程 E2E 已验证）

1. `crates/plugin/qexed_server/src/main.rs:184-186` 在 `StaticLoader` 中注册 `QexedChatPlugin::manifest()` 与构造闭包（位于 `QexedBrandPlugin` 注册之后、`load_all_with_io` 之前）；`crates/plugin/qexed_plugin/src/manager.rs:321-325` 在启用插件后调用 `config_host.publish_plugin_configs(id)`，由核心把 `<QEXED_ROOT>/plugins/qexed.chat/config/chat.toml` 经 `PluginConfigRead` 定向推送给 `qexed.chat`。
2. `crates/plugin/qexed_plugin/src/hooks.rs:386-412` 的 `register_default_chat_hook` 登记默认兜底 hook，经 `bind_play_world`（`hooks.rs:276`，由 `main.rs:309-311` 调用）同步到 `PlayWorld`；无需额外接线。
3. 聊天帧路径：`crates/status/qexed_play_world/src/world/session.rs:224` → `combat.rs:907-941` → `chat.rs:324-366` → hook 链。默认配置下 hook 返回 `SignDecision(AllowUnsigned)`，不短路 `ExternalEvent::Chat`，由 `combat.rs:934-940` 派发外部事件并广播单个 `<display> {message}` `PACKET_SYSTEM_CHAT`（`overlay = false`），无双发。
4. **自定义 `format` 契约**：当 `format != "<{name}> {message}"` 时，hook 返回 `ChatOutcome::ReplyFrames`（`crates/plugin/qexed_chat/src/hook.rs:88-93`），`chat.rs:356` 将其转为 `ChatDispatch::Frames`，因此**会短路 `ExternalEvent::Chat` 与核心默认广播**，只发送模板渲染后的系统聊天行；默认模板下外部事件与默认广播均不短路（P1 外部桥零回归）。
5. 服务退出 / 插件卸载路径已有 `hook_registry.unbind_play_world()` 与 `manager.shutdown()`，会自动注销 chat hook。
6. 真实进程端到端证据见 `crates/plugin/qexed_server/tests/chat_e2e.rs`（隔离端口、临时 `QEXED_ROOT`、独立 `CARGO_TARGET_DIR`）。
