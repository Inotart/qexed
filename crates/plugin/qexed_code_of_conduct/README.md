# `qexed_code_of_conduct`

默认内建 MIT 插件（**`id = "qexed.code_of_conduct"`、`runtime = "static"`**），实现 Minecraft Java 26.4.1（协议 779）的 **Server Code of Conduct（服务器行为准则）**。

## Wiki 定义

依据 [MC Wiki — Server Code of Conduct](https://minecraft.wiki/w/Server_Code_of_Conduct)（1.21.9 / 25w34a 引入，26.4.1 有效；25w36a 起剥离格式码）：

- `server.properties` 字段 `enable-code-of-conduct` 开启；
- 正文存于 `<root>/codeofconduct/<lang>.txt`，`<lang>` 为语言 ID（如 `en_us`、`zh_cn`）；
- 玩家**首次加入**或**接受了旧版本准则**时显示；按**客户端语言**选文件，缺失则回退 `en_us`；
- 显示前剥离格式化代码（`§` / `&` 类格式码）；
- 两个按钮：`Acknowledge` 与 `Disconnect`。

## 协议依据（`joined-26.4.1.jar` 字节码核实）

| 类 / 常量 | 核实结果 |
|---|---|
| `ClientboundCodeOfConductPacket.STREAM_CODEC` | `StreamCodec.composite(ByteBufCodecs.STRING_UTF8, ...)` |
| `ByteBufCodecs.STRING_UTF8` | `ByteBufCodecs.stringUtf8(32767)`：VarInt 长度 + 最多 32767 字节 UTF-8 |
| `ServerboundAcceptCodeOfConductPacket.STREAM_CODEC` | `StreamCodec.unit(INSTANCE)`：空载荷 |
| `ServerCodeOfConductConfigurationTask` | `TYPE = "server_code_of_conduct"`；`start` 发出 `ClientboundCodeOfConductPacket(supplier.get())` |
| `ConfigurationPacketTypes` | `CLIENTBOUND_CODE_OF_CONDUCT` / `SERVERBOUND_ACCEPT_CODE_OF_CONDUCT` |
| `CodeOfConductScreen` | `CommonComponents.GUI_ACKNOWLEDGE` / `GUI_DISCONNECT`；勾选后 `ServerData.acceptCodeOfConduct(text)` |
| `ServerData` | `acceptedCodeOfConduct` 为 `text.hashCode()`（`String.hashCode()`） |
| `StringUtil.stripColor` | 正则 `(?i)§[0-9A-FK-OR]`（本实现同时兼容 `&` 类格式码） |
| `qexed_packet_id_table/data/779.json` | `minecraft:code_of_conduct` = **20**（Configuration Clientbound）；`minecraft:accept_code_of_conduct` = **9**（Configuration Serverbound） |

`src/codec.rs` 为 779 两包的纯函数编解码：严格拒绝截断、尾随字节、非法 UTF-8、超长/负长度、VarInt 超长与错误包 ID；单测同时用 `qexed_packet_id_table` 反查确认 ID 不漂移。

## 配置与核心接线点

本插件**不直接读取任何配置文件**，禁止 `toml` / `toml_edit` / `qexed_toml`；`qexed_config` 1.0.0 仅用于 `ConductCoreConfig` 的 `PATH` / `NAME` schema 元数据。

1. **配置来源（`PluginConfigRead` JSON）**：核心读取 `server.properties` 的 `enable-code-of-conduct` 与 `<root>/codeofconduct/*.txt`，把规范化 JSON 定向推送给 `qexed.code_of_conduct`（配置名 `code_of_conduct`，也接受 `server` / `server.properties`）：
   ```json
   {
     "enable-code-of-conduct": true,
     "texts": { "en_us": "Be respectful.", "zh_cn": "请友善交流。" }
   }
   ```
   `ConductCoreConfig::from_core_json` 消费该 JSON；非法 JSON 保留最后一次有效配置。
2. **内容提供方（`CodeOfConductProvider`）**：核心/宿主可注入实现 `fn code_of_conduct(&self, lang: &str) -> Option<String>`，按 `<lang>` 返回 `<root>/codeofconduct/<lang>.txt` 的内容。README 中的 `<root>/codeofconduct/*.txt` 文件读取由核心独占，插件仅消费内存注入；测试使用 `MemoryCodeOfConductProvider`。
3. **客户端语言**：`QexedCodeOfConductPlugin::on_register` 注册 `CodeOfConductConfigurationHooks`（实现 `ConfigurationHooks::on_client_information`），并订阅 `qexed_configuration::client_locales()` 的按玩家 UUID 语言记录（来自 `ServerboundClientInformationPacket.locale`）。`CodeOfConductRuntime` 也可通过 `ClientLocaleSource` 注入自定义来源。
4. **Configuration 流程接线（待主会话接入服务端入口）**：
   - `runtime.start_configuration(player)` → `ConductAction::Show(packet)` 时发送 779 ID 20 帧；`AllowPlay` 则跳过；
   - 客户端 `minecraft:accept_code_of_conduct`（779 ID 9，空载荷）经 `decode_client_response_frame` → `runtime.handle_response(player, PlayerResponse::Acknowledge)`；
   - `Disconnect` 或未确认即试图 `finish_configuration` → `PlayerResponse::Disconnect` / `can_enter_play == false`，拒绝进入 Play；
   - `ServerCodeOfConductConfigurationTask.TYPE = "server_code_of_conduct"` 对应本插件的显示/确认语义。

## 版本判定与状态机

- 显示前剥离格式码并按 `stringUtf8(32767)` 在字符边界截断；
- `ContentVersion` = `(UTF-8 字节长度, Java String.hashCode)` 组合的 64 位哈希，与 vanilla `ServerData.acceptedCodeOfConduct` 哈希口径一致且可跨重启持久化；
- 每玩家接受版本通过 `AcceptedVersionStore` 记录：默认 `MemoryAcceptedVersionStore`，可注入数据库/存档实现（`record_accepted` / `accepted_version` / `forget`）；
- `start_configuration`：版本 `None`（首次）或不等于当前版本（旧版本）→ `Show`；相等 → `AllowPlay`；配置关闭或无有效正文（含 `en_us` 回退也为空）→ `AllowPlay` 安全关闭；
- `handle_response`：仅 `Acknowledge` 记录版本并放行，`Disconnect` 标记拒绝。

## 第三方顶替语义（`CodeOfConductHook`）

`CodeOfConductRuntime` 作为类型化内核服务提供；第三方插件通过 `ctx.require::<CodeOfConductRuntime>()?.hooks()` 注册：

```rust
let runtime = ctx.require::<CodeOfConductRuntime>()?;
let lease = runtime.hooks().register(ctx.id().clone(), 0, Arc::new(MyHook));
```

- 默认 `DefaultCodeOfConductHook` 返回 `None`，走内置配置/语言/版本判定；
- 第三方 `decide` / `on_response` 返回 `Some(HookOutcome)` 即**短路顶替**（`Allow` / `Show(String)` / `Deny`）；同优先级后注册优先，优先级大者优先；
- 卸载时调用 `CodeOfConductHooks::remove_plugin(&plugin_id)`，或持有 `HookLease` 让其 `Drop` **自动恢复默认**，卸载后无需重启。

## 可选扩展点：AI 翻译（`TranslationProvider`，无硬依赖）

为规划中的可选非内置插件 `qexed_openai_api`（`qexed.openai.api` 服务）预留干净契约；本 crate **不依赖 `async-openai`，不发起网络请求**：

- `TranslationProvider::translate(&self, authoritative_text, lang, authoritative_lang) -> Result<Option<String>, TranslationError>`；
- 默认 `NoopTranslationProvider`（`Ok(None)`）；配置 `enable-ai-translation`（默认 `false`）与 `authoritative_lang`（默认 `en_us`）同时门控；
- 选择顺序：本地 `<lang>.txt` → 若开启 AI 翻译且已注入 provider，查版本绑定缓存 → 调用 provider → 权威语言/`en_us` 回退；
- `Ok(None)` / `Err(_)` / 空白译文**立即回退 `en_us`，不阻塞 Configuration**；
- 译文采纳时经 `SaveTranslationCallback` 通知宿主，宿主可通过 `PluginConfigSave` 请求核心持久化 `<root>/codeofconduct/<lang>.txt`；异步任务完成后亦可用 `CodeOfConductRuntime::publish_translation(lang, translated, authoritative_text)` 回填（版本不匹配自动失效）；
- **接线点交主会话**：在检测到 `qexed.openai.api` 服务且配置启用时，由主会话/外部插件安装 `TranslationProvider` 与 `SaveTranslationCallback`（内部可 `tokio::spawn` 异步翻译），本插件保持零硬依赖。

## 测试与限制

`tests/` 覆盖：779 两包往返与畸形拒绝、`zh_cn` → `en_us` 回退与无内容安全关闭、格式化代码剥离、首次/旧版本/同版本判定、`Acknowledge` / `Disconnect` 状态机与帧级闭环、hook 顶替/优先级/卸载恢复、配置 JSON 消费、禁用不拦连接、核心 locale 与插件生命周期、以及「无 provider 时行为与 Wiki 一致」的 AI 翻译回归。

**限制**：本插件未接入服务端 Configuration 主入口（不发送/拦截实际连接帧，也不读写磁盘）；主会话需按上述接线点在 Configuration 流程中调用 `CodeOfConductRuntime` 并接好核心内容提供方。
