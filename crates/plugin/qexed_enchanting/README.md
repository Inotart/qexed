# qexed_enchanting

默认内建 MIT 附魔插件（`id = "qexed.enchanting"`、`runtime = "static"`、`services = ["qexed:enchanting_provider"]`）。

把附魔从 `qexed_play_world` 抽出为可替换服务，同时保持 26.4.1 附魔台与物品附魔应用**逐字节等价**：
- 三档选项 `OPTION_TABLE`、书架数、确定性种子与 `EnchantmentMenu` 10 个 DataSlot 对齐；
- 26.4.1 `REGISTRY_ORDER`（43 项）、`supported_items` 适用矩阵、`exclusive_set` 互斥组、`apply_enchantment` 公式全部保留在原位，本插件不改动任何原版表/公式。

## 接口契约（`qexed_play_world::enchanting`）

契约放在 `qexed_play_world::enchanting`，避免 `qexed_play_world` 反向依赖插件 crate。

```rust
pub trait EnchantingProvider: Send + Sync + 'static {
    // 能力组 A：附魔台选项 / 结算（对应 EnchantmentMenu）
    fn options_for(&self, session: &EnchantingSession) -> EnchantOptions { /* 26.4.1 默认 */ }
    fn option_for_slot(&self, session: &EnchantingSession, index: usize) -> Option<EnchantOption> { /* 默认取 options_for */ }
    fn clue_for_slot(&self, session: &EnchantingSession, index: usize) -> Option<(i32, i32)> { /* 默认 26.4.1 提示 */ }
    fn roll_option(&self, session: &EnchantingSession, index: usize) -> Option<ItemStack> { /* 默认结算，经 self.apply_enchantment 落地 */ }

    // 能力组 B：物品附魔应用（对应 EnchantmentHelper）
    fn apply_enchantment(&self, stack: &mut ItemStack, raw: &str, level: i32) -> bool { /* 26.4.1 默认 */ }
    fn enchantment_for_item(&self, raw: &str, item_name: &str) -> Option<&'static EnchantmentDef> { /* 默认 */ }
    fn enchantments_conflict(&self, a: &str, b: &str) -> bool { /* 默认 */ }
    fn enchantment_registry_id(&self, raw: &str) -> Option<i32> { /* 默认 */ }
}
```

所有方法都有 26.4.1 默认实现：第三方只需覆写关心的能力。仅覆写能力组 B 时，默认 `roll_option` 也会经由 `self.apply_enchantment` 同步生效；仅覆写能力组 A 时完全接管选项、提示与结算。

`EnchantingRegistry`（`Clone` 共享内部表）负责按 `plugin_id` 与 `priority` 管理顶替：
- `register_default(plugin_id, provider)`：内置兜底，仅当无常规顶替时生效；
- `register_with_priority(plugin_id, priority, provider)` / `register(...)`：常规顶替，**数值越大越优先，同优先级后注册优先**；
- `unregister(plugin_id)` / `remove_plugin(plugin_id)`：注销后自动恢复次高优先级或内置默认；
- `active_provider()` / `active_plugin()`：当前生效提供者与插件 ID。

`qexed_enchanting::on_register` 经 `ctx.provide(Arc::new(EnchantingRegistry))` 将注册表发布到内核服务表，并同步绑定到 `qexed_play_world::enchanting` 的服务桥。`PlayWorld` 的三个入口先查生效 provider，无注册时直接回退现有 26.4.1 默认（零回归）：
- `src/world/menus_open.rs`：`open_enchanting_table_for` → `recompute_with` + `enchanting_data_frames_with`；
- `src/world/menu_clicks_b.rs`：`handle_enchanting_click_for` / `handle_enchanting_button_for` → `on_input_changed_with` / `option_for_slot` / `roll_option_with` / `enchanting_data_frames_with`；
- `src/world/status_effects.rs`：`enchant_selected` → `provider.apply_enchantment`。

## 其他插件调用方式

### 1. 纯 API（无需注册顶替）

```rust
use qexed_enchanting::{enchant_item, options_for, roll_option, option_clue};

let options = options_for(&session);              // 当前生效 provider 的三档选项
let clue = option_clue(&session, 2);              // (26.4.1 附魔注册表 ID, 1 起等级)
let enchanted = roll_option(&session, 2);         // 结算后的物品栈
let ok = enchant_item(&mut stack, "sharpness", 5); // 物品附魔应用
```

也可以从内核服务表直接取注册表：

```rust
let registry = qexed_enchanting::registry_from_services(ctx.services());
let provider = qexed_enchanting::provider_from_services(ctx.services());
```

### 2. 按优先级顶替（自动回滚）

```rust
use std::sync::Arc;
use qexed_enchanting::{EnchantingProvider, register_provider_with_priority};

struct MyProvider;
impl EnchantingProvider for MyProvider {
    fn options_for(&self, session: &qexed_enchanting::EnchantingSession)
        -> qexed_enchanting::EnchantOptions
    {
        /* 自定义三档选项 */
        [None; qexed_enchanting::OPTION_COUNT]
    }
    fn apply_enchantment(&self, stack: &mut qexed_play_world::ItemStack, raw: &str, level: i32) -> bool {
        /* 自定义物品附魔应用 */
        true
    }
}

// 在第三方插件 on_register 中：
register_provider_with_priority(ctx, 10, Arc::new(MyProvider))?;
```

`register_provider(ctx, provider)` 等价于优先级 `0`。两者都会自动挂接 `ctx.on_cleanup`：插件禁用/卸载时调用 `registry.unregister(plugin_id)`，默认实现无需重启即恢复。`qexed_enchanting` 自身的 `on_cleanup` 也会移除默认注册并解绑服务桥。

## 配置

配置由核心独占解析，经 `qexed_kernel::PluginConfigRead` 定向推送规范化 JSON；本 crate **不依赖 `toml` / `toml_edit` / `qexed_toml`**，不直接读写配置文件，不使用 `println` 系宏（诊断使用 `log::*`）。

| 字段 | 默认值 | 语义 |
|---|---|---|
| `table_enabled` | `true` | `false` 时内置提供者的三档选项为空（第三方顶替不受影响） |
| `max_bookshelves` | `15` | 收敛到 `0..=15`；默认 15 与 26.4.1 原版一致 |

## 验证

```bash
cargo test -p qexed_play_world --lib --test enchanting_plugin -p qexed_enchanting --offline --locked
cargo clippy -p qexed_play_world -p qexed_enchanting --all-targets --offline --locked -- -D warnings
```
