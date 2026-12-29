//! 附魔与药水效果（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 给玩家当前选中物品附加附魔；返回是否成功（物品不适用/附魔未知时返回 false）。
    pub fn enchant_selected(&self, uuid: &Uuid, raw: &str, level: i32) -> bool {
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = players.get_mut(uuid) else {
            return false;
        };
        let slot = session.inventory.selected_index();
        let mut stack = session.inventory.get(slot);
        if !enchantment::apply_enchantment(&mut stack, raw, level) {
            return false;
        }
        session.inventory.set(slot, stack);
        true
    }

    /// 玩家当前活跃状态效果快照。
    pub fn effect_snapshot(&self, uuid: &Uuid) -> Vec<effects::ActiveEffect> {
        self.player_effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|set| set.all().to_vec())
            .unwrap_or_default()
    }

    /// 应用药水效果（含瞬间治疗/伤害），返回需要下发给玩家的包；未知效果返回空帧。
    pub fn apply_effect(
        &self,
        uuid: &Uuid,
        effect_id: u32,
        amplifier: i32,
        duration_ticks: i32,
    ) -> ReplyFrames {
        if effects::effect_name(effect_id).is_none() || duration_ticks <= 0 {
            return Vec::new();
        }
        let mut out = ReplyFrames::new();
        if effect_id == 5 || effect_id == 6 {
            let delta = ((amplifier.max(0) + 1) * 4) as f32;
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if session.survival.dead {
                return Vec::new();
            }
            if effect_id == 5 {
                session.survival.health = (session.survival.health + delta).min(session.survival.max_health);
            } else {
                session.survival.damage(delta);
            }
            let (sync, _) = self.prepare_survival_sync(uuid, session);
            out.extend(sync);
            return out;
        }
        {
            let mut map = self.player_effects.lock().unwrap_or_else(|e| e.into_inner());
            let Some(applied) = map
                .entry(*uuid)
                .or_default()
                .apply(effect_id, amplifier, duration_ticks)
            else {
                return Vec::new();
            };
            out.push((
                PACKET_UPDATE_MOB_EFFECT,
                update_mob_effect_payload(
                    1,
                    applied.effect_id,
                    applied.amplifier,
                    applied.remaining_ticks,
                    0x06,
                ),
            ));
        }
        // 力量/虚弱影响玩家攻击伤害属性。
        if matches!(effect_id, 4 | 17) {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid) {
                let strength = self
                    .effect_snapshot(uuid)
                    .into_iter()
                    .find(|effect| effect.effect_id == 4)
                    .map(|effect| 0.5 * (effect.amplifier + 1) as f32)
                    .unwrap_or(0.0);
                let weakness = self
                    .effect_snapshot(uuid)
                    .into_iter()
                    .find(|effect| effect.effect_id == 17)
                    .map(|effect| 0.5 * (effect.amplifier + 1) as f32)
                    .unwrap_or(0.0);
                session.attack_damage = (1.0 + strength - weakness).max(0.5);
            }
        }
        out
    }

    /// 清除玩家全部状态效果并返回移除帧。
    pub fn clear_effects(&self, uuid: &Uuid) -> ReplyFrames {
        let ids = self
            .player_effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(uuid)
            .map(|set| set.clear())
            .unwrap_or_default();
        if ids.is_empty() {
            return Vec::new();
        }
        let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = players.get_mut(uuid) {
            session.attack_damage = 1.0;
        }
        ids.into_iter()
            .map(|id| (PACKET_REMOVE_MOB_EFFECT, remove_mob_effect_payload(1, id)))
            .collect()
    }

    /// 每 tick 递减状态效果持续时间，处理周期作用（再生/中毒/凋零/饥饿）并同步血量。
    pub fn tick_effects_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        let _ = tick;
        let (expired, periodic) = {
            let mut map = self.player_effects.lock().unwrap_or_else(|e| e.into_inner());
            let Some(set) = map.get_mut(uuid) else {
                return Vec::new();
            };
            let expired = set.tick();
            let periodic: Vec<effects::ActiveEffect> = set
                .all()
                .iter()
                .copied()
                .filter(|effect| effects::EffectSet::periodic_interval(effect.effect_id, effect.amplifier).is_some())
                .collect();
            (expired, periodic)
        };
        let mut out: ReplyFrames = expired
            .into_iter()
            .map(|id| (PACKET_REMOVE_MOB_EFFECT, remove_mob_effect_payload(1, id)))
            .collect();
        for effect in &periodic {
            if let Some(interval) =
                effects::EffectSet::periodic_interval(effect.effect_id, effect.amplifier)
                && !tick.is_multiple_of(interval as u64)
            {
                continue;
            }
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                continue;
            };
            if session.survival.dead {
                continue;
            }
            match effect.effect_id {
                9 => {
                    session.survival.health =
                        (session.survival.health + 1.0).min(session.survival.max_health);
                }
                18 | 19 => {
                    session.survival.health = (session.survival.health - 1.0).max(0.5);
                }
                16 => {
                    if session.survival.saturation > 0.0 {
                        session.survival.saturation = (session.survival.saturation - 1.0).max(0.0);
                    } else if session.survival.food > 0 {
                        session.survival.food -= 1;
                    }
                }
                _ => {}
            }
        }
        if !periodic.is_empty() {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(session) = players.get_mut(uuid) {
                let (sync, _) = self.prepare_survival_sync(uuid, session);
                out.extend(sync);
            }
        }
        out
    }

}
