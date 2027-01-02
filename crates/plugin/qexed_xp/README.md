# `qexed_xp`（内置经验插件，MIT）

- 插件 ID：`qexed.xp`
- 运行时：`runtime = "static"`
- 清单：`crates/plugin/qexed_xp/plugin.toml`（经 `include_str!` 内嵌）
- 默认配置：`crates/plugin/qexed_xp/config/xp.toml`（经 `include_str!` 内嵌作语义文档；**插件不直接读取或写入配置文件**，运行时配置由核心 `PluginConfigHost` 经 `PluginConfigRead` 事件推送）
- 配置依赖：仅使用冻结的 `qexed_config` 1.0.0 公开 API 声明 schema（`impl qexed_config::Config for XpConfig`），核心完成 TOML ↔ JSON 转换，插件侧经 `serde_json` 消费规范化 JSON；**不直接依赖 `toml` / `toml_edit` / `qexed_toml`**
- 契约：提供 `XpHookRegistry`（内核服务 `qexed:xp_hook`）与可替换的 `XpHook` 扩展点；本插件自身注册为默认/兜底实现，与 `qexed_brand` 的顶替语义一致。

本插件只包含经验公式引擎、配置解析与 hook 注册表；**不直接改写** `qexed_play_world` 的玩家状态，主会话接线方式见文末「接线点」。

---

## 1. `empirical_formula` 配置语义

`config/xp.toml` 中 `empirical_formula` 是**区分大小写**的字面值字符串：

| `empirical_formula` | 类型 | Java Edition 历史版本 | 说明 |
| --- | --- | --- | --- |
| `"Now"`（默认） | 内置公式 | 14w02a+（含 26.4.1，原版 `Player.getXpNeededForNextLevel`） | 现代原版经验表与三段逆公式 |
| `"1.3.1"` | 内置公式 | 1.3.1–1.8（12w23a–14w02a） | 前 16 级线性 17 XP/级，之后按 3/7 递增 |
| `"Beta 1.8"` | 内置公式 | Beta 1.8–1.3.1（12w23a 之前） | 每级 diff 按 +3/+4 交替递增 |
| **其他任何值** | **Label 公式** | 由第三方经验系统自行定义 | **不报错、不静默失败**：原值作为标签保留（可通过 `XpHook::formula_label()` / `XpHookRegistry::active_formula_label()` 读取），交由第三方 `XpHook` 实现；**在未启用替代 hook 时如实回退到 `"Now"` 公式**，并记录 `log::warn!` 说明回退，绝不伪造自定义公式计算 |

例如 `"now"`、`"NOW"`、`"beta 1.8"`、`"CustomRPG"`、`""` 都属于 Label 公式，而不是内置公式。解析入口为 `FormulaSpec::parse` / `XpConfig::formula_spec`，回退决议（含告警文本）见 `XpConfig::resolution`。

### 其他已核实配置项

| 字段 | 默认值 | 语义 |
| --- | --- | --- |
| `max_total_experience` | `2147483647`（`i32::MAX`） | 对齐原版 `Player.addExperience` 的 `totalExperience` clamp 到 `[0, i32::MAX]`；必须 > 0。MC Wiki 另记载 JE 在等级 `238609312` 时经验条消失（`9L-158 = 2147483650` 超出 32 位整数上限，见 `JE_WIKI_BAR_DISAPPEAR_LEVEL` / `JE_MAX_LEVEL_BEFORE_NEEDED_OVERFLOW`）；本引擎以饱和到 `i32::MAX` 代替原版溢出 |
| `keep_inventory_on_death` | `false` | 对应 MC Wiki 的 `keep_inventory` gamerule：为 `true` 时死亡保留经验（默认死亡掉落 `min(7 * level, 100)` 经验点）。本插件仅暴露该接线标志，不接管死亡流程 |

### 配置事件流（核心独占 I/O）

1. 核心 `PluginConfigHost` 读取 `<root>/plugins/qexed.xp/config/xp.toml` 并解析为规范化 JSON，按 `plugin_id = "qexed.xp"`、`name = "xp"` 定向发布 `qexed_kernel::PluginConfigRead`；本插件在 `on_register` 中经 `EventBus::subscribe_for_plugin` 订阅（清理时自动退订），用 `XpConfig::from_json` 反序列化并更新与 `DefaultXpHook` 共享的 `Arc<RwLock<XpConfig>>`。
2. 文件不存在（`content = None`）或事件 `error = Some(...)` / JSON 非法时保留当前配置（首次为内嵌默认值），记录 `log::warn!`，不会崩溃或伪造配置。
3. 插件保存配置时调用 `publish_config_save(events, plugin_id, &config)` 发布 `qexed_kernel::PluginConfigSave`（JSON 文本）；核心校验路径并将 JSON 转为 TOML 原子写盘，再发布 `PluginConfigRead` 回执。
4. 动态插件的 `host_api.config_read` 亦由核心缓存/事件桥提供，静态插件不走文件读取。

---

## 2. 以 `Now` 为例的精确公式（MC Wiki 已核实）

来源：<https://minecraft.wiki/w/Experience>（`Leveling up` 表 + 三段逆公式 + Useful numbers）、26.4.1 `net.minecraft.world.entity.player.Player.getXpNeededForNextLevel`。记 `L` 为当前等级、`total` 为累计经验。

### 2.1 升下一级所需经验 `needed_for_next_level(L)`

```text
L < 15   : 7 + 2L          （L=0..15，故 L=15 时为 37）
15 ≤ L < 30 : 5L - 38      （L=16..30，故 L=30 时为 112）
L ≥ 30   : 9L - 158        （L=31 时为 121，L=64 时为 409）
```

### 2.2 累计到 L 级所需总经验 `total_xp_for_level(L)`

```text
L ≤ 16   : L² + 6L
17 ≤ L ≤ 31 : 2.5L² - 40.5L + 360      （实现用整数 (5L² - 81L + 720) / 2）
L ≥ 32   : 4.5L² - 162.5L + 2220       （实现用整数 (9L² - 325L + 4440) / 2）
```

### 2.3 由累计经验反求等级的逆公式 `level_for_total(total)`

```text
0..=16   (total 0..=352)   : sqrt(total + 9) - 3
17..=31  (total 353..=1507): 81/10 + sqrt((2/5)(total - 7839/40))
32+      (total 1508+)     : 325/18 + sqrt((2/9)(total - 54215/72))
```

实现取 `floor` 后用 `i128` 累计函数做单调校正，保证在 `0..=i32::MAX` 上精确（含浮点舍入边界与 `i32::MAX`）。`state_for_total(total)` 返回 `(progress, level, total)`，其中 `progress = (total - total_xp_for_level(level)) / needed_for_next_level(level)`。

### 2.4 锚点示例（`Now`）

| 等级 L | 升下一级所需 | 累计总经验 |
| --- | --- | --- |
| 0 | 7 | 0 |
| 1 | 9 | 7 |
| 15 | 37 | 315 |
| 16 | 42 | 352 |
| 30 | 112 | **1395**（0→30 需 1395 XP） |
| 31 | 121 | 1507 |
| 64 | 409 | 10252 |

`i32::MAX` 边界：`state_for_total(i32::MAX)` 为等级 21863；`total_xp_for_level(21863) ≤ i32::MAX < total_xp_for_level(21864)`。`add_experience` 的 `totalExperience` clamp 到 `[0, max_total_experience]`（默认 `[0, i32::MAX]`）。

### 2.5 另外两套内置公式摘要

`1.3.1`（<https://minecraft.wiki/w/Experience/Before_14w02a>）：

```text
needed : L ≤ 14 → 17 ; 15 ≤ L < 30 → 3L - 28 ; L ≥ 30 → 7L - 148
total  : L ≤ 15 → 17L ; 16 ≤ L < 30 → (3L² - 59L + 720)/2 ; L ≥ 30 → (7L² - 303L + 4440)/2
锚点   : L1=17, L15=255, L16=272, L30=825, L31=887, L40=1760
```

`Beta 1.8`（<https://minecraft.wiki/w/Experience/Before_12w23a>）：

```text
needed : floor(3.5L + 7) = floor(7(L + 2)/2) = 7(L + 2)/2（整数除法）
         前几级 diff：7, 10, 14, 17, 21, 24, 28, 31, ...（+3/+4 交替）
total  : ceil(7L²/4 + 5L) = (7L² + 20L + 3)/4（整数除法）
逆公式 : floor((sqrt(100 + 28·total) - 10) / 7)，实现以 i128 二分保证精确
锚点   : L1=7, L10=225, L20=800, L30=1725, L40=3000, L50=4625
```

---

## 3. 第三方通过 `XpHook` 顶替经验系统

### 3.1 接口

```rust
pub type XpState = (f32, i32, i32); // (progress, level, total)

pub trait XpHook: Send + Sync + 'static {
    fn formula_label(&self) -> String;
    fn needed_for_next_level(&self, level: i32) -> i32;
    fn total_xp_for_level(&self, level: i32) -> i32;
    fn state_for_total(&self, total: i32) -> XpState { /* 默认单调二分 */ }
    fn add_experience(&self, total: i32, level: i32, progress: f32, amount: i32) -> XpState {
        /* 默认对齐 Player.addExperience */
    }
    fn give_experience_levels(&self, total: i32, level: i32, progress: f32, levels: i32) -> XpState {
        /* 默认等级饱和加、进度归零 */
    }
}
```

最小实现只需 `formula_label` + `needed_for_next_level` + `total_xp_for_level`；若要完全接管经验发放（例如自定义货币、非单调等级、特殊死亡规则），额外覆写 `state_for_total` / `add_experience` / `give_experience_levels`。

### 3.2 注册与顶替语义

`qexed_xp` 在 `on_register` 中以 `ctx.provide::<XpHookRegistry>` 暴露共享注册表，并以 `register_default("qexed.xp", DefaultXpHook)` 注册默认实现。第三方插件（清单中建议声明 `[dependencies] "qexed.xp" = "^0.1"` 以保证加载顺序）：

```rust
impl Plugin for MyXpPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        qexed_xp::XpHookRegistry::install(ctx, Arc::new(MyXpHook))
    }
}
```

`XpHookRegistry::install` 会按 `ctx.id()` 注册 hook 并登记 `ctx.on_cleanup` 回滚，因此：

- 注册后立即短路顶替 `qexed.xp` 的默认实现（`active_provider()` 返回第三方插件 ID）；
- 可直接使用 `register_with_priority(plugin, priority, hook)` 处理多个第三方插件竞争（数值越大越优先，同优先级后注册优先；与 `HookRegistry` 的自定义载荷 hook 排序一致）；
- 第三方插件禁用/卸载后自动注销，`qexed.xp` 的默认兜底无需重启即恢复；
- 即使没有 `qexed.xp` 的默认注册，`active()` 仍返回内核级 `Now` 公式兜底，经验系统永不为空。

### 3.3 限制

1. 未覆写 `state_for_total` 时，默认实现要求 `total_xp_for_level(level)` 随等级**单调递增**，且采用 `[0, i32::MAX]` 二分；内置公式已用精确封闭形式/ `i128` 覆盖。
2. `add_experience` / `give_experience_levels` 的默认实现以 `total` 为权威（若传入 `level` 与 `state_for_total(total)` 不一致会重建状态）；自定义发放语义请直接覆写这两个方法。
3. 配置的 `empirical_formula` 只是标签：即使配置了 Label，若没有活跃第三方 `XpHook`，实际计算仍为 `Now`（记录 `log::warn!`）；第三方 hook 可通过 `formula_label()` 读取该标签并决定自己的行为。
4. 静态插件不得使用 `println!` 系宏（workspace `clippy::disallowed_macros = "deny"`），诊断输出使用 `log::*`。

---

## 4. 主会话接线点（`qexed_play_world`，本任务不修改现有文件）

当前 `qexed_play_world::player` 中已有：

- `xp_needed_for_level(level: i32) -> i32`（`Now` 公式）
- `xp_state_for_total(total: i32) -> (f32, i32, i32)`（循环扣减）
- `xp_total_for_level_progress(level, progress) -> i32`
- 调用点：`world/tick_living.rs`、`world/menu_clicks_a.rs`、`world/menu_clicks_b.rs`、`world/external_commands.rs`（`/xp add|set|query`）、`player.rs`（经验包同步 `set_experience_payload`）

建议主会话按以下顺序接入（保持旧函数签名作为 `Now` 兼容包装，避免大范围改动）：

1. 在 `qexed_play_world` 中取得共享服务：`ctx.require::<qexed_xp::XpHookRegistry>()`（或经 `HookRegistry` / `PlayWorld` 注入一个 `Arc<dyn XpHook>` 快照）。
2. 把 `xp_needed_for_level(level)` 委托为 `registry.needed_for_next_level(level)`；
   把 `xp_state_for_total(total)` 委托为 `registry.state_for_total(total)`；
   把 `/xp add` 的 `Command::XpAdd` 改为 `registry.add_experience(session.xp_total, session.xp_level, session.xp_progress, amount)`；
   把 `/xp set` 的 `Command::XpSet` 改为 `registry.give_experience_levels(...)` 或 `registry.state_for_total(registry.total_xp_for_level(target))`。
3. 经验球拾取（当前 `tick_living.rs` 中 `xp_state_for_total(total)` 调用点）改用 `registry.add_experience(...)`，以便第三方 `XpHook` 完全接管发放逻辑。
4. 死亡掉落与 `keep_inventory`：读取 `DefaultXpHook::config_snapshot().keep_inventory_on_death`（或由第三方 hook 自行决定），为 `false` 时沿用 Wiki 的 `min(7 * level, 100)` 掉落语义。
5. 兼容顺序：若 `qexed_xp` 尚未启用，注册表兜底 `Now` 与现有 `qexed_play_world` 行为一致（0→30=1395）。

---

## 5. Wiki 核对与验证

`tests/wiki_formulas.rs` 逐项硬编码核对 MC Wiki 原始表格：

- `Now` 0..=64：全部 `diff` 与 `total`，并对 0..=10252 每一个 `total` 核对 Wiki 三段逆公式；
- `1.3.1` 0..=40：全部 `diff` 与 `total`；
- `Beta 1.8` 0..=50：全部 `diff` 与 `total`，并核对 `floor(3.5L+7)` / `7(L+2)/2` 与代数逆公式 `floor((sqrt(100+28T)-10)/7)` 的等价性；
- 边界：0、15/16、30/31、JE 经验条消失阈值 238609312、`i32::MAX`；`add_experience` / `give_experience_levels` 的正负与 clamp。

`tests/hook_and_config.rs` 覆盖 `empirical_formula` 三种内置值 + Label 值（含大小写差异与空串）、`max_total_experience`、`keep_inventory_on_death`、`PluginConfigHost` 的 `PluginConfigSave` → `PluginConfigRead` 闭环、hook 顶替/优先级/注销恢复与真实插件生命周期。

验证命令（在本仓库根目录执行）：

```powershell
cargo test -p qexed_xp --offline
cargo clippy -p qexed_xp --all-targets --offline -- -D warnings
```
