//! `CombatEngine`：按 [`CombatVersion`] 分派的纯战斗计算函数。
//!
//! 所有函数均为无状态纯函数，不访问实体、世界、随机数或文件系统。
//! 数值锚点来自 MC Wiki 与 26.4.1 字节码（`javap -c -p`）：
//! - `Player.getCurrentItemAttackStrengthDelay()` = `20.0 / attack_speed`（tick）
//! - `Player.getAttackStrengthScale(0.5f)` = `clamp((ticker + 0.5) / delay, 0, 1)`
//! - `Player.baseDamageScaleFactor()` = `0.2 + 0.8 * p²`；附魔增伤乘 `p`
//! - `Player.attack()`：强攻击门控 `p > 0.9f`；暴击 `×1.5f`（附魔前）；冲刺击退 `+0.5f`
//! - `Player.doSweepAttack()`：`1.0 + sweeping_damage_ratio * base`（再乘 `p`）
//! - `CombatRules.getDamageAfterAbsorb()`：`f = clamp(armor / (2 + toughness/4) - amount, armor*0.2, 20) / 25`
//! - `CombatRules.getDamageAfterMagicAbsorb()`：`amount * (1 - clamp(epf, 0, 20) / 25)`
//! - `LivingEntity.getDamageAfterMagicAbsorb()`：抗性等级 `level = amplifier + 1`，`amount * (25 - 5*level) / 25`
//! - `Items.lambda$static$272()`：盾牌 `BlocksAttacks` = 0.25s 激活延迟、90° 水平角、100% 减伤、100 tick 破盾冷却

use crate::version::CombatVersion;

/// 26.4.1 `Attributes.ATTACK_SPEED` 默认值（裸手/其他物品）。
pub const DEFAULT_ATTACK_SPEED: f32 = 4.0;
/// 26.4.1 `Attributes.ATTACK_SPEED` 上限（`RangedAttribute` 1024.0）。
pub const MAX_ATTACK_SPEED: f32 = 1024.0;
/// 每游戏刻的换算基数（20 ticks = 1 秒）。
pub const TICKS_PER_SECOND: f32 = 20.0;
/// 暴击倍率（Wiki：+50%）。
pub const CRITICAL_MULTIPLIER: f32 = 1.5;
/// 旧战斗剑格挡减伤（Wiki `Sword_blocking`：50%）。
pub const LEGACY_SWORD_BLOCK_MULTIPLIER: f32 = 0.5;
/// 26.4.1 `Player.attack()` 强攻击/冲刺击退/横扫门控阈值（`p > 0.9f`）。
pub const NOW_STRONG_ATTACK_THRESHOLD: f32 = 0.9;
/// 1.9–1.20.6 Wiki 记载的 84.8% 暴击/冲刺击退/横扫门控阈值。
pub const V19_STRONG_ATTACK_THRESHOLD: f32 = 0.848;
/// 26.4.1 盾牌激活延迟（0.25s = 5 ticks）。
pub const SHIELD_ACTIVATION_TICKS: u32 = 5;
/// 26.4.1 斧头破盾冷却（5s = 100 ticks）。
pub const SHIELD_DISABLE_TICKS: u32 = 100;
/// 26.4.1 `CombatRules.MAX_ARMOR` / `ARMOR_PROTECTION_DIVIDER`（护甲属性上限 30，防御比分子上限 20，分母 25）。
pub const MAX_ARMOR_ATTRIBUTE: f32 = 30.0;
pub const MAX_ARMOR_RATIO_NUMERATOR: f32 = 20.0;
pub const ARMOR_PROTECTION_DIVIDER: f32 = 25.0;
pub const BASE_ARMOR_TOUGHNESS: f32 = 4.0;
pub const MAX_ARMOR_TOUGHNESS: f32 = 20.0;
/// 旧版 1.8 每点护甲减伤 4%，满 20 点 = 80%。
pub const LEGACY_ARMOR_REDUCTION_PER_POINT: f32 = 0.04;
/// 旧版 EPF 随机系数（50%–100%）的确定性期望取值。
pub const LEGACY_EPF_EXPECTED_RANDOM: f32 = 0.75;
/// 旧战斗固定击退基准（不使用攻击冷却充能）。
pub const LEGACY_FIXED_KNOCKBACK: f32 = 0.4;
/// 1.9+ 冲刺击退附加速度（26.4.1 `Player.attack()` 中的 `0.5f`）。
pub const SPRINT_KNOCKBACK_BONUS: f32 = 0.5;

/// 伤害类型粗分类；用于确定哪些伤害可被盾牌/剑格挡、吃护甲与保护附魔。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DamageKind {
    /// 玩家/生物近战（`player_attack` / `mob_attack`）。
    Melee,
    /// 箭、三叉戟等弹射物。
    Projectile,
    /// 爆炸。
    Explosion,
    /// 魔法、状态效果、荆棘、守护者光束。
    Magic,
    /// 火焰、岩浆、火焰弹持续伤害。
    Fire,
    /// 摔落。
    Fall,
    /// 虚空、饥饿、`/kill`（无视护甲与防御）。
    BypassesAll,
}

/// 对应 26.4.1 `DamageType` 标签（`bypasses_armor` / `bypasses_effects` /
/// `bypasses_shield` / `bypasses_resistance`）的结构化伤害来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DamageType {
    /// 伤害粗分类。
    pub kind: DamageKind,
    /// `#minecraft:bypasses_armor`。
    pub bypasses_armor: bool,
    /// `#minecraft:bypasses_effects`（跳过保护附魔与抗性）。
    pub bypasses_effects: bool,
    /// `#minecraft:bypasses_shield`。
    pub bypasses_shield: bool,
    /// `#minecraft:bypasses_resistance`（仅跳过抗性，不跳过保护附魔）。
    pub bypasses_resistance: bool,
}

impl DamageType {
    /// 玩家近战攻击（对齐 MC Wiki「Damage」的 `Other` 行：护甲/保护/抗性均生效）。
    #[must_use]
    pub const fn player_attack() -> Self {
        Self {
            kind: DamageKind::Melee,
            bypasses_armor: false,
            bypasses_effects: false,
            bypasses_shield: false,
            bypasses_resistance: false,
        }
    }

    /// 生物近战攻击。
    #[must_use]
    pub const fn mob_attack() -> Self {
        Self::player_attack()
    }

    /// 弹射物（护甲/弹射物保护/抗性生效）。
    #[must_use]
    pub const fn projectile() -> Self {
        Self {
            kind: DamageKind::Projectile,
            ..Self::player_attack()
        }
    }

    /// 爆炸（护甲/爆炸保护/抗性生效）。
    #[must_use]
    pub const fn explosion() -> Self {
        Self {
            kind: DamageKind::Explosion,
            ..Self::player_attack()
        }
    }

    /// 魔法伤害（护甲无效，保护与抗性生效）。
    #[must_use]
    pub const fn magic() -> Self {
        Self {
            kind: DamageKind::Magic,
            bypasses_armor: true,
            ..Self::player_attack()
        }
    }

    /// 火焰伤害（护甲无效，火焰保护/保护生效）。
    #[must_use]
    pub const fn fire() -> Self {
        Self {
            kind: DamageKind::Fire,
            bypasses_armor: true,
            ..Self::player_attack()
        }
    }

    /// 摔落伤害（护甲无效，摔落保护/保护生效，盾牌不可格挡）。
    #[must_use]
    pub const fn fall() -> Self {
        Self {
            kind: DamageKind::Fall,
            bypasses_armor: true,
            ..Self::player_attack()
        }
    }

    /// 虚空/饥饿等无视防御的来源。
    #[must_use]
    pub const fn bypasses_all() -> Self {
        Self {
            kind: DamageKind::BypassesAll,
            bypasses_armor: true,
            bypasses_effects: true,
            bypasses_shield: true,
            bypasses_resistance: true,
        }
    }

    /// 该来源能否被盾牌或旧版剑格挡（按 MC Wiki `Shield` / `Sword_blocking`）。
    #[must_use]
    pub const fn is_blockable(self) -> bool {
        !self.bypasses_shield
            && matches!(
                self.kind,
                DamageKind::Melee | DamageKind::Projectile | DamageKind::Explosion
            )
    }

    /// 该来源适用的保护附魔系数（现代线性 EPF：保护 1×，专精 2×）。
    #[must_use]
    pub const fn protection_multiplier(self, enchantments: ArmorEnchantments) -> u32 {
        match self.kind {
            DamageKind::Fire => enchantments.protection + 2 * enchantments.fire_protection,
            DamageKind::Explosion => enchantments.protection + 2 * enchantments.blast_protection,
            DamageKind::Projectile => enchantments.protection + 2 * enchantments.projectile_protection,
            DamageKind::Fall => enchantments.protection + 2 * enchantments.feather_falling,
            DamageKind::Melee | DamageKind::Magic | DamageKind::BypassesAll => enchantments.protection,
        }
    }
}

/// 护甲保护附魔总等级（求和后的等效等级，支持跨 4 件装备汇总）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ArmorEnchantments {
    /// 保护（Protection）。
    pub protection: u32,
    /// 火焰保护（Fire Protection）。
    pub fire_protection: u32,
    /// 爆炸保护（Blast Protection）。
    pub blast_protection: u32,
    /// 弹射物保护（Projectile Protection）。
    pub projectile_protection: u32,
    /// 摔落保护（Feather Falling）。
    pub feather_falling: u32,
}

/// 影响最终受伤的状态与护甲状态。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageEffects {
    /// 抗性等级（Resistance I..V，0 表示无；>5 饱和到 5）。
    pub resistance: i32,
    /// 吸收量（Absorption，先扣吸收值再扣生命值）。
    pub absorption: f32,
    /// 护甲剩余耐久比例 `[0, 1]`，仅用于 Indev/Beta 早期护甲耐久衰减公式；
    /// 1.0 表示满耐久（1.9.1+ 护甲值不再随耐久衰减，此字段被忽略）。
    pub armor_durability_ratio: f32,
}

impl Default for DamageEffects {
    fn default() -> Self {
        Self {
            resistance: 0,
            absorption: 0.0,
            armor_durability_ratio: 1.0,
        }
    }
}

/// `attack_damage` 的结果：主目标伤害与横扫波及目标的伤害。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AttackDamage {
    /// 主目标承受的近战伤害。
    pub primary: f32,
    /// 周围被横扫波及的实体承受的伤害；无横扫时为 `0.0`。
    pub sweep: f32,
}

impl AttackDamage {
    /// 主目标伤害。
    #[must_use]
    pub const fn primary(self) -> f32 {
        self.primary
    }

    /// 横扫伤害。
    #[must_use]
    pub const fn sweep(self) -> f32 {
        self.sweep
    }
}

/// 战斗计算纯函数命名空间（与同名的自由函数完全一致）。
#[derive(Debug, Clone, Copy, Default)]
pub struct CombatEngine;

impl CombatEngine {
    /// 攻击冷却时间（tick）；旧战斗恒为 `0.0`。
    #[must_use]
    pub fn attack_cooldown_ticks(version: CombatVersion, attack_speed: f32) -> f32 {
        attack_cooldown_ticks(version, attack_speed)
    }

    /// 冷却充能下是否允许发起攻击。
    #[must_use]
    pub fn can_attack(version: CombatVersion, cooldown_remaining: f32) -> bool {
        can_attack(version, cooldown_remaining)
    }

    /// 是否达到强攻击/暴击/冲刺击退/横扫所需充能。
    #[must_use]
    pub fn can_special_attack(version: CombatVersion, charge: f32) -> bool {
        can_special_attack(version, charge)
    }

    /// 满充能、无额外附魔增伤时的主目标与横扫伤害。
    #[must_use]
    pub fn attack_damage(
        version: CombatVersion,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
    ) -> AttackDamage {
        attack_damage(version, base, strength, weakness, crit, sweeping)
    }

    /// 按 26.4.1 字节码顺序计算含充能与武器附魔增伤的伤害。
    #[must_use]
    pub fn attack_damage_with_charge(
        version: CombatVersion,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
        charge: f32,
        enchantment_bonus: f32,
    ) -> AttackDamage {
        attack_damage_with_charge(
            version,
            base,
            strength,
            weakness,
            crit,
            sweeping,
            charge,
            enchantment_bonus,
        )
    }

    /// 击退速度强度（blocks/tick）。
    #[must_use]
    pub fn knockback(version: CombatVersion, charge: f32, enchantment: u32) -> f32 {
        knockback(version, charge, enchantment)
    }

    /// 格挡后透过的伤害比例（`1.0` = 未格挡，`0.0` = 完全格挡）。
    #[must_use]
    pub fn block_damage(
        version: CombatVersion,
        source: DamageType,
        shield: bool,
        sword_block: bool,
    ) -> f32 {
        block_damage(version, source, shield, sword_block)
    }

    /// 斧头破盾冷却（tick）。
    #[must_use]
    pub fn shield_disable_ticks(version: CombatVersion, attacker_uses_axe: bool) -> u32 {
        shield_disable_ticks(version, attacker_uses_axe)
    }

    /// 护甲/保护/抗性/吸收结算后的最终生命伤害。
    #[must_use]
    pub fn final_damage(
        version: CombatVersion,
        source: DamageType,
        amount: f32,
        armor: f32,
        toughness: f32,
        enchantments: ArmorEnchantments,
        effects: DamageEffects,
    ) -> f32 {
        final_damage(
            version,
            source,
            amount,
            armor,
            toughness,
            enchantments,
            effects,
        )
    }
}

/// 将攻击速度清洗为 26.4.1 `Attributes.ATTACK_SPEED` 的合法区间 `[>0, 1024]`；
/// 非有限或 `<= 0` 时回退到原版默认 `4.0`。
#[must_use]
fn sanitize_attack_speed(attack_speed: f32) -> f32 {
    if !attack_speed.is_finite() || attack_speed <= 0.0 {
        DEFAULT_ATTACK_SPEED
    } else {
        attack_speed.min(MAX_ATTACK_SPEED)
    }
}

/// 将充能比清洗到 `[0, 1]`；非有限视为 `0.0`。
#[must_use]
fn sanitize_charge(charge: f32) -> f32 {
    if charge.is_finite() {
        charge.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// 将伤害值清洗为非负有限值。
#[must_use]
fn sanitize_amount(amount: f32) -> f32 {
    if amount.is_finite() {
        amount.max(0.0)
    } else {
        0.0
    }
}

/// 攻击冷却时间（tick）：26.4.1 `Player.getCurrentItemAttackStrengthDelay()` = `20 / attack_speed`。
/// `1.9` 同式；`1.8` / `Beta 1.8` / `Indev` 无攻击冷却，返回 `0.0`。
#[must_use]
pub fn attack_cooldown_ticks(version: CombatVersion, attack_speed: f32) -> f32 {
    match version {
        CombatVersion::Now | CombatVersion::V19 => {
            TICKS_PER_SECOND / sanitize_attack_speed(attack_speed)
        }
        CombatVersion::V18 | CombatVersion::Beta18 | CombatVersion::Indev => 0.0,
    }
}

/// 冷却剩余（tick）`<= 0` 时允许攻击；旧战斗每次点击均可攻击。
#[must_use]
pub fn can_attack(version: CombatVersion, cooldown_remaining: f32) -> bool {
    match version {
        CombatVersion::Now | CombatVersion::V19 => {
            cooldown_remaining.is_finite() && cooldown_remaining <= 0.0
        }
        CombatVersion::V18 | CombatVersion::Beta18 | CombatVersion::Indev => true,
    }
}

/// 是否达到强攻击/暴击/冲刺击退/横扫所需充能：
/// - `Now`：26.4.1 字节码 `p > 0.9f`（Wiki 早期记载为 84.8%）
/// - `1.9`：Wiki 15w34c+ 的 84.8%
/// - 旧战斗：无充能门槛，恒 `true`
#[must_use]
pub fn can_special_attack(version: CombatVersion, charge: f32) -> bool {
    let p = sanitize_charge(charge);
    match version {
        CombatVersion::Now => p > NOW_STRONG_ATTACK_THRESHOLD,
        CombatVersion::V19 => p >= V19_STRONG_ATTACK_THRESHOLD,
        CombatVersion::V18 | CombatVersion::Beta18 | CombatVersion::Indev => true,
    }
}

/// Sweeping Edge 等级 `n` 对应的横扫伤害比：`n / (n + 1)`（I=50%、II=67%、III=75%）。
#[must_use]
fn sweeping_ratio(version: CombatVersion, sweeping: u32) -> f32 {
    if !version.is_modern() {
        return 0.0;
    }
    let level = sweeping.min(3) as f32;
    if level <= 0.0 {
        0.0
    } else {
        level / (level + 1.0)
    }
}

/// 满充能（`p = 1.0`）且无额外武器附魔增伤时的主目标/横扫伤害。
///
/// `base` 为含手持武器加成的 `attack_damage` 属性值（裸手 1.0，木剑 4.0，铁剑 6.0，
/// 钻石剑 7.0，下界合金剑 8.0；旧战斗为固定武器伤害表），**不含**力量/虚弱效果。
/// `strength` / `weakness` 为状态效果等级（JE 每级分别 +3 / -4，下限 0）。
/// `sweeping` 为 Sweeping Edge 等级；旧战斗与 `Indev` 无横扫，`sweep = 0.0`。
#[must_use]
pub fn attack_damage(
    version: CombatVersion,
    base: f32,
    strength: i32,
    weakness: i32,
    crit: bool,
    sweeping: u32,
) -> AttackDamage {
    attack_damage_with_charge(version, base, strength, weakness, crit, sweeping, 1.0, 0.0)
}

/// 按 26.4.1 `Player.attack()` / `doSweepAttack()` 的运算顺序计算伤害。
///
/// ```text
/// p           = charge.clamp(0, 1)                       // getAttackStrengthScale(0.5f)
/// base        = max(0, input_base + 3*strength - 4*weakness)
/// scaled      = base * (0.2 + 0.8*p*p)                   // baseDamageScaleFactor()
/// bonus       = enchantment_bonus * p                    // (getEnchantedDamage - base) * p
/// primary     = (if crit && strong { scaled * 1.5 } else { scaled }) + bonus
/// sweep       = (1 + sweeping_ratio * scaled + enchantment_bonus) * p
/// ```
///
/// 旧战斗无充能/横扫：`primary = max(0, base + 3*strength - 4*weakness) * (crit ? 1.5 : 1)`，
/// `sweep = 0.0`。`Beta 1.8` 与 `Indev` 无药水效果，忽略 `strength`/`weakness`；
/// `Indev` 无暴击。Beta 1.8 初版暴击为随机公式（见 README），此处统一按 1.8 稳定版 +50% 口径。
#[must_use]
pub fn attack_damage_with_charge(
    version: CombatVersion,
    base: f32,
    strength: i32,
    weakness: i32,
    crit: bool,
    sweeping: u32,
    charge: f32,
    enchantment_bonus: f32,
) -> AttackDamage {
    let base = sanitize_amount(base);
    let enchantment_bonus = sanitize_amount(enchantment_bonus);
    let effects = if matches!(version, CombatVersion::Beta18 | CombatVersion::Indev) {
        0.0
    } else {
        3.0 * strength.max(0) as f32 - 4.0 * weakness.max(0) as f32
    };
    let base_with_effects = (base + effects).max(0.0);

    match version {
        CombatVersion::Now | CombatVersion::V19 => {
            let p = sanitize_charge(charge);
            let scaled = base_with_effects * (0.2 + 0.8 * p * p);
            let strong = can_special_attack(version, p);
            let primary = (if crit && strong {
                scaled * CRITICAL_MULTIPLIER
            } else {
                scaled
            }) + enchantment_bonus * p;
            let sweep = (1.0 + sweeping_ratio(version, sweeping) * scaled + enchantment_bonus) * p;
            AttackDamage { primary, sweep }
        }
        CombatVersion::V18 | CombatVersion::Beta18 | CombatVersion::Indev => {
            let crit = crit && version != CombatVersion::Indev;
            let primary = if crit {
                base_with_effects * CRITICAL_MULTIPLIER
            } else {
                base_with_effects
            };
            AttackDamage {
                primary,
                sweep: 0.0,
            }
        }
    }
}

/// 击退速度强度（blocks/tick）：
/// - `Now`：`Knockback` 附魔等级（`(attack_knockback + 2L)/2`，26.4.1 `LivingEntity.getKnockback`）
///   加上充能门控的冲刺击退 `+0.5`（`p > 0.9`）。
/// - `1.9`：同上，充能门控按 Wiki 84.8%。
/// - `1.8`：固定基准 `0.4` + 每级附魔 `0.5`（无充能影响）。
/// - `Beta 1.8` / `Indev`：固定 `0.4`（附魔尚未引入，无充能）。
#[must_use]
pub fn knockback(version: CombatVersion, charge: f32, enchantment: u32) -> f32 {
    let level = enchantment.min(2) as f32;
    match version {
        CombatVersion::Now | CombatVersion::V19 => {
            level + if can_special_attack(version, charge) {
                SPRINT_KNOCKBACK_BONUS
            } else {
                0.0
            }
        }
        CombatVersion::V18 => LEGACY_FIXED_KNOCKBACK + 0.5 * level,
        CombatVersion::Beta18 | CombatVersion::Indev => LEGACY_FIXED_KNOCKBACK,
    }
}

/// 格挡后透过的伤害比例：
/// - `Now` / `1.9`：正面盾牌完全格挡可格挡来源（`0.0`）；剑格挡已移除（`1.0`）。
/// - `1.8` / `Beta 1.8`：剑右键格挡减伤 50%（`0.5`）；无盾牌（`1.0`）。
/// - `Indev`：无盾牌、无剑格挡（`1.0`）。
#[must_use]
pub fn block_damage(
    version: CombatVersion,
    source: DamageType,
    shield: bool,
    sword_block: bool,
) -> f32 {
    if !source.is_blockable() {
        return 1.0;
    }
    match version {
        CombatVersion::Now | CombatVersion::V19 => {
            if shield { 0.0 } else { 1.0 }
        }
        CombatVersion::V18 | CombatVersion::Beta18 => {
            if sword_block {
                LEGACY_SWORD_BLOCK_MULTIPLIER
            } else {
                1.0
            }
        }
        CombatVersion::Indev => 1.0,
    }
}

/// 斧头命中活跃盾牌时的破盾冷却（tick）：`Now` / `1.9` 为 100 tick（5s），旧战斗为 0。
#[must_use]
pub const fn shield_disable_ticks(version: CombatVersion, attacker_uses_axe: bool) -> u32 {
    if version.has_shield() && attacker_uses_axe {
        SHIELD_DISABLE_TICKS
    } else {
        0
    }
}

/// 旧版 1.8 EPF 公式：`floor((6 + level²) * type_modifier / 3)`。
#[must_use]
fn legacy_epf(level: u32, modifier: f32) -> f32 {
    if level == 0 {
        return 0.0;
    }
    let level = level as f32;
    (((6.0 + level * level) * modifier) / 3.0).floor()
}

/// 现代保护 EPF（level × 4%，上限 80%）。
#[must_use]
fn modern_epf(source: DamageType, enchantments: ArmorEnchantments) -> f32 {
    if source.bypasses_effects || source.kind == DamageKind::BypassesAll {
        return 0.0;
    }
    (source.protection_multiplier(enchantments).min(20) as f32) / ARMOR_PROTECTION_DIVIDER
}

/// 旧版 1.8 保护 EPF（50%–100% 随机，纯函数取期望 0.75；上限 20 → 80%）。
#[must_use]
fn legacy_epf_reduction(source: DamageType, enchantments: ArmorEnchantments) -> f32 {
    if source.bypasses_effects || source.kind == DamageKind::BypassesAll {
        return 0.0;
    }
    let raw = match source.kind {
        DamageKind::Fire => {
            legacy_epf(enchantments.protection, 0.75)
                + legacy_epf(enchantments.fire_protection, 1.25)
        }
        DamageKind::Explosion => {
            legacy_epf(enchantments.protection, 0.75)
                + legacy_epf(enchantments.blast_protection, 1.5)
        }
        DamageKind::Projectile => {
            legacy_epf(enchantments.protection, 0.75)
                + legacy_epf(enchantments.projectile_protection, 1.5)
        }
        DamageKind::Fall => {
            legacy_epf(enchantments.protection, 0.75)
                + legacy_epf(enchantments.feather_falling, 2.5)
        }
        DamageKind::Melee | DamageKind::Magic | DamageKind::BypassesAll => {
            legacy_epf(enchantments.protection, 0.75)
        }
    };
    let effective = (raw.min(25.0) * LEGACY_EPF_EXPECTED_RANDOM).ceil().min(20.0);
    effective * LEGACY_ARMOR_REDUCTION_PER_POINT
}

/// 结算护甲/保护附魔/抗性/吸收后的最终生命伤害。
///
/// 现代（`Now` / `1.9`）顺序对齐 `Player.actuallyHurt()`：
/// 1. [`CombatRules::getDamageAfterAbsorb`](CombatVersion::Now) 护甲衰减（`#bypasses_armor` 时跳过）
/// 2. 保护附魔（`#bypasses_effects` 时跳过）
/// 3. 抗性（`#bypasses_effects` / `#bypasses_resistance` 时跳过）
/// 4. 吸收值先扣
///
/// `1.8` 使用每点护甲 4% + 旧版 EPF（含 50%–100% 随机，取期望 0.75）；
/// `Beta 1.8` / `Indev` 使用 Wiki 记载的早期护甲耐久衰减公式
/// `multiplier = 1 - 0.04 * armor_points * armor_durability_ratio`（无附魔、无抗性、无吸收）。
#[must_use]
pub fn final_damage(
    version: CombatVersion,
    source: DamageType,
    amount: f32,
    armor: f32,
    toughness: f32,
    enchantments: ArmorEnchantments,
    effects: DamageEffects,
) -> f32 {
    let amount = sanitize_amount(amount);
    if amount <= 0.0 || source.kind == DamageKind::BypassesAll {
        return 0.0;
    }
    match version {
        CombatVersion::Now | CombatVersion::V19 => {
            let mut damage = amount;
            if !source.bypasses_armor {
                let armor = armor.clamp(0.0, MAX_ARMOR_ATTRIBUTE);
                let toughness = toughness.clamp(0.0, MAX_ARMOR_TOUGHNESS);
                let divisor = BASE_ARMOR_TOUGHNESS + toughness / BASE_ARMOR_TOUGHNESS;
                let ratio = (armor / divisor - damage)
                    .clamp(armor * 0.2, MAX_ARMOR_RATIO_NUMERATOR)
                    / ARMOR_PROTECTION_DIVIDER;
                damage *= 1.0 - ratio.clamp(0.0, 1.0);
            }
            let epf = modern_epf(source, enchantments);
            if epf > 0.0 {
                damage *= 1.0 - epf;
            }
            if !source.bypasses_effects && !source.bypasses_resistance {
                let level = effects.resistance.clamp(0, 5);
                if level > 0 {
                    damage *= (25.0 - 5.0 * level as f32) / ARMOR_PROTECTION_DIVIDER;
                }
            }
            (damage - effects.absorption.max(0.0)).max(0.0)
        }
        CombatVersion::V18 => {
            let armor = armor.clamp(0.0, 20.0);
            let mut damage = amount * (1.0 - LEGACY_ARMOR_REDUCTION_PER_POINT * armor);
            let reduction = legacy_epf_reduction(source, enchantments);
            if reduction > 0.0 {
                damage *= 1.0 - reduction;
            }
            damage
        }
        CombatVersion::Beta18 | CombatVersion::Indev => {
            let armor = armor.clamp(0.0, 20.0);
            let durability_ratio = if effects.armor_durability_ratio.is_finite() {
                effects.armor_durability_ratio.clamp(0.0, 1.0)
            } else {
                1.0
            };
            amount * (1.0 - LEGACY_ARMOR_REDUCTION_PER_POINT * armor * durability_ratio)
        }
    }
}
