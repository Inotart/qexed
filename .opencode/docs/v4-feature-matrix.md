# v4 → r1 服务端功能还原矩阵（M31 T31.2 输入）

> 文档状态：只读分析 + 汇总产出（对应 `.opencode/todo.md` M31 / T31.2 / S31.2.1）。
> 日期：2026-12-27。**本文件只做对照、定优先级与拆分批次，不改动代码、不运行编译/测试、不触碰运行中的 5 服与用户游戏窗口。**
> 对照基线：v4 参考 `E:\code\qexed-v4-merge\crates\qexed\src`（只读语义参考，**不复制 GPL 源码**）；r1 以 `E:\code\qexed_r1` **当前工作树**为准（含未提交 diff，见下）。
> 分析时点工作树状态：Workstream A（M33 MiningSpeed/BlockDrops）未提交改动位于 `crates/plugin/qexed_plugin_api/src/bridge.rs`、`crates/status/qexed_play_world/src/{world.rs,external_bridge.rs,player.rs}`、`plugins/v4-compat/src/bridge.rs`；另有 M34 T1 Native 相关未提交改动（`crates/kernel/qexed_kernel/src/manifest.rs`、`crates/plugin/qexed_plugin/src/{native.rs,tests/native_plugin.rs}`、`crates/plugin/qexed_plugin_api/src/payload.rs`、`plugins/v4-compat/Cargo.lock`）及 `.opencode/*` 文档改动。表中“已落地/进行中”均为源码静态阅读结论，**未运行任何构建/测试**。
> 路径简写：`v4/` = `E:\code\qexed-v4-merge\crates\qexed\src/`；`pw/` = `crates/status/qexed_play_world/src/`；`api/` = `crates/plugin/qexed_plugin_api/src/`；`compat/` = `plugins/v4-compat/src/`；`sdk/` = `crates/plugin/qexed_sdk_core/src/`；`translate/` = `crates/status/qexed_translate/src/`。
> 优先级口径：**P0** = rpg1/小游戏/现有 Play 立即受阻，或 M33/M35 的 P0/P1 直接依赖；**P1** = 原版玩法/服务端核心纵深；**P2** = 长期/低频，或依赖 T3 JVM 桥/复杂协议投影。
> 计数口径（已核对源码）：`PluginEvent` 实测 **41 个变体**（`ALL` 41 项，任务简报常称“42 类”，差异待上游口径确认）；`ExternalEvent` **17 个变体**（含 Workstream A 未提交新增 `MiningSpeed`/`BlockDrops`）；`ExternalAction` **22 个变体**（含未提交新增 `MiningSpeedResult`/`BlockDropsResult`）；`compat/plugins/mod.rs` 共 **55 个 `pub fn`**。

---

## 0. 结论先行

1. **r1 已不是“只有协议壳”**：779/777 原生 Play 世界、流式区块、方块放置/破坏、聊天/16 类命令、36 格背包与 46 槽同步、生存基础（生命/饥饿/饱和/回血/摔落/虚空/死亡重生）、玩家 NBT 与 `.mca` 持久化、三维度 + 自定义 void 维度、配置化箱子菜单、编辑区域保护、受管实体与 PR #48 的 `PlayerAttack`/`BlockBreak`/`PlayerDeath` 链、Velocity modern forwarding + RCON + `server.properties`、T0 内核/插件系统/Core SDK、T1 Native（待验收）、`v4-compat` 进程桥均已存在。
2. **最大结构性缺口是物品栈模型**：r1 `pw/player.rs::ItemStack{item:u32,count:i32}` + `pw/codec.rs::write_item_stack` 硬编码空组件，导致 `GiveItem` 的名称/lore/附魔、耐久、装备/副手、物品组件 NBT、PDC 等价数据、764..=777 物品投影全部受限；这是 rpg1 大量插件（ItemMeta/CustomModelData/Enchantment）与 M33 P0-4 的硬依赖，列 **Top-1 / P0**。
3. **命令/权限是 r1 最直接的 P0 空白**：`pw/commands.rs` 仅 16 类文本命令，不发 `minecraft:commands` 命令树，无权限节点/OP/白名单/封禁；所有玩家均可执行 `/gamemode`、`/give`、`/tp`、`/clear`（普通玩家可提权）。v4 具备命令树、本地/LuckPerms 权限、控制台 `op/reload/say`、warden 封禁与审计。
4. **`v4-compat` 方法面远大于宿主派发面**：41 个 `PluginEvent` 中宿主经 17 个 `ExternalEvent` 仅覆盖约 19 个插件方法；`CraftingRecipe/CraftItem/EnchantingOptions/FurnaceRecipe/FurnaceTick/ItemDurability/PlayerInput/PlayerUseItem/PlayerItemPickup/ProjectileHitPlayer/PlayerOxygenTick/Sound/AdvancementGrant/PotionEffectTick/Placeholders/BedrockFormResponse/CustomEntities/EntityAiTick/ChunkLoad/ChunkUnload/ProxyConnectResult/Pathfinding` 等已在 `v4-compat` 实现，但宿主无派发入口；`PathfindingBridge::find_path` 是恒 `None` 桩。
5. **`ExternalAction` 缺口集中在 HUD 与菜单**：`SetTitle` 退化为 `system_msg`；`BossBar` 只发一次性 add 包、无进度/映射更新；`GiveItem` 忽略 `name/lore`（且 `compat/bridge.rs` 转换时丢弃附魔字段）；`Velocity` 直接换算为传送；`PlayerAction::SpawnProjectile`/`SendBedrockForm` 在 `compat/bridge.rs::actions_from` 直接映射为 `None`；无 `SetActionBar`/`SetScoreboard`/`PlaySound`/`SendPluginMessage`/`SetHealth`/`SetAttribute`/`AddPotionEffect` 等动作。
6. **v4 自身也有缺口，不能把“移植 v4”当作完整原版**：v4 未发现独立铁砧/酿造台/砂轮/锻造台运行时（仅配方书数据）、无内置队伍/频道系统、无白名单（grep 无命中）、无 RCON 模块；这些需按原版/Paper 语义新建（M35 T35.3 范围）。
7. **红石/流体/随机刻/方块实体/合成/熔炉/附魔台/药水/氧气在 r1 全为未实现**；`sdk/furnace.rs::FurnaceBatch` 与 `qexed_kernel::engine::RedstoneEngine` 仅是基准/契约，未接 PlayWorld；Play tick 为 40ms（≈25 TPS，`pw/hooks.rs:106`），非 20 TPS。
8. **基岩表单与 `custom_payload` 双向通道完全断开**：`pw/world.rs` 不处理入站 `SERVERBOUND_CUSTOM_PAYLOAD`（`floodgate:form`/`floodgate:netease`/`pyrpc`），`SendBedrockForm` 被丢弃，`BedrockFormResponse` 无派发；这是 rpg1 表单 UI 与客户端 ModSDK（约 90 个 `qexed_*` 通道）的唯一可行路径（与 M33 P0-5 共享）。
9. **数据/存档兼容是 P0/P1 风险**：r1 玩家 NBT 使用平铺键（`Yaw/Pitch/Selected/Food/Saturation/XpProgress`，`DATA_VERSION=5141`，背包项带额外 `ItemId`），与 v4 原版键（`Pos/Rotation/OnGround` + `qexed` 子节点）不能互读；r1 保存会丢失原版未知字段与 `qexed.payload`、不写 `Rotation`；`pw/nbt_chunk.rs` 读写区块不保留 `block_entities`/`entities`/`block_ticks`/`fluid_ticks`/`PostProcessing`。
10. **协议投影边界**：`pw/hooks.rs::TRANSLATED_NATIVE_PROTOCOLS = 764..=779` 才有原生 Play 世界；764..=777 的 `translate/steps/legacy_play.rs::project_play_clientbound` 白名单仅 10 类玩法帧（+764 两项 `system_chat`/`player_combat_kill`），未列入的帧原样放行，新增玩法帧必须逐帧加入投影器；≤763 其余 37 协议仅 3 个 Clientbound 白名单帧（`login`/`player_position`/`custom_payload`）与少量 Serverbound 升级白名单，无法进入可玩世界。
11. **与 M33/M35 去重**：M33 第一批（PR #48）与 Workstream A（MiningSpeed/BlockDrops）已覆盖战斗/挖掘事件链；T2/T3 插件运行时见 `.opencode/docs/t2-t3-plugin-runtime-plan.md`；原版玩法/服务端完整度长期目标见 `.opencode/docs/server-parity-roadmap.md`（M35 T35.3/T35.4）；rpg1 插件逐项需求见 `.opencode/docs/rpg-plugin-capabilities.md`。本矩阵只定“v4 已有 → r1 还原”的取舍、优先级与文件所有权。

---

## 1. 逐域功能矩阵

> 表格列固定：`功能项 | v4 实现文件/函数 | r1 已有（文件/函数或“无”） | r1 缺口/差异 | 优先级 | 建议实现批次与涉及文件`。
> 已完成基线（不重复建议）：PR #48 已落地 `PlayerAttack` 事件链、`BlockBreak`、`PlayerDeath`、受管实体运行时血量/死亡移除广播；`BossBar`/`RemoveBossBar`/`EntityUpsert`/`EntityMove`/`EntityRemove`/`RegisterEditRegion`/`OpenMenu`/`Transfer`/`ProxyConnect`/`SetPlayersVisible`/`SetBlock`/`BreakBlock` 已落地；Workstream A 正在落地 `MiningSpeed`/`BlockDrops`（未提交，标注“进行中”）。

### 1.1 命令 / 权限 / OP / 白名单 / 封禁 / 控制台

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 命令树 / 补全 / 可见性 | `v4/commands.rs::command_tree_for/visible_commands/permission_node/is_known_vanilla_command/normalize_command_name`、`v4/play.rs::refresh_command_tree` | 无（`pw/world.rs::execute_command_for` 仅文本解析；`translate` 白名单出现过 `minecraft:commands` 但宿主从不发送） | 客户端无 Tab 补全/权限过滤后的命令可见性/坐标与玩家参数补全/插件命令注入 | P0 | W1：`pw/commands.rs`、新增 `pw/command_tree.rs`、`pw/world.rs` 集成（WS-A 后串行） |
| 内置命令集 | `v4/play/chat.rs` 分发 help/list/version/plugins/lobby/server/spawn/teleport/gamemode/give/reload/time/gamerule/scoreboard/entity/npc/structure + 插件命令 | `pw/commands.rs::parse/help_lines`（help/list/version/plugins/seed/spawn/gamemode/tp/give/time/kill/clear/xp/dimension/server 共 16 类）；`world.rs::execute_command_for` 先派发 `ExternalEvent::Command` | 缺 `/gamerule`、`/scoreboard`、`/entity`、`/npc`、`/structure`、`/reload`、`/lobby`、`/say`、`/tell`、`/effect`、`/enchant`、`/op`；`/tp` 不支持 `~` 相对坐标/玩家名目标/维度；`/give` 不支持目标玩家/组件；`/time` 仅全局无维度规则 | P1（`/gamerule`、`/scoreboard` 为核心） | W1：`pw/commands.rs`、`pw/command_tree.rs`、`pw/world_rules.rs`（W6） |
| 权限引擎 / 节点 / 分组 | `v4/permissions.rs::PermissionManager::{check,can_run_command,can_run_console_command}`、`v4/permissions/rules.rs`（`*`/`prefix.*`/`group.` 继承）、`local.rs`（本地文件）、`luckperms.rs`（MySQL） | 无（`qexed_server/src/server_config.rs` 无权限字段，`commands.rs` 无权限检查） | 无权限节点解析/默认组/拒绝文案/命令权限门；普通玩家可执行 `/gamemode`、`/give`、`/tp`、`/clear` 提权；OP/白名单/权限无联动 | P0 | W1：新增 `pw/permissions.rs`、`pw/command_tree.rs`、`qexed_server/src/server_config.rs`（W1 独占） |
| 控制台 / OP | `v4/console.rs::ConsoleCommand`（help/status/list/version/plugins/say/op/reload/stop/profile）、`op_player`、`reload_server` | 仅 RCON：`qexed_rcon` + `qexed_server/src/rcon_commands.rs`（list/version/plugins/tps + 插件命令）；无交互式控制台、无 `/op`、无 reload | 无控制台命令循环/状态打印/`op` 授权写盘/热重载广播 `ConfigReload`；RCON 无法执行玩法命令 | P1 | W1：`pw/commands.rs`、`pw/permissions.rs`、`qexed_server/src/{main.rs,rcon_commands.rs}` |
| 封禁（warden） | `v4/warden.rs::WardenManager::{from_config,ban_for,permanently_ban}`（持久化 `data.simple.bans/player_list`） | 无 | 无登录封禁查询/记录；`qexed_login` 未接准入检查 | P1 | W1/后续：新增 `pw/warden.rs` 或 server 侧 `warden.rs`，接 `qexed_login`/`qexed_server` |
| 白名单 | v4 合并仓 grep `whitelist.json/white-list/enforce-whitelist` 无命中（网络层未核实） | 无 | 无白名单开关/名单/拒绝文案；群组服需要则新建 | P2 | W1 之后：`server_config.rs` + 新 `whitelist.rs` |
| 玩家审计日志 | `v4/audit.rs::PlayerAuditLogger::{log_block_place,log_block_break,log_item_switch,log_command}` | 无（仅编辑区域 `plugin_can_write`） | 无审计落盘/配置 | P2 | W7：新 `audit.rs` + `server_config.rs` |
| 帮助/列表本地化 | `v4/commands.rs::localized_*`、`v4/l10n.rs` | `pw/commands.rs::help_lines` 硬编码中文；`rcon_commands.rs` 英文 | 文案未走语言资源；中英文混用 | P2 | W1/W7：`qexed_language` 接入 |

### 1.2 聊天 / 队伍 / 频道 / 过滤 / 安全聊天

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 公共聊天广播与格式 | `v4/play/chat.rs::handle_chat_command`、`v4/play/events.rs::player_event_message`、`v4/play.rs::ChatRateLimit::check/validate_player_chat_message`、`PlayerMessages` 模板 | `pw/world.rs::handle_chat_for`（trim、≤256 字符、`PACKET_SYSTEM_CHAT` 广播 `<name> text` 并回显；先派发 `ExternalEvent::Chat`，插件有动作则短路） | 无速率限制/静音/格式模板/富文本组件/`overlay`；广播无维度区分（全体）；无 `SERVERBOUND_CHAT_ACK(6)` 处理 | P1 | W1/新增 `pw/chat.rs`（`world.rs` 集成串行） |
| 聊天过滤 | `v4/content_filter.rs::ContentFilter::{from_config,check_chat}`（Fixed/Knowledge/Api） | 无（仅协议包定义） | 无敏感词/API 过滤、无 block 提示与日志 | P1 | W7：新 `content_filter.rs` + `server_config.rs` |
| 安全聊天 / 会话签名 | `v4/secure_chat.rs::SecureChatSession::{verify_message,apply_offset,add_pending_signature}`、`profile_key_payload`/`signed_chat_payload` | 无（协议层有 `chat_session_update` 包定义） | 无会话校验/签名链/Offset 管理；在线模式签名消息无法校验 | P2 | W7：新 `secure_chat.rs` |
| 队伍 / 频道 / 跨服 | v4 **无内置队伍/频道运行时**（仅 `team/teammsg` 字面量）；rpg1 由 `chat` 插件经 `Chat` 事件 + `Placeholder` 实现 | 无（仅 `ExternalEvent::Chat` 透传） | 无频道表/跨服广播/Placeholder 查询/`qexed:guild:ev` 消息总线 | P2（依赖插件运行时与外部服务） | 插件运行时 + `placeholders.rs`（W2）；宿主不新建 |
| 玩家进出消息 | `v4/play/events.rs::player_event_message` + `QexedPlayerMessages` | 无（仅派发 `PlayerJoin/PlayerLeave` 插件事件） | 无 join/leave 广播文案与模板配置 | P2 | W1/新 `chat.rs` |
| 控制台 `say` | `v4/console.rs::broadcast_message` | 无控制台；RCON 无 `say` | 无法从控制台/RCON 全服广播 | P2 | W1：`rcon_commands.rs` |
| 命令与聊天分流 | `v4/play/chat.rs::handle_chat_command` | `pw/world.rs::handle_chat_for` 派发 `ExternalEvent::Chat`，`execute_command_for` 派发 `Command` | 未签名/签名聊天命令细节未逐一核实 | P2 | 随 W1 核对 |

### 1.3 经济 / 占位符

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 原生占位符替换 | `v4/placeholders.rs::{format_placeholders,apply_native_placeholders,max_players_label}` | 仅 `api/placeholders.rs` 的 `NATIVE_PLACEHOLDER_DOCS`（9 个 token：`online_players/max_players/lobby_*/player_name/player_uuid/player_language/player_dimension`）与 `PlaceholderScope`；无格式化实现 | 宿主不替换任何占位符（聊天/菜单/计分板/BossBar 均无）；9 个原生 token 仅文档 | P0 | W2：新增 `pw/placeholders.rs`，接 `pw/menus.rs`/`pw/scoreboard.rs`/聊天渲染 |
| 插件占位符查询（Placeholders） | `v4/placeholders.rs:53 placeholder_replacements`（经 `PluginManager` 调用插件） | `compat/plugins/mod.rs::placeholder_replacements` 已实现；宿主无 `ExternalEvent`/调用入口（全仓 grep 仅定义处） | `PlaceholderQuery/Response` 载荷与 v4-compat 方法均存在但无派发路径 | P0 | W2：扩展 `ExternalEvent`（`api/bridge.rs`，WS-A 后串行）+ `pw/placeholders.rs` + `compat/bridge.rs`（WS-A 后串行） |
| 占位符渲染到 HUD/菜单 | `v4/play/scoreboard.rs`、`v4/play/lobby.rs::render_status_placeholders`、`v4/play/menus.rs` 渲染上下文 | 无计分板；`pw/menus.rs` 文本无占位符替换 | 无统一渲染上下文（玩家/状态/语言/在线数） | P1 | W2：`pw/placeholders.rs`、`pw/menus.rs`、`pw/scoreboard.rs` |
| 经济服务 | `v4/plugins/economy.rs`（25KB，SQLite/MySQL/MongoDB、Redis/Pika 配置）；`v4/plugins.rs::configure_economy` | 宿主无经济/货币/余额服务；`compat/plugins/economy.rs` 在独立 GPL 进程内有 `Economy` 配置（默认 `qexed:coin`） | 宿主侧无经济 API/数据库配置/Vault 等价/命令/占位符接入；rpg1 商店/任务/邮件依赖 | P1 | W7/M35-经济：新 `economy.rs` + `server_config.rs`；GPL 边界内继续走 v4-compat 或宿主自研 API |
| 结构化存储 | `v4/plugins/structured_storage.rs`（18KB，SQLite/MySQL/MongoDB） | 仅 `compat/plugins/structured_storage.rs`/`host.rs` 独立进程实现；宿主无通用 KV/DB 服务 | 同上；`configure_structured_storage` 仅在进程内配置 | P1 | W7/M35-存储：随经济批次 |
| 大厅状态占位符 | `v4/play/lobby.rs::{status_summary,render_status_placeholders,refresh_status,status_refresh_interval}` | 仅 3 个 `lobby_*` token 文档，无大厅运行时 | 无群组状态聚合与占位符数据来源 | P2 | M36-大厅 |
| 本地化占位符 | `v4/l10n.rs::{localize,localize_entity,localize_enchantment,translate}` + `%player_language%` | `api/placeholders.rs` 含 `player_language` 定义；无替换/语言切换 | 占位符输出与语言资源未联动 | P2 | W2：`qexed_language` 接入 |

### 1.4 玩家数据 / 背包 / 装备 / 经验 / 饥饿 / 耐久

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 物品栈模型（组件） | `v4/inventory.rs::PlayerInventory`（`Slot` 含 DataComponents）、`v4/play/gameplay/items.rs::item_stack_payload/upsert_component/display_name/enchantments/durability/decrement_slot` | `pw/player.rs:91 ItemStack{item:u32,count:i32}`；`pw/codec.rs::write_item_stack/read_item_stack` 固定 `added=removed=0`（拒绝非空组件） | 无 NBT/组件/自定义名/lore/附魔/耐久/`custom_model_data`；客户端带组件的 `SetCreativeModeSlot`/点击预测被拒；`api/payload.rs::ItemStackPayload` 已有丰富字段但宿主未用 | **P0** | W4：`pw/player.rs`（WS-A 后串行）、`pw/codec.rs`（或拆 `pw/codec/items.rs`）、`pw/world.rs` |
| 背包点击语义（46 槽） | `v4/inventory.rs` + `v4/play/gameplay/crafting.rs::{handle_inventory_click,apply_inventory_changed_slots,slot_from_hashed}` | `pw/player.rs:234 Inventory::click`（36 格，支持 0/1/2/3/4/6；`menu_slot_to_inventory` 映射 9..44） | 缺拖拽（QUICK_CRAFT 5）、副手 SWAP（40）、Shift 移入容器/合成格、槽 0..4（合成/护甲/副手）；无 `SetPlayerInventory` 单槽增量包，整包 46 槽重发 | P1 | W4：`pw/player.rs`、`pw/world.rs`、`pw/codec.rs` |
| 装备 / 副手 / 可见装备同步 | `v4/inventory.rs::visible_equipment/set_equipment_slot/equipment_packet` | 无（护甲槽 5..8 与副手 45 恒空；`codec.rs` 无 `PACKET_SET_EQUIPMENT`） | 无护甲/副手槽、无 `set_equipment` 广播（其他玩家看不到手持/装备）、无属性修饰入口（rpg1 LevelStats/元素套依赖） | P1 | W4：`pw/player.rs`、`pw/codec.rs`、`pw/world.rs` |
| 玩家 NBT 持久化 | `v4/player_data/{model,vanilla,database}.rs`（原版键 + `qexed.payload` JSON + 保留 `raw_nbt`；vanilla/mongodb/mysql 三引擎；异步锁+autosave） | `pw/player.rs:797 player_data_to_nbt`/`:843 apply_player_data`/`:951 load_player_data`/`:965 save_player_data`（`<save>/playerdata/<uuid>.dat`，DataVersion 5141；平铺键 `Dimension/Pos/Yaw/Pitch/GameMode/Selected/Health/Food/Saturation/Xp*/Inventory[Slot,Count,ItemId,Item]`） | 不保留未知原版 NBT（`raw_nbt` 丢失）；无 `Rotation` 列表；物品仅 id/name/count；无版本迁移/数据库引擎；每 100 tick + 退出同步写盘 | P1（数据兼容按 P0 处理） | W7：新增 `pw/player_data_compat.rs` 兼容读写（同时识别两套键，默认只读打开旧存档）；`pw/player.rs` 集成（串行） |
| 经验曲线 / 经验来源 | `v4/play/survival.rs` 经验字段 + 击杀/熔炼经验 | `pw/player.rs:633 xp_needed_for_level`/`:647 xp_state_for_total`；`/xp add/set/query`；`PACKET_SET_EXPERIENCE` | 仅命令改经验；无击杀/采矿/熔炼经验与经验球；无附魔/铁砧消耗；`last_xp_sent` 仅命令时更新 | P1 | W5/W4：`pw/player.rs`、`pw/world.rs` |
| 饥饿 / 饱和 / 回血 / 摔落 / 虚空 | `v4/play/survival.rs::SurvivalState`（`tick/apply_movement_with_flight/fall_damage_profile/apply_damage/heal/eat/can_eat/death_message/from_stored/to_stored`） | `pw/player.rs:407 SurvivalState`（`tick/on_move/damage/reset`）；`pw/world.rs:1416 prepare_survival_sync`、`:1802` 摔落累计 | 无进食（`SERVERBOUND_USE_ITEM=67` 未处理）、无干草/黏液/滴水石特殊落地、无本地化 DeathMessage（固定 `"{name} died"`、cause `"unknown"`）、无 `SetHealth` 动作 | P1 | W5：`pw/player.rs`、`pw/world.rs` |
| 死亡 / 重生 / 死亡掉落 | `v4/play.rs::handle_player_death/drop_player_inventory_on_death/respawn_player/broadcast_death_message` | `pw/world.rs:2879 respawn_for`（重置生存、回出生点、发 `respawn` + 区块/实体帧）；`world.rs:1467 apply_death_event`（派发 `PlayerDeath`） | 死亡不清空/不掉落背包（`respawn_for` 保留 inventory）；无死亡地点/床重生；无死亡掉落物 | P1 | W5：`pw/world.rs`、`pw/player.rs`（+ 掉落物实体） |
| 耐久消耗（ItemDurability） | `v4/play/gameplay/durability.rs::damage_item/apply_unbreaking`、`v4/play/gameplay/items.rs::durability/is_unbreakable`、`PluginEvent::ItemDurability` | 无（物品无 damage/max_damage 字段；挖掘/攻击不扣耐久） | 无耐久组件/Unbreaking/经验修补/破坏音效/`ItemDurability` 派发 | P1 | W4：`pw/player.rs`、`pw/world.rs`（`finish_break`/攻击路径） |
| 移动 / 飞行 / 游泳状态 | `v4/play.rs::apply_survival_movement/apply_fall_block_side_effects/fall_location_for_climbable` | `pw/world.rs:1802 handle_move_player_for` 仅更新坐标/朝向/on_ground + 摔落 | 无水中/攀爬/岩浆/飞行检测、无疾跑/游泳饱食消耗、无 `PlayerInput` 派发 | P1 | W5：`pw/world.rs`、`pw/player.rs` |

### 1.5 物品组件 / 附魔 / 铁砧 / 酿造

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 1.20.5+ DataComponents 编解码 | `v4/play/gameplay/items.rs::item_stack_payload/upsert_component`；`qexed_protocol::types::Slot` 组件读写 | `api/payload.rs::ItemStackPayload`（item_id/item_name/display_name/count/damage/max_damage/enchantments/plugin_enchantments）与 `ItemEnchantment`/`PluginEnchantment` 类型已移植；`pw/codec.rs` 写空组件 | 宿主无组件容器（名称/lore/附魔/自定义数据/`custom_model_data`）；`GiveItem` 忽略 name/lore；`compat/bridge.rs::actions_from` 丢弃 `PlayerAction::GiveItem` 的附魔字段；无 PDC 等价 KV | **P0**（rpg1 ItemMeta 硬依赖） | W4：`pw/player.rs`、`pw/codec.rs`、`api/bridge.rs`、`compat/bridge.rs` |
| 物品名称/lore/附魔显示 | `v4/play/gameplay/items.rs::display_name/enchantments/plugin_enchantments`、`v4/play/gameplay/enchanting.rs::upsert_vanilla_enchantment/upsert_plugin_enchantment/upsert_glint_override` | 无（`pw/codec.rs::component_literal` 仅纯文本，`MenuItemStack` 仅 name/lore 文本，无样式/附魔 glint） | 无富文本组件（颜色/样式/翻译键）、无附魔列表渲染、无 `stored_enchantments` | P1 | W4：`pw/codec.rs`、`pw/player.rs` |
| 附魔台（EnchantingOptions） | `v4/play/gameplay/enchanting.rs::open/close/handle_button_click/handle_click/recompute/sync`（`EnchantingRuntime`：书架数、等级/青金石消耗、原版+配置+插件附魔 offer、互斥集） | 无 | 无附魔台界面/菜单类型、offer 生成、`EnchantingOptions` 派发、附魔写入组件、等级扣除 | P1 | W5：`pw/player.rs`、`pw/world.rs`、`pw/codec.rs`、`api/payload.rs` |
| 铁砧 / 砂轮 / 锻造台 / 切石机 | v4 **未发现独立铁砧/酿造/砂轮/锻造台运行时**；仅 `v4/play/recipes.rs::update_recipes` 下发 `smithing_*` 属性集与 `stonecutter_recipes`；`v4/play/mining.rs` 仅含 anvil/grindstone 硬度名 | 无（`codec.rs` 无 `update_recipes` 包，无对应菜单） | v4 也缺（不可把“移植 v4”当完整原版）；r1 需按原版语义新建（修复/合并附魔/重命名、药水酿造） | P2（需新建而非移植） | W5 后续：`pw/world.rs`、`pw/codec.rs` |
| 酿造台 / 药水 | `v4/play/gameplay/effects.rs` 有药水效果运行时（`add_effect/apply_instant_effect/tick`）与 `potion_effects_for_id`，**无酿造台方块实体** | 无（无效果运行时/药水物品语义） | 无酿造台/炼药锅/药水效果；`PotionEffectTick` 无派发 | P1（效果运行时）/ P2（酿造台） | W5：`pw/player.rs`、`pw/world.rs`、`pw/codec.rs` |
| 配方书数据包 | `v4/play/recipes.rs::{send_initial_recipe_book,update_recipes_packet,recipe_book_add_packet,RecipeBookRegistry::load}`（读取 datapack recipe JSON，构造 `UpdateRecipes`/`RecipeBookAdd`/stonecutter/分类） | 无（`codec.rs` 无 `update_recipes`/`recipe_book_add` 包，无配方注册表） | 客户端无配方书；无 datapack 配方 JSON 读取/缓存；合成/熔炉配方表未建 | P1 | W5：`pw/codec.rs`、新增 `pw/recipes.rs`、`pw/world.rs` |
| 合成/熔炼/附魔/熔炉插件事件 | v4 各 `plugins.apply_*`：`CraftingRecipe/CraftItem/EnchantingOptions/FurnaceRecipe/FurnaceTick` | `compat/plugins/mod.rs:532/551/563/578/600` 已实现；宿主无调用点 | 类型与 v4-compat 方法齐备但宿主未接 | P1 | W5：`pw/world.rs`、`api/bridge.rs`（新增 ExternalEvent 或服务直连） |

### 1.6 合成 / 熔炉 / 方块实体 / 容器 / 告示牌 / 头颅

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 2×2 / 3×3 合成 | `v4/play/gameplay/crafting.rs::CraftingRuntime::{open,close,handle_click,handle_inventory_click,recompute_result,consume_grid_once}`、`RecipeRegistry::match_grid/matches_shaped_at`、`tag_matches_item` | 无（`pw/player.rs` 36 格无合成格/结果槽；46 槽映射 0..4 恒空） | 无合成网格/结果槽交互、shaped/shapeless/tag 匹配、Shift 批量合成、`CraftingRecipe`/`CraftItem` 派发 | P1 | W5：`pw/world.rs`、`pw/player.rs`、`pw/codec.rs`、新增 `pw/crafting.rs` |
| 熔炉 | `v4/play/gameplay/furnace.rs::FurnaceRuntime::{open,close,handle_click,tick,sync}`、`resolve_recipe/fuel_ticks/merge_output`、`FurnaceRegistry` | 无（`sdk/furnace.rs::FurnaceBatch/FurnaceState` 仅基准数据切片，未接 PlayWorld） | 无熔炉方块实体/燃料/烧炼进度/输出槽、无 `FurnaceRecipe`/`FurnaceTick` 派发 | P1 | W5：`pw/world.rs`、`sdk/furnace.rs` 接入、`pw/codec.rs` |
| 真实方块实体与容器（箱子/漏斗/发射器/告示牌/头颅/床） | `v4/world/chunk_nbt.rs::{block_entities,block_entity,block_entity_update_tag,remove_block_entity_at}`、`v4/play.rs` 容器/告示牌处理、`v4/entities/manager.rs`（头颅/展示） | 无（`pw/nbt_chunk.rs` 只保留 block_states/biomes/heightmaps，不解析/保存 `block_entities`；`ChunkData` 无方块实体表） | 无方块实体存储与 NBT 往返（`to_nbt` 不写 `block_entities`，读写会丢失原版区块内方块实体）；无 generic_9xN 之外的容器菜单类型、无漏斗 tick、无告示牌编辑、无头颅皮肤 | P1（rpg1 SignGuard/监控头颅/售货机依赖） | W5：`pw/nbt_chunk.rs`、`pw/world.rs`、`pw/codec.rs` |
| 配置化箱子菜单 | `v4/play/menus.rs::{open_menu,open_menu_for_client,handle_container_click,close_menu,resync_menu_content}`、`bedrock_form/action_for_bedrock_form_response`、`sync_hotbar_items/fixed_hotbar_slot/action_for_hotbar_item`、`render_menu_text/render_menu_lore` | `pw/menus.rs`（`Menus::load_from/from_toml/resolve_menu/slots/open_frames/content_payload`；`MenuActionKind` None/OpenMenu/Transfer/Command/Message/Hide/Show/TogglePlayers）；`pw/world.rs:2455/2518/2600` | 无 `hotbar_items` 同步/固定槽保护（反序列化但未使用）、无 `reset_inventory_on_join` 执行、无 Placeholder 渲染、无点击后 resync 保持打开语义、无基岩表单菜单（`qexed:menu:` form id） | P0/P1（rpg1 菜单/表单高频） | W3：`pw/menus.rs`、`pw/world.rs`（串行）、W2 `pw/placeholders.rs` |
| 容器点击语义（非菜单容器） | `v4/play.rs::container_click_affects_fixed_menu_slot/container_click_affects_navigator_slot`、`v4/play/gameplay/crafting.rs::handle_click` | `pw/world.rs:2408 handle_container_click_for`（仅 `container_id==0` 玩家背包与 `2` 菜单窗；其他容器 ID 忽略） | 无真实容器窗口 ID/槽位映射；无 `ContainerClick` 的 `state_id` 校验；菜单点击不触发事件 | P1 | W5：`pw/world.rs`、`pw/codec.rs` |
| 菜单/热键栏保护与导航 | `v4/play/menus.rs::hotbar_item_matches/action_for_hotbar_item`、`v4/play/lobby.rs::navigator_item/handle_use_item` | 无导航物品/热键栏锁定 | 无导航物品/菜单热键栏触发/背包锁定（rpg1 InventoryLock 需要） | P2 | W3：`pw/menus.rs`、`pw/world.rs` |
| 告示牌/书/头颅索引数据 | v4 无独立 SignIndex/BookIndex（由插件/配置侧）；`v4/world/chunk_nbt.rs` 可读写 block_entities NBT | 无 | 依赖方块实体表落地后提供 NBT 读取/更新通道（`SignChange`/`BookEdit` 包未处理） | P2 | W5 后续：`pw/nbt_chunk.rs`、`pw/world.rs` |

### 1.7 掉落物 / 经验球 / 拾取

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 方块破坏掉落物实体 | `v4/play/drops.rs::{block_drop_item,block_drop_preview_packets,collect_dropped_items}`、`v4/play/mining.rs::{default_block_drops,block_drop_outcome,drop_position}`、`v4/entities/manager.rs::drop_item` | `pw/world.rs:1629 finish_break` 直接把掉落塞进玩家背包（`inventory.add_item`）；`pw/player.rs:735 drop_item_for_block_state`（固定映射，无时运/精准采集/工具判定） | 无掉落物实体（`add_entity` item entity）/掉落预览/拾取延迟/合并堆叠；无 `PlayerItemPickup` 派发；挖掘速度不区分工具/效率/急迫（`MiningSpeed` 仅由插件给最终 speed） | P1 | W5/W4：`pw/world.rs`、`pw/codec.rs`、`pw/player.rs`（+ 实体表） |
| 玩家丢弃物品（Q 键 / 拖出） | `v4/inventory.rs::drop_selected/drain_droppable_items`、`v4/play.rs::player_action_drops_item` | `pw/world.rs:2160` `action 4\|5` 仅从背包删除并回发 `container_set_slot` | 丢弃物品直接消失（无掉落物实体/他人可见）；`ContainerClick` 拖出丢弃未处理 | P1 | W5：`pw/world.rs` |
| 死亡掉落 | `v4/play.rs::drop_player_inventory_on_death` | 无（`respawn_for` 保留全部背包） | 死亡不掉落（生存/冒险），与 v4 不一致 | P1 | W5：`pw/world.rs` |
| 经验球 | `v4/play/survival.rs` + 经验实体/拾取（`v4/entities/manager.rs`） | 无（经验仅命令设置） | 无经验球实体/拾取/`PlayerItemPickup` 经验分支 | P2 | W5 后续 |
| 拾取事件（PlayerItemPickup） | `v4/play.rs` 拾取流程调用 `plugins.handle_player_item_pickup` | `compat/plugins/mod.rs:1023 handle_player_item_pickup` 已实现；宿主无调用 | 无掉落物/拾取实体，事件链路无法触发；响应 `cancel/consume/actions` 未落地 | P1 | W5：`pw/world.rs`、`api/bridge.rs` |

### 1.8 方块编辑 / 区域保护 / 世界编辑 / 世界规则

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 方块破坏状态机 | `v4/play/mining.rs::{PendingDig,tick,matches,is_complete,destroy_stage,mining_context,required_break_duration}`、`held_item_allows_adventure_break/block_predicate_allows` | `pw/world.rs:1976 handle_player_action_for`（0/1/2/3）、`pw/player.rs:536 PendingDig`（`new/with_required/can_finish`）、`world.rs:1705 apply_start_destroy`；`BlockBreak` 已派发（PR #48） | 无破坏动画阶段广播（`destroy_stage`）、无冒险模式谓词白名单、无工具/附魔/急迫修正（仅硬度秒数）、无破坏音效/粒子；**`MiningSpeed` 进行中（WS-A 未提交）** | P1（WS-A 收尾） | W4 收尾：`pw/world.rs`、`pw/player.rs`、`pw/codec.rs` |
| 方块放置与放置上下文 | `v4/inventory.rs::block_state_for_placement/placed_block_state_for_item/PlacementContext`（台阶半砖/楼梯朝向/原木轴向/火把附着面/可替换方块）、`v4/play.rs` 放置分支 | `pw/world.rs:2234 handle_use_item_on_for`（仅把物品默认 block_state 放到 `pos+face`，要求目标为 air；`registry.item(..).block_state_id`） | 无朝向/半砖/楼梯/含水/可替换方块（草/雪/水）判定；仅 creative/survival，adventure 禁止放置；放置不扣耐久；`UseItemOn` 任何动作都会取消放置 | P1 | W4：`pw/world.rs`、`pw/registry.rs`（block state 属性元数据）、`pw/codec.rs` |
| 编辑区域保护 | `v4/play.rs` 编辑区域/小游戏场馆保护（对应 `RegisterEditRegion` 语义） | `pw/world.rs:462 register_edit_region`、`:474 regions_at`、`:497 player_can_break`、`:512 player_can_place`、`:527 plugin_can_write`；`ExternalAction::RegisterEditRegion`（`:3108`）；测试 `edit_regions_*` | 仅运行时内存（重启丢失，`runtime_only` dead_code）；无持久化/区域查询 API/事件钩子（领地查询、冻结模式）；自定义维度默认拒绝玩家破坏/放置，原版维度默认允许 | P0（小游戏/场馆保护已用） | W4（等 WS-A）：`pw/world.rs` 持久化与查询动作 |
| 世界编辑动作（SetBlock/BreakBlock 批量） | `v4/world/manager.rs::{place_block,set_runtime_block,place_blocks}`、`v4/play.rs::apply_vanilla_block_state_updates` | `pw/world.rs:3003 flush_block_edits`（按 `(dimension,cx,cz)` 分组、`plugin_can_write` 过滤、`set_blocks`、落盘、按维度投递 `block_update`）；`ExternalAction::SetBlock/BreakBlock` | 无邻域方块更新（只改目标格）、无流体/重力/植物/红石联动；批量写盘每 chunk 一次同步 `.mca` 写；`BreakBlock` 不产生掉落 | P1 | W5/W4：`pw/world.rs`、`pw/nbt_chunk.rs` |
| 世界规则（gamerule） | `v4/world/rules.rs::WorldRulesManager`（按维度 `read_only/block_updates/light/light_algorithm/time_value/fixed_time/daylight_cycle/tick_step`，落盘 rule 文件）、`v4/play/chat.rs::handle_gamerule_command` | 无（`pw/world.rs` 只有全局 `world_time: AtomicI64`；`/time` 仅改它；`pw/dimension.rs` 只有维度名/类型/目录） | 无按维度规则/时间/昼夜/只读/方块更新/光照/固定时间/tick_step、无 `gamerule` 命令、无规则持久化；`set_time` 仅 25 tick 广播一次全局时间 | P1 | W6：新增 `pw/world_rules.rs`、`pw/world.rs`（串行）、`pw/commands.rs`（W1 合并后）、`pw/dimension.rs` |
| 结构/实体/区域命令 | `v4/play/chat.rs::handle_structure_command/handle_entity_command/handle_npc_command` | 无（仅 `/dimension`） | 无 `/entity`、`/npc`、`/structure` 管理命令；与 rpg1 `npc`/`structure` 插件命令名冲突需统一 | P2 | W1/W6 后续 |

### 1.9 红石 / 流体 / 随机刻 / 区块 tick

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 红石信号/元件运行时 | `v4/play/gameplay/redstone.rs::RedstoneRuntime::{new,tick,schedule_button_release,schedule_tnt_explosion,should_delay_redstone_update,observer_updates_after_block_changes,updates_after_block_changes}`；`next_redstone_state/redstone_wire_state/repeater_state/comparator_state/tnt_explosion_air_blocks/pressure_plate_*/tripwire_*/daylight_detector_power` | 无（`qexed_kernel::engine::{RedstoneEngine,RedstoneMiddleware}` 仅契约 + `NoopRedstoneEngine`；`sdk/engine.rs::tick_redstone/differential_redstone` 仅槽调用） | 无计划刻队列/红石线/中继器/比较器/活塞/观察者/按钮/压力板/绊线/阳光传感器/TNT；无 `redstone_max_distance` 配置；`RedstoneMiddleware` 未接 PlayWorld | P1 | W6：新增 `pw/redstone.rs`、`pw/world.rs`（tick 挂钩）、`sdk/engine.rs` |
| 流体流动 | `v4/play.rs::{enqueue_block_change,enqueue_fluid_seeds,enqueue_fluid_continuation,compute_fluid_tick_changes,apply_fluid_updates}`、`v4/world/chunk_nbt.rs::fluid_positions_*` | 无（`pw/registry.rs::is_fluid` 仅用于 section `fluidCount`；`nbt_chunk.rs` 不持久化流体队列） | 水/岩浆不流动、不更新含水状态；无流体 tick 任务/队列 | P1 | W6：新增 `pw/fluid.rs`、`pw/world.rs`、`pw/registry.rs` |
| 随机刻 / 农作物 / 火 / 树苗 / 雪冰 | `v4/play.rs::{environment_tick_updates,collect_environment_tick_updates,crop_random_tick,fire_tick_updates,sapling_random_tick,column_plant_tick_updates,apply_environment_block_state_updates}`、`should_tick_farmland` | 无（`pw/world.rs:1197 on_tick_for` 只有生存/时间/区块/外部事件） | 无随机刻调度/农作物生长/耕地湿润/火蔓延/树苗生长/雪冰融化/甘蔗仙人掌；无 `farmland_tick_ms` 配置 | P1 | W6：新增 `pw/random_tick.rs`、`pw/world.rs` |
| 区块 tick / 计划刻 | `v4/play.rs` tick 循环（`GameplayRuntime::should_tick_furnace/redstone/oxygen/farmland`、`tick_due`） | 无（`pw/world.rs` 仅按玩家 `on_tick_for` 驱动，`pw/hooks.rs:106` 40ms/tick ≈ 25 TPS；无全局世界 tick/方块 tick 表） | 无每 tick 全局方块 tick/计划刻持久化；玩家离线时世界不 tick；tick 频率与 20 TPS 不一致（40ms 而非 50ms） | P1 | W6：`pw/world.rs`（+ 全局 tick 线程）、`pw/hooks.rs`、`pw/nbt_chunk.rs`（pending ticks） |
| 区块加载/卸载副作用（ChunkLoad/ChunkUnload） | `v4/play/chunks.rs::{update_center,apply_due_center_update,reset_after_respawn}`、`ChunkLoad`/`ChunkUnload` 插件事件 | `pw/world.rs::{chunk_in,update_center_for,enqueue_for,persist_chunk_in}`；无 `ChunkLoad/ChunkUnload` 派发 | 区块加载/卸载不通知插件（rpg1 BlockView/副本/世界编辑插件依赖） | P1 | W4：`pw/world.rs`、`api/bridge.rs` |
| 环境 tick 配置 | v4 `Gameplay` 配置（`furnace/furnace_blocks/redstone/furnace_tick_ms/redstone_tick_ms/redstone_max_distance/farmland_tick_ms/oxygen_tick_ms`） | 无（`pw/world.rs` 仅有 `QEXED_PLAY_VIEW_RADIUS`/`QEXED_PLAY_SPAWN_RADIUS`/`QEXED_WORLD_SEED`/`QEXED_PLAY_SAVE_DIR` 等环境变量） | 无玩法总开关/间隔配置；无法灰度启用 furnace/redstone/oxygen/farmland | P1 | W6：新增 `pw/gameplay_config.rs`（TOML）+ 环境变量兼容 |

### 1.10 世界生成 / 多世界 / 临时世界 / 结构 / 光照

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 地形/装饰生成 | `v4/world/vanilla_noise.rs`（152KB）、`world/generator.rs`、`world/manager.rs` | `crates/world/qexed_world/src/{density/*,generator/*,decoration/features/*}`、`chunk/nbt.rs`、`region.rs`；`qexed_world_plugin` `ChunkGenerationHook`、`CoreSdk::generate_chunk_in` | r1 已有独立完整生成管线（性能优于原版，M20）；结构放置与部分地表扩展未做；两实现细节未逐项对齐 | P2 | 不移植 v4 生成器；M36 仅对照验证 |
| 多世界/维度实例 | `v4/world/manager.rs::{with_instances,with_worlds}`、`WorldInstanceStorage`、`v4/world/cluster.rs::{ClusteredWorldGenerator,ClusterRouter}` | `pw/dimension.rs`（OVERWORLD/NETHER/THE_END、`region_dir` 支持 `dimensions/<ns>/<path>/region`、路径穿越防护）；`sdk/engine.rs::{register_world,create_world,unregister_world,world_source}` | 无 `WorldInstance` 配置/临时实例创建销毁/分片路由；自定义维度 `type_id` 回退 0；无每实例存储；自定义维度仅 void 区块 | P1 | W6：`pw/dimension.rs`、新增 `pw/world_instances.rs`、`sdk/engine.rs` 集成 |
| 世界编辑区域/临时世界 | `v4/world/manager.rs::{place_block,set_runtime_block,place_blocks,register_edit_region,replace_edit_regions}` | `pw/world.rs::EditRegion` + `ExternalAction::{RegisterEditRegion,SetBlock,BreakBlock}`、`plugin_can_write`、`flush_block_edits` | 有编辑区域与批量写入；无临时世界/实例生命周期/快照重置；`runtime_only` 仅透传 | P1 | W6：`pw/world_instances.rs`（`world.rs` 集成串行） |
| 结构模板放置 | `v4/structures.rs::{StructureTemplate::instantiate,get_template,list_templates}`、`v4/world/generator/features_structures.rs` | 无（`qexed_world/src/lib.rs` 明确 structure placement 未入管线；`data/mod.rs` 仅加载 structure 标签/模板池元数据） | 无结构模板实例化/放置/结构生成；`/structure` 命令不存在 | P1 | W6：新增 `crates/world/qexed_world/src/structures.rs` + 命令接入 |
| 光照引擎 | `v4/world/light.rs::{WorldLightMode/Algorithm,light_for_mode,sky_light_from_dampening,sky_light_from_neighbourhood,light_update_data,empty_chunk_packet}` | 无动态光照引擎；`nbt_chunk.rs` 仅序列化 light 段，区块包发既有 light | 无天空光/方块光传播、无局部 `light_update`；夜晚/洞穴/副本体验受限 | P1 | W6：新增 `crates/world/qexed_world/src/light.rs` + `nbt_chunk.rs` 集成 |
| 区块缓存/热路径优化 | `v4/world/optimized_blocks.rs::{FastBlockCache,IBlockKey,ArrayBlockProvider,prefetch_block_region}` | `pw/world.rs` `chunks: Mutex<HashMap<dim, HashMap<(i32,i32),ChunkData>>>` 全量内存缓存 | 无容量淘汰/LRU/热块缓存/预取；大视距内存与锁竞争风险 | P2 | 归 M32/GTASA 性能工作流，不在本矩阵重复 |
| 方块实体/箱子持久化 | `v4/world/manager.rs::{load_region_chunk,write_region_chunk}` + `v4/world/chunk_nbt.rs` | `pw/nbt_chunk.rs` 仅区块序列化；菜单容器不入世界存档 | 无箱子/告示牌/熔炉等方块实体 NBT 持久化 | P1 | W5：`pw/nbt_chunk.rs` + `pw/menus.rs` |
| 只读/每世界存储配置 | `v4/world/manager.rs::{read_only,ensure_storage,ensure_configured_storage}` | `pw/dimension.rs::region_dir` + `save_dir`（固定 `<save>/region`、`DIM-1/region`、`DIM1/region`、`dimensions/<ns>/<path>/region`） | 无只读模式/每世界独立存储路径配置 | P2 | W6：`pw/dimension.rs`、`server_config.rs`（W1） |
| ore_pits/集群实体（小游戏特性） | `v4/world/ore_pits.rs`、`v4/cluster_entities.rs`、`v4/services.rs::{evacuate_ore_pit_players,broadcast_ore_pit_updates}` | 无 | 属特定玩法，不在通用服务器核心 | P2 | 按需，不优先 |

### 1.11 实体 AI / 自定义实体 / 生成 / 战斗 / 投射物 / 载具

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 实体管理器 / 受管实体 | `v4/entities/manager.rs`（291KB）：`EntityManager::{spawn,spawn_local,remove,tick_ai,tick_ai_with_world_rules,spawn_packets_for_dimension,spawn_packets_for_view,apply_entity_ai_overrides}`、`managed_entity_view_packets` | `pw/world.rs:95 EntityRecord{entity_id,uuid,key,dimension,entity_type,x,y,z,yaw,pitch,display_name,main_hand_event,off_hand_event,attack_event,health}`；`ExternalAction::EntityUpsert/EntityMove/EntityRemove`；`entity_add_frames/apply_entity_upsert`；`NpcInteract` 派发（`:2733`） | 实体仅内存（重连/重启丢失）；无装备/姿态/属性；`display_name` 仅 custom name；无展示实体（ArmorStand/TextDisplay/ItemDisplay/BlockDisplay）；`entity_type` 缺省回退 villager(145) | **P0**（小游戏 NPC 已用；rpg1 NPC/展示实体受阻） | W4：新增 `pw/entities.rs`、`pw/world.rs` 迁移接入（串行） |
| 自定义实体注册（CustomEntities） | `v4/entities/manager.rs` 自定义实体/AI 定义 + `v4/play/context.rs:164 register_custom_entities`（`CustomEntityDefinition`：id/entity_type/shell_entity_type/registry_id/display_name/ai/ai_params） | `api/payload.rs::CustomEntityDefinition/CustomEntityRegistryResponse` 已有；`compat/plugins/mod.rs:760 custom_entities` 已实现；宿主无调用点 | 自定义实体定义不注入宿主实体表；无壳实体/模型映射（rpg1 `@cet_` 依赖 Geyser 补丁与实体元数据） | **P0** | W4：`pw/entities.rs`、`pw/world.rs`、`api/bridge.rs`、`compat/bridge.rs` |
| 实体 AI tick（EntityAiTick） | `v4/entities/manager.rs` 实体 tick + `EntityAiTickQuery/Response`（`EntityAiOperation`：移动/伤害/生成/移除/名称等） | `api/payload.rs::EntityAiTickQuery/EntityAiEntityPayload/EntityAiOperation` 已有；`compat/plugins/mod.rs:773 handle_entity_ai_tick` 已实现；宿主无 `ExternalEvent`/无每 tick 调用 | 无实体 AI tick 循环/附近玩家查询/AI 操作落地；与 `sdk/slot.rs` 行为槽未接通 | **P0** | W4：新增 `pw/entity_ai.rs`、`pw/world.rs`、`api/bridge.rs`、`sdk/slot.rs` 接入 |
| 自然生物 / 生成 / 掉落表 | `v4/entities/manager.rs::{spawn_from_rules,entity_death_drops,drop_item,attack_entity,drop_entity_death_loot,send_dropped_item_update,send_death_animation,send_damage_feedback,send_knockback}` | 无（无自然生物实体/生成器/死亡掉落表/伤害反馈/击退/死亡动画） | 无原版生物（僵尸/苦力怕/村民）实体同步与 AI、无刷怪、无掉落物、无击退/受伤动画/音效 | P1 | W4：`pw/entities.rs`、`pw/world.rs`、`pw/codec.rs` |
| 玩家攻击链（PlayerAttack） | `v4/play/gameplay/combat.rs::{attack_entity,base_attack_damage,material_damage,combat_enchantment_damage,base_knockback}`、`PlayerAttackQuery/Response` | `pw/world.rs:2664 handle_attack_for`（派发完整 `PlayerAttack`；合并 `NpcInteract(attack)`）；`ExternalAction::EntityAttackResult`（`:3338`：`cancel/damage` 扣血 + 死亡移除广播）；PR #48 已落地 | `weapon` 无组件/附魔（仅 name+count）；`target_player` 恒 `None`（无 PvP）；`knockback/fire_ticks` 被忽略（源码注释明示）；无伤害公式/暴击/护甲/附魔增伤；无 `EntityDeath` 掉落 | P0（在已有基础上补齐） | W4：`pw/world.rs`、`pw/player.rs`、`pw/codec.rs`、`compat/bridge.rs` |
| 投射物 / 弹射物命中（ProjectileHitPlayer） | `v4/entities/manager.rs::spawn_visual_projectile`、`v4/play.rs:1397 handle_projectile_hit_player`、`v4/play/chat.rs` `PlayerAction::SpawnProjectile`、`ProjectileHitPlayerPayload` | 无（`compat/bridge.rs::actions_from` 将 `SpawnProjectile` 映射为 `None` 丢弃；宿主无投射物实体/tick） | 无箭/雪球/自定义投射物实体、无命中检测与 `ProjectileHitPlayer` 派发；`ExternalAction` 无 `SpawnProjectile` | P2（依赖实体运行时；rpg1 射击类插件 P1） | W4：`pw/entities.rs`、`pw/world.rs`、`api/bridge.rs`、`compat/bridge.rs` |
| 寻路（Pathfinding） | `v4/play/pathfinding.rs::{find_path,PathQuery,neighbours_toward,movement_cost,is_walkable,collision_shape_at}`（A*，最大 4096 节点、1 格台阶/3 格下落） | `compat/bridge.rs:933 PathfindingBridge::find_path` 恒 `None`（桩）；`compat/plugins/mod.rs:1084 set_pathfinding_service`；`api/payload.rs::PathfindingQuery/Response`；`sdk/engine.rs::PathPlanner` 仅契约 | 无宿主寻路实现/桥接（插件 `Pathfinding` 查询返回空）；`qexed_kernel::engine::PathPlanner` 未实现 | P2（rpg1 Navigation 依赖客户端寻路；有需求可提前） | W4：新增 `pw/pathfinding.rs`、`pw/world.rs`、`compat/bridge.rs` |
| 空间索引 / 碰撞优化 | `v4/entities/optimized_spatial.rs::SpatialHash::{insert,remove,find_nearby,find_in_aabb}`、`optimized_collision.rs` | 无（仅 `pw/world.rs` 逐玩家移动/`last_step`/`on_ground`） | 无实体空间哈希/AABB 查询，实体多时攻击/交互/视距遍历退化 | P1 | W4：新增 `pw/spatial.rs` |
| 载具 / 坐骑 / 玩家实体属性 | `v4/entities/manager.rs` 载具、属性修饰（rpg1 LevelStats 需要 MAX_HEALTH/ATTACK_DAMAGE） | 无（`PlayerSession` 固定 `MAX_HEALTH=20`，无属性模型） | 无玩家/实体属性（最大生命/攻击/移速/击退抗性）、无 `SetHealth/SetAttribute` 动作、无船/矿车/马 | P1（属性）/ P2（载具） | W4：`pw/player.rs`、`pw/world.rs`、`api/bridge.rs` |

### 1.12 Boss / 计分板 / BossBar / ActionBar / Title / 音效 / 进度 / 药水 / 氧气

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| BossBar | `v4/play/chat.rs::apply_plugin_action`（`BossBar`/`RemoveBossBar`，颜色/样式映射）、`v4/play/lobby.rs::{show_boss_bar,update_boss_bar,update_boss_bar_status,remove_boss_bar}` | `pw/world.rs:3185/3198` `BossBar/RemoveBossBar` → `boss_event_add_payload/remove_payload`；`pw/codec.rs::boss_bar_color_id/overlay_id` | 已落地但简化：只发一次性 add 包，无 UUID→玩家映射/进度与标题更新/每玩家可见性；重复下发会创建多个 BossBar | P0/P1（更新语义） | W2：新增 `pw/hud.rs`、`pw/world.rs` 改调（串行） |
| 计分板（侧栏/objective/队伍） | `v4/play/scoreboard.rs::{lobby_sidebar_packets,refresh_lobby_sidebar_packets,custom_sidebar_packets,clear_sidebar_packet,sidebar_packets_with_lines,render_lobby_lines}`（Placeholder 渲染、最多 15 行、objective 名 16 字符）、`v4/play/chat.rs::handle_scoreboard_command` | 无（`pw/codec.rs` 无 `set_objective/set_score/set_display_objective/reset_score` 载荷；无 `Scoreboard` 配置） | 无侧栏/队伍/计分板数据模型与命令；rpg1 的 `spawner`/`story` 使用原版计分板 | P0/P1 | W2：新增 `pw/scoreboard.rs`、`pw/codec.rs`（或 `codec/scoreboard.rs`）、`pw/world.rs`、`pw/commands.rs`（W1 后） |
| Title / Subtitle / ActionBar | `v4/play/chat.rs::apply_plugin_action`（`SystemMessage{overlay}` 等）；v4 HUD 包发送函数名未逐一核实 | `ExternalAction::SetTitle(String)` 退化为 `pw/world.rs:3181` `system_msg`；`pw/codec.rs:1104 set_action_bar_text_payload` 已实现但无调用；`PACKET_SET_ACTION_BAR_TEXT` 已定义 | 无 `SetTitle/SetSubtitle/SetActionBar/SetTabListHeaderFooter/ClearTitle` 动作；Title 被当作聊天系统消息显示 | **P0**（rpg1 大量 Title/ActionBar 提示） | W2：`pw/codec.rs`（`set_title_text`/`set_subtitle_text`/`set_title_animation`）、`pw/hud.rs`、`pw/world.rs`、`api/bridge.rs`、`compat/bridge.rs` |
| 音效（Sound） | `v4/play/gameplay/sounds.rs::{play_at,sound_event_id,fallback_sound_event_id,sound_source_id}`、`SoundPayload/Response`、`PluginEvent::Sound` | 无（`pw/codec.rs` 无 `sound`/`entity_sound`/`level_event` 载荷；无 `Sound` 事件派发） | 无音效包发送/播放 API、无 `Sound` 插件事件（rpg1 音频走 `pyrpc` 客户端通道，另有 `QexedBgm`） | P1 | W2：`pw/codec.rs`、`pw/hud.rs`、`pw/world.rs`、`api/bridge.rs` |
| 进度（Advancements） | `v4/play/gameplay/advancements.rs::{send_initial,grant_triggers,advancement,normalized_advancement_id}`、`AdvancementGrantQuery/Response`、`CustomAdvancement` | 无（`pw/codec.rs` 无 `advancements`/`update_advancements` 载荷；无 `AdvancementGrant` 派发） | 无原版进度同步/自定义进度/触发；rpg1 `no_advancement` 目前“无进度可拦”但期望事件 | P2 | W2：`pw/codec.rs`、`pw/world.rs` |
| 药水效果 / 状态效果（PotionEffectTick） | `v4/play/gameplay/effects.rs::{EffectRuntime::new,has_effect,amplifier,add_effect,apply_instant_effect,tick,apply_periodic_effect,send_update}`、`PotionEffectTickQuery/Response` | 无（无 `update_mob_effect`/`remove_mob_effect` 载荷、无效果表、无周期伤害/回血） | 无状态效果运行时/属性修饰/粒子、无 `PotionEffectTick` 派发；食物/药水效果均缺 | P1 | W5：`pw/codec.rs`、`pw/player.rs`、`pw/world.rs`、新增 `pw/effects.rs` |
| 氧气 / 溺水（PlayerOxygenTick） | `v4/play/gameplay/oxygen.rs::{OxygenRuntime::new,air,tick}`（300 最大空气、-20 溺水伤害、水下呼吸/保护附魔）、`PlayerOxygenTickQuery/Response` | 无（`pw/world.rs` 无水下检测/air 状态） | 无氧气值/`set_air_supply` 同步、无溺水伤害、无 `PlayerOxygenTick` 派发 | P2（rpg1 低优先级；原版玩法 P1） | W5：`pw/world.rs`、`pw/player.rs`、`pw/codec.rs` |
| 大厅状态 BossBar 配置化 | `v4/play/lobby.rs::{boss_bar_enabled,show_boss_bar,update_boss_bar_status}` | 无配置化状态条 | 无周期刷新与状态聚合驱动 | P2 | M36-大厅 |

### 1.13 菜单 / 箱子界面 / 基岩表单 / Geyser

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 配置化箱子菜单引擎 | `v4/play/menus.rs::{Menus,open_menu,open_menu_for_client,handle_container_click,close_menu,resync_menu_content,resolve_menu,menu_slots}` | `pw/menus.rs`（`Menus::load_from/from_toml/resolve_menu/menu_type/slots/open_frames/content_payload`，`MenuActionKind` 8 种）；`pw/world.rs:2455/2518/2600`；`qexed_menus.toml` 单测通过 | 无热键栏物品/固定槽保护/重置背包；无 Placeholder；点击动作后 v4 先 resync 保持打开，r1 仅 OpenMenu/Command 保留 active；`menu_id` 大小写不敏感与 v4 一致 | P0/P1 | W3：`pw/menus.rs`、`pw/world.rs`（串行） |
| 基岩表单（Floodgate） | `v4/play/geyser.rs::{GeyserRuntime,mark_floodgate_player,apply_custom_payload,form_packet,apply_form_response,encode_form_payload}`、`v4/play/menus.rs::{bedrock_form,action_for_bedrock_form_response,is_bedrock_menu_form_id}`；通道 `floodgate:form`/`floodgate:skin`/`floodgate:packet` | 无（`pw/world.rs` 未处理 `SERVERBOUND_CUSTOM_PAYLOAD=22`；`pw/codec.rs` 只有 `parse_custom_payload` 工具与 `bungeecord:main` 发送）；`compat/bridge.rs` 将 `SendBedrockForm` 映射为 `None`；`api/payload.rs::BedrockFormResponsePayload` 与 `compat/plugins/mod.rs:787 emit_bedrock_form_response` 已实现 | 无基岩玩家标记/表单 ID 分配/表单 JSON 发送/响应回传；`BedrockFormResponse` 事件链路完全断开；无 Geyser 玩家信息注册（`GeyserPlayerInfoQuery/Response` 仅进程内桩） | **P0**（rpg1 表单 UI 核心：QexedCore/邮件/任务/商店） | W3：新增 `pw/geyser.rs`、`pw/menus.rs`、`pw/world.rs`（入站 custom_payload 分发，串行）、`api/bridge.rs`、`compat/bridge.rs` |
| Geyser/Floodgate 玩家标识 | `v4/play/geyser.rs::mark_floodgate_player/player_info`；`v4/play.rs:1586 upsert_geyser_player_info`；`PluginEvent::GeyserPlayerInfoQuery` | 无（无 `Geyser`/`floodgate` 标识、无客户端信息载荷填充） | 无法区分基岩/Java 玩家；`client_payload`/设备信息为空 | P1 | W3：`pw/geyser.rs`、`api/bridge.rs` |
| 通用 `custom_payload` 双向通道（含 `pyrpc`） | `v4/play/geyser.rs::apply_custom_payload`、`v4/play/chat.rs::apply_plugin_action` | 无（`pw/world.rs` 仅出站 BungeeCord `custom_payload`，无入站 `serverbound_custom_payload` 分发；`floodgate:form`/`pyrpc` 未处理） | 插件菜单与客户端 Mod 通道（`floodgate:netease` 约 90 个 `qexed_*` 通道）不可用；无 `ExternalEvent::PluginMessage`/`ExternalAction::SendPluginMessage` | **P0**（与 M33 P0-5 共享） | W3：`pw/world.rs`、`pw/codec.rs`、`api/bridge.rs`、`compat/bridge.rs`、`compat` 侧 MessagePack/zlib 服务 |
| 菜单动态刷新/占位符 | `v4/play/lobby.rs::{open_menu,refresh_open_menu}`、`v4/play/menus.rs` 渲染上下文 | 无（`menus.rs` 打开后静态内容，仅背包同步） | 无定时/事件驱动菜单刷新与占位符渲染 | P1 | W3/W2：`pw/menus.rs`、`pw/placeholders.rs` |
| 大厅（lobby）玩法 | `v4/play/lobby.rs`（navigator 物品、lobby 菜单、BossBar、状态刷新、`/lobby`、`/server`、状态占位符、传送） | `pw/commands.rs` `/server` + `ExternalAction::ProxyConnect/Transfer`；`pw/menus.rs` 配置菜单可配 Transfer/OpenMenu；无 lobby 模块 | 无内置 lobby 导航物品/状态菜单/自动刷新（目前由配置菜单+插件替代，可接受）；无 `/lobby` 与状态 Placeholder | P2 | W3/M36-大厅 |

### 1.14 资源包 / 注册表同步

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 注册表同步 | `v4/registry_sync.rs::{known_packs,accepts_vanilla_core_pack,ensure_data_ready,SYNCHRONIZED_REGISTRIES,STATIC_TAG_REGISTRIES}` | `qexed_configuration/src/flow.rs`：`select_known_packs` 声明 `minecraft:core/26.4.1`、`registry_data` 按 `data/779/registries.json`（34 动态注册表/601 条）多帧、`update_tags`（16 组）；764/765 单帧 NBT 路径 | 无数据包合并/热重载/覆盖式注册表；静态内嵌数据不可运行时刷新 | P2 | W7：`qexed_configuration/src/flow.rs`、`pw/registry.rs` |
| 资源包推送/合并 | `v4/resource_pack.rs::ResourcePackManager::{from_config,offer}`（Disabled/Url/ObjectStorage/Local）、`v4/resource_pack/model::{ResourcePackOffer,ResourcePackState}`、`local::LocalResourcePack` | 无（`flow.rs` 无 `resource_pack_push/pop`；`server_config.rs` 无资源包配置） | 无法向客户端提供服务端材质/模型/语言资源包 | P1 | W7：新增 `qexed_configuration/src/resource_pack.rs`、`flow.rs`、`server_config.rs`（W1 合并后） |
| 资源包校验/下载源 | `v4/resource_pack/{local,url,object_storage}.rs`、`qexed_resource_pack` 配置 | 无 | 同上 | P2 | 随 W7 资源包批次 |
| 数据包/语言重载 | `v4/l10n.rs::{initialize,localize,localize_entity,localize_enchantment,translate}`；`v4/plugins.rs::emit_config_reload` | `crates/language/qexed_language` 存在（接口未核实）；无 reload 命令 | 无运行时语言切换/配置热重载事件派发（`ConfigReload` 仅 v4-compat 进程启动一次） | P2 | W7：`server_config.rs`/`commands.rs` + `ExternalEvent::ConfigReload` |
| Known packs 协商策略 | `v4/registry_sync.rs::{known_packs,accepts_vanilla_core_pack}` | `flow.rs` 发送 `select_known_packs` 并 `wait_known_packs` 校验 `minecraft:core/26.4.1` | 仅接受原版 core；无资源包/数据包作为 known pack 的协商 | P2 | W7 |
| 语言/实体名本地化 | `v4/l10n.rs` | `qexed_language` 存在但接入点未核实；无 `l10n` 服务注入 Play | 菜单/占位符/物品名无统一本地化 | P2 | W7 |

### 1.15 跨服 / 代理 / RCON / 网络

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| Velocity modern forwarding | `v4/proxy_forwarding.rs::parse_velocity_forwarding_response`（`velocity:player_info`、version 1、HMAC-SHA256、`ForwardedLogin`） | `qexed_login/src/lib.rs::query_velocity_forwarding` + `velocity.rs`（验签、跳过在线认证）；`server_config.rs` 读取 `paper-global.yml` `proxies.velocity.*` 与 `QEXED_VELOCITY_*` | 基础已具备；版本协商/属性上限/失败提示细节未逐项对照 | P2 | 对照验证：`qexed_login/src/velocity.rs` |
| BungeeCord legacy forwarding | `v4/proxy_forwarding.rs::parse_bungeecord_forwarding` | 无（`qexed_login` 仅 Velocity；无 bungeecord 配置） | 无法接传统 BungeeCord/Spigot 群组转发 | P1 | W7：新增 `qexed_login/src/bungee.rs` + `server_config.rs` |
| 出站 `/server`/Transfer/ProxyConnect | `v4/play/chat.rs::apply_proxy_connect_action`；`bungeecord:main` 常量与测试 | `pw/world.rs`：`Command::Server`/`ExternalAction::Transfer`/`ProxyConnect` 发 `PACKET_TRANSFER` 或 `bungeecord:main` `custom_payload`（已实现） | 无 `ProxyConnectResult` 回传（`emit_proxy_connect_result` 未被宿主调用）；无 Velocity 模式出站判断 | P1 | W3/W7：`pw/world.rs`（串行）+ `ExternalEvent::ProxyConnectResult` |
| RCON | v4 合并仓 `crates/qexed/src` 未见 RCON 模块（未核实） | `qexed_rcon/src/lib.rs`（`RconPacket`、`RconServer::{bind,serve,spawn_connection}`、`RconConfig`）；`qexed_server/src/rcon_commands.rs`（list/version/plugins/tps + 插件命令） | 无权限节点、无更多内置命令（op/reload/say 等）、无审计 | P2 | W1：`rcon_commands.rs` |
| 集群/跨服 RPC | `v4/cluster_rpc.rs::{send_request,write_frame,read_frame,endpoint_addr}`、`v4/cluster_shard.rs`、`v4/cluster_entities.rs`、`v4/services.rs` 集群 tick | 无 | 无分片服务器/跨服实体/跨服通信（代理侧 `/server` 已有） | P2 | M36+ 集群（不在当前里程碑） |
| 局域网发现 | `v4/lan_discovery.rs` + `v4/server.rs:14 spawn` | 无 | 无 LAN 广播 | P2 | 按需 |
| 服务器列表/状态 | v4 状态响应（未深读） | `qexed_status/src/lib.rs`（MOTD/max_players/version/protocol/`ServerSettings`、`server_version` 可被 `CoreSdk` 覆盖） | 基本对齐；`sample` 恒空、无图标/`enforces_secure_chat` | P2 | 按需 |
| 连接加密与会话密钥 | v4 协议层实现（合并仓未含网络 crate，未核实） | `qexed_login/src/lib.rs::{enable_legacy_encryption,enable_directional_encryption}`、`session_keys.rs`（RSA-1024 + 778/779 X25519-HKDF 分方向 AES） | 4..=777 legacy 加密与 778/779 方向加密均已实现；与 v4 行为细节未对照 | P2 | 对照验证 |
| 连接限速/接入限制 | v4 `qexed_config` 存在 `app/qexed_ip_connection_speed_test` 配置（服务端实现未核实） | 无（`qexed_hand` 直接接受连接） | 无 IP 限速/连接速度探测配置 | P2 | M36-网络：`qexed_hand`（按需） |

### 1.16 插件宿主 / 事件 / 查询 / 动作（总览）

| 功能项 | v4 实现文件/函数 | r1 已有 | r1 缺口/差异 | 优先级 | 建议批次与涉及文件 |
|---|---|---|---|---|---|
| 宿主插件运行时 | `v4/plugins.rs::PluginManager`、`v4/plugins/host.rs`（56KB）、`v4/plugins/instance.rs`（21KB，wasmtime host APIs/服务） | `qexed_plugin`：`PluginManager`/`HookRegistry`/`StaticLoader`/`ProcessLoader`（v1 帧协议）/`NativeLoader`（T1，M34 待验收）；T0 `PlayWorldPlugin`；独立 GPL 进程 `plugins/v4-compat`（wasmtime 48） | 宿主内无 WASM 运行时（T2）；无 Bukkit/Paper JVM 桥（T3）；插件签名/权限/下载未实现（见 `.opencode/docs/t2-t3-plugin-runtime-plan.md`） | 边界：T2/T3 不在本矩阵 | M34 验收 Native；M35 按 T2/T3 计划 |
| `PluginEvent` 枚举与命名 | `v4`/r1 `api/event.rs`：均 41 变体 + `ALL` 41 | `api/event.rs` 41 变体 + `name()` 映射 | 已对齐；简报“42 类”与源码 41 的偏差需确认口径 | P2 | 仅文档/验收对齐计数 |
| 事件派发面 | v4 各 gameplay 模块调用 `PluginManager::*`（`play.rs`、`play/chat.rs`、`play/chunks.rs`、`play/mining.rs`、`combat.rs`、`crafting.rs`、`durability.rs`、`effects.rs`、`enchanting.rs`、`furnace.rs`、`oxygen.rs`、`sounds.rs`、`advancements.rs`、`placeholders.rs`、`console.rs`、`session.rs`、`context.rs`、`manager.rs`） | `ExternalEvent` 17 变体：PlayerJoin/Leave/Tick/Move/Chat/Command/BlockBreak/BlockPlace/ContainerClick/ContainerClose/PlayerDeath/PlayerAttack/BlockStep/UseItemOn/NpcInteract/MiningSpeed/BlockDrops；`pw/world.rs` 已派发这些点；`compat/bridge.rs` 按事件调用 `compat/plugins/mod.rs` 对应方法 | 41 个 `PluginEvent` 中宿主仅经 17 个 `ExternalEvent` 覆盖约 19 个插件方法；其余无入口（见 §2.1） | **P0/P1** | W2/W4/W5 分批扩展 `ExternalEvent`（`api/bridge.rs` 串行）与 `compat/bridge.rs`（串行） |
| `ExternalAction` 处理 | 对应 v4 插件动作回调/`apply_plugin_action` | `api/bridge.rs` 22 变体；`pw/world.rs::{apply_external_actions,apply_single_external_action}` 多处简化 | 见 §2.2 | **P0/P1** | 按 W2/W3/W4/W5 落地 |
| 查询/服务/命令注册 | `v4/plugins/host.rs`（PathfindingService/WorldEditService/EntityControlService）、`v4/plugins.rs::{plugin_commands,custom_entities,placeholder_replacements,query_npc_mutations}` | `compat/plugins/host.rs` 实现三服务 + `BridgeState`；宿主 `pw/external_bridge.rs` 仅 `dispatch/dispatch_batch`；`sdk::{register_server_command,call_remote,remote_service}` | 宿主不消费自定义实体/占位符/命令表（`plugin_commands` 仅 PlayerJoin 以系统消息展示）；`query_npc_mutations` 仅进程启动消费一次 | **P0** | W2/W3/W4：`pw/world.rs`/`play_plugin` + v4-compat |
| 批量事件桥协议 | 进程内直接调用（无跨进程批次协议） | `api/bridge.rs`：`EventBatch`/`ActionBatch`/`DISPATCH_METHOD`/`PLAY_EVENTS_SERVICE`；`pw/external_bridge.rs::{dispatch,dispatch_batch,install}`；`qexed_play_plugin::install_external_bridge` 由 `qexed_server/src/main.rs` 调用 | 单事件跨进程往返（每事件一次 `call_remote`），高事件量下延迟/序列化开销未基准化 | P1 | 归 M35 性能/事件桥接（批量合并优化，与 GTASA P0-4 对齐） |
| 插件清单/发现/依赖拓扑 | `v4/plugins/{instance,files,host}.rs` | `qexed_plugin/src/{loader.rs,manager.rs}`（`StaticLoader`、`plugins/*/plugin.toml`、依赖拓扑）、`qexed_kernel::manifest`；`qexed_plugin_api::PluginManifest` | 无插件签名/权限声明/在线下载；`PluginCommandDefinition` 无 permission 字段 | P2 | M35-插件管理 |

---

## 2. 专项缺口标注

### 2.1 `v4-compat` 已实现但宿主未派发 / 未落地清单

> 依据：`compat/plugins/mod.rs` 共 55 个 `pub fn`（`emit_*/apply_*/handle_*/query_*` 等）；宿主 `pw/external_bridge.rs` 仅暴露 `install/uninstall/has_sink/dispatch/dispatch_batch`，经 `qexed_play_plugin::install_external_bridge` 调用进程插件 `dispatch`（`compat/bridge.rs`）。全仓 grep `placeholder_replacements` 仅定义处。

| PluginEvent / 能力 | v4-compat 方法（`compat/plugins/mod.rs`） | v4 调用点 | r1 宿主现状（`pw/world.rs` / `compat/bridge.rs`） | 缺口 | 优先级 | 涉及文件 |
|---|---|---|---|---|---|---|
| Init | `:436 emit_init` / `:102 ensure_initialized` | v4 启动 | 仅 `compat/bridge.rs:45` 进程启动调用一次 | 无启动/重载/语言切换联动 | P2 | `compat/bridge.rs`、`pw/world.rs` |
| PlayerJoin / PlayerLeave | `:440 emit_player_join` / `:444 emit_player_leave` | `play/chat.rs` 等 | `pw/world.rs:872` / `:1339`（`on_exit`） | 已通；插件命令仅输出 `SystemMessage`，未进命令树 | P2 | `pw/world.rs`、`compat/bridge.rs` |
| ChunkLoad / ChunkUnload | `:448 emit_chunk_load` / `:459 emit_chunk_unload` | `play/chunks.rs` | 无 | 区块加载/卸载不通知插件（rpg1 BlockView/副本/世界编辑依赖） | P1 | `pw/world.rs`、`api/bridge.rs` |
| ConfigReload / LanguageChange | `:470 emit_config_reload` / `:479 emit_language_change` | v4 配置/语言 | 无（仅启动时） | 无 `/reload`、无客户端语言解析（`ExternalPlayer.language` 恒 `"zh-CN"`） | P2 | `pw/world.rs`、`pw/commands.rs` |
| MiningSpeed | `:488 apply_mining_speed` | `play/mining.rs:308` | `pw/world.rs:1730/2034/2190`（**WS-A 进行中，未提交**） | 已按 `hardness/speed` 改 `PendingDig`；缺工具附魔/插件附魔上下文（`MiningSpeedQuery.enchantments` 恒空）、基准 speed 恒 1.0 | P1（收尾） | `pw/world.rs`、`pw/player.rs`、`compat/bridge.rs` |
| BlockDrops | `:513 apply_block_drops` | `play/mining.rs:364` | `pw/world.rs:1615/1629/1778`（**WS-A 进行中，未提交**） | `replace/items` 已落地入背包；`break_positions` 仅透传未连锁破坏；无附魔/工具判定；掉落直接入背包无掉落物实体 | P1（收尾） | `pw/world.rs`、`api/bridge.rs`、`compat/bridge.rs` |
| Commands / CommandExecute | `:701 plugin_commands` / `:723 execute_command` | `play/chat.rs:2526` | `compat/bridge.rs:356`（PlayerJoin 转 `SystemMessage`）、`:697`（`dispatch_command` 内）；`pw/world.rs:3471` → `ExternalEvent::Command` | 插件命令不进客户端命令树/补全/`/help`；无参数补全上下文；`CommandExecute` 仅命中声明同名命令时触发 | P1 | `pw/world.rs`、`pw/commands.rs`、`compat/bridge.rs` |
| NpcMutations | `:747 query_npc_mutations` | `play.rs` | 仅 `compat/bridge.rs:51` 进程启动调用一次（转 pending 动作） | 运行期 NPC 变更/移除不同步 | P1 | `compat/bridge.rs`、`pw/world.rs` |
| NpcInteract | `:1116 handle_npc_interact` | `play.rs` | `pw/world.rs:2733 handle_npc_interact_for`（交互/攻击均走） | 已通；受管实体无持久化/重载，无 NPC 配置动作 | P1 | `pw/world.rs` |
| ProxyConnectResult | `:783 emit_proxy_connect_result` | `play/chat.rs` | 无 | `ProxyConnect` 发送后无结果回执事件 | P1 | `pw/world.rs`、`api/bridge.rs` |
| Placeholders | `:791 placeholder_replacements` | `placeholders.rs` | 无 | 玩法侧（菜单/计分板/聊天/lobby/BossBar）不渲染占位符 | **P0** | `pw/placeholders.rs`（新）、`pw/menus.rs`、`pw/world.rs`、`compat/plugins/mod.rs` |
| PlayerBlockStep | `:801 handle_player_block_step` | `play.rs` | `pw/world.rs:1895/1932` → `ExternalEvent::BlockStep` | 仅 on_ground 且方块变化时派发；无压力板/耕地踩踏副作用 | P2 | `pw/world.rs` |
| PlayerBlockInteract | `:829 handle_player_block_interact` | `play.rs` | `pw/world.rs:2277 UseItemOn` → `compat/bridge.rs:421` | `face/cursor/inside_block/input/client` 上下文为空；`SERVERBOUND_USE_ITEM(67)` 未处理；`PlayerBlockInteract` 与 `UseItemOn` 合并但缺字段 | P1 | `pw/world.rs`、`pw/codec.rs`、`api/bridge.rs` |
| PlayerMove | `:872 handle_player_move` | `play.rs` | `pw/world.rs:1880` → `ExternalEvent::PlayerMove` | 无旋转-only 移动（`handle_move_rot_for` 不派发）、无输入状态/飞行/攀爬 | P2 | `pw/world.rs` |
| PlayerTick | `:896 handle_player_tick` | `play.rs` | `pw/world.rs:1287` → `ExternalEvent::PlayerTick` | tick 间隔 40ms（≈25 TPS，`pw/hooks.rs:106`）非 20 TPS；无每 tick 动作批处理上限 | P1（TPS 口径统一） | `pw/hooks.rs`、`pw/world.rs` |
| PlayerInput | `:920 handle_player_input` | `play.rs:7313` | 无 | 无输入状态解析/派发（`PlayerInputState` 类型已有） | P1 | `pw/world.rs`、`pw/codec.rs` |
| PlayerUseItem | `:948 handle_player_use_item` | `play.rs:7398` | 无（`SERVERBOUND_USE_ITEM=67` 未匹配） | 无右键使用物品（食物/药水/弓/末影珍珠/盾）与事件 | P1 | `pw/world.rs`、`pw/codec.rs` |
| ClickDetected | `:1003 emit_click_detected` | `play.rs:5988` | 仅 `compat/bridge.rs:524` 在 `ContainerClick` 时伪触发（`clicks=1, window_ms=500`） | 无真实 CPS/窗口统计/攻击点击统计（rpg1 反作弊/连点） | P1 | `compat/bridge.rs`、`pw/world.rs` |
| PlayerItemPickup | `:1023 handle_player_item_pickup` | `play.rs:11415` | 无 | 无掉落物实体/拾取流程（响应 `cancel/consume/actions` 未落地） | P1 | `pw/world.rs` |
| PlayerDeath | `:1054 handle_player_death` | `play.rs:4672,5006` | `pw/world.rs:1436/1467`（PR #48） | `cause` 固定 `"unknown"`；无死亡掉落；`cancel` 仅阻止 SystemMessage | P1（收尾） | `pw/world.rs` |
| CraftingRecipe / CraftItem | `:532 apply_crafting_recipe` / `:551 handle_craft_item` | `play/gameplay/crafting.rs:338,388,131,221` | 无 | 无合成查询/合成动作事件（r1 无合成系统） | P1 | `pw/world.rs`、新增 `pw/crafting.rs` |
| EnchantingOptions | `:563 apply_enchanting_options` | `play/gameplay/enchanting.rs:337` | 无 | 无附魔台 offer 查询 | P1 | `pw/world.rs`、`api/payload.rs` |
| FurnaceRecipe / FurnaceTick | `:578 apply_furnace_recipe` / `:600 emit_furnace_tick` | `play/gameplay/furnace.rs:234` | 无 | 无熔炉配方查询/tick 通知 | P1 | `pw/world.rs` |
| ItemDurability | `:604 apply_item_durability` | `play/gameplay/durability.rs::damage_item` | 无 | 无耐久扣减事件（`ItemStack` 无耐久字段） | P1 | `pw/world.rs`、`pw/player.rs` |
| PlayerAttack | `:617 apply_player_attack` | `play/gameplay/combat.rs::attack_entity` | `pw/world.rs:2699`（PR #48）→ `EntityAttackResult` | `weapon` 无组件/附魔；`target_player` 恒 `None`；`knockback/fire_ticks` 忽略；仅受管实体可攻击 | **P0**（补齐） | `pw/world.rs`、`compat/bridge.rs` |
| ProjectileHitPlayer | `:986 handle_projectile_hit_player` | `play.rs:1397` | 无 | 无投射物系统 | P2 | `pw/world.rs` |
| PlayerOxygenTick | `:637 apply_player_oxygen` | `play/gameplay/oxygen.rs:75` | 无 | 无氧气运行时 | P2 | `pw/world.rs`、`pw/player.rs` |
| Sound | `:651 apply_sound` | `play/gameplay/sounds.rs:32` | 无 | 无音效发送/事件 | P1 | `pw/codec.rs`、`pw/world.rs` |
| AdvancementGrant | `:668 apply_advancement_grant` | `play/gameplay/advancements.rs:83` | 无 | 无进度系统 | P2 | `pw/codec.rs`、`pw/world.rs` |
| PotionEffectTick | `:681 apply_potion_effect_tick` | `play/gameplay/effects.rs:121` | 无 | 无药水效果运行时 | P1 | `pw/world.rs`、`pw/player.rs` |
| BedrockFormResponse | `:787 emit_bedrock_form_response` | `play.rs:1659` | 无（`PlayerAction::SendBedrockForm` 在 `compat/bridge.rs` 映射为 `None`） | 表单发送与响应链路完全缺失 | **P0** | `pw/world.rs`、`pw/codec.rs`、`api/bridge.rs`、`compat/bridge.rs` |
| Pathfinding | `:1084 set_pathfinding_service` | `play/pathfinding.rs` | `compat/bridge.rs:933 PathfindingBridge::find_path` 恒 `None`；宿主无 | 无寻路实现/查询入口 | P2 | `pw/world.rs`、`compat/bridge.rs` |
| CustomEntities | `:760 custom_entities` | `play/context.rs:164` | 无 | 自定义实体定义未注入宿主 | **P0** | `pw/world.rs`、`api/bridge.rs` |
| EntityAiTick | `:773 handle_entity_ai_tick` | `entities/manager.rs:7635` | 无 | 无 AI tick 循环/操作落地 | **P0** | `pw/world.rs`、`api/bridge.rs` |
| ApiCall | `:390 call`（`PluginApiRouter`） | 插件 API 调用 | 仅进程内路由 | 宿主不参与插件 API 调用；rpg1 跨插件服务经此路由 | P2 | `compat/plugins/mod.rs` |
| Geyser 玩家信息 | `upsert_geyser_player_info` / `remove_geyser_player_info` | `play.rs:1586` | 无 | 基岩/Java 玩家不可区分 | P1 | `pw/geyser.rs`（新） |
| 经济 / 结构化存储配置 | `configure_economy` / `configure_structured_storage` | `plugins/economy.rs` 等 | 仅进程内 `host.rs`/`config.rs` 配置；宿主无 DB/经济服务 | rpg1 经济/存储断链 | P1 | 宿主 `economy.rs`（W7） |
| 服务安装 | `set_pathfinding_service` / `set_world_edit_service` / `set_entity_control_service` | `plugins/host.rs` | 在 `compat/bridge.rs::install` 内安装进程内服务 | 寻路/世界编辑/实体控制缺宿主侧输入 | P1 | `pw/world.rs`（随 W4） |

### 2.2 `ExternalEvent` 派发状态与 `ExternalAction` 落地缺口

`ExternalEvent` 17 类当前派发点（`pw/world.rs`，行号为分析时点工作树）：

| ExternalEvent | 宿主派发点 | 状态 | 说明 |
|---|---|---|---|
| PlayerJoin / PlayerLeave / PlayerTick / PlayerMove | `:872` / `:1339` / `:1287` / `:1880` | 已派发 | 单条同步跨进程调用（冷路径） |
| Chat / Command | `:2848` / `:3474` | 已派发 | 插件返回非空动作时短路内置行为 |
| BlockBreak / BlockPlace / BlockStep / UseItemOn | `:1522` / `:2376` / `:1932` / `:2277` | 已派发 | `BlockBreak` 为 PR #48；`UseItemOn` 字段不全（见 §2.1） |
| NpcInteract / ContainerClick / ContainerClose | `:2761` / `:2443` / `:2508` | 已派发 | `ContainerClose` 忽略返回动作 |
| PlayerDeath / PlayerAttack | `:1436` / `:2699` | 已派发 | PR #48；`EntityAttackResult` 忽略 `knockback`/`fire_ticks` |
| MiningSpeed / BlockDrops | `:2034` / `:2190`、`:1615` / `:1629` | **进行中（WS-A 未提交）** | `PendingDig` 时长已接；`BlockDropsResult.break_positions` 未落地；无附魔上下文 |

`ExternalAction` 落地缺口（22 变体全量对照）：

| ExternalAction | r1 宿主处理（`pw/world.rs`） | 当前落地程度 | 缺口 | 优先级 | 建议批次 |
|---|---|---|---|---|---|
| `SystemMessage` | `apply_single_external_action` → `system_msg`（`PACKET_SYSTEM_CHAT`） | 已落地 | 仅纯文本，无组件/Overlay/颜色 | P2 | W2 |
| `Teleport` | 跨维度 `switch_dimension_at_for`，同维度 `teleport_for`（含 yaw/pitch） | 已落地 | 跨维度区块加载边界未核实完整 | P2 | — |
| `GiveItem` | 仅 `item`+`count` 加入 `Inventory` | 部分 | 忽略 `name/lore/附魔/组件/custom_data`；`api/bridge.rs` 无 enchantments 字段；`compat/bridge.rs` 丢弃附魔字段 | **P0** | W4-物品组件 |
| `ResetInventory` | 清空背包并发 `inventory_frames` | 已落地 | 丢 `restore_menu_items` | P1 | W3 |
| `Velocity` | 速度直接换算为 `teleport_for` 位移 | 简化 | 不发速度/动量包，无击退物理/二段跳 | P1 | W4-战斗 |
| `DamagePlayer` | `SurvivalState::damage` + 死亡同步/死亡事件 | 已落地 | 无 `uuid/username/kind/source_entity_id/knockback`、护甲/来源/反馈动画（`compat/bridge.rs` 已丢弃这些字段） | P1 | W4 |
| `SetTitle` | 退化为 `system_msg(out, &text)` | 未落地 | 应发 `set_title_text`/`set_subtitle_text`/`set_title_animation`，当前语义错误 | **P0** | W2-HUD |
| `OpenMenu` | `open_menu_for` 查 `qexed_menus.toml`，无则返回 None | 部分 | 不支持插件动态菜单/基岩表单；无占位符渲染 | **P0** | W3-菜单/M35-基岩 |
| `SetBlock` | `flush_block_edits` 按区块批量写入（`plugin_can_write` 限制） | 已落地 | 无光照更新/邻块更新/审计/分批上限 | P1 | W5 |
| `BreakBlock` | 同上，写 `AIR_STATE_ID` | 已落地 | 无掉落/粒子/工具校验 | P1 | W5 |
| `RegisterEditRegion` | `register_edit_region` 转 `EditRegion` | 已落地 | 跨维度持久化/`runtime_only` 语义未核实 | P0/P2 | W4（等 WS-A） |
| `BossBar` | 一次性 `PACKET_BOSS_EVENT` + `boss_event_add_payload` | 部分 | 无 UUID→玩家映射、无进度/标题更新、无每玩家可见性；重复下发创建多个 BossBar | **P0** | W2-HUD |
| `RemoveBossBar` | `boss_event_remove_payload` 按 id 哈希 UUID | 已落地 | 无多玩家状态清理 | P2 | W2 |
| `SetPlayersVisible` | `set_players_visible` 增删 `hidden_players` + 重发 PlayerInfo | 已落地 | 无队伍/实体可见性联动 | P2 | — |
| `Transfer` | 发 `PACKET_TRANSFER` | 已落地 | 主机/端口来源与代理模式未核实 | P2 | — |
| `ProxyConnect` | 发 `bungeecord:main` `custom_payload` | 已落地 | 仅 BungeeCord 通道；无 Velocity/结果回调 | P1 | W7 |
| `EntityUpsert` | 建 `EntityRecord` 并广播 `PACKET_ADD_ENTITY`（默认 health 20.0） | 已落地（PR #48） | 无 AI/装备/属性/持久化 | P1 | W4-实体 |
| `EntityMove` | 更新位置 + `PACKET_TELEPORT_ENTITY` | 已落地 | 无插值/动画细节 | P2 | W4 |
| `EntityRemove` | 移除记录 + `PACKET_REMOVE_ENTITIES` | 已落地 | 无死亡动画/掉落 | P2 | W4 |
| `EntityAttackResult` | 扣血/死亡移除（PR #48） | 部分 | 忽略 `knockback`、`fire_ticks`（源码注释明示） | P1 | W4-战斗 |
| `MiningSpeedResult` | WS-A 未提交：`required_dig_duration(hardness, speed)` + `PendingDig::with_required` | 进行中 | 待验收；硬度/工具速度边界待测试 | **P0** | M33 验收 |
| `BlockDropsResult` | WS-A 未提交：`cancel`/`items`/`break_positions` | 部分/进行中 | `break_positions` 仅透传未连锁破坏；掉落物实体未生成（仅背包添加） | P0/P1 | M33/M34 |

**缺失的 `ExternalAction` 变体**（v4 有、r1 `api/bridge.rs` 无）：`SetActionBar`、`SetSubtitle`/`ClearTitle`/`TitleTimes`、`SetScoreboard`/`SetObjective`/`SetScore`、`PlaySound`、`SendPluginMessage`（`custom_payload` 出站/定向下发）、`SendBedrockForm`、`SetHealth`、`SetAttribute`、`AddPotionEffect`/`RemovePotionEffect`、`SpawnProjectile`、`SetTabList`、粒子、`EntitySetDisplay`/`EntityMeta`、`SetItemMeta`/`SpawnItemEntity`、`PublishEvent` 等。

### 2.3 结构缺口：r1 `ItemStack` 仅 `(item, count)`

- 定义：`pw/player.rs:91 ItemStack{item:u32,count:i32}`；编码：`pw/codec.rs::write_item_stack/read_item_stack` 固定 `added=removed=0`（拒绝非空组件）。
- 连锁影响：① `GiveItem` 名称/lore/附魔/`custom_model_data` 无法落地；② 物品组件 NBT、耐久（`damage/max_damage`）、附魔/插件附魔、PDC 等价数据无载体；③ 护甲/副手槽（5..8、45）恒空；④ `PlayerAttack` 的 `weapon` 无附魔上下文；⑤ `MiningSpeed`/`BlockDrops` 无工具附魔/效率/时运上下文；⑥ `translate/steps/legacy_play.rs::project_item_stack_payload` 仅保留 item/count，764..=777 物品组件需同步降级策略；⑦ `player_data_to_nbt` 背包仅 `Slot/Count/ItemId/Item`。
- 建议模型：`ItemStack { item_id: u32, count: i32, components: ItemComponents }`（display_name/lore/enchantments/plugin_enchantments/custom_model_data/damage/max_damage/pdc/custom_data），编码层与 `api/payload.rs::ItemStackPayload` 对齐，读写 NBT 组件与 1.20.5+ `DataComponents` 线格式对齐。

### 2.4 ≤763 旧协议投影白名单限制

| 协议族 | 当前链路 | 玩法帧覆盖/限制 | 影响与优先级 |
|---|---|---|---|
| 779（26.4.1） | 直通 779 原生 `PlayWorld`（`pw/hooks.rs:57 TRANSLATED_NATIVE_PROTOCOLS = 764..=779`） | 全部 r1 玩法帧可用 | 主目标版本，P0 |
| 778（26.4） | `qexed_hand` 默认链，按 779 表收发 | 与 779 同（未核实 778 独立差异） | 跟随 779，P2 |
| 764..=777（1.20.2..26.3） | `ProtocolStepLegacy` 升级入站/投影出站，`PlayWorld` 看到 779 帧；`translate/steps/legacy_play.rs::project_play_clientbound` 白名单 10 类：`level_chunk_with_light`、`block_update`、`container_set_content`、`container_set_slot`、`set_cursor_item`、`set_time`、`set_default_spawn_position`、`respawn`、`add_entity`、`teleport_entity`，另 764 专用 `system_chat`/`player_combat_kill` 转 JSON 组件 | 未列入白名单的玩法帧（`boss_event`、`set_action_bar_text`、`set_title_*`、`set_objective`/`set_score`、`sound`、`update_mob_effect`、`set_equipment`、`set_entity_data`、`open_screen`、`container_close`、`set_experience`、`set_health`、`remove_entities`、`block_changed_ack`、`transfer` 等）不在投影器分支；`project_play_clientbound` 对未知帧返回 `Ok(false)` 后由 `protocol_legacy.rs` 原样放行（`DROP_PLAY_CLIENTBOUND` 仅列 12 个丢弃名）——按 779 编码发给旧客户端可能解码失败/被忽略；物品栈投影仅 item/count，组件被丢弃 | **P1**：每新增玩法帧（Title/ActionBar/Scoreboard/音效/药水/装备/物品组件）必须同步加入投影器并补 `protocol_legacy` 测试；建立“协议 × 玩法帧”覆盖矩阵 |
| 340（1.12.2） | `ProtocolStep340` 13 帧最小序列；`PlayWorldHooks` 不激活（`supports_native_world(340)==false`） | 仅 login/player_position/空区块/health/held_slot/container_set_content(空)/player_info_update/game_event | P2（仅进服演示基线，不可玩法） |
| 4..=763 其余 37 协议 | `ProtocolStepLegacyPlay`：`CLIENTBOUND_PROJECTORS` 仅 3 帧（`login`、`player_position`、`custom_payload`）；`SERVERBOUND_UPGRADERS` 仅 keep_alive/move_*/accept_teleportation（G1/G2 5 项）；`PlayWorldHooks` 不激活 | 入站玩法包（player_action/use_item_on/container_click/chat/command/attack/interact 等）全部被 `translate_serverbound` 丢弃；出站所有玩法帧不在 3 帧白名单按 `drop_packet` 丢弃；`initial_play_baseline` 仅 2 帧 | P2：≤763 客户端无法进入可玩世界；如需开放须先扩白名单+投影器并处理 1.8 前无线格式差异 |

### 2.5 v4 → r1 配置 / 数据 / 世界存档迁移差异

| 对象 | v4 位置/格式 | r1 位置/格式 | 可直接迁移？ | 差异/迁移策略 | 优先级/批次 |
|---|---|---|---|---|---|
| 主配置 | `v4/config.rs::RuntimeConfig::load` + `qexed_config` 多文件（`config/qexed.toml`：`Gameplay{furnace,furnace_blocks,redstone,furnace_tick_ms,redstone_tick_ms,redstone_max_distance,farmland_tick_ms,oxygen_tick_ms}`、`Server{player_data,menus,lobby,scoreboard,placeholders,world,...}`，TOML 自动创建默认） | `qexed_server/src/server_config.rs`：`server.properties` + `QEXED_*` env + `paper-global.yml` Velocity 段；`pw/menus.rs`（`qexed_menus.toml`）；`qexed_config`/`qexed_toml` 库存在但玩法未接入 | 否 | 以 r1 解析为主，新增 `qexed.server.*`/`qexed_gameplay.toml` 兼容读取层，环境变量保留为覆盖；字段映射表随批次产出 | P1 / W6/W7 |
| 菜单配置 | `QexedMenus`（TOML） | `qexed_menus.toml`（r1 子集 schema：`enable/reset_inventory_on_join/fixed_slots_only/hotbar_items/chests`） | 部分 | 兼容读取 v4 菜单字段/动作类型到 r1 `MenuActionKind`；补 `hotbar_items`/`reset_inventory_on_join` 执行 | P1 / W3 |
| 权限配置 | `QexedPermissions`（`permissions.local` 文件、groups/users/default_group/allow_by_default；LuckPerms MySQL） | 无 | 否 | 新 schema，可对齐 v4 local 字段语义（`*`/`prefix.*`/`group.` 继承），不复制实现 | **P0** / W1 |
| 计分板配置 | `QexedScoreboard`（`play/scoreboard.rs`） | 无 | 否 | 新 schema：标题/行/刷新间隔；接占位符渲染 | P0 / W2 |
| 玩家数据 | 原版键（`Dimension/Pos/Rotation/OnGround` 等）+ `qexed` 子节点（`qexed.payload` JSON）+ DB `raw_nbt` | `<save>/playerdata/<uuid>.dat`，r1 平铺键（DataVersion 5141、`Yaw/Pitch/Selected/Food/Saturation/XpProgress/Inventory` 项含 `ItemId`） | 否 | 写兼容读取层：优先识别 v4 原版键/`Rotation`，再回退 r1 键；保存时按配置选择格式；**保存时保留原始 NBT 根/未知字段**；数据库后端另立批次 | **P0（数据兼容）/ P1** |
| 世界存档 | `v4/world/chunk_nbt.rs`/`region.rs`（Anvil，DataVersion 未核实）+ 光照/流体位置/方块实体 + 规则文件 | `qexed_world/src/{chunk/nbt.rs,region.rs}`（DataVersion 5141）+ `pw/nbt_chunk.rs`（仅 xPos/zPos/sections/block_states/biomes/heightmaps） | 需验证 | 两者均 Anvil/5141 基准；先做 region 互读与区块反序列化测试，再对齐光照/方块实体/结构/pending ticks；**保留 `block_entities`/`entities`/`block_ticks`/`fluid_ticks`/`PostProcessing`** | P1 / W5 |
| 占位符/语言 | `QexedPlaceholders`、`l10n.rs` 语言文件 | `NATIVE_PLACEHOLDER_DOCS`（仅 9 token 定义）；`qexed_language` | 部分 | 在 `pw/placeholders.rs` 落地 9 个原生 token，再扩展 v4 占位符配置 | P1 / W2 |
| 经济/存储配置 | `qexed_config::public::{mysql,mongodb,pika}` + `plugins/economy.rs` | 仅 `compat/config.rs` 独立进程结构（默认 `qexed:coin`） | 否 | 宿主新增 DB/经济配置段；可复用 v4 字段名（表名、连接串、货币 id） | P1 / W7 |
| 世界规则 | `v4/world/rules.rs` 读取 `world` 配置并持久化规则 | 无 | 否 | 新 `pw/world_rules.rs` + `server_config.rs` 配置段 | P1 / W6 |
| 内容过滤配置 | `QexedContentFilter` / `ContentFilterEngine` | 无 | 否 | 新 `content_filter.rs` + `server_config.rs` | P1 / W7 |

---

## 3. v4 → r1 还原 Top-10 清单

> 排序兼顾 P0 阻塞度、rpg1/M33 依赖与并行度；**所有实现批次在 `vsc-qexed_r1` Docker 隔离环境（独立 target/cargo volume、`--cpus 4`）验证，不触碰 5 服与用户游戏窗口**；每批完成后代码/文档分离提交并 PR。

| # | 还原项 | 优先级 | 覆盖域/事件 | 独占文件（唯一所有权） | 验收命令（Docker 隔离） |
|---|---|---|---|---|---|
| 1 | **物品栈组件模型 + `GiveItem` 完整语义**（名称/lore/附魔/`custom_model_data`/耐久/PDC；`ItemStack` 扩展、组件 NBT 读写、764..=777 降级） | P0 | §1.4、§1.5、§2.3；ItemDurability 前置 | `pw/player.rs`（WS-A 后串行）、`pw/codec.rs`（或拆 `pw/codec/items.rs`）、`api/bridge.rs`（串行）、`compat/bridge.rs`（串行） | `cargo test -p qexed_play_world -p qexed_plugin_api --locked`（新增组件往返/GiveItem 帧断言）；`cargo test -p qexed_translate --test protocol_legacy`；`cargo test --manifest-path plugins/v4-compat/Cargo.toml --locked` |
| 2 | **命令树 + 权限/OP 底座**（`minecraft:commands` 包、`permission_node`、`*`/`prefix.*`/`group.` 继承、默认组、`/op`、权限拒绝文案） | P0 | §1.1；Commands/CommandExecute 注入 | `pw/commands.rs`、新增 `pw/command_tree.rs`、新增 `pw/permissions.rs`、`qexed_server/src/{server_config.rs,rcon_commands.rs}`；`pw/world.rs` 集成串行 | `cargo test -p qexed_play_world --locked`（权限解析/命令树包字段单测）；`cargo test -p qexed_server --test paper_config_rcon`；`cargo test --workspace --locked` |
| 3 | **HUD 表现层**：真实 `SetTitle`/`SetSubtitle`/`SetActionBar`/`ClearTitle`、`BossBar` 更新/映射、计分板 sidebar、音效包与 `Sound` 事件 | P0/P1 | §1.12；SetTitle 退化、BossBar 部分、Sound/AdvancementGrant | `pw/codec.rs`（或拆 `pw/codec/hud.rs`）、新增 `pw/hud.rs`、新增 `pw/scoreboard.rs`、`api/bridge.rs`、`compat/bridge.rs` | `cargo test -p qexed_play_world --locked`（Title/ActionBar/Scoreboard/Sound 包 hex 断言）；`cargo test -p qexed_plugin_api --locked`；`cargo test -p qexed_translate --test protocol_legacy` |
| 4 | **基岩表单 + 通用双向 `custom_payload`**（`floodgate:form` 表单 JSON/ID/响应、入站 `serverbound_custom_payload` 分发、`SendPluginMessage`、`BedrockFormResponse`、`floodgate` 标记） | P0 | §1.13、§2.1；BedrockFormResponse/GeyserPlayerInfo；与 M33 P0-5 共享 | 新增 `pw/geyser.rs`、`pw/menus.rs`、`pw/world.rs`（串行）、`pw/codec.rs`、`api/bridge.rs`、`compat/bridge.rs` | `cargo test -p qexed_play_world -p qexed_plugin_api --locked`（表单 JSON 构建/响应解析、通道帧注入）；`cargo test --manifest-path plugins/v4-compat/Cargo.toml --locked` |
| 5 | **占位符引擎 + `Placeholders` 查询派发**（9 个原生 token、`PlaceholderQuery/Response`、菜单/计分板/聊天/BossBar 渲染） | P0/P1 | §1.3、§1.13；Placeholders | 新增 `pw/placeholders.rs`、`api/placeholders.rs`、`pw/menus.rs`、`pw/world.rs`（串行）、`api/bridge.rs`、`compat/bridge.rs` | `cargo test -p qexed_play_world -p qexed_plugin_api --locked`（原生 token/插件替换/菜单渲染单测）；`cargo test --manifest-path plugins/v4-compat/Cargo.toml --locked` |
| 6 | **实体运行时：`EntityAiTick` + `CustomEntities` + 属性/KV + 空间索引**（`EntityRecord` 迁入 `entities.rs`、AI tick 循环、`EntityAiOperation` 落地、`SetHealth/SetAttribute`、`EntitySetDisplay`、寻路桩实现） | P0/P1 | §1.11；EntityAiTick/CustomEntities/Pathfinding；与 M33 P0-3 共享 | 新增 `pw/entities.rs`、`pw/entity_ai.rs`、`pw/spatial.rs`、`pw/pathfinding.rs`、`sdk/slot.rs`、`api/bridge.rs`、`compat/bridge.rs`；`pw/world.rs` 迁移串行 | `cargo test -p qexed_play_world -p qexed_kernel --locked`（空间哈希/AI 操作/实体事件链回归）；`cargo test --manifest-path plugins/v4-compat/Cargo.toml --locked`；`cargo test --workspace --locked` |
| 7 | **方块实体 + 容器 NBT 往返**（箱子/熔炉/告示牌/头颅 `block_entities` 保留与持久化、容器窗口 ID/槽位、告示牌/书 NBT 通道） | P1 | §1.6、§1.10、§2.5；方块实体 | `pw/nbt_chunk.rs`、`pw/world.rs`（串行）、`pw/codec.rs`、新增 `pw/block_entities.rs` | `cargo test -p qexed_play_world --locked`（`block_entities` 往返/容器点击）；`cargo test -p qexed_world --lib region_roundtrip` |
| 8 | **合成/熔炉/配方书 + `CraftingRecipe`/`CraftItem`/`FurnaceRecipe`/`FurnaceTick`/`EnchantingOptions`**（2×2/3×3 网格、熔炉方块实体 tick 接入 `sdk/furnace.rs`、datapack 配方 JSON、附魔台 offer） | P1 | §1.5、§1.6；合成/熔炉/附魔事件 | 新增 `pw/crafting.rs`、`pw/furnace.rs`、`pw/recipes.rs`、`pw/effects.rs`、`sdk/furnace.rs`、`pw/world.rs`（串行） | `cargo test -p qexed_play_world -p qexed_sdk_core --locked`（配方匹配/熔炼进度/附魔 offer 单测）；`cargo run --release -p qexed_bench_plugins --bin qexed_bench -- all --strict` |
| 9 | **生存纵深：耐久/食物/死亡掉落/掉落物实体 + `PlayerUseItem`/`PlayerItemPickup`/`ProjectileHitPlayer` + 药水效果/氧气** | P1 | §1.4、§1.5、§1.7、§1.11、§1.12；ItemDurability/PlayerUseItem/PlayerItemPickup/PotionEffectTick/PlayerOxygenTick | `pw/player.rs`、`pw/world.rs`（串行）、`pw/codec.rs`、新增 `pw/effects.rs`、`pw/entities.rs` | `cargo test -p qexed_play_world --locked`（耐久扣减/进食/死亡掉落/掉落物拾取/药水到期/溺水单测）；`cargo test --manifest-path plugins/v4-compat/Cargo.toml --locked` |
| 10 | **红石/流体/随机刻/区块 tick/世界规则**（`RedstoneRuntime` 语义、流体队列、随机刻、全局方块 tick 与 50ms 对齐、`WorldRulesManager` + `/gamerule`、`Gameplay` 配置） | P1 | §1.8、§1.9、§1.10、§2.5；环境 tick | 新增 `pw/redstone.rs`、`pw/fluid.rs`、`pw/random_tick.rs`、`pw/world_rules.rs`、`pw/gameplay_config.rs`、`pw/hooks.rs`、`pw/world.rs`（串行）、`pw/commands.rs`（W1 后） | `cargo test -p qexed_play_world -p qexed_kernel --locked`（红石基本电路/水流/随机刻/规则快照单测）；`cargo run --release -p qexed_bench_plugins --bin qexed_bench -- all --strict` |

**Top-10 之后的 P1/P2 储备**：玩家数据兼容读写器与 `Rotation`/`raw_nbt` 保留（W7，数据安全优先，可与 #1 同批）；资源包推送/合并（W7）；BungeeCord legacy forwarding（W7）；控制台/封禁/审计/内容过滤（W1/W7）；结构模板放置与光照引擎（W6）；实体空间索引后投射物/载具（W4）；`ChunkLoad/ChunkUnload`/`PlayerInput`/`ClickDetected` 派发（W4）；计分板配置化/大厅（W2/W3）；≤763 旧协议投影（M36，不建议在 M34/M35 前投入）；经济/结构化存储宿主服务（W7）。

---

## 4. 可并行工作流与文件所有权分组

> 前置纪律：**Workstream A 已占用（不得并行修改）** `crates/plugin/qexed_plugin_api/src/bridge.rs`、`crates/status/qexed_play_world/src/{world.rs,external_bridge.rs,player.rs}`、`plugins/v4-compat/src/bridge.rs`；这些文件及 `pw/world.rs`、`pw/player.rs`、`pw/codec.rs` 为共享串行集成热点，必须在 WS-A 合并后按序接入。**其他工作流**：M34 T1 Native 正在改 `crates/plugin/qexed_plugin/src/native.rs`、`crates/kernel/qexed_kernel/src/manifest.rs`、`crates/plugin/qexed_plugin_api/src/payload.rs`（W4 若需改 `payload.rs` 须等其合并）；基准工作流在 `crates/plugin/qexed_bench_plugins/**`；文档工作流仅改各自文档。

| 组 | 内容 | 独占文件（唯一所有权） | 集成点（WS-A 后串行） | 依赖 / 可并行性 |
|---|---|---|---|---|
| **W1** | 命令树 + 权限/OP/RCON/控制台（Top-2） | `pw/commands.rs`、新增 `pw/command_tree.rs`、新增 `pw/permissions.rs`、`qexed_server/src/{server_config.rs,rcon_commands.rs,main.rs}`、新增 `pw/warden.rs`、新增 `pw/audit.rs` | `pw/world.rs` join 发命令树、执行前 `check`、`/op` 写权限文件 | 可立即开工（不碰 WS-A 文件）；与 W2/W3/W4 文件不重叠 |
| **W2** | HUD/占位符/表现层：Title/ActionBar/BossBar/计分板/音效/原生占位符（Top-3、Top-5） | `pw/codec.rs`（建议由本组拆为 `pw/codec/{hud,item,chat,container,entity}.rs`）、新增 `pw/hud.rs`、新增 `pw/scoreboard.rs`、新增 `pw/placeholders.rs`、`api/placeholders.rs`、新增 `pw/chat.rs` | `pw/world.rs::apply_single_external_action` 的 BossBar/SetTitle 改调 `hud`；join 渲染 sidebar/占位符；`api/bridge.rs` 扩展动作（串行） | 可立即开工；`codec.rs` 拆分需先行以解除与 W3/W4 的冲突 |
| **W3** | 菜单 + 基岩表单/Geyser + 通用 `custom_payload`（Top-4） | `pw/menus.rs`、新增 `pw/geyser.rs` | `pw/world.rs` 入站 `serverbound_custom_payload` 分发与 `open_menu_for` 基岩分支（串行）；`api/bridge.rs`/`compat/bridge.rs`（串行） | 可立即开工；表单响应/自定义通道测试与 W4 共享 `api/bridge.rs` 串行队列 |
| **W4** | 实体运行时 + 战斗补齐 + 物品组件/耐久（Top-1、Top-6、Top-9 部分） | 新增 `pw/entities.rs`、`pw/entity_ai.rs`、`pw/spatial.rs`、`pw/pathfinding.rs`、`pw/codec/items.rs`（或 W2 拆分后子模块）、`pw/player.rs`（WS-A 后）、`api/payload.rs`（等 M34 合并） | `pw/world.rs` 实体迁移与攻击/拾取接入（串行）；`api/bridge.rs`/`compat/bridge.rs`（串行） | 实体部分可立即开工（新文件）；物品组件/玩家属性需等 WS-A |
| **W5** | 方块实体/合成/熔炉/附魔/药水/掉落物（Top-7、Top-8、Top-9 部分） | `pw/nbt_chunk.rs`、新增 `pw/block_entities.rs`、新增 `pw/crafting.rs`、`pw/furnace.rs`、`pw/recipes.rs`、`pw/effects.rs`、`sdk/furnace.rs`、`pw/registry.rs`（方块属性元数据） | `pw/world.rs` 容器/合成/熔炉/拾取接入（串行）；`pw/codec.rs` 经 W2 拆分后改子模块 | 新文件可立即开工；`world.rs`/`codec.rs` 接入排 W2/W3 之后 |
| **W6** | 红石/流体/随机刻/世界规则/多世界实例/光照/结构（Top-10、储备） | 新增 `pw/redstone.rs`、`pw/fluid.rs`、`pw/random_tick.rs`、`pw/world_rules.rs`、`pw/world_instances.rs`、`pw/gameplay_config.rs`、`pw/hooks.rs`、`pw/dimension.rs`、新增 `crates/world/qexed_world/src/light.rs`、`structures.rs` | `pw/world.rs` 全局 tick/规则/实例接入（串行） | 新文件可立即开工；`hooks.rs` 40ms→50ms 对齐需与 W4 实体 tick 协调 |
| **W7** | 数据/配置迁移 + 资源包/注册表 + 代理/存储（Top-1 前置、储备） | 新增 `pw/player_data_compat.rs`、新增 `content_filter.rs`、`secure_chat.rs`、`qexed_configuration/src/{flow.rs,resource_pack.rs}`、`qexed_login/src/bungee.rs`、新增 `economy.rs` | `pw/player.rs` 保存路径接入（串行）；`pw/registry.rs`（与 W5 共享需串行）；`server_config.rs`（W1 合并后） | 兼容读取器/资源包可立即开工；**写旧存档前必须备份，默认只读打开** |

**共享串行集成文件（不得并行写）**：`pw/world.rs`（4800+ 行，最大冲突热点）、`pw/player.rs`、`pw/codec.rs`（建议 W2 先拆模块）、`api/bridge.rs`、`pw/external_bridge.rs`、`compat/bridge.rs`、`compat/plugins/mod.rs`、`qexed_server/src/server_config.rs`、`pw/registry.rs`。建议 WS-A 合入后先做“按域拆 `world.rs`”（`world/{chat,commands,movement,blocks,external_actions,entities}.rs`），再由一个集成串行队列合并各组对 `world.rs`/`bridge.rs` 的改动。

---

## 5. 与 M33（rpg1 插件能力）/ M35 / 其它工作流的共享与复用

### 5.1 与 M33（`.opencode/docs/rpg-plugin-capabilities.md`）共享

| M33 项 | 本矩阵对应 | 复用关系 |
|---|---|---|
| P0-1 完整 `PlayerAttack` 链 + 受管实体血量/死亡广播（S33.2.1 / PR #48） | §1.11 玩家攻击链（已落地） | 已完成；本矩阵仅补 `knockback`/`fire_ticks`/`target_player`/武器附魔（W4） |
| P0-2 `BlockBreak`/`PlayerDeath` 派发 + `MiningSpeed`/`BlockDrops` 挂接（S33.3.1 / WS-A 进行中） | §1.8、§2.1、§2.2 | 进行中，未提交；`break_positions` 连锁破坏、附魔上下文、掉落物实体待收尾（W4/W5） |
| P0-3 命名空间 KV + 实体/玩家属性模型 | §1.11 实体运行时、§1.4 玩家数据 | 共享 `pw/player.rs`/`pw/world.rs` 与 `api/bridge.rs`（W4/W7）；`EntityRecord` 扩展与 PDC 等价 KV 由同一组落地 |
| P0-4 物品扩展数据 + 真实 Title/ActionBar | §1.4、§1.5、§1.12、§2.3 | 共享 Top-1（物品组件）与 Top-3（HUD）；rpg1 `EntityModel`/`QexedElement`/`QexedSoulBanner`/`InventoryLock` 直接受益 |
| P0-5 通用双向 `custom_payload`（`floodgate:netease`/`pyrpc`）+ 定时器 | §1.13、§1.16 | 共享 Top-4（W3）；`ExternalEvent::PluginMessage`/`ExternalAction::SendPluginMessage` 为共同底座；`pyrpc` MessagePack+zlib 编解码在 `v4-compat` 进程侧 |
| P1/P2 rpg1 插件（`QexedDaoshi`/`QexedWraith`/`QexedElement`/`QexedVending`/`QexedInstance` 等） | §1.11 `EntityAiTick`/`CustomEntities`/展示实体、§1.5 药水/附魔、§1.13 基岩表单、§1.10 多世界实例 | 能力底座由本矩阵 W3/W4/W5/W6 提供；插件业务逻辑由 M33 后续批次实现，不重复 |
| 经济/存储/跨服（`Money`/`Database`/`Guild`/`Mail`/`Sync`） | §1.3 经济/占位符、§1.15 跨服、§1.16 查询/服务 | 宿主侧经济/结构化存储服务（W7）与 `v4-compat` 现有实现二选一/并存；`Sync` 完整背包序列化依赖 Top-1 物品组件 |

### 5.2 与 M35（`.opencode/docs/server-parity-roadmap.md`）及 T2/T3 的边界

- **M35 T35.3.1 原版玩法与引擎完整度**（合成/熔炉/附魔/铁砧/酿造/食物/药水/经验/耐久/物品组件与 NBT、方块实体/容器/箱子/漏斗/告示牌、掉落物/经验球、红石/流体/随机刻/区块 tick、世界生成/结构/维度、床/难度/PVP/世界边界）：本矩阵 §1.4–§1.10 是其“v4 可参考”部分的细化与优先级输入；**铁砧/酿造/床/难度/PVP/世界边界等 v4 也没有的项**归 M35 新建，不列入 v4 还原 Top-10。
- **M35 T35.3.2 实体/生物系统**：本矩阵 §1.11 的 `EntityAiTick`/`CustomEntities`/空间索引/投射物/载具与 T35.3.2 对齐；自然生物 AI/寻路/刷怪/战利品表为 M35 长期项（v4 有 `entities/manager.rs` 可参考）。
- **M35 T35.3.3 服务端规则与管理**：本矩阵 §1.1 命令/权限/OP/白名单/封禁/审计、§1.2 聊天过滤、§1.15 控制台/RCON 与 T35.3.3 对齐。
- **M35 T35.4.1 协议投影/Geyser/资源包**：本矩阵 §2.4 ≤763 投影限制、§1.13 基岩表单/`floodgate:netease`、§1.14 资源包/注册表同步与 T35.4.1 对齐；764..=777 的逐帧投影必须与每个玩法批次同步回归。
- **M35 T35.4.2 性能与基准**：本矩阵的 `FurnaceBatch`/`RedstoneEngine` 基准不接入 PlayWorld 的现状归 T35.4.2 与 GTASA 性能工作流；本矩阵只要求“接入后 `qexed_bench all --strict` 不回退”。
- **T2/T3 插件运行时**：见 `.opencode/docs/t2-t3-plugin-runtime-plan.md`；本矩阵不重复 T2 WASM 内核直载/T3 JVM 桥设计，仅指出 `v4-compat` 已实现的 55 个方法需经宿主 `ExternalEvent`/`ExternalAction` 扩展落地（W2–W5 的共享串行队列）。
- **M34 T1 Native**：不涉及本矩阵；但 `api/payload.rs`、`qexed_kernel/src/manifest.rs` 的未提交改动需等其合并后再由 W4 修改 `payload.rs`。

### 5.3 不做 / 明确排除

- 不移植 v4 的 `world/generator/*`、`world/vanilla_noise.rs`（r1 已有更优独立生成管线，见 M19/M20）。
- 不移植 v4 的 `cluster_*`/`ore_pits`/`lan_discovery`/`warden` 接入细节等低频/特定玩法（仅按需列入 P2）。
- 不引入 GPL 依赖到宿主 workspace：`v4-compat` 继续作为独立 GPL 进程，宿主只经 `qexed_plugin_api` 中性 JSON 协议通信（`cargo tree -p qexed_server` 守卫）。
- 不复制 v4 GPL 源码；所有“v4 实现文件/函数”仅作语义对照。

---

## 6. 风险与未核实事项

| 项 | 说明 |
|---|---|
| 事件计数口径 | `PluginEvent` 源码实测 41 变体（`ALL` 41），任务简报/历史文档称“42 类”；需在 M33/M35 文档中统一口径 |
| Workstream A 未验收 | `MiningSpeed`/`BlockDrops` 为未提交 diff，`break_positions` 仅透传、无附魔上下文、未运行测试；M33 P0-2 收尾前不得声称完成 |
| 工作树持续变化 | 分析期间 M34 T1 Native 相关文件（`manifest.rs`/`native.rs`/`payload.rs`）亦有未提交改动；行号与状态以 2026-12-27 读取时点为准 |
| 数据兼容风险 | r1 写回玩家 NBT 会丢原版未知字段/`qexed.payload`/`Rotation`；区块 NBT 会丢 `block_entities`/`entities`/tick 列表；兼容读写器默认只读打开旧存档，写入前备份 |
| 性能风险 | `pw/world.rs` 单文件 4800+ 行且全局 `Mutex`；新增 tick/方块实体/红石若直接同步写盘或逐实体跨进程调用会放大延迟（与 GTASA P0-1/2/4 对齐，需异步批/批量 outbox） |
| 协议投影风险 | 764..=777 白名单 10 类；新增玩法帧未加入投影器会被原样放行，旧客户端可能解码失败；每批玩法改动必须同步 `qexed_translate` 回归与 54 协议矩阵 |
| 未核实项 | v4 RCON/网络层实现（合并仓 `crates/qexed/src` 无对应模块）；v4 音效/Title/ActionBar 具体包函数名；v4 白名单/封禁接入登录链路位置；v4 `player_data` 保存时机；r1 `qexed_language` 接口；`qexed_sdk_core`/`qexed_kernel` 全量行为；`qexed_world` 结构资产细节；v4 `DATA_VERSION` 常量 |
| 验证状态 | 本文件所有“已落地/进行中”均为只读源码分析结论，**未运行任何构建/测试/服务器**；实施批次须在 Docker 隔离环境按 Top-10 验收命令复验后才可标记完成 |

---

## 7. 证据索引（只读读取范围）

- v4：`commands.rs`、`console.rs`、`config.rs`、`placeholders.rs`、`permissions.rs`、`permissions/{local,luckperms,rules}.rs`、`warden.rs`、`audit.rs`、`content_filter.rs`、`secure_chat.rs`、`proxy_forwarding.rs`、`resource_pack.rs`、`registry_sync.rs`、`structures.rs`、`plugins.rs`、`plugins/{economy,structured_storage,instance,host}.rs`、`world/{manager,chunk_nbt,region,rules,light,optimized_blocks,cluster}.rs`、`entities/{manager,optimized_spatial,optimized_collision}.rs`、`play.rs`、`play/{mining,drops,survival,chat,menus,recipes,scoreboard,geyser,lobby,pathfinding,chunks,events,bootstrap}.rs`、`play/gameplay/{combat,crafting,durability,effects,enchanting,furnace,items,oxygen,redstone,sounds,advancements}.rs`、`inventory.rs`、`player_data/{vanilla,model,database}.rs`、`cluster_*.rs`、`services.rs`、`l10n.rs`、`crates/qexed_plugin_api/src/event.rs`。
- r1：`pw/{world,player,commands,menus,codec,external_bridge,dimension,hooks,registry,nbt_chunk}.rs`、`api/{bridge,event,payload,placeholders}.rs`、`compat/{bridge.rs,plugins/mod.rs,plugins/host.rs,plugins/economy.rs,plugins/structured_storage.rs,plugins/instance.rs,config.rs}`、`qexed_play_plugin`、`qexed_server/src/{main.rs,server_config.rs,rcon_commands.rs}`、`qexed_login/src/{lib.rs,velocity.rs}`、`qexed_configuration/src/flow.rs`、`qexed_status/src/lib.rs`、`qexed_rcon/src/lib.rs`、`qexed_plugin/src/{lib.rs,manager.rs,loader.rs,process.rs,native.rs}`、`qexed_sdk_core/src/{abi,engine,command,server_command,furnace,sdk}.rs`、`qexed_kernel/src/{engine,events,schedule}.rs`、`translate/steps/{protocol_legacy,protocol_legacy_play,protocol_340,protocol_772,legacy_play}.rs`、`qexed_world/src/{lib.rs,chunk/nbt.rs,region.rs}`、`qexed_bench_plugins/src/**`、`crates/language/qexed_language`；`git status --short` / `git diff` 摘要。
- 文档：`.opencode/todo.md`、`.opencode/status.md`、`.opencode/context.md`、`.opencode/sync-issues.md`、`.opencode/docs/{server-parity-roadmap.md,rpg-plugin-capabilities.md,t2-t3-plugin-runtime-plan.md,plugin-system-design.md}`。

> 文档结束。本文件为只读分析汇总，不包含任何代码改动；后续实现批次须遵循 `.opencode/todo.md` M31/M33/M35 的 Docker 隔离验证、零回归、代码/文档分离提交与 PR 合并纪律，不触碰运行中的 5 服与用户游戏窗口。
