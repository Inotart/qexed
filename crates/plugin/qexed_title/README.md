# qexed_title

内置 MIT 标题插件（`id = "qexed.title"`、`runtime = "static"`），面向 Minecraft Java Edition 26.4.1 / 协议 779：
779 标题帧纯函数编解码、每玩家标题状态机、`/title` 指令、核心 JSON 配置、可顶替 `TitleHook` 与纯 API。

## 字节码依据

依据 `crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`
（`javap -c -p` 逐字段核实），标题系统使用 **5 类真实客户端包**：

| 779 包 id | 包 ident（`GamePacketTypes`） | 真实类名 | `STREAM_CODEC` 线格式 |
|---|---|---|---|
| 117 | `minecraft:set_title_text` | `net.minecraft.network.protocol.game.ClientboundSetTitleTextPacket` | `ComponentSerialization.TRUSTED_STREAM_CODEC` |
| 115 | `minecraft:set_subtitle_text` | `net.minecraft.network.protocol.game.ClientboundSetSubtitleTextPacket` | `ComponentSerialization.TRUSTED_STREAM_CODEC` |
| 90 | `minecraft:set_action_bar_text` | `net.minecraft.network.protocol.game.ClientboundSetActionBarTextPacket` | `ComponentSerialization.TRUSTED_STREAM_CODEC` |
| 118 | `minecraft:set_titles_animation` | `net.minecraft.network.protocol.game.ClientboundSetTitlesAnimationPacket` | `writeInt(fadeIn) + writeInt(stay) + writeInt(fadeOut)`，3 × i32 BE |
| 15 | `minecraft:clear_titles` | `net.minecraft.network.protocol.game.ClientboundClearTitlesPacket` | `writeBoolean(resetTimes)`，1 字节 |

- `ComponentSerialization.TRUSTED_STREAM_CODEC = ByteBufCodecs.fromCodecWithRegistriesTrusted(ComponentSerialization.CODEC)`，
  底层 `Utf8String.write/read(..., 32767)`：**VarInt 字节长度 + UTF-8 编码的组件 JSON 文本**
  （上限 32767 字符 / 98301 UTF-8 字节）。
- `ComponentSerialization.CODEC` 接受 JSON 字符串（纯文本简写）、非空字符串数组或组件对象
  （含 `text` / `translate` / `keybind` / `score` / `selector` / `nbt` / `object` / `type` 之一）。
- `net.minecraft.server.commands.TitleCommand.register`：`title <targets: EntityArgument.players()>`
  下挂 `title|subtitle|actionbar <title: ComponentArgument.textComponent()>`、
  `times <fadeIn|stay|fadeOut: TimeArgument.time(0)>`（单位 `t=1`、`s=20`、`d=24000`，非负）、
  `clear`（`ClientboundClearTitlesPacket(false)`）与 `reset`（`ClientboundClearTitlesPacket(true)`）；
  权限 `CommandPermissionLevels.LEVEL_GAMEMASTERS`。
- 客户端 `net.minecraft.client.gui.Hud` 字段与计时：`titleFadeInTime=10`、`titleStayTime=70`、
  `titleFadeOutTime=20`；`setTitle` 重启 `titleTime = fadeIn+stay+fadeOut`，`setSubtitle` 不重启；
  `setTimes` 忽略负数字段，若 `titleTime>0` 则重设；`setOverlayMessage(..., false)` 固定 60 tick；
  `clearTitles` 清空 title/subtitle/titleTime 且保留时长；`resetTitleTimes` 恢复 10/70/20；
  每 tick 递减，归零清空组件。
- 响应文案取 `assets/minecraft/lang/en_us.json` 的 `commands.title.*` 与 `CommandResponseTracker`：
  单目标 `Showing new title for <target>` / `Changed title display times for <target>` /
  `Cleared titles for <target>` / `Reset title options for <target>`；
  其余目标数用 `... for <n> players`。旧版（1.12）的 `Set title time to ...` /
  `Cleared title` / `Reset title settings to default` 不适用于 26.4.1。

## 模块与契约

- `codec.rs`：`TitleFrame` 枚举、`TitleFrame::encode`/`decode`/`encode_payload`/`decode_payload`、
  `encode_frames`/`decode_frames`、`join_frames`/`encode_join_frames`。
  严格拒绝截断、尾随字节、非法/超长 VarInt、非规范布尔（仅 `0x00`/`0x01`）、
  负时长与总和溢出、非法组件 JSON 与超限字符串。
- `title.rs`：`TitleTimes`、`TitleKind`、`PlayerTitleState`、`TitleStateMachine`，逐 tick 过期与
  `clear`/`reset` 语义对齐 `Hud`。`clear` 不重置时长、不清 actionbar（与 `Hud.clearTitles` 一致）；
  `reset` 清除 title/subtitle 并恢复 10/70/20。
- `command.rs`：`/title` 六类子命令解析、`TimeArgument` 单位解析、原版响应文案、
  `TargetResolver` 占位接口（`PlaceholderTargetResolver` 直接透传目标 token）与 `arg_candidates`
  Tab 候选（目标位 `@a/@s/@p/@r` + 在线玩家名、子命令位、时间参数位）。
- `config.rs`：`TitleConfig` 经核心 `PluginConfigRead` 规范化 JSON 消费（无配置事件默认
  `default_fade_in=10`、`default_stay=70`、`default_fade_out=20`、`enable_title_command=true`），
  仅用 `serde_json`，不依赖 `toml` / `toml_edit` / `qexed_toml`；可发布 `PluginConfigSave`。
- `service.rs`：`TitleService`（每玩家权威状态机 + 帧订阅 + 待广播队列）、`TitleHook` 扩展点、
  `DefaultTitleHook`、`TitleRegistry`（`default → overrides(priority, seq)` 顶替注册与
  `on_cleanup` 自动恢复）。
- `plugin.rs`：`QexedTitlePlugin`、`apply_title_command`、`register_title_hook` /
  `register_title_hook_with_priority`。

### 纯 API

```rust
use qexed_title::{encode_title_frames, apply_title_command, title_service};
use qexed_title::codec::{TitleFrame, decode_frames};
use qexed_title::command::PlaceholderTargetResolver;
use qexed_title::service::TitleRegistry;

let bytes = encode_title_frames(&[TitleFrame::SetTitlesAnimation {
    fade_in: 10, stay: 70, fade_out: 20,
}]);
assert_eq!(decode_frames(&bytes).unwrap().len(), 1);

let service = title_service();
let registry = TitleRegistry::new();
// 主会话可将 DefaultTitleHook 注册为默认兜底
let response = apply_title_command(
    &registry,
    &["@a", "title", r#"{"text":"Hello"}"#],
    &PlaceholderTargetResolver,
);
```

### 第三方顶替

```rust
use std::sync::Arc;
use qexed_kernel::{KernelError, PluginContext};
use qexed_title::register_title_hook_with_priority;

fn on_register(ctx: &mut PluginContext) -> Result<(), KernelError> {
    register_title_hook_with_priority(ctx, 10, Arc::new(MyTitleHook))
}
```
数值越大越优先，同优先级后注册优先；`TitleHook::command_response` 可按需覆盖 `/title` 响应文案，
返回 `None` 即使用 26.4.1 原版文案。禁用/卸载插件后自动恢复次高优先级或内置默认。

## 主会话接线点

1. 根 `Cargo.toml` 已含 `members = ["crates/plugin/*"]`，自动纳入本 crate；主会话统一将
   `QexedTitlePlugin` 注册进内置静态插件列表，并在必要时更新 `Cargo.lock`。
2. 在核心 `CoreSdk` 已提供的插件宿主中启用 `qexed.title`；本插件自行注册 `/title` 服务端命令
   （含 `.with_arg_candidates`），主会话无需再在 `crates/status/qexed_play_world/src/commands.rs`
   重复实现 `/title`。
3. 主会话可通过 `QexedTitlePlugin::with_resolver(Arc<dyn TargetResolver>)` 注入核心目标解析，
   将 `@a`/`@s`/`@p`/玩家名展开为真实玩家名列表。
4. 每 tick 调用 `TitleRegistry::tick()`（或 `TitleService::tick()`）推进计时；
   从 `TitleRegistry::drain_frames()` / `TitleService::drain_frames()` 取出
   `(target, TitleFrame)` 队列，经 `encode_title_frames(&frames)` 下发目标客户端；
   玩家入服时用 `TitleRegistry::frames_for_join(player)` 同步时长与当前标题。

## 限制

- 不实现客户端 GUI 富文本渲染（仅生成/编码 `serde_json::Value` 文本组件帧）；
- 目标选择器解析由核心目标解析通过 `TargetResolver` 提供，插件内置占位解析器仅透传 token；
- 不在插件内读写磁盘配置或解析 TOML，配置由核心 `PluginConfigHost` 经 `PluginConfigRead` 提供；
- 未触碰运行中的 5 服与用户游戏窗口，未修改任何既有文件或提交/推送。
