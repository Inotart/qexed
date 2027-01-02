//! 可替换战斗 hook：`PvpHook` trait 与按插件 ID 登记的 `PvpHookRegistry`。
//!
//! 顶替语义与 `qexed_brand` / `qexed_xp` 一致：
//! - `qexed_pvp` 以 `register_default("qexed.pvp", ...)` 注册默认/兜底实现；
//! - 任何第三方插件以 `register` / `register_with_priority` 注册常规 hook 即短路顶替，
//!   按优先级（数值越大优先；同优先级后注册优先）选择唯一主提供者；
//! - 第三方插件被禁用/卸载（调用 `unregister` / `remove_plugin`，或使用
//!   [`PvpHookRegistry::install`] 自动挂接 `PluginContext::on_cleanup`）后，默认实现无需重启即自动恢复；
//! - 若尚未有默认实现，`active()` 仍返回内置 `Now`（26.4.1）兜底，战斗计算永不为空。

use std::sync::{Arc, OnceLock, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};

use crate::combat::{
    ArmorEnchantments, AttackDamage, CombatEngine, DamageEffects, DamageType,
};
use crate::config::{PvpConfig, PvpConfigHandle};
use crate::version::CombatVersion;

/// 战斗计算扩展点。第三方插件实现本 trait 即可完全代替伤害/冷却/击退/格挡计算。
///
/// 全部方法均提供与 26.4.1 原版一致的默认实现，第三方只需覆写关心的部分；
/// 若要整体接管版本选择，同时覆写 [`combat_version`](Self::combat_version) 与
/// [`version_name`](Self::version_name)。
pub trait PvpHook: Send + Sync + 'static {
    /// 当前生效的战斗版本（默认 `Now` = 26.4.1）。
    fn combat_version(&self) -> CombatVersion {
        CombatVersion::Now
    }

    /// 当前版本标签（供诊断与接线汇报）。
    fn version_name(&self) -> String {
        self.combat_version().key().to_string()
    }

    /// 攻击冷却时间（tick）。
    fn attack_cooldown_ticks(&self, attack_speed: f32) -> f32 {
        CombatEngine::attack_cooldown_ticks(self.combat_version(), attack_speed)
    }

    /// 冷却剩余是否允许攻击。
    fn can_attack(&self, cooldown_remaining: f32) -> bool {
        CombatEngine::can_attack(self.combat_version(), cooldown_remaining)
    }

    /// 是否达到暴击/冲刺击退/横扫的充能门槛。
    fn can_special_attack(&self, charge: f32) -> bool {
        CombatEngine::can_special_attack(self.combat_version(), charge)
    }

    /// 满充能主目标与横扫伤害。
    fn attack_damage(
        &self,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
    ) -> AttackDamage {
        CombatEngine::attack_damage(
            self.combat_version(),
            base,
            strength,
            weakness,
            crit,
            sweeping,
        )
    }

    /// 含充能与武器附魔增伤的伤害。
    fn attack_damage_with_charge(
        &self,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
        charge: f32,
        enchantment_bonus: f32,
    ) -> AttackDamage {
        CombatEngine::attack_damage_with_charge(
            self.combat_version(),
            base,
            strength,
            weakness,
            crit,
            sweeping,
            charge,
            enchantment_bonus,
        )
    }

    /// 击退速度强度。
    fn knockback(&self, charge: f32, enchantment: u32) -> f32 {
        CombatEngine::knockback(self.combat_version(), charge, enchantment)
    }

    /// 格挡后透过的伤害比例。
    fn block_damage(&self, source: DamageType, shield: bool, sword_block: bool) -> f32 {
        CombatEngine::block_damage(self.combat_version(), source, shield, sword_block)
    }

    /// 斧头破盾冷却（tick）。
    fn shield_disable_ticks(&self, attacker_uses_axe: bool) -> u32 {
        CombatEngine::shield_disable_ticks(self.combat_version(), attacker_uses_axe)
    }

    /// 护甲/保护/抗性/吸收结算后的最终生命伤害。
    fn final_damage(
        &self,
        source: DamageType,
        amount: f32,
        armor: f32,
        toughness: f32,
        enchantments: ArmorEnchantments,
        effects: DamageEffects,
    ) -> f32 {
        CombatEngine::final_damage(
            self.combat_version(),
            source,
            amount,
            armor,
            toughness,
            enchantments,
            effects,
        )
    }
}

/// `qexed_pvp` 的默认/兜底 `PvpHook` 实现。
///
/// 由核心 `PluginConfigRead` 事件维护共享配置句柄，热更新无需重注册 hook。
/// `combat_version` 非法时通过 [`PvpConfig::effective_version`] 记录 `log::warn!`
/// 并安全回退到 `Now`（26.4.1）。
#[derive(Debug, Clone)]
pub struct DefaultPvpHook {
    config: PvpConfigHandle,
}

impl DefaultPvpHook {
    /// 由核心配置事件维护的共享配置句柄构造默认 hook。
    #[must_use]
    pub fn new(config: PvpConfigHandle) -> Self {
        Self { config }
    }

    /// 当前配置快照。
    #[must_use]
    pub fn config_snapshot(&self) -> PvpConfig {
        self.config.read().unwrap_or_else(|err| err.into_inner()).clone()
    }

    /// 当前配置中的原始版本键（非法时如实保留原值供诊断）。
    #[must_use]
    pub fn configured_version(&self) -> String {
        self.config_snapshot().combat_version
    }

    /// 实际生效版本（非法时告警并回退 `Now`）。
    #[must_use]
    pub fn effective_version(&self) -> CombatVersion {
        self.config_snapshot().effective_version()
    }
}

impl PvpHook for DefaultPvpHook {
    fn combat_version(&self) -> CombatVersion {
        self.effective_version()
    }

    fn version_name(&self) -> String {
        self.configured_version()
    }

    fn can_attack(&self, cooldown_remaining: f32) -> bool {
        let config = self.config_snapshot();
        if config.legacy_click_attack {
            return true;
        }
        CombatEngine::can_attack(config.effective_version(), cooldown_remaining)
    }

    fn attack_damage(
        &self,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
    ) -> AttackDamage {
        let config = self.config_snapshot();
        let mut result = CombatEngine::attack_damage(
            config.effective_version(),
            base,
            strength,
            weakness,
            crit && config.enable_critical,
            sweeping,
        );
        if !config.enable_sweeping {
            result.sweep = 0.0;
        }
        result
    }

    fn attack_damage_with_charge(
        &self,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
        charge: f32,
        enchantment_bonus: f32,
    ) -> AttackDamage {
        let config = self.config_snapshot();
        let mut result = CombatEngine::attack_damage_with_charge(
            config.effective_version(),
            base,
            strength,
            weakness,
            crit && config.enable_critical,
            sweeping,
            charge,
            enchantment_bonus,
        );
        if !config.enable_sweeping {
            result.sweep = 0.0;
        }
        result
    }

    fn block_damage(&self, source: DamageType, shield: bool, sword_block: bool) -> f32 {
        let config = self.config_snapshot();
        CombatEngine::block_damage(
            config.effective_version(),
            source,
            shield && config.enable_shield,
            sword_block,
        )
    }
}

#[derive(Default)]
struct Inner {
    default: Option<(PluginId, Arc<dyn PvpHook>)>,
    overrides: Vec<(PluginId, i32, Arc<dyn PvpHook>)>,
}

/// 按插件 ID 管理 `PvpHook` 的共享注册表（`Clone` 共享内部表）。
#[derive(Clone, Default)]
pub struct PvpHookRegistry {
    inner: Arc<RwLock<Inner>>,
}

impl PvpHookRegistry {
    /// 注册默认/兜底 hook（仅当无常规 hook 时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn PvpHook>) {
        let mut guard = self.write();
        guard.default = Some((plugin.into(), hook));
    }

    /// 注册常规 hook（默认优先级 0），注册后即顶替兜底实现。
    pub fn register(&self, plugin: impl Into<PluginId>, hook: Arc<dyn PvpHook>) {
        self.register_with_priority(plugin, 0, hook);
    }

    /// 注册带优先级的常规 hook（数值越大越优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn PvpHook>,
    ) {
        let plugin = plugin.into();
        let mut guard = self.write();
        guard.overrides.retain(|(id, _, _)| id != &plugin);
        guard.overrides.push((plugin, priority, hook));
    }

    /// 在插件 `on_register` 中安装自身 `PvpHook`，并自动登记 `on_cleanup` 回滚；
    /// 插件禁用/卸载后默认实现自动恢复。
    pub fn install(ctx: &mut PluginContext, hook: Arc<dyn PvpHook>) -> Result<(), KernelError> {
        let registry = match ctx.require::<PvpHookRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(Self::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        let id = ctx.id().clone();
        registry.register(id.clone(), hook);
        ctx.on_cleanup(move || {
            registry.unregister(&id);
        });
        Ok(())
    }

    /// 注销某插件的常规与默认 hook，返回移除条目数。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.write();
        let before = guard.overrides.len();
        guard.overrides.retain(|(id, _, _)| id != plugin);
        let removed = before - guard.overrides.len();
        let default_removed = usize::from(
            guard
                .default
                .as_ref()
                .is_some_and(|(id, _)| id == plugin),
        );
        if default_removed > 0 {
            guard.default = None;
        }
        removed + default_removed
    }

    /// 注销某插件的 hook，返回是否移除成功。
    pub fn unregister(&self, plugin: &PluginId) -> bool {
        self.remove_plugin(plugin) > 0
    }

    /// 清空全部 hook。
    pub fn clear(&self) {
        let mut guard = self.write();
        guard.default = None;
        guard.overrides.clear();
    }

    /// 当前生效的唯一 `PvpHook`（常规最高优先级 → 默认兜底 → 内核级 `Now`）。
    #[must_use]
    pub fn active(&self) -> Arc<dyn PvpHook> {
        static FALLBACK: OnceLock<Arc<dyn PvpHook>> = OnceLock::new();
        let guard = self.read();
        if let Some(hook) = select_override(&guard.overrides) {
            return hook;
        }
        if let Some((_, hook)) = guard.default.as_ref() {
            return hook.clone();
        }
        drop(guard);
        FALLBACK
            .get_or_init(|| Arc::new(DefaultPvpHook::new(Arc::new(RwLock::new(PvpConfig::default())))))
            .clone()
    }

    /// 当前生效 hook 的插件 ID（`None` 表示内核级 `Now` 兜底）。
    #[must_use]
    pub fn active_provider(&self) -> Option<PluginId> {
        let guard = self.read();
        select_provider(&guard.overrides).or_else(|| guard.default.as_ref().map(|(id, _)| id.clone()))
    }

    /// 是否存在顶替默认实现的第三方 hook。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        self.read().overrides.iter().any(|(id, _, _)| id.as_str() != crate::PLUGIN_ID)
    }

    /// 已登记条目总数（含默认兜底）。
    #[must_use]
    pub fn hook_count(&self) -> usize {
        let guard = self.read();
        guard.overrides.len() + usize::from(guard.default.is_some())
    }

    /// 当前生效 hook 的版本标签。
    #[must_use]
    pub fn active_version_name(&self) -> String {
        self.active().version_name()
    }

    /// 当前生效 hook 的战斗版本。
    #[must_use]
    pub fn active_version(&self) -> CombatVersion {
        self.active().combat_version()
    }

    /// 便捷转发：攻击冷却 tick。
    #[must_use]
    pub fn attack_cooldown_ticks(&self, attack_speed: f32) -> f32 {
        self.active().attack_cooldown_ticks(attack_speed)
    }

    /// 便捷转发：是否允许攻击。
    #[must_use]
    pub fn can_attack(&self, cooldown_remaining: f32) -> bool {
        self.active().can_attack(cooldown_remaining)
    }

    /// 便捷转发：是否达到强攻击充能门槛。
    #[must_use]
    pub fn can_special_attack(&self, charge: f32) -> bool {
        self.active().can_special_attack(charge)
    }

    /// 便捷转发：主目标与横扫伤害。
    #[must_use]
    pub fn attack_damage(
        &self,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
    ) -> AttackDamage {
        self.active().attack_damage(base, strength, weakness, crit, sweeping)
    }

    /// 便捷转发：含充能与附魔增伤的伤害。
    #[must_use]
    pub fn attack_damage_with_charge(
        &self,
        base: f32,
        strength: i32,
        weakness: i32,
        crit: bool,
        sweeping: u32,
        charge: f32,
        enchantment_bonus: f32,
    ) -> AttackDamage {
        self.active().attack_damage_with_charge(
            base,
            strength,
            weakness,
            crit,
            sweeping,
            charge,
            enchantment_bonus,
        )
    }

    /// 便捷转发：击退速度强度。
    #[must_use]
    pub fn knockback(&self, charge: f32, enchantment: u32) -> f32 {
        self.active().knockback(charge, enchantment)
    }

    /// 便捷转发：格挡后透过伤害比例。
    #[must_use]
    pub fn block_damage(&self, source: DamageType, shield: bool, sword_block: bool) -> f32 {
        self.active().block_damage(source, shield, sword_block)
    }

    /// 便捷转发：破盾冷却 tick。
    #[must_use]
    pub fn shield_disable_ticks(&self, attacker_uses_axe: bool) -> u32 {
        self.active().shield_disable_ticks(attacker_uses_axe)
    }

    /// 便捷转发：最终伤害。
    #[must_use]
    pub fn final_damage(
        &self,
        source: DamageType,
        amount: f32,
        armor: f32,
        toughness: f32,
        enchantments: ArmorEnchantments,
        effects: DamageEffects,
    ) -> f32 {
        self.active().final_damage(
            source,
            amount,
            armor,
            toughness,
            enchantments,
            effects,
        )
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

fn select_override(overrides: &[(PluginId, i32, Arc<dyn PvpHook>)]) -> Option<Arc<dyn PvpHook>> {
    let mut best: Option<&(PluginId, i32, Arc<dyn PvpHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(_, _, hook)| hook.clone())
}

fn select_provider(overrides: &[(PluginId, i32, Arc<dyn PvpHook>)]) -> Option<PluginId> {
    let mut best: Option<&(PluginId, i32, Arc<dyn PvpHook>)> = None;
    for entry in overrides {
        if best.is_none_or(|current| entry.1 >= current.1) {
            best = Some(entry);
        }
    }
    best.map(|(id, _, _)| id.clone())
}
