# qexed_recipe_book

默认内建 MIT 配方之书插件（`id = "qexed.recipe.book"`，`runtime = "static"`），为 26.4.1（协议 779）工作台、背包 2×2、熔炉/高炉/烟熏炉与切石机提供配方之书协议帧、分类查询、解锁状态与「点击填充网格」原料布局。

## 设计边界

- **不实现 GUI 本体**：客户端配方书界面由 26.4.1 原版客户端渲染；本插件只负责下发包与服务端状态机。
- **配方执行仍由核心处理**：`place_recipe` 只解析并产出原料布局（`RecipeLayout`），实际写入容器槽位、校验与消耗由主会话接入 `qexed_play_world::crafting` / `furnace` 完成。
- **配置经核心 `PluginConfigRead`**：配置文件 TOML I/O 由 `PluginConfigHost` 完成，本插件仅消费规范化 JSON；不依赖 `toml` / `toml_edit` / `qexed_toml`，禁止 `println` 系宏。

## 线格式依据

逐字段核实自 `joined-26.4.1.jar`（`javap -c -p`），并与 `crates/status/qexed_play_world/src/crafting.rs` 及 `data/779/items.tsv` 对齐：

| 帧 | 协议 ID | 线格式 |
|---|---|---|
| `ClientboundUpdateRecipesPacket` (`minecraft:update_recipes`) | CB 137 | `ByteBufCodecs.map(ResourceKey.streamCodec(recipe_property_set), RecipePropertySet.STREAM_CODEC)` + `SelectableRecipe$SingleInputSet.noRecipeCodec()`；`RecipePropertySet` = `VarInt(count) + count × VarInt(item)`；`SingleInputEntry` = `Ingredient.CONTENTS_STREAM_CODEC` + `SlotDisplay.STREAM_CODEC` |
| `ClientboundRecipeBookAddPacket` (`minecraft:recipe_book_add`) | CB 76 | `List<Entry>` + `bool replace`；`Entry` = `RecipeDisplayEntry` + `byte flags`（bit0 notification / bit1 highlight）；`RecipeDisplayEntry` = `RecipeDisplayId(VarInt)` + `RecipeDisplay(registry VarInt + payload)` + `OptionalInt group(0 空 / value+1)` + `RecipeBookCategory(VarInt)` + `Optional<List<Ingredient>>(bool + list)` |
| `ClientboundRecipeBookSettingsPacket` (`minecraft:recipe_book_settings`) | CB 78 | 4 × `TypeSettings(open: bool, filtering: bool)`（`crafting`、`furnace`、`blast_furnace`、`smoker`），固定 8 字节 |
| `ClientboundRecipeBookRemovePacket` (`minecraft:recipe_book_remove`) | CB 77 | `List<RecipeDisplayId>`（`VarInt count` + `count × VarInt index`） |
| `ServerboundPlaceRecipePacket` (`minecraft:place_recipe`) | SB 39 | `CONTAINER_ID(VarInt)` + `RecipeDisplayId(VarInt)` + `bool useMaxItems`；**线格式不含书类别**，类别由服务端按条目查得 |

注册表 ID（26.4.1 `official/26.4.1.json` / `RecipeDisplays.bootstrap` / `SlotDisplays.bootstrap` / `RecipeBookCategories`）：

- `RECIPE_DISPLAY`：`crafting_shapeless=0`、`crafting_shaped=1`、`furnace=2`、`stonecutter=3`、`smithing=4`；
- `SLOT_DISPLAY`：`empty=0`、`any_fuel=1`、`item=4`、`item_stack=5`、`tag=6`；
- `RECIPE_BOOK_CATEGORY`：`0..=3` 工作台（building_blocks / redstone / equipment / misc）、`4..=6` 熔炉（food / blocks / misc）、`7..=8` 高炉、`9` 烟熏炉、`10` 切石机、`11` 锻造台、`12` 营火；
- `Ingredient.CONTENTS_STREAM_CODEC`（`HolderSet`）：`0 + Identifier` 表示标签，`(size + 1) + size × VarInt(holder id)` 表示直接列表。

`src/codec.rs` 全部为纯函数，严格拒绝截断、尾随字节、超过 5 字节或第 5 字节溢出的 VarInt、越界注册表/分类/布尔/标志 ID、非法标识符与非空 `DataComponentPatch`。

## 与 `qexed_recipe` 的依赖契约

- 服务契约来自 `qexed_recipe`（插件 `id = "qexed.recipe"`，服务 `qexed:recipe_provider`）：`Arc<dyn qexed_recipe::RecipeProvider>`，方法含 `recipe(id)`、`by_output`、`by_category`、`match_crafting_grid`、`cooking_recipe_for`、`smelting_recipes`、`all_recipes`、`recipe_count`。
- `on_register` 经 `ctx.require::<dyn RecipeProvider>()`（兼容 `ctx.require::<RecipeRegistry>()`）获取；**缺失时安全降级为空书 + `log::warn!`**，仍输出合法空帧（`update_recipes=[0,0]`、`settings=[0;8]`、`recipe_book_add=[0,1]`），不会崩溃或发非法物品 ID。
- 本插件消费 `qexed_recipe::model::{Recipe, RecipeData, Ingredient, RecipeKind, CookingKind}` 与 `TagIndex`（静态 26.4.1 标签）展开 `update_recipes` 的 `itemSets`；运行期动态标签不包含在 `itemSets` 展开中（仅显示层 `SlotDisplay::Tag` 仍按标签名发送）。
- 配方条目按 `Recipe.id` 升序确定性排列，`RecipeDisplayId.index` 为从 0 开始的连续下标；未知 779 物品 ID 的配方会被跳过。
- 当前仅生成 `crafting_shaped` / `crafting_shapeless` / `smelting` / `blasting` / `smoking` / `campfire_cooking` / `stonecutting` 显示；smithing / brewing / special 不生成显示条目，也不提供 `place_recipe` 布局。

## 顶替语义与优先级

1. `QexedRecipeBookPlugin::on_register` 发布 `RecipeBookRegistry` 与 `dyn RecipeBookService`（`DelegatingBookService` 代理），并以默认优先级 `0` 注册 `BuiltinRecipeBookService`。
2. 第三方插件可调用 `register_service_with_priority(ctx, priority, service)` 顶替：数值越大越优先，同优先级后注册优先；`on_cleanup` 自动回滚本插件声明并恢复下一优先级实现。
3. 所有 `ctx.require::<dyn RecipeBookService>()` 调用方经代理自动取得当前生效实现；`service_from_services(&services)` 提供同一语义的便捷入口。

## 主会话接线点（待主会话验证）

1. **启用顺序**：`qexed.recipe`（发布 `dyn RecipeProvider`）→ `qexed.recipe.book`；本插件清单仅声明 `[requires] services = ["qexed:recipe_provider"]`（软依赖，不阻断启用）。
2. **入服下发**：进入 Play 时读取 `service.join_frames(&config)` 或自行组合 `update_recipes_payload()` / `settings_payload()` / `add_payload(true, ...)`，按序发送三条 CB 帧。
3. **解锁**：玩家进服或获得物品时调用 `service.discover_items(&item_names)`，将返回的 `PACKET_RECIPE_BOOK_ADD` 帧（带 notification/highlight 标志）下发；创造/管理员可调用 `unlock_all()`。
4. **点击填充（SB 39）**：解码 `decode_place_recipe(payload)` → `service.place_recipe(packet)` → 依据 `PlacedRecipe.layout` 把原料写入 `packet.container_id`（0 背包 2×2 / 21 工作台 3×3 / 熔炉输入槽 / 切石机输入槽）；`use_max_items` 表示 shift 放置。
5. **配方变更**：主会话/第三方注册或覆盖配方后发布 `publish_recipes_changed(events, plugin_id, revision)`；本插件订阅后重算条目并通过 `RecipeBookRegistry::push_pending_frames` 缓存 `replace=true` 的 `recipe_book_add`，主会话调用 `take_pending_frames()` 取出并按连接下发。
6. **四组开关**：`set_group` / `set_settings` 与 `settings_payload()` 保持四组开关与打开标志同步。

## 配置

`config/recipe_book.toml`（由核心 `PluginConfigHost` 读取并推送 JSON）：

| 字段 | 默认 | 语义 |
|---|---|---|
| `send_on_join` | `true` | 入服时自动下发三帧 |
| `auto_unlock` | `true` | 发现物品时自动解锁满足 `craftingRequirements` 的配方 |
| `max_display_entries` | `4096` | 单包 `recipe_book_add` 条目上限（收敛到 `0..=16384`） |

## 测试与验证

```powershell
cargo test -p qexed_recipe_book --offline
cargo clippy -p qexed_recipe_book --all-targets --offline -- -D warnings
```

测试覆盖：四类 779 帧往返与畸形拒绝、`shaped`/`shapeless`/熔炉/切石机分类与 `by_output`、`place_recipe` 网格布局、解锁与刷新、无 `RecipeProvider` 安全降级、优先级顶替与恢复、插件生命周期与 `RecipesChanged`、核心配置事件。
