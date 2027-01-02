//! `AdvancementProvider` 与按插件 ID 登记的 `AdvancementRegistry`。
//!
//! 顶替语义与 `qexed_brand` / `qexed_permission` 一致：
//! - `qexed.advancement` 以 `register_default` 注册编译期全量原版静态表作为兜底；
//! - 第三方插件可按优先级注册 [`AdvancementProvider`] 顶替默认 provider，或注册自定义/覆盖成就；
//! - 分层顺序 `plugin > json > vanilla_static`，卸载按 `plugin_id` 回滚，默认兜底自动恢复。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, PluginContext, PluginId};

use crate::model::Advancement;
use crate::static_table;

/// 成就提供器扩展点；第三方插件实现本 trait 即可整体接管成就集合。
pub trait AdvancementProvider: Send + Sync {
    /// 提供器标识（通常为插件 ID）。
    fn id(&self) -> &str;
    /// 提供完整成就集合。
    fn advancements(&self) -> Vec<Advancement>;
}

/// 默认 26.4.1 原版静态表提供器（1919 条）。
#[derive(Debug, Clone, Copy, Default)]
pub struct VanillaAdvancementProvider;

impl AdvancementProvider for VanillaAdvancementProvider {
    fn id(&self) -> &str {
        crate::PLUGIN_ID
    }

    fn advancements(&self) -> Vec<Advancement> {
        static_table::vanilla_advancements().into_values().collect()
    }
}

#[derive(Default)]
struct Inner {
    default: Option<(PluginId, Arc<dyn AdvancementProvider>, Arc<BTreeMap<String, Advancement>>)>,
    providers: Vec<(PluginId, i32, u64, Arc<dyn AdvancementProvider>, Arc<BTreeMap<String, Advancement>>)>,
    json_layer: Vec<(PluginId, i32, u64, BTreeMap<String, Advancement>)>,
    plugin_layer: Vec<(PluginId, i32, u64, BTreeMap<String, Advancement>)>,
    seq: u64,
    effective: Option<Arc<BTreeMap<String, Advancement>>>,
    layout: Option<Arc<BTreeMap<String, (f32, f32)>>>,
}

fn provider_map(provider: &dyn AdvancementProvider) -> Arc<BTreeMap<String, Advancement>> {
    let mut map = BTreeMap::new();
    for adv in provider.advancements() {
        map.insert(adv.id.clone(), adv);
    }
    Arc::new(map)
}

/// 共享成就注册表（`Clone` 共享内部表）。
#[derive(Clone, Default)]
pub struct AdvancementRegistry {
    inner: Arc<RwLock<Inner>>,
}

impl std::fmt::Debug for AdvancementRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdvancementRegistry")
            .field("active_provider", &self.active_provider())
            .field("len", &self.len())
            .finish_non_exhaustive()
    }
}

impl AdvancementRegistry {
    /// 注册默认兜底 provider（仅当无常规 provider 时生效；同插件重复注册即替换）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, provider: Arc<dyn AdvancementProvider>) {
        let mut guard = self.write();
        let map = provider_map(provider.as_ref());
        guard.default = Some((plugin.into(), provider, map));
        guard.effective = None;
        guard.layout = None;
    }

    /// 注册常规 provider（默认优先级 0），注册后即顶替兜底。
    pub fn register_provider(&self, plugin: impl Into<PluginId>, provider: Arc<dyn AdvancementProvider>) {
        self.register_provider_with_priority(plugin, 0, provider);
    }

    /// 注册带优先级的 provider（数值越大越优先；同优先级后注册优先）。
    pub fn register_provider_with_priority(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        provider: Arc<dyn AdvancementProvider>,
    ) {
        let mut guard = self.write();
        let plugin = plugin.into();
        let map = provider_map(provider.as_ref());
        guard.providers.retain(|(id, _, _, _, _)| id != &plugin);
        guard.seq += 1;
        let seq = guard.seq;
        guard.providers.push((plugin, priority, seq, provider, map));
        guard.effective = None;
        guard.layout = None;
    }

    /// 注册 JSON 动态层（叠加在 provider 之上，低于直接插件注册）。
    pub fn register_json_layer(&self, plugin: impl Into<PluginId>, advancements: Vec<Advancement>) {
        let mut guard = self.write();
        let plugin = plugin.into();
        guard.json_layer.retain(|(id, _, _, _)| id != &plugin);
        let map = advancements.into_iter().map(|a| (a.id.clone(), a)).collect();
        guard.seq += 1;
        let seq = guard.seq;
        guard.json_layer.push((plugin, 0, seq, map));
        guard.effective = None;
        guard.layout = None;
    }

    /// 注册单条自定义成就或覆盖同 ID 原版成就。
    pub fn register_advancement(&self, plugin: impl Into<PluginId>, advancement: Advancement) {
        let mut guard = self.write();
        let plugin = plugin.into();
        let priority = guard
            .plugin_layer
            .iter()
            .find(|(id, _, _, _)| id == &plugin)
            .map_or(0, |(_, p, _, _)| *p);
        guard.seq += 1;
        let seq = guard.seq;
        let entry = guard
            .plugin_layer
            .iter_mut()
            .find(|(id, _, _, _)| id == &plugin);
        if let Some((_, _, existing_seq, map)) = entry {
            *existing_seq = seq;
            map.insert(advancement.id.clone(), advancement);
        } else {
            let mut map = BTreeMap::new();
            map.insert(advancement.id.clone(), advancement);
            guard.plugin_layer.push((plugin, priority, seq, map));
        }
        guard.effective = None;
        guard.layout = None;
    }

    /// 批量注册自定义成就/覆盖（同插件一次提交）。
    pub fn register_advancements(&self, plugin: impl Into<PluginId>, advancements: Vec<Advancement>) {
        let plugin = plugin.into();
        for adv in advancements {
            self.register_advancement(plugin.clone(), adv);
        }
    }

    /// [`register_advancement`] 的语义别名（覆盖同 ID 原版成就）。
    pub fn register_override(&self, plugin: impl Into<PluginId>, advancement: Advancement) {
        self.register_advancement(plugin, advancement);
    }

    /// 在 `Plugin::on_register` 中安装默认 provider 并登记 `on_cleanup` 回滚。
    pub fn install_default(
        ctx: &mut PluginContext,
        provider: Arc<dyn AdvancementProvider>,
    ) -> Result<(), KernelError> {
        let registry = match ctx.require::<AdvancementRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(Self::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        let id = ctx.id().clone();
        registry.register_default(id.clone(), provider);
        ctx.on_cleanup(move || {
            registry.remove_plugin(&id);
        });
        Ok(())
    }

    /// 在 `Plugin::on_register` 中安装常规 provider 并登记 `on_cleanup` 回滚。
    pub fn install(
        ctx: &mut PluginContext,
        provider: Arc<dyn AdvancementProvider>,
    ) -> Result<(), KernelError> {
        let registry = match ctx.require::<AdvancementRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(Self::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        let id = ctx.id().clone();
        registry.register_provider(id.clone(), provider);
        ctx.on_cleanup(move || {
            registry.remove_plugin(&id);
        });
        Ok(())
    }

    /// 注销某插件的全部注册条目（自定义/覆盖/JSON/provider/默认），返回移除条目数。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut guard = self.write();
        let mut removed = 0;
        if guard.default.as_ref().is_some_and(|(id, _, _)| id == plugin) {
            guard.default = None;
            removed += 1;
        }
        let before = guard.providers.len();
        guard.providers.retain(|(id, _, _, _, _)| id != plugin);
        removed += before - guard.providers.len();
        let before = guard.json_layer.len();
        guard.json_layer.retain(|(id, _, _, _)| id != plugin);
        removed += before - guard.json_layer.len();
        let before = guard.plugin_layer.len();
        guard.plugin_layer.retain(|(id, _, _, _)| id != plugin);
        removed += before - guard.plugin_layer.len();
        if removed > 0 {
            guard.effective = None;
            guard.layout = None;
        }
        removed
    }

    /// 是否存在顶替默认实现的常规 provider。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        !self.read().providers.is_empty()
    }

    /// 当前生效 provider 的插件 ID。
    #[must_use]
    pub fn active_provider(&self) -> Option<PluginId> {
        let guard = self.read();
        select_provider_id(&guard.providers)
            .or_else(|| guard.default.as_ref().map(|(id, _, _)| id.clone()))
    }

    /// 生效成就数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.effective_advancements().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 生效成就表：`plugin > json > provider(default vanilla_static)`，并刷新父子关系。
    #[must_use]
    pub fn effective_advancements(&self) -> Arc<BTreeMap<String, Advancement>> {
        {
            let guard = self.read();
            if let Some(cached) = &guard.effective {
                return cached.clone();
            }
        }
        let mut guard = self.write();
        if let Some(cached) = &guard.effective {
            return cached.clone();
        }
        let mut map = select_provider(&guard.providers)
            .or_else(|| guard.default.as_ref().map(|(_, _, m)| m.clone()))
            .unwrap_or_default()
            .as_ref()
            .clone();

        let mut json = guard.json_layer.clone();
        json.sort_by_key(|(_, priority, seq, _)| (*priority, *seq));
        for (_, _, _, layer) in json {
            for (id, adv) in layer {
                map.insert(id, adv);
            }
        }
        let mut plugin = guard.plugin_layer.clone();
        plugin.sort_by_key(|(_, priority, seq, _)| (*priority, *seq));
        for (_, _, _, layer) in plugin {
            for (id, adv) in layer {
                map.insert(id, adv);
            }
        }

        // 统一重算 children，保证顶替/覆盖后父子关系一致。
        let parents: BTreeMap<String, String> = map
            .values()
            .filter_map(|adv| adv.parent.as_ref().map(|p| (adv.id.clone(), p.clone())))
            .collect();
        let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (child, parent) in parents {
            if map.contains_key(&parent) {
                children.entry(parent).or_default().push(child);
            }
        }
        for (id, adv) in &mut map {
            adv.children = children.remove(id).unwrap_or_default();
        }

        let result = Arc::new(map);
        guard.effective = Some(result.clone());
        guard.layout = None;
        result
    }

    /// 成就树节点坐标（根 x=0/y=0，后代按层与兄弟序展开）。
    #[must_use]
    pub fn layout_positions(&self) -> Arc<BTreeMap<String, (f32, f32)>> {
        {
            let guard = self.read();
            if let Some(cached) = &guard.layout {
                return cached.clone();
            }
        }
        let advs = self.effective_advancements();
        let mut positions = BTreeMap::new();
        let mut roots: Vec<&str> = advs
            .values()
            .filter(|adv| adv.parent.as_ref().is_none_or(|p| !advs.contains_key(p)))
            .map(|adv| adv.id.as_str())
            .collect();
        roots.sort_unstable();
        for (root_idx, root) in roots.iter().enumerate() {
            let mut stack: Vec<(String, u32, i32)> = vec![((*root).to_string(), 0, root_idx as i32)];
            let mut visited = BTreeSet::new();
            while let Some((id, depth, sibling)) = stack.pop() {
                if !visited.insert(id.clone()) {
                    continue;
                }
                positions.insert(
                    id.clone(),
                    (depth as f32 * 2.0, sibling as f32 - (depth as f32 * 0.25)),
                );
                let Some(adv) = advs.get(&id) else { continue };
                let mut kids = adv.children.clone();
                kids.sort();
                let count = kids.len() as i32;
                for (i, child) in kids.into_iter().enumerate() {
                    stack.push((child, depth + 1, sibling * (count + 1) + i as i32));
                }
            }
        }
        let result = Arc::new(positions);
        let mut guard = self.write();
        guard.layout = Some(result.clone());
        result
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(|e| e.into_inner())
    }
}

fn select_provider_id(
    providers: &[(PluginId, i32, u64, Arc<dyn AdvancementProvider>, Arc<BTreeMap<String, Advancement>>)],
) -> Option<PluginId> {
    let mut best: Option<&(PluginId, i32, u64, Arc<dyn AdvancementProvider>, Arc<BTreeMap<String, Advancement>>)> = None;
    for entry in providers {
        if best.is_none_or(|cur| (entry.1, entry.2) >= (cur.1, cur.2)) {
            best = Some(entry);
        }
    }
    best.map(|(id, _, _, _, _)| id.clone())
}

fn select_provider(
    providers: &[(PluginId, i32, u64, Arc<dyn AdvancementProvider>, Arc<BTreeMap<String, Advancement>>)],
) -> Option<Arc<BTreeMap<String, Advancement>>> {
    let mut best: Option<&(PluginId, i32, u64, Arc<dyn AdvancementProvider>, Arc<BTreeMap<String, Advancement>>)> = None;
    for entry in providers {
        if best.is_none_or(|cur| (entry.1, entry.2) >= (cur.1, cur.2)) {
            best = Some(entry);
        }
    }
    best.map(|(_, _, _, _, map)| map.clone())
}
