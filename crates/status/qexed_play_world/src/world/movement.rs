//! 玩家移动、攀爬、脚步方块与视角状态（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// `ServerboundMovePlayerPacket$Pos` / `$PosRot`：3×f64 BE 坐标 + 可选 2×f32 + flags。
    pub(super) fn handle_move_player_for(&self, uuid: &Uuid, id: i32, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(x) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(y) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(z) = read_f64_be(payload, &mut idx) else {
            return Vec::new();
        };
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Vec::new();
        }
        let (yaw, pitch) = if id == SERVERBOUND_MOVE_PLAYER_POS_ROT {
            let yaw = read_f32_be(payload, &mut idx);
            let pitch = read_f32_be(payload, &mut idx);
            (yaw, pitch)
        } else {
            (None, None)
        };
        let flags = read_u8(payload, &mut idx).unwrap_or(0);
        let on_ground = flags & 0x01 != 0;
        if let Ok(mut ground) = self.on_ground.lock() {
            ground.insert(*uuid, on_ground);
        }
        let cx = match i32::try_from((x.floor() as i64).div_euclid(16)) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let cz = match i32::try_from((z.floor() as i64).div_euclid(16)) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let mut out = ReplyFrames::new();
        let previous: ExternalPose;
        let mut death_event = None;
        {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            previous = ExternalPose {
                x: session.position.0,
                y: session.position.1,
                z: session.position.2,
                yaw: session.yaw,
                pitch: session.pitch,
                on_ground,
            };
            let moved_horizontal = (x - session.position.0).hypot(z - session.position.2);
            let prev_y = session.position.1;
            session.position = (x, y, z);
            if let Some(yaw) = yaw
                && yaw.is_finite() {
                    session.yaw = yaw;
                }
            if let Some(pitch) = pitch
                && pitch.is_finite() {
                    session.pitch = pitch;
                }
            if session.game_mode.is_survival_like() && !session.survival.dead {
                let (fall_damage, multiplier) = {
                    let rules = self.rules_snapshot();
                    (rules.fall_damage, rules.damage_multiplier())
                };
                let climbing = self.player_on_ladder(&session.dimension, &session.position);
                let in_water = self.player_in_water(&session.dimension, &session.position);
                if climbing || in_water {
                    session.survival.fall_start_y = None;
                    session.survival.exhaust_for_move(
                        moved_horizontal + (y - prev_y).max(0.0),
                        false,
                    );
                } else {
                    session.survival.exhaust_for_move(moved_horizontal, false);
                }
                let grounded = on_ground || climbing;
                if let Some(damage) = session.survival.on_move(y, grounded)
                    && fall_damage
                    && multiplier > 0.0
                {
                    session.survival.damage(damage * multiplier);
                }
                let (sync, death) = self.prepare_survival_sync(uuid, session);
                out.extend(sync);
                death_event = death;
            }
        }
        self.apply_death_event(uuid, death_event, &mut out);
        out.extend(self.update_center_fast_for(uuid, cx, cz));
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid)
        {
            let block_name = self
                .get_block_cached(&player.dimension, player.x.floor() as i32, player.y.floor() as i32, player.z.floor() as i32)
                .and_then(|state| self.registry.block_state_name(state).map(str::to_string))
                .unwrap_or_default();
            let actions = external_bridge::dispatch(ExternalEvent::PlayerMove {
                player,
                previous,
                block_name,
            });
            out.extend(self.apply_external_actions(uuid, actions));
        }
        if on_ground {
            self.dispatch_block_step_for(uuid, &mut out);
        }
        out
    }

    /// 高速位移（鞘翅/末影珍珠/超远传送）的中心更新快路径。
    /// 大服且单 tick 跨 >2 区块时，跳过 `surrounding`/`HashSet`/`load` 分配与瞬态区块流送，
    /// 仅复用已有 `sent` 集合计算卸载差集、更新中心；其余情况完全复用 `update_center_for`。
    pub(super) fn update_center_fast_for(&self, uuid: &Uuid, cx: i32, cz: i32) -> ReplyFrames {
        if self.online_players.load(Ordering::Relaxed) <= 32 {
            return self.update_center_for(uuid, cx, cz);
        }
        let jump = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return Vec::new();
            };
            if session.center == (cx, cz) {
                return Vec::new();
            }
            cx.abs_diff(session.center.0)
                .max(cz.abs_diff(session.center.1))
        };
        // 与 `update_center_for` 的 `skip_stream = async_stream && jump > 2` 完全同口径。
        if jump <= 2 {
            return self.update_center_for(uuid, cx, cz);
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if session.center == (cx, cz) {
            return Vec::new();
        }
        let dimension = session.dimension.clone();
        let radius = self.view_radius;
        let in_target = |x: i32, z: i32| {
            radius >= 0
                && x.abs_diff(cx) <= radius as u32
                && z.abs_diff(cz) <= radius as u32
        };
        let mut unload: Vec<(i32, i32)> = Vec::new();
        // 原地保留新视距盒内区块并收集卸载差集，避免构造 surrounding Vec/HashSet 与 load Vec。
        let mut sent = std::mem::take(&mut session.sent);
        sent.retain(|&(x, z)| {
            if in_target(x, z) {
                true
            } else {
                unload.push((x, z));
                false
            }
        });
        session.sent = sent;
        // 先卸载离新中心最远的区块，与 `update_center_for` 顺序一致。
        unload.sort_by_key(|&(x, z)| std::cmp::Reverse(x.abs_diff(cx).max(z.abs_diff(cz))));
        let mut out = ReplyFrames::with_capacity(unload.len() + 1);
        for (x, z) in unload {
            out.push((PACKET_FORGET_LEVEL_CHUNK, forget_level_chunk_payload(x, z)));
        }
        self.prune_dimension_chunks(&dimension, (cx, cz), &session.sent, MAX_DIRTY_CHUNKS);
        out.push((
            PACKET_SET_CHUNK_CACHE_CENTER,
            set_chunk_cache_center_payload(cx, cz),
        ));
        session.center = (cx, cz);
        out
    }

    /// 玩家脚部或眼睛所在方块是否为水（落水免摔落伤害、水下氧气判定）。
    pub(super) fn player_in_water(&self, dimension: &str, position: &(f64, f64, f64)) -> bool {
        let bx = position.0.floor() as i32;
        let by = position.1.floor() as i32;
        let bz = position.2.floor() as i32;
        // 极端 f64 坐标经 `as i32` 饱和后 `by + 1` 会溢出，用饱和加法。
        [(bx, by, bz), (bx, by.saturating_add(1), bz)]
            .iter()
            .any(|(x, y, z)| {
            self.get_block_cached(dimension, *x, *y, *z)
                .and_then(|id| self.registry.block_state_name(id))
                .and_then(crate::fluid::fluid_at)
                .is_some_and(|(kind, _)| kind == crate::fluid::FluidKind::Water)
        })
    }

    /// 玩家是否附着梯子/藤蔓（用于攀爬免摔落伤害）。
    pub(super) fn player_on_ladder(&self, dimension: &str, position: &(f64, f64, f64)) -> bool {
        let bx = position.0.floor() as i32;
        let by = position.1.floor() as i32;
        let bz = position.2.floor() as i32;
        let check = |x: i32, y: i32, z: i32| {
            self.get_block_cached(dimension, x, y, z)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    let base = name.split('[').next().unwrap_or(name);
                    base == "minecraft:ladder" || base == "minecraft:vine"
                })
        };
        // 恶意/极端坐标经 `as i32` 饱和为 i32::MAX/MIN 后，直接 `+1` 会在 debug 下溢出 panic；
        // 用饱和加法保证任意 f64 包输入都安全。
        [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dz)| {
                let (x, z) = (bx.saturating_add(*dx), bz.saturating_add(*dz));
                check(x, by, z) || check(x, by.saturating_add(1), z)
            })
    }

    /// 脚下方块位置变化时派发 `BlockStep`（对齐 v4 `stepped_plugin_block`）。
    pub(super) fn dispatch_block_step_for(&self, uuid: &Uuid, out: &mut ReplyFrames) {
        let (dimension, px, py, pz) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return;
            };
            (
                session.dimension.clone(),
                session.position.0,
                session.position.1,
                session.position.2,
            )
        };
        let sx = px.floor() as i32;
        let sy = (py - 0.0001).floor() as i32;
        let sz = pz.floor() as i32;
        let step = self
            .get_block_cached(&dimension, sx, sy, sz)
            .filter(|&state| state != AIR_STATE_ID as u32)
            .map(|state| (dimension.clone(), sx, sy, sz, state));
        let should_dispatch = {
            let mut last = self.last_step.lock().unwrap_or_else(|e| e.into_inner());
            let next_key = step.as_ref().map(|(dim, x, y, z, _)| {
                (dim.clone(), *x, *y, *z)
            });
            let previous = last.insert(*uuid, next_key.clone());
            if let Some(Some((ref dim, x, y, z))) = previous
                && next_key.as_ref() != Some(&(dim.clone(), x, y, z))
            {
                // 离开压力板：若没有其他玩家站在同一坐标，则复位为未通电。
                let occupied = self.players.fold_shards(false, |occupied, players| {
                    occupied
                        || players.iter().any(|(other, session)| {
                            *other != *uuid
                                && session.dimension == *dim
                                && (session.position.0.floor() as i32,
                                    (session.position.1 - 0.0001).floor() as i32,
                                    session.position.2.floor() as i32) == (x, y, z)
                        })
                });
                if !occupied
                    && let Some(state) = self.get_block_in(dim, x, y, z)
                    && let Some(name) = self.registry.block_state_name(state)
                {
                    let (base, props) = redstone::parse_state_name(name);
                    if base.ends_with("_pressure_plate") && props.get("powered") == Some(&"true")
                        && let Some(off) = redstone::set_bool_prop(self.registry, name, "powered", false)
                    {
                        self.set_block_in(dim, x, y, z, off);
                        out.push((
                            PACKET_BLOCK_UPDATE,
                            block_update_payload((x, y, z), off),
                        ));
                        self.enqueue_redstone(dim, x, y, z);
                    }
                }
            }
            next_key.is_some()
                && previous.as_ref().is_none_or(|prev| prev.as_ref() != next_key.as_ref())
        };
        if !should_dispatch {
            return;
        }
        let Some((_, sx, sy, sz, state)) = step else {
            return;
        };
        let block_name = self
            .registry
            .block_state_name(state)
            .unwrap_or_default()
            .to_string();
        // 踩上压力板：置 powered=true 并触发红石传播（无外部桥接时同样生效）。
        let (base, props) = redstone::parse_state_name(&block_name);
        if base.ends_with("_pressure_plate") && props.get("powered") == Some(&"false")
            && let Some(pressed) = redstone::set_bool_prop(self.registry, &block_name, "powered", true)
        {
            self.set_block_in(&dimension, sx, sy, sz, pressed);
            out.push((
                PACKET_BLOCK_UPDATE,
                block_update_payload((sx, sy, sz), pressed),
            ));
            self.enqueue_redstone(&dimension, sx, sy, sz);
        }
        if let Some(player) = self.external_player(uuid) {
            let actions = external_bridge::dispatch(ExternalEvent::BlockStep {
                player,
                x: sx,
                y: sy,
                z: sz,
                block_state: state,
                block_name,
            });
            out.extend(self.apply_external_actions(uuid, actions));
        }
    }

    /// `ServerboundMovePlayerPacket$Rot`：yaw f32 + pitch f32 + flags。
    pub(super) fn handle_move_rot_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(yaw) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(pitch) = read_f32_be(payload, &mut idx) else {
            return Vec::new();
        };
        let mut players = self.players.lock_shard(uuid);
        if let Some(session) = players.get_mut(uuid) {
            if yaw.is_finite() {
                session.yaw = yaw;
            }
            if pitch.is_finite() {
                session.pitch = pitch;
            }
        }
        Vec::new()
    }

    /// `ServerboundMovePlayerPacket$StatusOnly`：flags 字节。
    pub(super) fn handle_move_status_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        if let Some(&flags) = payload.first()
            && let Ok(mut ground) = self.on_ground.lock() {
                ground.insert(*uuid, flags & 0x01 != 0);
            }
        Vec::new()
    }

}
