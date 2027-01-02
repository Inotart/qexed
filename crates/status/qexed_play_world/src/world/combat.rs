//! 可见性、攻击/交互、聊天/重生/游戏模式（`PlayWorld` 分片实现，零行为变更）。
//!
// 暴露给主会话在 session.rs / interact.rs / menu_clicks_a.rs 接线的盾牌与蛋糕/蜡烛 API，
// 在接线落地前以 `allow(dead_code)` 避免未使用告警。
#![allow(dead_code)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Mutex;

use super::*;
use paintings::HangingEntityStore;
use crate::codec::{
    read_item_stack_with_components, read_set_creative_mode_slot_payload,
    write_item_stack_with_components, write_string, write_varint,
};
use crate::entity_sounds::{
    PlayerAttackSound, mob_death_sound_frame, mob_hurt_sound_frame, player_attack_sound_frame,
    player_hurt_sound,
};
use crate::sound::{SOURCE_BLOCK, SOURCE_PLAYER, sound_frame};

thread_local! {
    /// PvP 攻击者路径把死亡聊天交给全局聊天批次，避免受害者从 `sync` 与全服广播各收一份。
    /// 仅作用于 `handle_attack_for` 内的 `resolve_player_hit` 调用，其他伤害来源语义不变。
    static PVP_DEATH_CHAT_BATCHED: Cell<bool> = const { Cell::new(false) };
}

struct PvpChatBatchGuard;

impl PvpChatBatchGuard {
    fn enter() -> Self {
        PVP_DEATH_CHAT_BATCHED.with(|flag| flag.set(true));
        Self
    }
}

impl Drop for PvpChatBatchGuard {
    fn drop(&mut self) {
        PVP_DEATH_CHAT_BATCHED.with(|flag| flag.set(false));
    }
}

/// 26.4.1 `EntityEvent` 常量（`net.minecraft.world.entity.EntityEvent`）。
pub const ENTITY_EVENT_DEATH: u8 = 3;
pub const ENTITY_EVENT_START_ATTACKING: u8 = 4;
pub const ENTITY_EVENT_STOP_ATTACKING: u8 = 5;
pub const ENTITY_EVENT_USE_ITEM_COMPLETE: u8 = 9;
/// `LivingEntity.tickDeath` 在 `deathTime >= 20` 时 `broadcastEntityEvent(this, (byte)60)`（POOF 粒子）后移除。
pub const ENTITY_EVENT_POOF: u8 = 60;
/// 26.4.1 `LivingEntity.tickDeath` 字节码：`deathTime` 累计到 20 tick 时移除实体。
pub const NATURAL_MOB_DEATH_TICKS: u32 = 20;
/// 26.4.1 `SoundEvents.PLAYER_DEATH`。
pub const SOUND_PLAYER_DEATH: &str = crate::entity_sounds::SOUND_PLAYER_DEATH;

/// 生物受伤/死亡音效的确定性随机音高种子（`getVoicePitch` 0.8..1.2）。
fn mob_sound_seed(mob: &spawning::NaturalMob, tick: u64) -> i64 {
    (mob.entity_id as i64)
        .wrapping_mul(0x09E3_779B_97F4_A7C1)
        .wrapping_add(tick as i64)
}

/// 自然生物受伤瞬间的原版音效帧：`getHurtSound()`（`makeSound` → volume/pitch）。
pub(super) fn natural_mob_hurt_sound_frames(
    mob: &spawning::NaturalMob,
    tick: u64,
) -> ReplyFrames {
    vec![mob_hurt_sound_frame(
        mob.entity_type,
        (mob.x, mob.y, mob.z),
        mob_sound_seed(mob, tick),
    )]
}

/// 自然生物死亡瞬间的原版客户端帧：`entity_event(id, 3)`（客户端播放死亡动画）+
/// `getDeathSound()` 音效帧（与服务端 `LivingEntity.hurtServer` 的 `makeSound(getDeathSound())` 对齐）。
pub(super) fn natural_mob_death_frames(
    mob: &spawning::NaturalMob,
    tick: u64,
) -> ReplyFrames {
    vec![
        (
            PACKET_ENTITY_EVENT,
            entity_event_payload(mob.entity_id, ENTITY_EVENT_DEATH),
        ),
        mob_death_sound_frame(
            mob.entity_type,
            (mob.x, mob.y, mob.z),
            mob_sound_seed(mob, tick),
        ),
    ]
}

/// 779 `minecraft:damage_event`（id 26）与 `minecraft:cooldown`（id 23）。
pub const PACKET_DAMAGE_EVENT: &str = "minecraft:damage_event";
pub const PACKET_COOLDOWN: &str = "minecraft:cooldown";

/// 26.4.1 原版 `DamageType` 注册表 ID（按 `data/minecraft/damage_type/*.json` 顺序）。
pub const DAMAGE_TYPE_ARROW: i32 = 0;
pub const DAMAGE_TYPE_EXPLOSION: i32 = 9;
pub const DAMAGE_TYPE_GENERIC: i32 = 18;
/// 26.4.1 `data/minecraft/damage_type/in_wall.json`（`message_id=inWall`，按注册名字典序 ID=22）。
pub const DAMAGE_TYPE_IN_WALL: i32 = 22;
pub const DAMAGE_TYPE_MOB_ATTACK: i32 = 28;
pub const DAMAGE_TYPE_MOB_PROJECTILE: i32 = 30;
/// 26.4.1 `DamageTypes.ON_FIRE`（阳光灼烧/着火持续伤害，id 31）。
pub const DAMAGE_TYPE_ON_FIRE: i32 = 31;
pub const DAMAGE_TYPE_PLAYER_ATTACK: i32 = 34;
pub const DAMAGE_TYPE_PLAYER_EXPLOSION: i32 = 35;

/// 原版 `BlocksAttacks`（`Items.lambda$static$272`）：
/// `blockDelaySeconds = 0.25` → 5 tick 后生效；斧 `Weapon.disableBlockingForSeconds = 5.0` → 100 tick。
/// `DamageReduction(horizontalBlockingAngle=90, base=0, factor=1)` → 正面半圆非穿透攻击全额免伤；
/// `ItemDamageFunction(threshold=3.0, base=1.0, factor=1.0)`，Wiki 记作 ≥3 HP 时损失 ceil(强度)。
pub const SHIELD_ACTIVATION_TICKS: u64 = 5;
pub const SHIELD_AXE_DISABLE_TICKS: u64 = 100;
pub const SHIELD_MAX_DAMAGE: i32 = 336;
pub const SHIELD_MIN_DAMAGE_THRESHOLD: f32 = 3.0;
pub const SHIELD_BLOCK_SOUND: &str = "minecraft:item.shield.block";
pub const SHIELD_BREAK_SOUND: &str = "minecraft:item.shield.break";
pub const SHIELD_COOLDOWN_GROUP: &str = "minecraft:shield";
pub const OFFHAND_MENU_SLOT: i16 = 45;

/// 蛋糕每口 +2 饥饿 / +0.4 饱和，7 口（bites=0..6，最后一口移除方块）。
pub const CAKE_MAX_BITES: u32 = 6;
pub const CAKE_HUNGER_PER_SLICE: i32 = 2;
pub const CAKE_SATURATION_PER_SLICE: f32 = 0.4;
pub const SOUND_CAKE_ADD_CANDLE: &str = "minecraft:block.cake.add_candle";
pub const SOUND_CANDLE_EXTINGUISH: &str = "minecraft:block.candle.extinguish";
pub const SOUND_FLINT_AND_STEEL_USE: &str = "minecraft:item.flintandsteel.use";

impl PlayWorld {
    /// 隐藏/显示其他玩家：隐藏时移除其 PlayerInfo，显示时重新 ADD_LOAD。
    pub(super) fn set_players_visible(&self, uuid: &Uuid, visible: bool) -> ReplyFrames {
        {
            let mut hidden = self
                .hidden_players
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if visible {
                hidden.remove(uuid);
            } else {
                hidden.insert(*uuid);
            }
        }
        let online: Vec<(Uuid, [u8; 16], String, Vec<qexed_packet::net_types::ProfileProperty>)> =
            self.players.fold_shards(Vec::new(), |mut out, players| {
                out.extend(players.iter().filter(|(u, _)| **u != *uuid).map(|(u, session)| {
                    let mut bytes = [0u8; 16];
                    bytes.copy_from_slice(u.as_bytes());
                    (*u, bytes, session.username.clone(), session.profile_properties.clone())
                }));
                out
            });
        if visible {
            online
                .into_iter()
                .map(|(_, bytes, name, properties)| {
                    (
                        PACKET_PLAYER_INFO_UPDATE,
                        player_info_update_payload(&bytes, &name, &properties, 0),
                    )
                })
                .collect()
        } else {
            let uuids: Vec<[u8; 16]> = online.into_iter().map(|(_, bytes, _, _)| bytes).collect();
            if uuids.is_empty() {
                Vec::new()
            } else {
                vec![(
                    PACKET_PLAYER_INFO_REMOVE,
                    player_info_remove_payload(&uuids),
                )]
            }
        }
    }

    /// 按原版 `Player.attack` / `canCriticalAttack` / `isSweepAttack` / `attackVisualEffects`
    /// 近似选择玩家攻击音效：
    /// - 满蓄力（本服未跟踪攻击冷却，按原版满蓄力处理）；
    /// - 下落中且非地面（`on_ground == Some(false)` 且 `fall_start_y > y`）→ CRIT；
    /// - 主手剑且站在地面 → SWEEP；
    /// - 其余满蓄力命中 → STRONG。
    fn player_attack_sound_for(&self, uuid: &Uuid) -> PlayerAttackSound {
        let (position, fall_start_y, selected_name) = {
            let players = self.players.lock_shard(uuid);
            match players.get(uuid) {
                Some(session) => (
                    session.position,
                    session.survival.fall_start_y,
                    self.registry
                        .item(session.inventory.selected_stack().item)
                        .map(|info| info.name),
                ),
                None => ((0.0, 0.0, 0.0), None, None),
            }
        };
        let on_ground = self
            .on_ground
            .lock()
            .ok()
            .and_then(|ground| ground.get(uuid).copied());
        let crit =
            on_ground == Some(false) && fall_start_y.is_some_and(|start| position.1 < start);
        if crit {
            return PlayerAttackSound::Crit;
        }
        let sword = selected_name.is_some_and(|name| name.ends_with("_sword"));
        if sword && on_ground == Some(true) {
            PlayerAttackSound::Sweep
        } else {
            PlayerAttackSound::Strong
        }
    }

    /// `ServerboundAttackPacket`：entityId VarInt。
    /// 先派发完整 `PlayerAttack`（对齐 v4 战斗/插件事件链），再保留 r1 小游戏棋子的
    /// `NpcInteract(action="attack")` 行为，合并两路帧。
    pub(super) fn handle_attack_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(entity_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        // 26.4.1 挂墙装饰实体（画 / 展示框 / 发光展示框）先于玩家、生物与 NPC 判定。
        if let Some(frames) = self.handle_hanging_attack_for(uuid, entity_id) {
            return frames;
        }
        let mut frames = Vec::new();
        // 玩家 vs 玩家：校验 /gamerule pvp、按武器计算伤害并同步目标血量/死亡。
        let target_uuid = {
            let ids = self.player_entity_ids.lock().unwrap_or_else(|e| e.into_inner());
            ids.iter()
                .find(|(id, entity)| **id != *uuid && **entity == entity_id)
                .map(|(id, _)| *id)
        };
        if let Some(target_uuid) = target_uuid {
            let (pvp, attack, attacker_dead, attacker_pos, attacker_entity_id, weapon_axe) = {
                let players = self.players.lock_shard(uuid);
                let pvp = self.rules_snapshot_fast().pvp;
                let session = players.get(uuid);
                let attack = session
                    .map(|session| {
                        durability::attack_damage(&session.inventory.selected_stack(), self.registry)
                            + self.attack_damage_bonus(uuid)
                    })
                    .unwrap_or(1.0);
                let weapon_axe = session.is_some_and(|session| {
                    let stack = session.inventory.selected_stack();
                    self.registry
                        .item(stack.item)
                        .is_some_and(|info| info.name.split('_').next_back() == Some("axe"))
                });
                let attacker_pos = session.map(|session| session.position);
                (
                    pvp,
                    attack,
                    session.is_some_and(|s| s.survival.dead),
                    attacker_pos,
                    self.player_entity_id(uuid),
                    weapon_axe,
                )
            };
            if pvp && !attacker_dead {
                let damage = attack * self.incoming_damage_multiplier(&target_uuid);
                let tick = self.world_tick.load(Ordering::Relaxed);
                let attack_frame = (damage > 0.0).then(|| {
                    player_attack_sound_frame(
                        self.player_attack_sound_for(uuid),
                        attacker_pos.unwrap_or((0.0, 0.0, 0.0)),
                        tick as i64,
                    )
                });
                let (actor_frames, broadcast_frames, death_event) = {
                    let _guard = PvpChatBatchGuard::enter();
                    self.resolve_player_hit(
                        uuid,
                        &target_uuid,
                        damage,
                        attacker_pos,
                        DAMAGE_TYPE_PLAYER_ATTACK,
                        attacker_entity_id,
                        attacker_entity_id,
                        weapon_axe,
                        tick,
                    )
                };
                frames.extend(actor_frames);
                if let Some(frame) = &attack_frame {
                    frames.push(frame.clone());
                }
                // 方案 4：全服死亡聊天消息保持原版全服可见；聊天帧由每 tick 全局批次
                // 统一投递（每名在线玩家含死者/击杀者恰好 1 条），不再重复附加到击杀者帧或
                // 再次 `broadcast_except` 给已收到 sync 的受害者。其余广播帧（如小服 damage_event）
                // 只按受害者所在维度与 64 格追踪范围裁剪，禁止把死亡画面/game_mode/光标帧
                // 越界扇出给全服在线玩家。
                let mut chat_frames = ReplyFrames::new();
                let mut near_frames = ReplyFrames::new();
                for frame in &broadcast_frames {
                    if frame.0 == PACKET_SYSTEM_CHAT {
                        chat_frames.push(frame.clone());
                    } else {
                        near_frames.push(frame.clone());
                    }
                }
                self.broadcasts.enqueue_global_chat(&chat_frames);
                frames.extend(near_frames.iter().cloned());
                let victim_pos = self
                    .players
                    .lock_shard(&target_uuid)
                    .get(&target_uuid)
                    .map(|session| {
                        (
                            session.dimension.clone(),
                            session.position.0,
                            session.position.2,
                        )
                    });
                if let Some((victim_dim, victim_x, victim_z)) = victim_pos {
                    if !near_frames.is_empty() {
                        // 受害者已通过 sync 收到受伤/死亡/伤害事件帧；其余追踪玩家按 64 格广播，
                        // 避免同一 clientbound damage_event / sound / entity_event 重复投递。
                        self.broadcast_near_position_excluding(
                            uuid,
                            &target_uuid,
                            &victim_dim,
                            victim_x,
                            victim_z,
                            &near_frames,
                        );
                    }
                    if let Some(frame) = &attack_frame {
                        self.broadcast_near_position(
                            uuid,
                            &victim_dim,
                            victim_x,
                            victim_z,
                            std::slice::from_ref(frame),
                        );
                    }
                }
                self.apply_death_event(&target_uuid, death_event, &mut frames);
            }
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid)
                && durability::wear_selected_tool(self.registry, session)
            {
                frames.push((
                    PACKET_CONTAINER_SET_CONTENT,
                    container_set_content_payload(&session.inventory.slots),
                ));
            }
            return frames;
        }
        if external_bridge::has_sink() {
            let record = {
                let entities = self
                    .entities
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                entities
                    .values()
                    .find(|record| record.entity_id == entity_id)
                    .cloned()
            };
            if let Some(record) = record {
                let player = self.external_player(uuid);
                let (weapon_item, weapon_count) = {
                    let players = self.players.lock_shard(uuid);
                    players
                        .get(uuid)
                        .map(|session| {
                            let stack = session.inventory.selected_stack();
                            let name = self
                                .registry
                                .item(stack.item)
                                .map(|info| info.name.to_string())
                                .unwrap_or_else(|| "minecraft:air".to_string());
                            (name, stack.count)
                        })
                        .unwrap_or_else(|| ("minecraft:air".to_string(), 0))
                };
                if let Some(player) = player {
                    let actions = external_bridge::dispatch(ExternalEvent::PlayerAttack {
                        player,
                        target: record.entity_type,
                        target_entity_id: entity_id,
                        target_uuid: record.uuid,
                        target_player: None,
                        weapon_item,
                        weapon_count,
                        damage: 1.0,
                        knockback: 0.0,
                        fire_ticks: 0,
                    });
                    frames.extend(self.apply_external_actions(uuid, actions));
                }
            }
        }
        // 自然生成生物：计算武器伤害、同步血量或击杀并掉落战利品与经验。
        let dimension = self.dimension_of(uuid);
        let mob = dimension
            .as_deref()
            .and_then(|dim| self.natural_mobs.get(dim, entity_id));
        if let Some(mob) = mob {
            // 已进入死亡动画（deathTime > 0 或已标记死亡）的尸体不可再被攻击。
            if self.natural_mobs.is_dead(&mob.dimension, entity_id) {
                return ReplyFrames::new();
            }
            let attack = {
                let players = self.players.lock_shard(uuid);
                players
                    .get(uuid)
                    .map(|session| {
                        durability::attack_damage(&session.inventory.selected_stack(), self.registry)
                            + self.attack_damage_bonus(uuid)
                    })
                    .unwrap_or(1.0)
            };
            let mut out = ReplyFrames::new();
            if attack > 0.0 {
                let tick = self.world_tick.load(Ordering::Relaxed);
                // 原版 ClientboundDamageEventPacket(id 26)：客户端生物受击红闪 + 受伤音效。
                let attacker_entity_id = self.player_entity_id(uuid);
                let attacker_pos = self
                    .players
                    .lock_shard(uuid)
                    .get(uuid)
                    .map(|session| session.position);
                let attack_frame = player_attack_sound_frame(
                    self.player_attack_sound_for(uuid),
                    attacker_pos.unwrap_or((mob.x, mob.y, mob.z)),
                    tick as i64,
                );
                out.push(attack_frame.clone());
                self.broadcast_except_in(uuid, Some(&mob.dimension), &[attack_frame]);
                let damage_event = (
                    PACKET_DAMAGE_EVENT,
                    damage_event_payload(
                        entity_id,
                        DAMAGE_TYPE_PLAYER_ATTACK,
                        attacker_entity_id,
                        attacker_entity_id,
                        attacker_pos,
                    ),
                );
                out.push(damage_event.clone());
                self.broadcast_except_in(uuid, Some(&mob.dimension), &[damage_event]);
                let remaining = (mob.health - attack).max(0.0);
                if remaining <= 0.0 {
                    if self.natural_mobs.mark_dead(&mob.dimension, entity_id) {
                        // 原版 die：立即广播 event 3 + 死亡音效，尸体保留 20 tick 后再移除。
                        let death_frames = natural_mob_death_frames(&mob, tick);
                        self.broadcast_except_in(uuid, Some(&mob.dimension), &death_frames);
                        out.extend(death_frames);
                        if let Some((drop, xp)) = spawning::mob_drop(
                            self.registry,
                            mob.entity_type,
                            tick,
                            self.seed,
                        ) {
                            {
                                let mut players = self.players.lock_shard(uuid);
                                if let Some(session) = players.get_mut(uuid) {
                                    session.inventory.add_item(drop.item, drop.count);
                                    out.extend(Self::inventory_frames(&session.inventory));
                                }
                            }
                            self.spawn_xp_orb_for(uuid, &mob.dimension, mob.x, mob.y, mob.z, xp, &mut out);
                        }
                    }
                } else {
                    let mut updated = mob;
                    updated.health = remaining;
                    self.natural_mobs.insert(updated.clone());
                    // 原版 LivingEntity.dealDefaultKnockback：沿攻击者→目标方向击退（远离攻击者，
                    // 强度 0.4 并受 KNOCKBACK_RESISTANCE 衰减；Warden/铁傀儡抵抗 100% 不移动）。
                    self.apply_mob_knockback(&updated, attacker_pos, 0.4);
                    // 非致命：原版 LivingEntity.hurtServer → playHurtSound（entity.<type>.hurt）
                    // + set_entity_data(DATA_HEALTH_ID)。受击红闪/抖动由先前广播的 damage_event 触发。
                    let hurt_frames = natural_mob_hurt_sound_frames(&updated, tick);
                    let health = [(
                        PACKET_SET_ENTITY_DATA,
                        entity_health_payload(entity_id, remaining),
                    )];
                    let mut near_frames = hurt_frames;
                    near_frames.extend(health.iter().cloned());
                    self.broadcast_except_in(uuid, Some(&updated.dimension), &near_frames);
                    out.extend(near_frames);
                }
            }
            {
                let mut players = self.players.lock_shard(uuid);
                if let Some(session) = players.get_mut(uuid)
                    && durability::wear_selected_tool(self.registry, session)
                {
                    out.push((
                        PACKET_CONTAINER_SET_CONTENT,
                        container_set_content_payload(&session.inventory.slots),
                    ));
                }
            }
            return out;
        }
        frames.extend(self.handle_npc_interact_for(uuid, entity_id, "attack"));
        {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid)
                && entity_id > 0
                && durability::wear_selected_tool(self.registry, session)
            {
                frames.push((
                    PACKET_CONTAINER_SET_CONTENT,
                    container_set_content_payload(&session.inventory.slots),
                ));
            }
        }
        frames
    }

    /// `ServerboundInteractPacket`：entityId VarInt + hand VarInt + 其余忽略。
    pub(super) fn handle_interact_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(entity_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(hand_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let hand = if hand_id == 1 { "off_hand" } else { "main_hand" };
        if let Some(frames) = self.handle_hanging_interact_for(uuid, entity_id, hand) {
            return frames;
        }
        self.handle_npc_interact_for(uuid, entity_id, hand)
    }

    /// 26.4.1 `ItemFrame#interact` 的显示/旋转音效名（`GlowItemFrame` 覆盖同名方法）。
    fn hanging_sound(kind: &paintings::DecorationKind, action: &str) -> &'static str {
        match kind {
            paintings::DecorationKind::Painting => "minecraft:entity.painting.break",
            paintings::DecorationKind::ItemFrame => match action {
                "add" => "minecraft:entity.item_frame.add_item",
                "rotate" => "minecraft:entity.item_frame.rotate_item",
                "remove" => "minecraft:entity.item_frame.remove_item",
                _ => "minecraft:entity.item_frame.break",
            },
            paintings::DecorationKind::GlowItemFrame => match action {
                "add" => "minecraft:entity.glow_item_frame.add_item",
                "rotate" => "minecraft:entity.glow_item_frame.rotate_item",
                "remove" => "minecraft:entity.glow_item_frame.remove_item",
                _ => "minecraft:entity.glow_item_frame.break",
            },
        }
    }

    /// 把 `FramedItem` 的 26.4.1 栈字节解回带组件的 `ItemStack`（用于击落掉落）。
    fn framed_item_stack(framed: &paintings::FramedItem) -> Option<ItemStack> {
        let bytes = framed.encoded();
        if bytes.first().copied() == Some(0) {
            return Some(ItemStack::empty());
        }
        let mut pos = 0;
        if let Some(stack) = read_item_stack_with_components(bytes, &mut pos)
            && pos == bytes.len()
        {
            return Some(stack);
        }
        // 未知组件补丁时退化为物品 ID + 数量，仍保证实体物品可掉落。
        let mut pos = 0;
        let count = read_varint(bytes, &mut pos)?;
        let item = read_varint(bytes, &mut pos)?;
        (item >= 0 && count > 0)
            .then(|| ItemStack::new(item as u32, count.min(crate::player::MAX_STACK)))
    }

    /// 生成挂墙实体掉落的物理 `minecraft:item` 实体（原版 `HangingEntity.spawnAtLocation`）。
    fn spawn_hanging_drop(
        &self,
        dimension: &str,
        pos: (i32, i32, i32),
        stack: ItemStack,
    ) -> ReplyFrames {
        if stack.is_empty() {
            return Vec::new();
        }
        let entity_id = self.dropped_items.allocate_id();
        let drop = drops::DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: dimension.to_string(),
            stack,
            x: f64::from(pos.0) + 0.5,
            y: f64::from(pos.1) + 0.5,
            z: f64::from(pos.2) + 0.5,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.2, 0.0),
        };
        let frames = drop.spawn_frames();
        self.dropped_items.insert(drop);
        frames
    }

    /// 26.4.1 `ItemFrame#interact`：
    /// - 框内已有物品 → `rotation = (rotation + 1) % 8`（45° 一档）；
    /// - 空框且手持非空物品 → 放入 1 件（保留组件、生存模式扣量）；
    ///   发 `ClientboundSetEntityDataPacket`（`ITEM_STACK=7` + `INT=1` rotation）并更新实体表。
    pub(super) fn handle_hanging_interact_for(
        &self,
        uuid: &Uuid,
        entity_id: i32,
        hand: &str,
    ) -> Option<ReplyFrames> {
        let mut state = self.hangings.get(entity_id)?;
        if state.kind.is_painting() {
            return Some(Vec::new());
        }
        let is_offhand = hand == "off_hand";
        let (held, survival, menu_slot) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let held = if is_offhand {
                self.offhand_stack(uuid)
            } else {
                session.inventory.selected_stack()
            };
            (
                held,
                session.game_mode == GameMode::Survival,
                inventory_to_menu_slot(session.inventory.selected_index()),
            )
        };
        let mut out = ReplyFrames::new();
        let center = (
            f64::from(state.attachment_pos.0) + 0.5,
            f64::from(state.attachment_pos.1) + 0.5,
            f64::from(state.attachment_pos.2) + 0.5,
        );
        let seed = self.world_tick.load(Ordering::Relaxed) as i64;
        let action = if !state.framed_item.is_empty() {
            paintings::rotate_framed_item(&mut state, 1);
            "rotate"
        } else if !held.is_empty() && self.registry.item(held.item).is_some() {
            let mut encoded = Vec::new();
            write_item_stack_with_components(&mut encoded, &held.with_count(1));
            state.framed_item = paintings::FramedItem::from_encoded(encoded);
            if survival {
                let mut players = self.players.lock_shard(uuid);
                if let Some(session) = players.get_mut(uuid) {
                    if is_offhand {
                        let mut offhand = self.offhand_stack(uuid);
                        offhand.count -= 1;
                        if offhand.count <= 0 {
                            offhand = ItemStack::empty();
                        }
                        self.set_offhand_stack(uuid, offhand.clone());
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(OFFHAND_MENU_SLOT, &offhand),
                        ));
                    } else {
                        session.inventory.consume_selected(1);
                        let current = session.inventory.selected_stack();
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(menu_slot, &current),
                        ));
                    }
                }
            }
            "add"
        } else {
            return Some(Vec::new());
        };
        // 实体表条目内嵌状态，需先删旧后插新（`insert` 拒绝已存在 ID）。
        self.hangings.remove(entity_id)?;
        self.hangings.insert(state.clone()).ok()?;
        let data_frame = (PACKET_SET_ENTITY_DATA, state.set_entity_data_payload());
        self.broadcast_except_in(
            uuid,
            Some(&state.dimension),
            std::slice::from_ref(&data_frame),
        );
        out.push(data_frame);
        out.push(sound_frame(
            Self::hanging_sound(&state.kind, action),
            SOURCE_BLOCK,
            center,
            1.0,
            1.0,
            seed,
        ));
        Some(out)
    }

    /// 26.4.1 `ItemFrame#hurtServer` / `BlockAttachedEntity#hurtServer`：
    /// 展示框被攻击时掉落框内物品与展示框本体，画直接击落并掉落画布物品；
    /// 从实体表 `remove` 后回发 `remove_frame`，`flush_hanging_views` 补发观众移除帧。
    pub(super) fn handle_hanging_attack_for(
        &self,
        uuid: &Uuid,
        entity_id: i32,
    ) -> Option<ReplyFrames> {
        let state = self.hangings.remove(entity_id)?;
        let pos = state.attachment_pos;
        let center = (
            f64::from(pos.0) + 0.5,
            f64::from(pos.1) + 0.5,
            f64::from(pos.2) + 0.5,
        );
        let seed = self.world_tick.load(Ordering::Relaxed) as i64;
        let mut out = ReplyFrames::new();
        if state.kind.is_painting() {
            if let Some(id) = self.registry.item_id("minecraft:painting") {
                out.extend(self.spawn_hanging_drop(&state.dimension, pos, ItemStack::new(id, 1)));
            }
            out.push(sound_frame(
                Self::hanging_sound(&state.kind, "break"),
                SOURCE_BLOCK,
                center,
                1.0,
                1.0,
                seed,
            ));
        } else {
            if let Some(framed) = Self::framed_item_stack(&state.framed_item)
                && !framed.is_empty()
            {
                out.extend(self.spawn_hanging_drop(&state.dimension, pos, framed));
                out.push(sound_frame(
                    Self::hanging_sound(&state.kind, "remove"),
                    SOURCE_BLOCK,
                    center,
                    1.0,
                    1.0,
                    seed,
                ));
            }
            let frame_item_name = match state.kind {
                paintings::DecorationKind::ItemFrame => "minecraft:item_frame",
                paintings::DecorationKind::GlowItemFrame => "minecraft:glow_item_frame",
                paintings::DecorationKind::Painting => unreachable!(),
            };
            if let Some(id) = self.registry.item_id(frame_item_name) {
                out.extend(self.spawn_hanging_drop(&state.dimension, pos, ItemStack::new(id, 1)));
            }
            out.push(sound_frame(
                Self::hanging_sound(&state.kind, "break"),
                SOURCE_BLOCK,
                center,
                1.0,
                1.0,
                seed,
            ));
        }
        out.push(state.remove_frame());
        // 同步广播掉落/音效/remove_frame：`flush_hanging_views` 在实体表清空时会早退，
        // 因此击落最后一个挂墙实体时必须由本路径显式下发移除帧。
        self.broadcast_near_actor(uuid, &out);
        Some(out)
    }

    /// `ServerboundSetCreativeModeSlotPacket`：slot i16 BE + 带 `DataComponentPatch` 的 ItemStack。
    /// 调用 `read_set_creative_mode_slot_payload` 保留 `potion_contents`（ID 54）等组件，
    /// 再经 `container_set_slot_payload` 回发完整组件栈（显示名由客户端本地化，不写 `custom_name`）。
    pub(super) fn handle_set_creative_mode_slot_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let Some((slot, mut stack)) = read_set_creative_mode_slot_payload(payload) else {
            return Vec::new();
        };
        if slot < 0 {
            return Vec::new();
        }
        let Some(index) = menu_slot_to_inventory(slot) else {
            return Vec::new();
        };
        if !stack.is_empty() && self.registry.item(stack.item).is_none() {
            return Vec::new();
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if !session.game_mode.is_creative() {
            return Vec::new();
        }
        stack.count = stack.count.min(crate::player::MAX_STACK);
        session.inventory.set(index, stack);
        let current = session.inventory.get(index);
        vec![(
            PACKET_CONTAINER_SET_SLOT,
            container_set_slot_payload(slot, &current),
        )]
    }

    /// 反查受管实体并按配置事件派发 `NpcInteract`。
    pub(super) fn handle_npc_interact_for(&self, uuid: &Uuid, entity_id: i32, hand: &str) -> ReplyFrames {
        if !external_bridge::has_sink() {
            return Vec::new();
        }
        let Some(player) = self.external_player(uuid) else {
            return Vec::new();
        };
        let record = {
            let entities = self
                .entities
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            entities
                .values()
                .find(|record| record.entity_id == entity_id)
                .cloned()
        };
        let Some(record) = record else {
            return Vec::new();
        };
        let configured_event = match hand {
            "main_hand" => record.main_hand_event.clone(),
            "off_hand" => record.off_hand_event.clone(),
            _ => record.attack_event.clone(),
        };
        if configured_event.trim().is_empty() {
            return Vec::new();
        }
        let actions = external_bridge::dispatch(ExternalEvent::NpcInteract {
            player,
            key: record.key,
            entity_id,
            dimension: record.dimension,
            x: record.x,
            y: record.y,
            z: record.z,
            yaw: record.yaw,
            pitch: record.pitch,
            action: configured_event.clone(),
            hand: hand.to_string(),
            configured_event,
        });
        self.apply_external_actions(uuid, actions)
    }

    /// 注册常规（非默认）chat hook；同 `plugin_id` 重复注册即替换，
    /// 并抑制全部默认兜底 chat hook（第三方顶替语义，与 `qexed_brand` 一致）。
    pub fn register_chat_hook(
        &self,
        plugin_id: &str,
        priority: i32,
        hook: crate::chat::ChatHook,
    ) -> bool {
        crate::chat::register_hook(self.world_addr(), plugin_id, priority, false, hook)
    }

    /// 注册默认/兜底 chat hook：仅当本世界无任何常规 chat hook 时参与派发。
    /// 供内建 `qexed_chat` 插件使用，第三方注册后自动顶替、注销后自动恢复。
    pub fn register_default_chat_hook(
        &self,
        plugin_id: &str,
        hook: crate::chat::ChatHook,
    ) -> bool {
        crate::chat::register_hook(self.world_addr(), plugin_id, 0, true, hook)
    }

    /// 注销指定插件在本世界的 chat hook，返回移除条数。
    pub fn unregister_chat_hook(&self, plugin_id: &str) -> usize {
        crate::chat::unregister_hook(self.world_addr(), plugin_id)
    }

    /// 清空本世界全部 chat hook。
    pub fn clear_chat_hooks(&self) {
        crate::chat::clear_hooks(self.world_addr());
    }

    /// 本世界当前已注册的 chat hook 总数（含默认兜底）。
    pub fn chat_hook_count(&self) -> usize {
        crate::chat::hook_count(self.world_addr())
    }

    /// 构造 `PACKET_SYSTEM_CHAT` 出站帧（`overlay = false`），供 hook 与默认广播复用。
    #[must_use]
    pub fn send_system_chat(text: &str) -> ReplyFrames {
        vec![(PACKET_SYSTEM_CHAT, system_chat_payload(text, false))]
    }

    /// 向除 `except` 外的在线玩家广播系统聊天帧，并返回该帧供发送者使用。
    pub fn broadcast_system_chat(&self, except: Option<&Uuid>, text: &str) -> ReplyFrames {
        let frames = Self::send_system_chat(text);
        match except {
            Some(uuid) => self.broadcast_except(uuid, &frames),
            None => self.broadcast_except(&Uuid::nil(), &frames),
        }
        frames
    }

    /// 按确定性顺序派发 chat hook 链，并应用签名策略门禁。
    pub(super) fn dispatch_chat_hook(
        &self,
        uuid: &Uuid,
        name: &str,
        message: &str,
        signed: Option<&crate::chat::SignedChatInfo>,
    ) -> crate::chat::ChatDispatch {
        let entries = crate::chat::ordered_hooks(self.world_addr());
        let dimension = self.dimension_of(uuid).unwrap_or_else(|| OVERWORLD.to_string());
        crate::chat::run_chat_hooks(&entries, self, uuid, name, message, &dimension, signed)
    }

    /// `ServerboundChatPacket`：先解析正文与 26.4.1 签名上下文，经 chat hook 链后
    /// 再走既有 `ExternalEvent::Chat` 短路与 `<name> text` 默认广播。
    pub(super) fn handle_chat_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(message) = read_string(payload, &mut idx) else {
            return Vec::new();
        };
        let text = message.trim();
        if text.is_empty() || text.chars().count() > crate::chat::DEFAULT_MAX_CHAT_LENGTH {
            return Vec::new();
        }
        let signed = crate::chat::decode_signed_chat_info(payload, idx);
        let username = {
            let players = self.players.lock_shard(uuid);
            players
                .get(uuid)
                .map(|session| session.username.clone())
                .unwrap_or_default()
        };
        let display = if username.is_empty() {
            "Player"
        } else {
            username.as_str()
        };
        let final_message = match self.dispatch_chat_hook(uuid, display, text, signed.as_ref()) {
            crate::chat::ChatDispatch::Frames(frames) => return frames,
            crate::chat::ChatDispatch::Continue { message, .. } => message,
            crate::chat::ChatDispatch::NoHooks => text.to_string(),
        };
        if let Some(actions) = self.dispatch_external_chat(uuid, final_message.clone()) {
            return actions;
        }
        let line = format!("<{display}> {final_message}");
        let frame = (PACKET_SYSTEM_CHAT, system_chat_payload(&line, false));
        self.broadcast_except(uuid, std::slice::from_ref(&frame));
        vec![frame]
    }

    /// `ServerboundClientCommandPacket`：action VarInt；0 = PERFORM_RESPAWN。
    pub(super) fn handle_client_command_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(action) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if action == 0 {
            self.respawn_for(uuid)
        } else {
            Vec::new()
        }
    }

    pub(super) fn respawn_for(&self, uuid: &Uuid) -> ReplyFrames {
        let dimension = match self.dimension_of(uuid) {
            Some(dimension) => dimension,
            None => return Vec::new(),
        };
        let spawn_y = self.spawn_y_in(&dimension, 8, 8);
        let (mode, username, respawn_dimension) = {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            if !session.survival.dead {
                return Vec::new();
            }
            session.survival.reset();
            session.pending_dig = None;
            self.clear_shield_state_for(uuid);
            let (respawn_dimension, position) = match session.spawn_point.clone() {
                Some((dim, x, y, z)) => (
                    dim,
                    (x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5),
                ),
                None => (dimension, (8.5, spawn_y as f64, 8.5)),
            };
            session.dimension = respawn_dimension.clone();
            session.position = position;
            session.yaw = 0.0;
            session.pitch = 0.0;
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
            (session.game_mode, session.username.clone(), respawn_dimension)
        };
        let mut frames = vec![(
            PACKET_RESPAWN,
            respawn_payload_in(&respawn_dimension, mode.as_u8(), 3),
        )];
        frames.extend(self.spawn_frames_with(uuid, &username, false, false));
        frames
    }

    /// `ServerboundChangeGameModePacket`：GameType VarInt。
    pub(super) fn handle_change_game_mode_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(raw) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(mode) = GameMode::from_id(raw) else {
            return Vec::new();
        };
        self.set_game_mode_for(uuid, mode)
    }

    pub(super) fn set_game_mode_for(&self, uuid: &Uuid, mode: GameMode) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        session.game_mode = mode;
        session.pending_dig = None;
        session.survival.fall_start_y = None;
        vec![
            (
                PACKET_PLAYER_ABILITIES,
                player_abilities_payload_for(mode.as_u8()),
            ),
            (PACKET_GAME_EVENT, game_event_payload(3, mode.as_u8() as f32)),
        ]
    }

    // ===== 26.4.1 盾牌格挡、伤害事件与蛋糕/蜡烛 =====

    pub(super) fn world_addr(&self) -> usize {
        std::ptr::from_ref(self) as *const () as usize
    }

    /// 是否持有可格挡盾牌（副手优先，其次主手）；供 `session.rs` 接线 `SERVERBOUND_USE_ITEM`。
    pub fn is_shield_equipped(&self, uuid: &Uuid) -> bool {
        self.blocking_shield_slot(uuid).is_some()
    }

    /// 主会话在 `SERVERBOUND_USE_ITEM`（手持盾牌右键）时调用，记录 5 tick 激活起点。
    pub fn begin_shield_use(&self, uuid: &Uuid) {
        let tick = self.world_tick.load(Ordering::Relaxed);
        let addr = self.world_addr();
        let mut guard = SHIELD_STATES.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.entry(*uuid).or_insert(ShieldState {
            world_addr: addr,
            use_start_tick: None,
            disabled_until_tick: 0,
        });
        if state.world_addr != addr {
            *state = ShieldState {
                world_addr: addr,
                use_start_tick: None,
                disabled_until_tick: 0,
            };
        }
        if tick >= state.disabled_until_tick && state.use_start_tick.is_none() {
            state.use_start_tick = Some(tick);
        }
    }

    /// 松开右键 / 切换物品 / 死亡时调用，清除格挡状态。
    pub fn end_shield_use(&self, uuid: &Uuid) {
        let addr = self.world_addr();
        let mut guard = SHIELD_STATES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = guard.get_mut(uuid)
            && state.world_addr == addr
        {
            state.use_start_tick = None;
        }
    }

    pub fn clear_shield_state_for(&self, uuid: &Uuid) {
        SHIELD_STATES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(uuid);
        OFFHAND_SLOTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(self.world_addr(), *uuid));
    }

    /// 副手物品栈（`InventoryMenu` 槽位 45），与 `session.inventory` 分离但同生命周期由世界地址隔离。
    pub fn set_offhand_stack(&self, uuid: &Uuid, stack: ItemStack) {
        OFFHAND_SLOTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((self.world_addr(), *uuid), stack);
    }

    pub fn offhand_stack(&self, uuid: &Uuid) -> ItemStack {
        OFFHAND_SLOTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(self.world_addr(), *uuid))
            .cloned()
            .unwrap_or_else(ItemStack::empty)
    }

    fn blocking_shield_slot(&self, uuid: &Uuid) -> Option<(ShieldSlot, ItemStack)> {
        let offhand = self.offhand_stack(uuid);
        if is_shield_stack(self.registry, &offhand) {
            return Some((ShieldSlot::OffHand, offhand));
        }
        let mainhand = self
            .players
            .lock_shard(uuid)
            .get(uuid)
            .map(|session| session.inventory.selected_stack())
            .unwrap_or_else(ItemStack::empty);
        if is_shield_stack(self.registry, &mainhand) {
            Some((ShieldSlot::MainHand, mainhand))
        } else {
            None
        }
    }

    /// 原版 `LivingEntity.applyItemBlocking`：仅正面 90°、5 tick 激活后、未处于斧禁用冷却时格挡。
    /// 未接线 `begin_shield_use` 时，持盾玩家首次受击自动开始 5 tick 激活计时。
    fn shield_block_outcome(
        &self,
        uuid: &Uuid,
        attacker_pos: Option<(f64, f64, f64)>,
        damage: f32,
        disabling_axe: bool,
        tick: u64,
    ) -> Option<(ShieldBlockOutcome, ShieldSlot, ItemStack)> {
        let (slot, stack) = self.blocking_shield_slot(uuid)?;
        let addr = self.world_addr();
        let active = {
            let mut guard = SHIELD_STATES.lock().unwrap_or_else(|e| e.into_inner());
            let state = guard.entry(*uuid).or_insert(ShieldState {
                world_addr: addr,
                use_start_tick: None,
                disabled_until_tick: 0,
            });
            if state.world_addr != addr {
                *state = ShieldState {
                    world_addr: addr,
                    use_start_tick: None,
                    disabled_until_tick: 0,
                };
            }
            if tick < state.disabled_until_tick {
                false
            } else if let Some(start) = state.use_start_tick {
                tick >= start.saturating_add(SHIELD_ACTIVATION_TICKS)
            } else {
                state.use_start_tick = Some(tick);
                false
            }
        };
        if !active || damage <= 0.0 {
            return None;
        }
        let frontal = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            match attacker_pos {
                Some((ax, _, az)) => {
                    let dx = ax - session.position.0;
                    let dz = az - session.position.2;
                    let len = dx.hypot(dz);
                    if len <= f64::EPSILON {
                        true
                    } else {
                        // 原版 yaw=0 面向 +Z：look = (-sin(yaw), cos(yaw))
                        let yaw = (session.yaw as f64).to_radians();
                        let dot = (-yaw.sin()) * (dx / len) + yaw.cos() * (dz / len);
                        dot >= 0.0
                    }
                }
                None => true,
            }
        };
        if !frontal {
            return None;
        }
        let durability_loss = shield_durability_loss(damage);
        let current_damage = stack.damage.unwrap_or(0).max(0);
        let broke = current_damage + durability_loss >= SHIELD_MAX_DAMAGE;
        let outcome = ShieldBlockOutcome {
            remaining_damage: 0.0,
            durability_loss,
            disable_ticks: if disabling_axe {
                SHIELD_AXE_DISABLE_TICKS
            } else {
                0
            },
            broke,
        };
        if disabling_axe {
            let mut guard = SHIELD_STATES.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(state) = guard.get_mut(uuid)
                && state.world_addr == addr
            {
                state.disabled_until_tick = tick.saturating_add(SHIELD_AXE_DISABLE_TICKS);
                state.use_start_tick = None;
            }
        }
        Some((outcome, slot, stack))
    }

    /// 扣减盾牌耐久并产生客户端可见反馈：格挡音效、耐久同步、破盾/禁用冷却。
    fn commit_shield_block(
        &self,
        uuid: &Uuid,
        outcome: ShieldBlockOutcome,
        slot: ShieldSlot,
        stack: ItemStack,
        tick: u64,
    ) -> ShieldFeedback {
        let mut feedback = ShieldFeedback::default();
        let center = self
            .players
            .lock_shard(uuid)
            .get(uuid)
            .map(|session| session.position)
            .unwrap_or((0.0, 0.0, 0.0));
        feedback.broadcast_frames.push(sound_frame(
            SHIELD_BLOCK_SOUND,
            SOURCE_PLAYER,
            center,
            1.0,
            1.0,
            tick as i64,
        ));
        if outcome.durability_loss > 0 {
            let mut updated = stack;
            let next = updated.damage.unwrap_or(0).max(0) + outcome.durability_loss;
            let new_stack = if next >= SHIELD_MAX_DAMAGE {
                ItemStack::empty()
            } else {
                updated.damage = Some(next);
                updated
            };
            let survival_like = self
                .players
                .lock_shard(uuid)
                .get(uuid)
                .is_some_and(|s| s.game_mode.is_survival_like());
            if survival_like {
                let frame = match slot {
                    ShieldSlot::MainHand => {
                        let mut players = self.players.lock_shard(uuid);
                        if let Some(session) = players.get_mut(uuid) {
                            session.inventory.set(session.inventory.selected_index(), new_stack);
                            Some((
                                PACKET_CONTAINER_SET_SLOT,
                                container_set_slot_payload(
                                    inventory_to_menu_slot(session.inventory.selected_index()),
                                    &session.inventory.selected_stack(),
                                ),
                            ))
                        } else {
                            None
                        }
                    }
                    ShieldSlot::OffHand => {
                        self.set_offhand_stack(uuid, new_stack.clone());
                        Some((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(OFFHAND_MENU_SLOT, &new_stack),
                        ))
                    }
                };
                if let Some(frame) = frame {
                    feedback.target_frames.push(frame);
                }
            }
            if outcome.broke {
                feedback.broadcast_frames.push(sound_frame(
                    SHIELD_BREAK_SOUND,
                    SOURCE_PLAYER,
                    center,
                    0.8,
                    1.0,
                    tick as i64,
                ));
            }
        }
        if outcome.disable_ticks > 0 {
            feedback.target_frames.push((
                PACKET_COOLDOWN,
                cooldown_payload(SHIELD_COOLDOWN_GROUP, outcome.disable_ticks as i32),
            ));
            feedback.broadcast_frames.push((
                PACKET_ENTITY_EVENT,
                entity_event_payload(self.player_entity_id(uuid), ENTITY_EVENT_USE_ITEM_COMPLETE),
            ));
        }
        feedback
    }

    /// 统一结算玩家受击（PvP / 怪物近战 / 投射物 / 爆炸）：
    /// 盾牌格挡优先于掉血；未格挡时发 `ClientboundDamageEventPacket` 并同步生存状态。
    /// 返回 `(actor_frames, broadcast_frames, death_event)`。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_player_hit(
        &self,
        actor: &Uuid,
        uuid: &Uuid,
        raw_damage: f32,
        attacker_pos: Option<(f64, f64, f64)>,
        damage_type_id: i32,
        source_cause_id: i32,
        source_direct_id: i32,
        disabling_axe: bool,
        tick: u64,
    ) -> (ReplyFrames, ReplyFrames, Option<ExternalEvent>) {
        let mut actor_frames = ReplyFrames::new();
        let mut broadcast_frames = ReplyFrames::new();
        if raw_damage <= 0.0 {
            return (actor_frames, broadcast_frames, None);
        }
        let (dead, entity_id) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return (actor_frames, broadcast_frames, None);
            };
            (session.survival.dead, self.player_entity_id(uuid))
        };
        if dead {
            return (actor_frames, broadcast_frames, None);
        }
        let block = self.shield_block_outcome(uuid, attacker_pos, raw_damage, disabling_axe, tick);
        if let Some((outcome, slot, stack)) = block {
            let feedback = self.commit_shield_block(uuid, outcome, slot, stack, tick);
            self.deliver_to_player(actor, uuid, &feedback.target_frames, &mut actor_frames);
            if actor == uuid {
                actor_frames.extend(feedback.broadcast_frames.iter().cloned());
            }
            return (actor_frames, feedback.broadcast_frames, None);
        }
        let (sync, death_event) = {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return (actor_frames, broadcast_frames, None);
            };
            if !session.survival.dead {
                session.survival.damage(raw_damage);
            }
            // 非致命：按 DamageEffects 选 player.hurt*；致命：prepare_survival_sync 只发死亡音效。
            self.prepare_survival_sync_with_hurt(
                uuid,
                session,
                Some((player_hurt_sound(damage_type_id), 1.0)),
            )
        };
        let mut others = sync.clone();
        others.retain(|(name, _)| {
            *name != PACKET_SET_HEALTH
                && *name != PACKET_CONTAINER_SET_CONTENT
                && *name != PACKET_PLAYER_COMBAT_KILL
                && *name != PACKET_GAME_EVENT
                && *name != PACKET_SET_CURSOR_ITEM
        });
        // 原版 damage_event 是受伤者客户端的红闪/受伤方向反馈；
        // 小服（≤32 在线）保持原版对同维度玩家的完整广播，
        // 大服（>32 在线，如 1000 玩家压测）只投递受伤者本人，避免 O(玩家数) 帧爆炸。
        let damage_fx = (
            PACKET_DAMAGE_EVENT,
            damage_event_payload(
                entity_id,
                damage_type_id,
                source_cause_id,
                source_direct_id,
                attacker_pos,
            ),
        );
        // 小服（≤32 在线）按原版把 damage_event 一并广播给附近玩家；
        // 大服只随受害者 sync 定向投递（下方 sync_for_victim），避免 O(玩家数) 帧爆炸。
        if self.online_players.load(Ordering::Relaxed) <= 32 {
            broadcast_frames.push(damage_fx.clone());
        }
        broadcast_frames.extend(others);
        let mut sync_for_victim = if PVP_DEATH_CHAT_BATCHED.with(|flag| flag.get()) {
            let mut filtered = sync.clone();
            filtered.retain(|(name, _)| *name != PACKET_SYSTEM_CHAT);
            filtered
        } else {
            sync.clone()
        };
        // 原版 ClientboundDamageEventPacket 由 broadcastDamageEvent 同时发给追踪者与受伤者本人。
        // 受害者从 sync 收到唯一一份 damage_event；附近玩家从 broadcast_frames 收到。
        sync_for_victim.push(damage_fx.clone());
        self.deliver_to_player(actor, uuid, &sync_for_victim, &mut actor_frames);
        if actor == uuid {
            // 受害者本人也是触发 tick 的 actor 时，避免同一帧（damage_event/受伤音效/事件）
            // 在 actor_frames 中出现两次。
            for frame in &broadcast_frames {
                if !actor_frames.contains(frame) {
                    actor_frames.push(frame.clone());
                }
            }
        }
        (actor_frames, broadcast_frames, death_event)
    }

    /// 蛋糕/蜡烛/可燃方块右键交互的可复用入口；`None` 表示交由默认放置流程处理。
    /// 主会话在 `handle_use_item_on_for` 的方块菜单/开关判断之后、`apply_bucket_or_flint_for` 之前调用。
    pub(super) fn handle_cake_or_candle_use_item_on(
        &self,
        uuid: &Uuid,
        dimension: &str,
        pos: (i32, i32, i32),
        hit_y: f64,
        sequence: i32,
        hand: &str,
    ) -> Option<ReplyFrames> {
        let state = self.get_block_in(dimension, pos.0, pos.1, pos.2)?;
        let state_name = self.registry.block_state_name(state)?;
        let (held_name, slot_index, survival) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let is_offhand = hand == "off_hand";
            let stack = if is_offhand {
                self.offhand_stack(uuid)
            } else {
                session.inventory.selected_stack()
            };
            let name = self
                .registry
                .item(stack.item)
                .map(|info| info.name)
                .unwrap_or("minecraft:air")
                .to_string();
            (name, session.inventory.selected_index(), session.game_mode == GameMode::Survival)
        };
        let is_igniter = matches!(held_name.as_str(), "minecraft:flint_and_steel" | "minecraft:fire_charge");
        let candle_color = candle_color_from_item(&held_name);
        let center = (pos.0 as f64 + 0.5, pos.1 as f64 + 0.5, pos.2 as f64 + 0.5);
        let mut out = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let mut changed_state: Option<u32> = None;
        let mut sound: Option<(&'static str, f32)> = None;
        let mut wear_held = false;
        let mut consume_held = false;
        let mut hunger_gain = 0;

        if let Some(bites) = cake_bites_from_state(state_name) {
            // CakeBlock.useItemOn：仅未咬过（bites=0）且手持蜡烛时插蜡烛。
            if bites == 0 && candle_color.is_some() {
                if let Some(next_name) = candle_cake_state_for_color(candle_color, false) {
                    changed_state = self.registry.block_state_id(next_name);
                    consume_held = true;
                    sound = Some((SOUND_CAKE_ADD_CANDLE, 1.0));
                }
            } else if !is_igniter && candle_color.is_none() {
                // CakeBlock.eat：每口 +2 饥饿 / +0.4 饱和，bites=6 时移除方块。
                hunger_gain = CAKE_HUNGER_PER_SLICE;
                changed_state = if bites >= CAKE_MAX_BITES {
                    Some(u32::from(AIR_STATE_ID))
                } else {
                    self.registry.block_state_id(cake_state_name(bites + 1))
                };
            } else {
                return None;
            }
        } else if let Some(color) = candle_cake_color_from_state(state_name) {
            let lit = state_name.contains("lit=true");
            if is_igniter && !lit {
                changed_state = self
                    .registry
                    .block_state_id(candle_cake_state_for_color(Some(color), true)?);
                sound = Some((SOUND_FLINT_AND_STEEL_USE, 1.0));
                wear_held = true;
            } else if hit_y > 0.5 && lit && held_name == "minecraft:air" {
                // CandleCakeBlock.useItemOn / AbstractCandleBlock.extinguish
                changed_state = self.registry.block_state_id(
                    candle_cake_state_for_color(Some(color), false)?,
                );
                sound = Some((SOUND_CANDLE_EXTINGUISH, 1.0));
            } else {
                hunger_gain = CAKE_HUNGER_PER_SLICE;
                changed_state = Some(u32::from(AIR_STATE_ID));
                // CandleCakeBlock.useWithoutItem：吃掉蛋糕后蜡烛掉落。
                if let Some(candle_item) = candle_item_for_color(color) {
                    let mut players = self.players.lock_shard(uuid);
                    if let Some(session) = players.get_mut(uuid) {
                        session.inventory.add_item(candle_item, 1);
                    }
                }
            }
        } else if let Some((color, candles, lit, waterlogged)) = candle_state_parts(state_name) {
            if held_name == candle_item_name(color) && candles < 4 {
                changed_state = self
                    .registry
                    .block_state_id(&candle_state_name(color, candles + 1, lit, waterlogged));
                consume_held = true;
            } else if is_igniter && !lit {
                changed_state = self
                    .registry
                    .block_state_id(&candle_state_name(color, candles, true, waterlogged));
                sound = Some((SOUND_FLINT_AND_STEEL_USE, 1.0));
                wear_held = true;
            } else if held_name == "minecraft:air" && lit {
                changed_state = self
                    .registry
                    .block_state_id(&candle_state_name(color, candles, false, waterlogged));
                sound = Some((SOUND_CANDLE_EXTINGUISH, 1.0));
            } else {
                return None;
            }
        } else {
            return None;
        }

        let next_state = changed_state?;
        self.set_block_in(dimension, pos.0, pos.1, pos.2, next_state)?;
        let block_frame = (PACKET_BLOCK_UPDATE, block_update_payload(pos, next_state));
        out.push(block_frame.clone());
        broadcast.push(block_frame);
        out.push((PACKET_BLOCK_CHANGED_ACK, block_changed_ack_payload(sequence)));
        if let Some((name, volume)) = sound {
            let frame = sound_frame(name, SOURCE_BLOCK, center, volume, 1.0, pos.0 as i64);
            out.push(frame.clone());
            broadcast.push(frame);
        }
        {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                if hunger_gain > 0 && survival && !session.survival.dead {
                    session.survival.food =
                        (session.survival.food + hunger_gain).min(crate::player::MAX_FOOD);
                    session.survival.saturation = (session.survival.saturation
                        + CAKE_SATURATION_PER_SLICE)
                        .clamp(0.0, session.survival.food as f32);
                    let (sync, _) = self.prepare_survival_sync(uuid, session);
                    out.extend(sync);
                }
                if consume_held && survival {
                    let mut stack = if hand == "off_hand" {
                        self.offhand_stack(uuid)
                    } else {
                        session.inventory.selected_stack()
                    };
                    stack.count -= 1;
                    if stack.count <= 0 {
                        stack = ItemStack::empty();
                    }
                    if hand == "off_hand" {
                        self.set_offhand_stack(uuid, stack.clone());
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(OFFHAND_MENU_SLOT, &stack),
                        ));
                    } else {
                        session.inventory.set(slot_index, stack);
                        out.push((
                            PACKET_CONTAINER_SET_SLOT,
                            container_set_slot_payload(
                                inventory_to_menu_slot(slot_index),
                                &session.inventory.selected_stack(),
                            ),
                        ));
                    }
                }
                if wear_held && survival && durability::wear_selected_tool(self.registry, session) {
                    out.push((
                        PACKET_CONTAINER_SET_SLOT,
                        container_set_slot_payload(
                            inventory_to_menu_slot(session.inventory.selected_index()),
                            &session.inventory.selected_stack(),
                        ),
                    ));
                }
            }
        }
        self.broadcast_except_in(uuid, Some(dimension), &broadcast);
        Some(out)
    }
}

/// 26.4.1 `ClientboundDamageEventPacket`（id 26）官方布局：
/// `VarInt entityId` + `VarInt DamageType(registry holder)` +
/// `VarInt(sourceCauseId + 1)` + `VarInt(sourceDirectId + 1)` +
/// `Optional<Vec3 sourcePosition>`（`bool` + 3×f64 BE）。
pub fn damage_event_payload(
    entity_id: i32,
    damage_type_id: i32,
    source_cause_id: i32,
    source_direct_id: i32,
    source_position: Option<(f64, f64, f64)>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    write_varint(&mut out, entity_id);
    write_varint(&mut out, damage_type_id);
    write_varint(&mut out, source_cause_id + 1);
    write_varint(&mut out, source_direct_id + 1);
    match source_position {
        Some((x, y, z)) => {
            out.push(1);
            for coord in [x, y, z] {
                out.extend_from_slice(&coord.to_bits().to_be_bytes());
            }
        }
        None => out.push(0),
    }
    out
}

/// 26.4.1 `ClientboundCooldownPacket`（id 23）：`Identifier cooldownGroup` + `VarInt duration`。
pub fn cooldown_payload(group: &str, duration_ticks: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    write_string(&mut out, group);
    write_varint(&mut out, duration_ticks);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShieldSlot {
    MainHand,
    OffHand,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ShieldBlockOutcome {
    pub remaining_damage: f32,
    pub durability_loss: i32,
    pub disable_ticks: u64,
    pub broke: bool,
}

#[derive(Debug, Default)]
pub(super) struct ShieldFeedback {
    pub target_frames: ReplyFrames,
    pub broadcast_frames: ReplyFrames,
}

#[derive(Debug, Clone, Copy)]
struct ShieldState {
    world_addr: usize,
    use_start_tick: Option<u64>,
    disabled_until_tick: u64,
}

static SHIELD_STATES: Mutex<BTreeMap<Uuid, ShieldState>> = Mutex::new(BTreeMap::new());
static OFFHAND_SLOTS: Mutex<BTreeMap<(usize, Uuid), ItemStack>> = Mutex::new(BTreeMap::new());

pub fn is_shield_stack(registry: &Registry, stack: &ItemStack) -> bool {
    !stack.is_empty()
        && registry
            .item(stack.item)
            .is_some_and(|info| info.name == "minecraft:shield")
}

/// 26.4.1 `BlocksAttacks.ItemDamageFunction(threshold=3.0, base=1.0, factor=1.0).apply`：
/// `strength < 3.0 ? 0 : floor(1.0 + strength)`（Wiki 记作 ≥3 HP 时约 ceil(强度)，官方字节码精确为 floor(1+强度)）。
pub fn shield_durability_loss(attack_strength: f32) -> i32 {
    if attack_strength < SHIELD_MIN_DAMAGE_THRESHOLD {
        0
    } else {
        (1.0 + attack_strength).floor() as i32
    }
}

pub fn cake_state_name(bites: u32) -> &'static str {
    match bites {
        0 => "minecraft:cake[bites=0]",
        1 => "minecraft:cake[bites=1]",
        2 => "minecraft:cake[bites=2]",
        3 => "minecraft:cake[bites=3]",
        4 => "minecraft:cake[bites=4]",
        5 => "minecraft:cake[bites=5]",
        _ => "minecraft:cake[bites=6]",
    }
}

pub fn cake_bites_from_state(state_name: &str) -> Option<u32> {
    let (base, props) = state_name.split_once('[')?;
    if base != "minecraft:cake" {
        return None;
    }
    props
        .strip_prefix("bites=")?
        .strip_suffix(']')?
        .parse()
        .ok()
        .filter(|bites| *bites <= CAKE_MAX_BITES)
}

/// 由蜡烛物品名得到颜色键（`""` 为普通蜡烛）；非蜡烛返回 `None`。
pub fn candle_color_from_item(item_name: &str) -> Option<&'static str> {
    const COLORS: [&str; 17] = [
        "", "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
        "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
    ];
    let short = item_name.strip_prefix("minecraft:")?;
    let color = if short == "candle" {
        ""
    } else {
        short.strip_suffix("_candle")?
    };
    COLORS.iter().copied().find(|&c| c == color)
}

pub fn candle_item_name(color: &str) -> String {
    if color.is_empty() {
        "minecraft:candle".to_string()
    } else {
        format!("minecraft:{color}_candle")
    }
}

pub fn candle_item_for_color(color: &str) -> Option<u32> {
    Registry::get().item_id(&candle_item_name(color))
}

pub fn candle_cake_state_for_color(color: Option<&str>, lit: bool) -> Option<&'static str> {
    const VARIANTS: [(&str, &str, &str); 17] = [
        ("", "minecraft:candle_cake[lit=false]", "minecraft:candle_cake[lit=true]"),
        ("white", "minecraft:white_candle_cake[lit=false]", "minecraft:white_candle_cake[lit=true]"),
        ("orange", "minecraft:orange_candle_cake[lit=false]", "minecraft:orange_candle_cake[lit=true]"),
        ("magenta", "minecraft:magenta_candle_cake[lit=false]", "minecraft:magenta_candle_cake[lit=true]"),
        ("light_blue", "minecraft:light_blue_candle_cake[lit=false]", "minecraft:light_blue_candle_cake[lit=true]"),
        ("yellow", "minecraft:yellow_candle_cake[lit=false]", "minecraft:yellow_candle_cake[lit=true]"),
        ("lime", "minecraft:lime_candle_cake[lit=false]", "minecraft:lime_candle_cake[lit=true]"),
        ("pink", "minecraft:pink_candle_cake[lit=false]", "minecraft:pink_candle_cake[lit=true]"),
        ("gray", "minecraft:gray_candle_cake[lit=false]", "minecraft:gray_candle_cake[lit=true]"),
        ("light_gray", "minecraft:light_gray_candle_cake[lit=false]", "minecraft:light_gray_candle_cake[lit=true]"),
        ("cyan", "minecraft:cyan_candle_cake[lit=false]", "minecraft:cyan_candle_cake[lit=true]"),
        ("purple", "minecraft:purple_candle_cake[lit=false]", "minecraft:purple_candle_cake[lit=true]"),
        ("blue", "minecraft:blue_candle_cake[lit=false]", "minecraft:blue_candle_cake[lit=true]"),
        ("brown", "minecraft:brown_candle_cake[lit=false]", "minecraft:brown_candle_cake[lit=true]"),
        ("green", "minecraft:green_candle_cake[lit=false]", "minecraft:green_candle_cake[lit=true]"),
        ("red", "minecraft:red_candle_cake[lit=false]", "minecraft:red_candle_cake[lit=true]"),
        ("black", "minecraft:black_candle_cake[lit=false]", "minecraft:black_candle_cake[lit=true]"),
    ];
    let color = color?;
    VARIANTS
        .iter()
        .find(|(name, _, _)| *name == color)
        .map(|(_, unlit, on)| if lit { *on } else { *unlit })
}

pub fn candle_cake_color_from_state(state_name: &str) -> Option<&'static str> {
    let (base, props) = state_name.split_once('[')?;
    let prefix = base.strip_prefix("minecraft:")?;
    let color = if prefix == "candle_cake" {
        ""
    } else {
        prefix.strip_suffix("_candle_cake")?
    };
    if !props.contains("lit=") {
        return None;
    }
    candle_color_from_item(&candle_item_name(color))
}

/// 解析独立蜡烛方块状态：`(<color>_)candle[candles=1..4,lit=...,waterlogged=...]`。
pub fn candle_state_parts(state_name: &str) -> Option<(&'static str, u32, bool, bool)> {
    let (base, props) = state_name.split_once('[')?;
    let short = base.strip_prefix("minecraft:")?;
    let color = if short == "candle" {
        ""
    } else {
        short.strip_suffix("_candle")?
    };
    let color = candle_color_from_item(&candle_item_name(color))?;
    let mut candles = 0;
    let mut lit = false;
    let mut waterlogged = false;
    for part in props.trim_end_matches(']').split(',') {
        if let Some(v) = part.strip_prefix("candles=") {
            candles = v.parse().ok()?;
        } else if let Some(v) = part.strip_prefix("lit=") {
            lit = v == "true";
        } else if let Some(v) = part.strip_prefix("waterlogged=") {
            waterlogged = v == "true";
        }
    }
    if (1..=4).contains(&candles) {
        Some((color, candles, lit, waterlogged))
    } else {
        None
    }
}

pub fn candle_state_name(color: &str, candles: u32, lit: bool, waterlogged: bool) -> String {
    format!(
        "minecraft:{}{}[candles={},lit={},waterlogged={}]",
        if color.is_empty() { "" } else { color },
        if color.is_empty() { "candle" } else { "_candle" },
        candles.clamp(1, 4),
        lit,
        waterlogged
    )
}

pub fn candle_light_level(candles: u32, lit: bool) -> u8 {
    if lit {
        (3 * candles.clamp(1, 4)) as u8
    } else {
        0
    }
}

#[cfg(test)]
#[path = "tests_combat_wiki.rs"]
mod tests_combat_wiki_verify;

