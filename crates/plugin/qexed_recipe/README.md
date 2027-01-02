# `qexed_recipe`（MIT，内置插件 `qexed.recipe`）

26.4.1（协议 779）配方插件：把 `qexed_play_world::crafting.rs` 的 Rust 硬编码配方表拆成
**编译期原版静态表 + 运行期 JSON/插件分层注册表**，支持数据包 JSON 注册、其他插件按优先级顶替与卸载自动回滚。

- `id = "qexed.recipe"`，`runtime = "static"`（见 `plugin.toml`）
- 内核服务：`qexed:recipe_registry`（`RecipeRegistry`）、`qexed:recipe_provider`（`Arc<dyn RecipeProvider>`）
- 配置经核心 `PluginConfigRead` 推送规范化 JSON；本 crate 不依赖 `toml` / `toml_edit` / `qexed_toml`，
  `qexed_config` 1.0.0 仅用于冻结的 `Config` 元数据声明。

## 分层架构（`build.rs` 静态层 + 运行期动态层）

```
joined-26.4.1.jar
    │  tools/gen_recipes.py --check（逐字段漂移校验）
    ▼
assets/vanilla/{manifest.json, minecraft/recipe/**, minecraft/tags/item/**}
    │  build.rs + 共享 src/parse.rs（同一套解析语义）
    ▼
$OUT_DIR/vanilla_recipes.rs + vanilla_tags.rs   ← 生成物不入库，include! 读取
    │  vanilla_table()（只读静态底座，永不改写）
    ▼
RecipeRegistry  overlay:  plugin  >  json  >  vanilla_static
```

- `build.rs` 与 `qexed_protocol/build.rs` 同套路：编译期生成强类型静态表与稠密索引
  （`VANILLA_RECIPES`、`VANILLA_INGREDIENTS`、`VANILLA_INGREDIENT_OPTIONS`、`VANILLA_PATTERN`、
  `VANILLA_SLOTS`、`VANILLA_TYPE_COUNTS`、`VANILLA_BY_OUTPUT`、`VANILLA_TAGS`），
  运行期经 `include!` 载入一次。生成规模：2107 条原版配方、241 个物品标签、22 种真实类型，
  `$OUT_DIR` Rust 静态表约 0.94 MB（不入库）。
- `build.rs` 通过 `cargo:rerun-if-changed` 监听 `build.rs`、`tools/gen_recipes.py`、
  `assets/vanilla/`、`plugin.toml`、共享解析器及官方 jar / `items.tsv` 路径。
- 静态层只读：运行期 JSON 与插件注册只写入独立 overlay，`vanilla_table()` 始终返回同一原版数据。

### 分层优先级与回滚

1. `plugin`：其他插件经 `RecipeRegistry::register` / `register_with_priority` 注册；同 ID 多插件按
   `(priority, seq)` 决胜（数值越大越优先、同优先级后注册优先）。
2. `json`：运行期数据包 / 插件 JSON 的增补与同 ID 覆盖。
3. `vanilla_static`：编译期 26.4.1 原版表。

按 `plugin_id` 卸载时（`remove_plugin` / `ctx.on_cleanup`）仅移除该插件声明，同 ID 自动落到下层
（其他插件 → JSON → 静态原版），静态层不受影响。

## 真实配方类型覆盖（22 种，全部来自官方导出 JSON）

| 类型 | 数量 | 类型 | 数量 |
|---|---:|---|---:|
| `minecraft:crafting_shaped` | 848 | `minecraft:crafting_special_bannerduplicate` | 16 |
| `minecraft:crafting_shapeless` | 375 | `minecraft:crafting_special_bookcloning` | 1 |
| `minecraft:stonecutting` | 382 | `minecraft:crafting_special_firework_rocket` | 1 |
| `minecraft:brewing` | 292 | `minecraft:crafting_special_firework_star` | 1 |
| `minecraft:smelting` | 73 | `minecraft:crafting_special_firework_star_fade` | 1 |
| `minecraft:crafting_transmute` | 33 | `minecraft:crafting_special_mapextending` | 1 |
| `minecraft:blasting` | 25 | `minecraft:crafting_special_repairitem` | 1 |
| `minecraft:smithing_trim` | 18 | `minecraft:crafting_special_shielddecoration` | 1 |
| `minecraft:smithing_transform` | 12 | `minecraft:crafting_dye` | 6 |
| `minecraft:campfire_cooking` | 9 | `minecraft:crafting_imbue` | 1 |
| `minecraft:smoking` | 9 | `minecraft:crafting_decorated_pot` | 1 |

合计 2107 条。`RecipeKind::ALL` 与 `RecipeData` 逐一对应上述真实类型，不臆造不存在的类型名
（例如 26.4.1 实际为 `minecraft:stonecutting`，非 `stone_cutting`）。
cooking 配方完整保留原版 `cookingtime`（如普通熔炉 200、营火 600）与 `experience`（如 0.1 / 0.35）。

## JSON 来源与 `--check`

```bash
python3 crates/plugin/qexed_recipe/tools/gen_recipes.py            # 从官方 jar 导出到 assets/vanilla/
python3 crates/plugin/qexed_recipe/tools/gen_recipes.py --check    # 与官方 jar 逐字段漂移校验（只读）
python3 crates/plugin/qexed_recipe/tools/gen_recipes.py --check-assets  # 仅校验入库资产（CI 无 jar）
```

脚本可执行名优先 `python3`、回退 `python`（Rust 测试自动按此顺序探测）。

- 默认数据源：`crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`
  （可用 `--jar` 覆盖，测试可用环境变量 `QEXED_RECIPE_JAR`）。
- 导出内容为规范化 JSON（键排序、2 空格缩进、LF），包含 2107 条 `data/minecraft/recipe/*.json`
  与 241 条 `data/minecraft/tags/item/*.json`；`assets/vanilla/manifest.json` 记录计数、类型分布与
  聚合 sha256（`5472f4b8477fbb478c07058c2a62d1904260245ae81349c3e452fa44c12f717b`）。
- `--check` 校验文件集合、逐字段 JSON 等价、LF 行尾与 manifest 漂移；任何差异均返回非零。
- **CI 无 jar 行为**：`build.rs` 中该 jar 路径仅用于 `cargo:rerun-if-changed` 提示，不构成构建期硬依赖；
  当默认 jar 不存在（含 `QEXED_RECIPE_JAR` 指向不存在路径）时，测试不 panic、不执行 jar `--check`，
  改为校验入库资产/manifest sha256/LF/JSON 解析及与 `vanilla_table()` 的等价性；若 Python 可用还会运行
  `--check-assets` 做规范化哈希复核。仅当 jar 实际存在时执行官方 jar 逐字段严格门禁。
- 物品 ID 校验器 `ItemValidator` / `Registry` 从 `qexed_play_world/data/779/items.tsv` 编译期内嵌 1686 个
  779 物品 ID；未知精确物品 ID 会在注册时返回 `RecipeError::UnknownItem`。

## 注册 / 覆盖 API

### 第三方插件按优先级顶替（推荐）

```rust,ignore
use qexed_kernel::{KernelError, Plugin, PluginContext};
use qexed_recipe::{Recipe, register_recipe_with_priority};

struct MyPlugin;
impl Plugin for MyPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        // 同 ID 覆盖原版 minecraft:stick；priority = 10 压过普通插件；
        // 禁用/卸载本插件时 ctx.on_cleanup 自动回滚本条声明。
        register_recipe_with_priority(ctx, 10, my_stick_recipe())?;
        Ok(())
    }
}
```

### 直接用 `RecipeRegistry` / `RecipeProvider`

```rust,ignore
use qexed_recipe::{CookingKind, RecipeCategory, RecipeRegistry, RecipeProvider, ResourceLocation};
use std::sync::Arc;

let registry = RecipeRegistry::new();                  // 自动载入编译期 2107 条静态原版配方

// 1) JSON 层：单条配方 / ID→配方映射 / 配方数组；同 ID 覆盖静态原版
registry.register_json(r#"{
  "minecraft:stick": {
    "type": "minecraft:crafting_shaped",
    "pattern": ["#", "#"],
    "key": {"#": "minecraft:oak_planks"},
    "result": {"id": "minecraft:stick", "count": 64}
  }
}"#)?;

// 2) 插件层：按 plugin_id + priority 注册/覆盖，按 plugin_id 回滚
registry.register_with_priority("my.plugin", 10, custom_recipe)?;
let (effective, layer) = registry
    .effective_with_layer(&ResourceLocation::parse("minecraft:stick")?)
    .unwrap();
assert_eq!(layer.as_str(), "plugin");
registry.remove_plugin("my.plugin"); // 自动落回 json / vanilla_static

// 3) 查询（RecipeProvider trait）
let provider: &dyn RecipeProvider = &registry;
let stick = provider.recipe(&ResourceLocation::parse("minecraft:stick")?);
let sticks = provider.by_output("minecraft:stick");
let building = provider.by_category(RecipeCategory::Building);
let crafted = provider.match_crafting_grid(&["minecraft:oak_planks", "", "minecraft:oak_planks", ""], 2, 2);
let cooked = provider.cooking_recipe_for("minecraft:potato", CookingKind::Smelting);
let smelting = provider.smelting_recipes();

// 4) 冲突诊断
let conflicts = registry.conflicts();  // Vec<RecipeConflict>（含各层声明与生效层）
```

服务获取：`services.get::<RecipeRegistry>()`、`services.get::<dyn RecipeProvider>()`，或
`qexed_recipe::active_registry()` / `qexed_recipe::registry()`。

配置（`config/recipe.toml`，经 `PluginConfigRead` JSON 热更新）：

| 字段 | 默认 | 作用 |
|---|---|---|
| `vanilla_enabled` | `true` | 是否启用静态原版底层 |
| `json_layer_enabled` | `true` | 是否启用 JSON 层 |
| `strict_item_validation` | `true` | 是否按 779 Registry 严格校验精确物品 ID |

## 主会话接线点

主会话可将现有硬编码路径委托到本插件（本 crate 不改动这些文件）：

- `crates/status/qexed_play_world/src/crafting.rs`：`match_grid` / `CraftingGrid::recompute` /
  `recipe_book_entries` / `recipe_book_ingredients` / `declare_recipes_payload` 改查
  `RecipeProvider::match_crafting_grid`、`all_recipes` / `by_category` / `by_output`；
  常量 `PACKET_UPDATE_RECIPES` / `PACKET_RECIPE_BOOK_ADD` / `PACKET_RECIPE_BOOK_SETTINGS` 保留原值。
- `crates/status/qexed_play_world/src/furnace.rs`：`smelting_recipes()` 与 `recipe_for(input)` 改查
  `RecipeProvider::smelting_recipes()` / `cooking_recipe_for(input, CookingKind::Smelting)`，
  `cooking_time` / `experience` 取原版 JSON 值（普通熔炉 200 tick、经验 0.35 等）。
- `menu_clicks`（配方书点击填充）：按生效配方 `RecipeData::Shaped { pattern, key }` 或
  `RecipeData::Shapeless { ingredients }` 计算填入网格的原料布局；点击熔炉配方时用
  `RecipeData::Cooking { ingredient, .. }` 填充输入槽。

## 限制

- 标签成员来自 26.4.1 官方 `data/minecraft/tags/item/*.json` 静态递归展开（241 个标签，含嵌套）；
  运行期可经 `register_tag` 顶替，但不会重新读取 jar 或外部数据包目录。
- 配方 JSON 中的 `components`（如药水内容、可疑炖汤效果）在静态模型中被忽略：匹配仅依据物品 ID，
  不执行 NBT/组件匹配；完整原始 JSON 保留在 `assets/vanilla/` 供 `--check` 校验。
- `match_crafting_grid` 只匹配 `crafting_shaped` / `crafting_shapeless`；
  `cooking_recipe_for` 覆盖四类 cooking；`stonecutting` / `smithing_*` / `brewing` /
  `crafting_special_*` / `crafting_dye` / `crafting_transmute` / `crafting_imbue` /
  `crafting_decorated_pot` 已完整解析并供查询，但不执行对应专属容器的交互逻辑。
- 原版静态层配方 ID 按文件名确定（`brewing/` 子目录仅为原版文件组织，不改变配方资源位置）。
