# `qexed_pvp`（内置战斗插件，MIT）

- 插件 ID：`qexed.pvp`
- 运行时：`runtime = "static"`
- 清单：`crates/plugin/qexed_pvp/plugin.toml`（经 `include_str!` 内嵌）
- 默认配置：`crates/plugin/qexed_pvp/config/pvp.toml`（经 `include_str!` 内嵌；配置读取由核心通过 `PluginConfigRead` 定向推送）
- 契约：提供 `PvpHookRegistry`（内核服务 `qexed:pvp_hook`）与可替换的 `PvpHook` 扩展点；本插件自身注册为默认/兜底实现，与 `qexed_brand` / `qexed_chat` / `qexed_xp` 的顶替语义一致。

本插件只包含战斗公式引擎、配置解析与 hook 注册表；**不直接改写** `qexed_play_world` 的玩家状态，主会话接线方式见文末「接线点」。

---

## 1. 合法版本枚举（严格，只接受明确支持的版本枚举）

`combat_version` 是**区分大小写**的严格版本键，**只接受下表 5 个字面值，默认 `"Now"`（26.4.1）**：

| `combat_version` | Java Edition 版本区间 | 机制定位 | 主要 Wiki 依据 |
| --- | --- | --- | --- |
| `"Now"`（默认） | 26.4.1（现代原版，1.21.2+ / 26.x） | `attack_speed` / `attack_damage` 属性与攻击冷却、强度/虚弱、暴击 1.5×、Sweeping Edge、`blocks_attacks` 数据组件盾牌、击退随充能门控、`CombatRules` 护甲/韧性/保护/抗性/吸收、`DamageType` 标签 | [Damage](https://minecraft.wiki/w/Damage)、[Melee attack](https://minecraft.wiki/w/Melee_attack)、[Armor](https://minecraft.wiki/w/Armor)、[Shield](https://minecraft.wiki/w/Shield)、[Knockback](https://minecraft.wiki/w/Knockback_(mechanic))、[Attribute](https://minecraft.wiki/w/Attribute) |
| `"1.9"` | 1.9–1.20.6（Combat Update 新战斗） | 攻击冷却 `20/speed` tick、`0.2 + 0.8p²` 减伤、84.8% 强攻击门控、横扫 1 HP + Sweeping Edge 50/67/75%、盾牌取代剑格挡（1.11+ 近战 100% 格挡、斧破盾 5s）、属性系统、护甲韧性 + `CombatRules` | [Java Edition 1.9](https://minecraft.wiki/w/Java_Edition_1.9)、[Combat#History](https://minecraft.wiki/w/Combat#History)、[Armor](https://minecraft.wiki/w/Armor) |
| `"1.8"` | 1.0.0–1.8.9（旧战斗） | 无攻击冷却（每次点击即攻击）、固定武器伤害表、跳落暴击 +50%、剑右键格挡减伤 50%、固定击退、无横扫/盾牌；每点护甲 4% 减伤、旧版 EPF 保护附魔 | [Sword blocking](https://minecraft.wiki/w/Sword_blocking)、[Armor/Old](https://minecraft.wiki/w/Armor/Old)、[Melee attack#History](https://minecraft.wiki/w/Melee_attack#History) |
| `"Beta 1.8"` | Beta 1.8–Beta 1.8.1（**最早可考的旧战斗**） | 与 `1.8` 同口径：无冷却、固定武器伤害、剑格挡 50%、固定击退、无横扫/盾牌、无药水效果与附魔；护甲采用 Indev–Beta 1.7 耐久衰减公式 | [Java Edition Beta](https://minecraft.wiki/w/Java_Edition_Beta)、[Combat#History](https://minecraft.wiki/w/Combat#History)、[Armor#History](https://minecraft.wiki/w/Armor#History) |
| `"Indev"` | Indev 20100218-0011 – Beta 1.7.3 | **仅按 Wiki 明确记载**：护甲 3/8/6/3（头盔/胸甲/护腿/靴子）与耐久衰减公式、无暴击、无剑格挡、无盾牌、无冷却；其余近战细节按最早可考的 `Beta 1.8` 旧战斗口径，不伪造更早期未在 Wiki 定量的伤害/击退数值 | [Java Edition Indev](https://minecraft.wiki/w/Java_Edition_Indev)、[Armor#History](https://minecraft.wiki/w/Armor#History)、[Melee attack#History](https://minecraft.wiki/w/Melee_attack#History) |

### 未知 / 非法版本值的处理

- `CombatVersion::parse` 与 `PvpConfig::from_json` 对任何非上述 5 个字面值的输入（含 `"now"`、`"NOW"`、`"1.9.1"`、`"1.8.9"`、`"Alpha"`、`"CustomRPG"`、`""`）**返回明确错误** `UnknownCombatVersion` / `ConfigError::UnknownCombatVersion`，错误消息包含全部合法取值列表：
  `unknown combat_version "..."; valid values: "Now", "1.9", "1.8", "Beta 1.8", "Indev"`
- 核心 `PluginConfigRead` 收到非法配置时记录 `log::warn!`，**不覆盖当前有效配置**；若此前未加载过有效配置，则保持内嵌默认 `Now`。
- `PvpConfig::effective_version()` 与 `DefaultPvpHook::combat_version()` 在遇到非法值时记录 `log::warn!` 并安全回退到默认 `Now`。
- 本插件**不提供**自定义战斗公式字符串、标签分发或第三方公式注册入口；若需自定义战斗，请通过下方的 `PvpHook` 顶替机制实现。

### 其他明确配置项

| 字段 | 默认值 | 语义 |
| --- | --- | --- |
| `enable_sweeping` | `true` | 1.9+ 横扫伤害开关；关闭时 `AttackDamage.sweep = 0.0`。旧战斗恒无横扫 |
| `enable_shield` | `true` | 1.9+ 正面盾牌格挡开关；关闭时 `block_damage` 视为无盾牌。旧战斗恒无盾牌 |
| `enable_critical` | `true` | 跳落/空中暴击开关；关闭时忽略 `crit` 参数 |
| `legacy_click_attack` | `false` | 为 `true` 时跳过攻击冷却判定（每次点击均允许攻击），仅影响冷却门控 |

---

## 2. 版本机制差异表

| 机制 | `Now`（26.4.1） | `1.9` | `1.8` | `Beta 1.8` | `Indev` |
| --- | --- | --- | --- | --- | --- |
| 攻击冷却 | `20 / attack_speed` tick；`clamp((t+0.5)/delay,0,1)` | 同左 | 无（每次点击） | 无 | 无 |
| 冷却伤害缩放 | `0.2 + 0.8p²`（附魔增伤 × `p`） | 同左（16w05b 起） | 无 | 无 | 无 |
| 强攻击/暴击门控 | `p > 0.9`（26.4.1 字节码） | `p ≥ 0.848`（Wiki 15w34c） | 无 | 无 | 无 |
| 暴击 | `×1.5`（附魔前） | `×1.5` | 跳落 `×1.5` | Beta 1.8 初版为随机暴击；本引擎按 1.8 稳定版 `×1.5` 口径并标注差异 | 无暴击（Beta 1.8 才引入） |
| 力量/虚弱 | 每级 `+3` / `-4` | 每级 `+3` / `-4` | 每级 `+3` / `-4` | 无药水效果 | 无药水效果 |
| 横扫 / Sweeping Edge | `1 + ratio × 基础伤害`，`ratio = n/(n+1)`；`sweeping_damage_ratio` 属性 | 同左（I/II/III = 50/67/75%） | 无 | 无 | 无 |
| 格挡 | 盾牌正面 90° 100% 格挡（0.25s 激活、斧破盾 5s / 100 tick）；剑格挡已移除 | 盾牌 100% 格挡（1.11+ 口径）；剑格挡已移除 | 剑右键格挡 `×0.5`；无盾牌 | 同 `1.8` | 无盾牌、无剑格挡 |
| 击退 | `Knockback` 等级 + 充能门控冲刺击退 `+0.5` | 同左（84.8% 门控） | 固定 `0.4` + `0.5 × 附魔等级` | 固定 `0.4`（无附魔） | 固定 `0.4` |
| 护甲 | `CombatRules`：`clamp(armor/(2+toughness/4) − amount, 0.2×armor, 20) / 25`，上限 80% | 同左（1.9.1 pre1 起） | 每点 4%，满 20 点 = 80% | `1 − 0.04 × armor × 耐久比例`（Wiki 早期公式） | 同 `Beta 1.8`（20091218-0011 起护甲 3/8/6/3） |
| 保护附魔 | 线性 `level × 4%`（专精 `2×`），上限 80% | 同左（15w36a 起） | 旧 EPF `floor((6+level²)×modifier/3)`，上限 80%（随机 50–100%，纯函数取期望 0.75） | 无附魔 | 无附魔 |
| 抗性 / 吸收 | 抗性 `5×(等级+1)%`；吸收先扣 | 同左 | 无 | 无 | 无 |
| DamageType 标签 | 支持 `bypasses_armor` / `bypasses_effects` / `bypasses_shield` / `bypasses_resistance` | 同左（1.9 引入伤害类型标签） | 无 | 无 | 无 |

---

## 3. 以 `Now`（26.4.1）为例的精确公式与锚点值

### 3.1 攻击冷却（26.4.1 字节码 `Player.getCurrentItemAttackStrengthDelay` / `getAttackStrengthScale`）

```text
delay_ticks = 20.0 / attack_speed
p           = clamp((ticker + 0.5) / delay_ticks, 0, 1)
strong      = p > 0.9f                         // 暴击 / 冲刺击退 / 横扫门控
```

| 武器 | `attack_speed` | `delay_ticks` | 满伤害间隔（秒） |
| --- | --- | --- | --- |
| 裸手 / 钻石锄 | 4.0 | 5.0 | 0.25 |
| 各材质剑 | 1.6 | 12.5 | 0.625 |
| 各材质镐 | 1.2 | 16.667 | 0.833 |
| 木斧 / 石斧 / 铜斧 | 0.8 | 25.0 | 1.25 |
| 钉锤 | 0.6 | 33.333 | 1.667 |

### 3.2 攻击伤害与暴击（`Player.attack` / `baseDamageScaleFactor` / `doSweepAttack`）

```text
base        = attack_damage 属性（含手持武器加成 + 3×力量 − 4×虚弱，下限 0）
scaled      = base × (0.2 + 0.8 × p²)
bonus       = 武器附魔增伤 × p                    // Sharpness 0.5n+0.5 等由调用方提供
primary     = (crit && p > 0.9 ? scaled × 1.5 : scaled) + bonus
sweep_ratio = n / (n + 1)                        // Sweeping Edge 等级 n = 0..3 → 0, 0.5, 0.667, 0.75
sweep       = (1 + sweep_ratio × scaled + 武器附魔增伤) × p
```

锚点（无附魔、满充能 `p = 1`）：

| 武器 | `attack_damage` | 暴击 `×1.5` | Sweeping Edge I/II/III 横扫伤害 |
| --- | --- | --- | --- |
| 木剑 / 金剑 | 4.0 | 6.0 | 3.0 / 3.667 / 4.0 |
| 铁剑 | 6.0 | 9.0 | 4.0 / 5.0 / 5.5 |
| 钻石剑 | 7.0 | 10.5 | 4.5 / 5.667 / 6.25 |
| 下界合金剑 | 8.0 | 12.0 | 5.0 / 6.333 / 7.0 |

### 3.3 护甲与最终伤害（`CombatRules.getDamageAfterAbsorb` / `getDamageAfterMagicAbsorb`）

```text
divisor = 2.0 + clamp(toughness, 0, 20) / 4.0
ratio   = clamp(armor / divisor − amount, 0.2 × armor, 20.0) / 25.0   // armor 上限 30
after_armor = amount × (1 − ratio)
after_prot  = after_armor × (1 − min(20, protection_epf) / 25)         // 保护 1×，专精 2×，上限 80%
after_res   = after_prot × (25 − 5 × resistance_level) / 25
final       = max(0, after_res − absorption_amount)
```

锚点（无附魔/效果）：

| 护甲套 | 护甲 / 韧性 | 减伤上限 / 下限 | 10 点伤害实收 | 64 点伤害实收 |
| --- | --- | --- | --- | --- |
| 铁套 | 15 / 0 | 60% / 12% | 8.8 | 56.32 |
| 钻石套 | 20 / 8 | 80% / 16% | 8.4 | 53.76 |
| 下界合金套 | 20 / 12 | 80% / 16% | 8.4 | 53.76 |

---

## 4. 与完整原版战斗的边界

本插件是**纯函数战斗计算引擎**，不包含以下原版运行时行为，需要主会话或现有 `qexed_play_world` 提供：

1. **实体碰撞、命中判定与攻击距离**：`attack_range` 数据组件、`entity_interaction_range` 属性、AABB、视线遮挡、矛的最小/最大距离、横扫 1×0.25×1 膨胀盒与 3 格半径筛查。
2. **实体 AI 与攻击调度**：生物攻击冷却、 vindicator / 铁傀儡 / 监守者破盾、疾跑撞击、击退同步包（26.4 snap6）、`knockback_resistance` 向量积分。
3. **附魔运行时**：`EnchantmentHelper.modifyDamage` / `modifyArmorEffectiveness`（Breach）/ `modifyKnockback` / `doPostAttackEffects`（Fire Aspect、Thorns），本引擎仅通过 `enchantment_bonus` 与 `ArmorEnchantments` 接收调用方汇总后的数值。
4. **玩家输入时序与状态机**：点击/按住攻击、物品切换重置冷却、破损/挖掘重置冷却、盾牌 5 tick 激活延迟与举盾角度、疾跑/下落/水中/攀爬/骑乘/盲眼等暴击前提。
5. **伤害免疫与无敌帧**：20 tick 伤害免疫（仅当新伤害大于 `lastHurt` 才命中）、Creative/Spectator 无敌、难度缩放、伤害事件与死亡消息。
6. **Beta 1.8 初版随机暴击**：Wiki 记载 Beta 1.8 Pre-release 的暴击为 `+0% ~ +100% × weapon damage + 2` 且附加在附魔之后；纯函数无法表达随机性，统一按 1.8 稳定版 `×1.5` 口径实现并在本表标注。Indev/Alpha 缺少完整可考的近战伤害/击退定量公式，故不以 `Beta 1.8` 之外的更老版本伪造数值。

---

## 5. 第三方通过 `PvpHook` 顶替战斗计算

### 5.1 接口

```rust
pub trait PvpHook: Send + Sync + 'static {
    fn combat_version(&self) -> CombatVersion { CombatVersion::Now }
    fn version_name(&self) -> String { self.combat_version().key().to_string() }
    fn attack_cooldown_ticks(&self, attack_speed: f32) -> f32 { /* Now */ }
    fn can_attack(&self, cooldown_remaining: f32) -> bool { /* Now */ }
    fn can_special_attack(&self, charge: f32) -> bool { /* Now */ }
    fn attack_damage(&self, base: f32, strength: i32, weakness: i32, crit: bool, sweeping: u32) -> AttackDamage { /* Now */ }
    fn attack_damage_with_charge(...) -> AttackDamage { /* 26.4.1 字节码 */ }
    fn knockback(&self, charge: f32, enchantment: u32) -> f32 { /* Now */ }
    fn block_damage(&self, source: DamageType, shield: bool, sword_block: bool) -> f32 { /* Now */ }
    fn shield_disable_ticks(&self, attacker_uses_axe: bool) -> u32 { /* Now */ }
    fn final_damage(&self, source: DamageType, amount: f32, armor: f32, toughness: f32,
                    enchantments: ArmorEnchantments, effects: DamageEffects) -> f32 { /* Now */ }
}
```

所有方法均有 26.4.1 默认实现，第三方只需覆写关心的部分（例如只覆写 `attack_damage` 与 `knockback`）。

### 5.2 注册与顶替语义

`qexed_pvp` 在 `on_register` 中以 `ctx.provide::<PvpHookRegistry>` 暴露共享注册表，并以 `register_default("qexed.pvp", DefaultPvpHook)` 注册默认实现。第三方插件（清单中建议声明 `[dependencies] "qexed.pvp" = "^0.1"` 以保证加载顺序）：

```rust
impl Plugin for MyPvpPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        qexed_pvp::PvpHookRegistry::install(ctx, Arc::new(MyPvpHook))
    }
}
```

`PvpHookRegistry::install` 会按 `ctx.id()` 注册 hook 并登记 `ctx.on_cleanup` 回滚，因此：

- 注册后立即短路顶替 `qexed.pvp` 的默认实现（`active_provider()` 返回第三方插件 ID）；
- 可用 `register_with_priority(plugin, priority, hook)` 处理多个第三方插件竞争（数值越大越优先，同优先级后注册优先）；
- 第三方插件禁用/卸载后自动注销，`qexed.pvp` 的默认兜底无需重启即恢复；
- 即使没有 `qexed.pvp` 的默认注册，`active()` 仍返回内核级 `Now`（26.4.1）兜底，战斗计算永不为空。

---

## 6. 主会话接线点（`qexed_play_world`，本任务不修改现有文件）

建议在 `qexed_play_world` 的攻击/伤害路径中：

1. 取得共享服务 `ctx.require::<qexed_pvp::PvpHookRegistry>()`（或经 `HookRegistry` / `PlayWorld` 注入 `Arc<dyn PvpHook>` 快照）。
2. 攻击入口（玩家点击攻击 / `ServerboundPlayerActionPacket` / `attack` 路径）：
   - `registry.can_attack(cooldown_remaining)` 判定是否允许发起攻击；
   - `registry.attack_cooldown_ticks(attack_speed)` 计算冷却；
   - `registry.attack_damage_with_charge(base, strength, weakness, crit, sweeping_level, charge, enchantment_bonus)` 得到 `AttackDamage { primary, sweep }`；
   - `registry.knockback(charge, knockback_enchant)` 计算击退；
   - `registry.block_damage(source, shield_active, sword_blocking)` 将格挡系数乘到伤害上；
   - `registry.shield_disable_ticks(attacker_uses_axe)` 处理破盾冷却。
3. 受伤入口（`LivingEntity.hurtServer` / `Player.actuallyHurt` 对应路径）：
   - `registry.final_damage(source, amount, armor, toughness, armor_enchantments, damage_effects)` 得到最终生命伤害；
   - 按 `DamageEffects.absorption` 更新吸收值，按 `DamageEffects.armor_durability_ratio` 处理早期护甲耐久（仅 `Beta 1.8` / `Indev`）。
4. 兼容顺序：若 `qexed_pvp` 尚未启用，注册表兜底 `Now` 与 26.4.1 原版数值一致。

---

## 7. Wiki / 字节码核对与验证

- Wiki：<https://minecraft.wiki/w/Damage>、<https://minecraft.wiki/w/Combat#History>、<https://minecraft.wiki/w/Melee_attack>、<https://minecraft.wiki/w/Critical_hit>、<https://minecraft.wiki/w/Sweeping_edge>、<https://minecraft.wiki/w/Shield>、<https://minecraft.wiki/w/Sword_blocking>、<https://minecraft.wiki/w/Knockback_(mechanic)>、<https://minecraft.wiki/w/Armor>、<https://minecraft.wiki/w/Armor/Old>、<https://minecraft.wiki/w/Attribute>、<https://minecraft.wiki/w/Java_Edition_1.9>、<https://minecraft.wiki/w/Java_Edition_Indev>、<https://minecraft.wiki/w/Java_Edition_Beta>
- 26.4.1 字节码：`javap -c -p -cp crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar net.minecraft.world.entity.player.Player net.minecraft.world.entity.LivingEntity net.minecraft.world.damagesource.CombatRules net.minecraft.world.item.component.BlocksAttacks net.minecraft.world.item.component.BlocksAttacks$DamageReduction net.minecraft.world.item.enchantment.EnchantmentHelper net.minecraft.world.entity.ai.attributes.Attributes net.minecraft.world.item.Items`

`tests/combat_versions.rs` 覆盖 18 项黄金向量：默认 `Now`、未知版本被明确拒绝并回退默认 `Now`（含合法取值列表）、冷却 20/speed、1.8 无冷却、26.4.1 充能公式与强攻击门控、暴击与力量/虚弱、横扫比例、逐版本格挡、击退、`CombatRules` 护甲锚点、保护/抗性/吸收链、旧版 EPF 与早期耐久护甲、配置开关热更新、hook 顶替与卸载恢复、优先级、保存回执、无效输入安全。

验证命令（在本仓库根目录执行）：

```powershell
cargo test -p qexed_pvp --offline
cargo clippy -p qexed_pvp --all-targets --offline -- -D warnings
```
