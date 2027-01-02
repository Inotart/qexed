//! 每玩家成就状态、criteria 进度、父/子与组解锁、奖励发放与 779 增量包生成。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::codec::{
    AdvancementProgress, PositionedAdvancement, SeenAdvancements, SelectAdvancementsTab,
    UpdateAdvancements,
};
use crate::model::Advancement;
use crate::registration::AdvancementRegistry;
use crate::triggers::{EmptyTagLookup, GameEvent, TagLookup, matches_criterion, normalize_trigger, trigger_support, TriggerSupport};

/// 可由宿主注入的持久化快照（通过 `PluginConfigSave` 或外部存储落地）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerProgressSnapshot {
    /// 成就 ID → (criterion 名 → 完成毫秒时间戳)。
    pub completed: BTreeMap<String, BTreeMap<String, i64>>,
}

/// 进度存储接口；宿主可注入数据库/文件后端，本插件不直接写任意文件。
pub trait AdvancementStore: Send + Sync {
    fn load(&self, player: &str) -> Option<PlayerProgressSnapshot>;
    fn save(&self, player: &str, snapshot: &PlayerProgressSnapshot) -> Result<(), String>;
    fn remove(&self, player: &str) -> Result<(), String> {
        let _ = player;
        Ok(())
    }
}

/// 默认内存存储。
#[derive(Debug, Clone, Default)]
pub struct MemoryAdvancementStore {
    data: Arc<RwLock<BTreeMap<String, PlayerProgressSnapshot>>>,
}

impl MemoryAdvancementStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn snapshot_map(&self) -> BTreeMap<String, PlayerProgressSnapshot> {
        self.data.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl AdvancementStore for MemoryAdvancementStore {
    fn load(&self, player: &str) -> Option<PlayerProgressSnapshot> {
        self.data.read().unwrap_or_else(|e| e.into_inner()).get(player).cloned()
    }

    fn save(&self, player: &str, snapshot: &PlayerProgressSnapshot) -> Result<(), String> {
        self.data.write().unwrap_or_else(|e| e.into_inner())
            .insert(player.to_string(), snapshot.clone());
        Ok(())
    }

    fn remove(&self, player: &str) -> Result<(), String> {
        self.data.write().unwrap_or_else(|e| e.into_inner()).remove(player);
        Ok(())
    }
}

/// 奖励发放请求（由宿主实际执行经验/配方/战利品/函数）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardGrant {
    pub player: String,
    pub advancement: String,
    pub experience: u32,
    pub recipes: Vec<String>,
    pub loot: Vec<String>,
    pub function: Option<String>,
}

/// 一次触发产生的客户端增量包与奖励。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdvancementOutcome {
    pub packets: Vec<UpdateAdvancements>,
    pub rewards: Vec<RewardGrant>,
    pub unlocked: Vec<String>,
}

impl AdvancementOutcome {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packets.is_empty() && self.rewards.is_empty() && self.unlocked.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
struct PlayerAdvancements {
    completed: BTreeMap<String, BTreeMap<String, i64>>,
    unlocked: BTreeSet<String>,
    rewarded: BTreeSet<String>,
}

/// 成就引擎：持有注册表、玩家进度与可选持久化后端。
#[derive(Clone)]
pub struct AdvancementEngine {
    registry: AdvancementRegistry,
    store: Arc<dyn AdvancementStore>,
    tags: Arc<dyn TagLookup>,
    players: Arc<RwLock<BTreeMap<String, PlayerAdvancements>>>,
}

impl std::fmt::Debug for AdvancementEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdvancementEngine")
            .field("advancement_count", &self.registry.len())
            .finish_non_exhaustive()
    }
}

impl AdvancementEngine {
    #[must_use]
    pub fn new(registry: AdvancementRegistry) -> Self {
        Self {
            registry,
            store: Arc::new(MemoryAdvancementStore::new()),
            tags: Arc::new(EmptyTagLookup),
            players: Arc::new(RwLock::new(BTreeMap::new())),
        }
    }

    #[must_use]
    pub fn with_store(mut self, store: Arc<dyn AdvancementStore>) -> Self {
        self.store = store;
        self
    }

    #[must_use]
    pub fn with_tag_lookup(mut self, tags: Arc<dyn TagLookup>) -> Self {
        self.tags = tags;
        self
    }

    /// 从注入的 [`AdvancementStore`] 恢复玩家快照。
    pub fn load_player(&self, player: &str) {
        let Some(snapshot) = self.store.load(player) else { return };
        let mut state = PlayerAdvancements::default();
        let advs = self.registry.effective_advancements();
        for (adv_id, criteria) in &snapshot.completed {
            let Some(adv) = advs.get(adv_id) else { continue };
            let completed = criteria
                .iter()
                .filter(|(name, _)| adv.criteria.contains_key(*name))
                .map(|(name, millis)| (name.clone(), *millis))
                .collect();
            let satisfied = adv.is_satisfied_by(&criteria.keys().map(String::as_str).collect());
            state.completed.insert(adv_id.clone(), completed);
            if satisfied {
                state.unlocked.insert(adv_id.clone());
                state.rewarded.insert(adv_id.clone());
            }
        }
        self.players.write().unwrap_or_else(|e| e.into_inner())
            .insert(player.to_string(), state);
    }

    /// 持久化单名玩家进度。
    pub fn save_player(&self, player: &str) -> Result<(), String> {
        let guard = self.players.read().unwrap_or_else(|e| e.into_inner());
        let state = guard.get(player);
        let snapshot = state.map_or_else(PlayerProgressSnapshot::default, |s| PlayerProgressSnapshot {
            completed: s.completed.clone(),
        });
        self.store.save(player, &snapshot)
    }

    /// 移除玩家内存与存储记录。
    pub fn remove_player(&self, player: &str) -> Result<(), String> {
        self.players.write().unwrap_or_else(|e| e.into_inner()).remove(player);
        self.store.remove(player)
    }

    /// 查询玩家快照。
    #[must_use]
    pub fn snapshot(&self, player: &str) -> PlayerProgressSnapshot {
        let guard = self.players.read().unwrap_or_else(|e| e.into_inner());
        guard.get(player).map_or_else(PlayerProgressSnapshot::default, |s| {
            PlayerProgressSnapshot { completed: s.completed.clone() }
        })
    }

    /// 查询成就是否已解锁。
    #[must_use]
    pub fn is_unlocked(&self, player: &str, advancement_id: &str) -> bool {
        self.players.read().unwrap_or_else(|e| e.into_inner())
            .get(player)
            .is_some_and(|s| s.unlocked.contains(advancement_id))
    }

    /// 查询已解锁总数。
    #[must_use]
    pub fn unlocked_count(&self, player: &str) -> usize {
        self.players.read().unwrap_or_else(|e| e.into_inner())
            .get(player)
            .map_or(0, |s| s.unlocked.len())
    }

    /// 生成全量重置包（登录/重载/新 provider 生效时）。
    #[must_use]
    pub fn full_update(&self, player: &str) -> UpdateAdvancements {
        let advs = self.registry.effective_advancements();
        let positions = self.registry.layout_positions();
        let guard = self.players.read().unwrap_or_else(|e| e.into_inner());
        let state = guard.get(player);
        let mut added = Vec::with_capacity(advs.len());
        let mut progress = BTreeMap::new();
        for (id, adv) in advs.iter() {
            let (x, y) = positions.get(id).copied().unwrap_or((0.0, 0.0));
            if let Ok(pos) = PositionedAdvancement::from_advancement(adv, x, y) {
                added.push(pos);
            }
            let criteria = state
                .and_then(|s| s.completed.get(id))
                .map(|done| {
                    adv.criteria
                        .keys()
                        .map(|name| (name.clone(), done.get(name).copied()))
                        .collect()
                })
                .unwrap_or_else(|| adv.criteria.keys().map(|name| (name.clone(), None)).collect());
            progress.insert(id.clone(), AdvancementProgress { criteria });
        }
        UpdateAdvancements { reset: true, added, removed: Vec::new(), progress, show_advancements: true }
    }

    /// 处理宿主事件，求值所有核心触发器并发放增量包/奖励。
    pub fn handle_event(&self, player: &str, event: &GameEvent, now_millis: i64) -> AdvancementOutcome {
        let advs = self.registry.effective_advancements();
        let mut outcome = AdvancementOutcome::default();
        let matching: Vec<(String, String)> = advs
            .values()
            .flat_map(|adv| {
                adv.criteria.iter().filter(|(_, criterion)| {
                    trigger_support(&criterion.trigger) == TriggerSupport::Evaluated
                        && matches_criterion(
                            &criterion.trigger,
                            criterion.conditions.as_ref(),
                            event,
                            self.tags.as_ref(),
                        )
                }).map(|(name, _)| (adv.id.clone(), name.clone()))
            })
            .collect();
        for (adv_id, criterion) in matching {
            self.grant_criterion_inner(player, &adv_id, &criterion, now_millis, &advs, &mut outcome);
        }
        self.persist_silent(player);
        outcome
    }

    /// `DataOnly` / 插件自定义触发器直投：授予所有 trigger 匹配的 criterion。
    pub fn trigger(&self, player: &str, trigger: &str, now_millis: i64) -> AdvancementOutcome {
        let canonical = normalize_trigger(trigger);
        let advs = self.registry.effective_advancements();
        let mut outcome = AdvancementOutcome::default();
        let matching: Vec<(String, String)> = advs
            .values()
            .flat_map(|adv| {
                adv.criteria.iter()
                    .filter(|(_, criterion)| normalize_trigger(&criterion.trigger) == canonical)
                    .map(|(name, _)| (adv.id.clone(), name.clone()))
            })
            .collect();
        for (adv_id, criterion) in matching {
            self.grant_criterion_inner(player, &adv_id, &criterion, now_millis, &advs, &mut outcome);
        }
        self.persist_silent(player);
        outcome
    }

    /// 直接授予指定成就的指定 criterion（宿主 `DataOnly` 输入接口）。
    pub fn grant_criterion(
        &self,
        player: &str,
        advancement_id: &str,
        criterion: &str,
        now_millis: i64,
    ) -> AdvancementOutcome {
        let advs = self.registry.effective_advancements();
        let mut outcome = AdvancementOutcome::default();
        if advs.contains_key(advancement_id) {
            self.grant_criterion_inner(player, advancement_id, criterion, now_millis, &advs, &mut outcome);
            self.persist_silent(player);
        }
        outcome
    }

    /// 撤销全部进度并发送重置包。
    pub fn revoke_all(&self, player: &str) -> UpdateAdvancements {
        self.players.write().unwrap_or_else(|e| e.into_inner()).remove(player);
        let _ = self.store.remove(player);
        self.full_update(player)
    }

    /// 处理客户端 `ServerboundSeenAdvancementsPacket`（打开标签时回显 `SelectAdvancementsTab`）。
    #[must_use]
    pub fn handle_seen_advancements(&self, packet: &SeenAdvancements) -> Option<SelectAdvancementsTab> {
        match packet {
            SeenAdvancements::OpenedTab(tab) => Some(SelectAdvancementsTab::Tab(tab.clone())),
            SeenAdvancements::ClosedScreen => None,
        }
    }

    fn persist_silent(&self, player: &str) {
        if let Err(err) = self.save_player(player) {
            log::warn!(target: "qexed_advancement", "failed to persist advancements for `{player}`: {err}");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn grant_criterion_inner(
        &self,
        player: &str,
        adv_id: &str,
        criterion: &str,
        now_millis: i64,
        advs: &BTreeMap<String, Advancement>,
        outcome: &mut AdvancementOutcome,
    ) {
        let Some(adv) = advs.get(adv_id) else { return };
        if !adv.criteria.contains_key(criterion) {
            return;
        }
        {
            let mut guard = self.players.write().unwrap_or_else(|e| e.into_inner());
            let state = guard.entry(player.to_string()).or_default();
            let entry = state.completed.entry(adv_id.to_string()).or_default();
            if entry.contains_key(criterion) {
                return;
            }
            entry.insert(criterion.to_string(), now_millis);
        }
        outcome.packets.push(UpdateAdvancements::progress(adv_id, criterion, Some(now_millis)));
        self.try_unlock(player, adv_id, now_millis, advs, outcome);
    }

    fn try_unlock(
        &self,
        player: &str,
        adv_id: &str,
        now_millis: i64,
        advs: &BTreeMap<String, Advancement>,
        outcome: &mut AdvancementOutcome,
    ) {
        let Some(adv) = advs.get(adv_id) else { return };
        let (already_unlocked, satisfied, parent_ok) = {
            let guard = self.players.read().unwrap_or_else(|e| e.into_inner());
            let Some(state) = guard.get(player) else { return };
            if state.unlocked.contains(adv_id) {
                (true, false, false)
            } else {
                let completed = state.completed.get(adv_id);
                let satisfied = completed.is_some_and(|done| {
                    adv.is_satisfied_by(&done.keys().map(String::as_str).collect())
                });
                let parent_ok = adv.parent.as_ref().is_none_or(|p| state.unlocked.contains(p));
                (false, satisfied, parent_ok)
            }
        };
        if already_unlocked || !satisfied || !parent_ok {
            return;
        }
        self.mark_unlocked(player, adv_id, now_millis, advs, outcome);
    }

    fn mark_unlocked(
        &self,
        player: &str,
        adv_id: &str,
        now_millis: i64,
        advs: &BTreeMap<String, Advancement>,
        outcome: &mut AdvancementOutcome,
    ) {
        let Some(adv) = advs.get(adv_id) else { return };
        {
            let mut guard = self.players.write().unwrap_or_else(|e| e.into_inner());
            let state = guard.entry(player.to_string()).or_default();
            if !state.unlocked.insert(adv_id.to_string()) {
                return;
            }
            if state.rewarded.insert(adv_id.to_string()) && !adv.rewards.is_empty() {
                outcome.rewards.push(RewardGrant {
                    player: player.to_string(),
                    advancement: adv_id.to_string(),
                    experience: adv.rewards.experience,
                    recipes: adv.rewards.recipes.clone(),
                    loot: adv.rewards.loot.clone(),
                    function: adv.rewards.function.clone(),
                });
            }
        }
        outcome.unlocked.push(adv_id.to_string());

        // 父解锁后检查子成就是否已满足需求。
        for child in &adv.children {
            if advs.contains_key(child) {
                self.try_unlock(player, child, now_millis, advs, outcome);
            }
        }
        // 组解锁：声明了相同 group 名的成就整组发放（group 名单侧声明也生效）。
        for group in &adv.groups {
            for (other_id, other) in advs {
                if other_id != adv_id && other.groups.contains(group) {
                    self.grant_group_member(player, other_id, now_millis, advs, outcome);
                }
            }
        }
    }

    fn grant_group_member(
        &self,
        player: &str,
        member: &str,
        now_millis: i64,
        advs: &BTreeMap<String, Advancement>,
        outcome: &mut AdvancementOutcome,
    ) {
        let Some(adv) = advs.get(member) else { return };
        let mut granted = Vec::new();
        {
            let mut guard = self.players.write().unwrap_or_else(|e| e.into_inner());
            let state = guard.entry(player.to_string()).or_default();
            if state.unlocked.contains(member) {
                return;
            }
            let entry = state.completed.entry(member.to_string()).or_default();
            for name in adv.criteria.keys() {
                if entry.insert(name.clone(), now_millis).is_none() {
                    granted.push((name.clone(), now_millis));
                }
            }
            state.unlocked.insert(member.to_string());
        }
        for (criterion, millis) in granted {
            outcome.packets.push(UpdateAdvancements::progress(member, criterion, Some(millis)));
        }
        outcome.unlocked.push(member.to_string());
        let mut rewards = Vec::new();
        {
            let mut guard = self.players.write().unwrap_or_else(|e| e.into_inner());
            let state = guard.entry(player.to_string()).or_default();
            if state.rewarded.insert(member.to_string()) && !adv.rewards.is_empty() {
                rewards.push(RewardGrant {
                    player: player.to_string(),
                    advancement: member.to_string(),
                    experience: adv.rewards.experience,
                    recipes: adv.rewards.recipes.clone(),
                    loot: adv.rewards.loot.clone(),
                    function: adv.rewards.function.clone(),
                });
            }
        }
        outcome.rewards.extend(rewards);
        for child in &adv.children {
            if advs.contains_key(child) {
                self.try_unlock(player, child, now_millis, advs, outcome);
            }
        }
    }
}
