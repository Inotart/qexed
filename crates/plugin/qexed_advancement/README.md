# `qexed_advancement`（内置 MIT 成就插件）

默认支持 **Minecraft Java 26.4.1（协议 779）全部 1919 条原版成就**，提供编译期静态表、779 帧编解码、每玩家进度与核心触发器求值、以及按插件优先级顶替/覆盖的扩展注册表。

- `id = "qexed.advancement"`、`runtime = "static"`、`services = ["qexed:advancement"]`
- **数据源链路与 `qexed_recipe` 一致**：`joined-26.4.1.jar` → `tools/export_advancements.py` → 入库 `assets/vanilla/`（1919 条规范化 JSON + `manifest.json`）→ `build.rs` → `$OUT_DIR/vanilla_advancements.rs`；官方 jar 与 `$OUT_DIR` 生成物均不入库，CI 无 jar 仍可编译
- 禁 `toml`/`toml_edit`/`qexed_toml`、禁 println 系宏（仅 `build.rs` 使用 `writeln!(stdout().lock(), "cargo:...")`）；LF

## 覆盖清单

| 项目 | 规模 / 口径 |
|---|---|
| 原版成就 JSON | 入库 `assets/vanilla/minecraft/advancement/*.json` **1919 条**（`build.rs` 编译期校验 + `manifest.json` SHA-256） |
| 有 display 的成就 | 127 条（task 92 / challenge 25 / goal 10） |
| criterion 总数 | 由官方 jar 统计，编译期写入 `VANILLA_MANIFEST` |
| 触发器种类 | 54 种（10 种核心求值 + 44 种 `DataOnly`） |
| 静态表字段 | ID、父/子关系、display 图标/标题/描述/帧/背景/flags、criteria（trigger + conditions）、requirements、rewards（经验/配方）、`sends_telemetry_event`、groups |
| 图标线格式 | `assets/vanilla/icon_wire.json`：1686 个 26.4.1 物品注册表数字 ID + 2 个官方 `DataComponentPatch` 十六进制字节（覆盖全部含组件图标） |
| `--check` | `cargo test -p qexed_advancement --offline check_static_table_equals_official_jar_field_by_field`（逐字段 + SHA-256，本地有 jar 时额外比对 jar）、`tools/export_advancements.py --check`（入库资产 vs jar）、`tools/check_vanilla.py --check`（资产/静态表/可选 jar） |

静态表通过字符串池/条件池/偏移表紧凑存储，未把 `$OUT_DIR` 生成物入库；`cargo:rerun-if-changed` 指向入库资产、导出器与共享解析模块。重新同步官方数据时运行 `python tools/export_advancements.py`。

## 779 帧编解码（`src/codec.rs`）

按 `ClientboundUpdateAdvancementsPacket.STREAM_CODEC` 等官方字节码实现纯函数编解码：

| 包 | 779 ID | 操作 |
|---|---|---|
| `ClientboundUpdateAdvancementsPacket` | 134 | 重置（全量添加）、添加、移除、进度更新四类，`reset` / `added` / `removed` / `progress` / `show_advancements` |
| `ClientboundSelectAdvancementsTabPacket` | 88 | `Option<Identifier>` |
| `ServerboundSeenAdvancementsPacket` | 51 | `VarInt action`（0=OPENED_TAB + Identifier，1=CLOSED_SCREEN） |

- 金标准向量来自 `tools/AdvancementOracle.java` 在 JDK 25 下直接调用官方 jar 的 `STREAM_CODEC` 生成，存于 `assets/vanilla/oracle_vectors.tsv`（11 个向量，覆盖重置/添加/显示/flags/移除/进度/混合/标签/已查看）。
- 严格拒绝截断、尾随字节、非法 VarInt、非法布尔、非法 NBT、非法 UTF-8、越界资源 ID、非法帧枚举、超长集合/字符串与未知组件补丁。
- 原版 `AdvancementProgress` 使用 `HashMap`，Map 条目线序不固定；本实现对 crate 内外均按 `BTreeMap` 稳定排序，语义等价。

## 触发器支持与 `DataOnly` 边界（`src/triggers.rs`）

26.4.1 官方 JSON 实际出现 **54 种** trigger。以下 **10 种**按 `CriterionTrigger` 字节码与 JSON 条件求值（支持 exact ID / `#tag` / `count` 区间 / 简单实体与位置谓词；未知复杂谓词保守拒绝，避免误发）：

`minecraft:inventory_changed`、`minecraft:recipe_unlocked`、`minecraft:placed_block`、`minecraft:tick`、`minecraft:player_killed_entity`、`minecraft:consume_item`、`minecraft:enchanted_item`、`minecraft:location`、`minecraft:enter_block`、`minecraft:fishing_rod_hooked`。

其余 **44 种**标注 `TriggerSupport::DataOnly`，保留条件元数据，由宿主经 `AdvancementEngine::grant_criterion` / `AdvancementEngine::trigger` 直接输入。`broke_block` 在 26.4.1 **不存在原版 criterion trigger**；宿主可用 `GameEvent::BrokeBlock` 驱动自定义成就，或直接 `grant_criterion`。

常见别名由 `normalize_trigger` 转换：`inventory_change` → `minecraft:inventory_changed`，`enchant_item` → `minecraft:enchanted_item`，`fish_caught` → `minecraft:fishing_rod_hooked`。

`#tag` 条件需要宿主注入 `TagLookup`（`item_in_tag` / `block_in_tag` / `entity_in_tag`）；默认 `EmptyTagLookup` 不把任何标签判为命中。

## 注册 / 覆盖 API 示例

```rust
use std::sync::Arc;
use qexed_advancement::{
    Advancement, AdvancementEngine, AdvancementProvider, AdvancementRegistry,
    Criterion, GameEvent, QexedAdvancementPlugin, Rewards, VanillaAdvancementProvider,
};

// 1. 默认全原版（1919 条）兜底
let registry = AdvancementRegistry::default();
registry.register_default(QexedAdvancementPlugin::ID, Arc::new(VanillaAdvancementProvider));
let engine = AdvancementEngine::new(registry.clone());

// 2. 第三方插件注册自定义成就 / 覆盖同 ID 原版成就
let custom = Advancement {
    id: "qexed:custom/first".into(),
    parent: None, children: vec![], display: None,
    criteria: [("c".into(), Criterion { trigger: "minecraft:tick".into(), conditions: None })].into_iter().collect(),
    requirements: vec![vec!["c".into()]],
    rewards: Rewards { experience: 10, recipes: vec![], loot: vec![], function: None },
    groups: vec![], sends_telemetry_event: false,
};
registry.register_advancement("qexed.custom", custom);
registry.register_override("qexed.custom", /* 同 ID 的 minecraft:story/root 覆盖对象 */);

// 3. 按优先级整体顶替默认 provider（卸载后自动恢复 1919 条原版）
struct MyProvider;
impl AdvancementProvider for MyProvider {
    fn id(&self) -> &str { "my.plugin" }
    fn advancements(&self) -> Vec<Advancement> { vec![] }
}
registry.register_provider_with_priority("my.plugin", 10, Arc::new(MyProvider));
registry.remove_plugin(&qexed_kernel::PluginId::new("my.plugin"));

// 4. 宿主事件输入（含 DataOnly 直投）
let outcome = engine.handle_event("Steve", &GameEvent::Tick, 1_700_000_000_000);
engine.trigger("Steve", "minecraft:bred_animals", 1_700_000_000_001);
engine.grant_criterion("Steve", "minecraft:story/cure_zombie_villager", "cured_zombie", 1_700_000_000_002);
for packet in outcome.packets { /* 编码 134 包并发送给客户端 */ }
for reward in outcome.rewards { /* 发放经验 / 解锁配方 / 战利品 / 函数 */ }
```

分层顺序：`plugin（直接注册/覆盖） > json（JSON 动态层） > provider（默认原版静态表）`；`remove_plugin(&PluginId)` 按插件 ID 一次性回滚该插件的全部注册。

## 接线点（主会话负责）

1. 将 `qexed_advancement` 加入服务端 crates 依赖并在内建静态插件装载列表中注册 `QexedAdvancementPlugin`（根 `Cargo.toml` 的 `members = ["crates/plugin/*"]` 已自动纳入 workspace）。
2. 登录/初始化：调用 `AdvancementEngine::load_player(name)` + `full_update(name)` 编码 134 包下发；配置 `send_full_update_on_join` 控制是否发送。
3. Play 阶段：将玩家 `Tick` / 物品栏 / 放置方块 / 击杀实体 / 配方解锁 / 钓鱼 / 食用 / 附魔 / 位置 / 进入方块等宿主事件转成 `GameEvent` 调用 `handle_event`，把 `AdvancementOutcome.packets` 发往客户端、`rewards` 交给经验与配方系统。
4. 入站 51 包：`decode_seen_advancements` → `handle_seen_advancements`，`OpenedTab` 时回显 88 包 `SelectAdvancementsTab::Tab`。
5. 持久化：实现 `AdvancementStore`（`load`/`save`/`remove`）注入 `QexedAdvancementPlugin::with_store`，配合核心 `PluginConfigSave` 落盘；配置经核心 `PluginConfigRead` 定向 JSON 热更新。
6. 注入 `TagLookup` 使 `#minecraft:*` 标签条件生效。

## 限制

- **不实现 GUI 本体**，客户端成就界面完全由 134/88 包驱动。
- 44 种 `DataOnly` 触发器不做完整谓词求值，需宿主按事件直接授予 criterion。
- `DataComponentPatch` 线格式解码仅识别编译期从官方 jar 导出的 2 个原版图标补丁；插件自定义含组件图标需扩展 `KNOWN_PATCHES` / 接入完整 779 组件注册表。
- 树节点 `x/y` 由 `AdvancementRegistry::layout_positions` 按父子深度确定性计算，与官方客户端 `AdvancementNode` 布局算法不完全一致（不影响解锁与显示状态）。
- 奖励中的 `loot` / `function` 字段保留为 `RewardGrant` 请求，由宿主执行；26.4.1 原版成就实际仅使用 `experience` 与 `recipes`。
