//! 系统消息/标题、命令执行与传送（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    pub(super) fn system_msg(out: &mut ReplyFrames, text: &str) {
        out.push((PACKET_SYSTEM_CHAT, system_chat_payload(text, false)));
    }

    /// 真实 779 Title/Subtitle/TitleAnimation/ClearTitles 包序列。
    pub(super) fn title_frames(
        out: &mut ReplyFrames,
        title: &str,
        subtitle: &str,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
        clear: bool,
    ) {
        if clear {
            out.push((PACKET_CLEAR_TITLES, clear_titles_payload(true)));
        }
        out.push((
            PACKET_SET_TITLES_ANIMATION,
            set_titles_animation_payload(fade_in, stay, fade_out),
        ));
        if !subtitle.is_empty() {
            out.push((
                PACKET_SET_SUBTITLE_TEXT,
                set_subtitle_text_payload(subtitle),
            ));
        }
        if !title.is_empty() {
            out.push((PACKET_SET_TITLE_TEXT, set_title_text_payload(title)));
        }
    }

    pub(super) fn execute_command_for(&self, uuid: &Uuid, command: &str) -> ReplyFrames {
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let actions = external_bridge::dispatch(ExternalEvent::Command {
                    player,
                    command: command.to_string(),
                });
                if !actions.is_empty() {
                    return self.apply_external_actions(uuid, actions);
                }
            }
        let parsed = commands::parse(command);
        let mut out = ReplyFrames::new();
        let requires_op = matches!(
            parsed,
            Command::GameMode { .. }
                | Command::Teleport { .. }
                | Command::Give { .. }
                | Command::TimeSet(_)
                | Command::TimeAdd(_)
                | Command::XpAdd(_)
                | Command::XpSet(_)
                | Command::Op { .. }
                | Command::Deop { .. }
                | Command::Whitelist(_)
                | Command::Ban { .. }
                | Command::Kick { .. }
                | Command::Pardon { .. }
                | Command::Difficulty { .. }
                | Command::GameRule { .. }
                | Command::Effect(_)
                | Command::Enchant { .. }
                | Command::WorldBorder(_)
                | Command::SpawnPoint { .. }
                | Command::Weather { .. }
                | Command::Summon { .. }
        );
        if requires_op && !self.is_operator_player(uuid) {
            Self::system_msg(&mut out, "你没有权限执行此命令（需要 OP）。");
            return out;
        }
        match parsed {
            Command::Help => {
                for line in commands::help_lines() {
                    Self::system_msg(&mut out, &line);
                }
            }
            Command::List => {
                let names: Vec<String> = {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .values()
                        .map(|session| {
                            if session.username.is_empty() {
                                "Player".to_string()
                            } else {
                                session.username.clone()
                            }
                        })
                        .collect()
                };
                Self::system_msg(
                    &mut out,
                    &format!("在线玩家 ({}): {}", names.len(), names.join(", ")),
                );
            }
            Command::Version => {
                Self::system_msg(&mut out, "qexed 26.4.1 (协议 779) · 原生 Play 世界层");
            }
            Command::Plugins => {
                Self::system_msg(
                    &mut out,
                    "世界引擎：qexed.world.vanilla（可选进程插件经 qexed 插件运行时加载）",
                );
            }
            Command::Seed => {
                Self::system_msg(&mut out, &format!("世界种子：{}", self.seed));
            }
            Command::Spawn => {
                let dimension = self
                    .dimension_of(uuid)
                    .unwrap_or_else(|| OVERWORLD.to_string());
                let y = self.spawn_y_in(&dimension, 8, 8);
                out.extend(self.teleport_for(uuid, 8.5, y as f64, 8.5));
                Self::system_msg(&mut out, "已传送至世界出生点");
            }
            Command::Dimension { dimension } => match dimension {
                Some(raw) => match dimension::normalize(&raw) {
                    Some(target) => {
                        let current = self.dimension_of(uuid);
                        if current.as_deref() == Some(target.as_str()) {
                            Self::system_msg(&mut out, &format!("当前已在维度 {target}"));
                        } else {
                            let frames = self.switch_dimension_for(uuid, &target);
                            if frames.is_empty() {
                                Self::system_msg(&mut out, "未找到玩家会话");
                            } else {
                                out.extend(frames);
                                Self::system_msg(&mut out, &format!("已切换到维度 {target}"));
                            }
                        }
                    }
                    None => Self::system_msg(
                        &mut out,
                        "用法：/dimension <overworld|nether|end|命名空间:维度>",
                    ),
                },
                None => {
                    let current = self
                        .dimension_of(uuid)
                        .unwrap_or_else(|| OVERWORLD.to_string());
                    Self::system_msg(&mut out, &format!("当前维度：{current}"));
                }
            },
            Command::Server { name } => match name {
                Some(target) => {
                    if let Err(reason) = commands::validate_server_name(&target) {
                        Self::system_msg(&mut out, reason);
                    } else {
                        Self::system_msg(&mut out, &format!("正在发送你到 {target}..."));
                        out.push((
                            PACKET_CUSTOM_PAYLOAD,
                            custom_payload_payload(
                                BUNGEECORD_CHANNEL_MODERN,
                                &bungeecord_connect_payload(&target),
                            ),
                        ));
                    }
                }
                None => Self::system_msg(&mut out, "用法：/server <name>"),
            },
            Command::GameMode { mode } => match mode {
                Some(mode) => {
                    let frames = self.set_game_mode_for(uuid, mode);
                    if frames.is_empty() {
                        Self::system_msg(&mut out, "未找到玩家会话");
                    } else {
                        out.extend(frames);
                        Self::system_msg(
                            &mut out,
                            &format!("游戏模式已设置为 {}", mode.name()),
                        );
                    }
                }
                None => {
                    let current = {
                        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                        players.get(uuid).map(|s| s.game_mode.name())
                    };
                    Self::system_msg(
                        &mut out,
                        &format!("当前游戏模式：{}", current.unwrap_or("unknown")),
                    );
                }
            },
            Command::Teleport { x, y, z } => {
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    Self::system_msg(&mut out, "坐标无效");
                } else {
                    let frames = self.teleport_for(uuid, x, y, z);
                    if frames.is_empty() {
                        Self::system_msg(&mut out, "未找到玩家会话");
                    } else {
                        out.extend(frames);
                        Self::system_msg(&mut out, &format!("已传送至 ({x:.1}, {y:.1}, {z:.1})"));
                    }
                }
            }
            Command::Give { item, count } => {
                let name = commands::normalize_item_name(&item);
                match self.registry.item_id(&name) {
                    Some(item_id) => {
                        let mut players =
                            self.players.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(session) = players.get_mut(uuid) {
                            let leftover = session.inventory.add_item(item_id, count);
                            let added = count - leftover;
                            out.extend(Self::inventory_frames(&session.inventory));
                            drop(players);
                            Self::system_msg(
                                &mut out,
                                &format!("已给予 {name} ×{added}（剩余未放入 {leftover}）"),
                            );
                        } else {
                            Self::system_msg(&mut out, "未找到玩家会话");
                        }
                    }
                    None => {
                        Self::system_msg(&mut out, &format!("未知物品：{name}"));
                    }
                }
            }
            Command::TimeSet(ticks) => {
                self.world_time.store(ticks, Ordering::Relaxed);
                Self::system_msg(&mut out, &format!("时间已设置为 {ticks}"));
                out.push((
                    PACKET_SET_TIME,
                    set_time_payload(ticks, Some((0, ticks, 0.0, 1.0))),
                ));
            }
            Command::TimeAdd(delta) => {
                let now = self.world_time.fetch_add(delta, Ordering::Relaxed) + delta;
                Self::system_msg(&mut out, &format!("时间已增加 {delta}，当前 {now}"));
                out.push((
                    PACKET_SET_TIME,
                    set_time_payload(now, Some((0, now, 0.0, 1.0))),
                ));
            }
            Command::TimeQuery => {
                let now = self.world_time.load(Ordering::Relaxed);
                Self::system_msg(&mut out, &format!("当前时间：{now}"));
            }
            Command::Kill => {
                let mut death_event = None;
                {
                    let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(session) = players.get_mut(uuid) {
                        if !session.survival.dead {
                            session.survival.damage(MAX_HEALTH);
                        }
                        let (sync, death) = self.prepare_survival_sync(uuid, session);
                        out.extend(sync);
                        death_event = death;
                    }
                }
                self.apply_death_event(uuid, death_event, &mut out);
            }
            Command::Clear => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    session.inventory.clear();
                    out.extend(Self::inventory_frames(&session.inventory));
                    drop(players);
                    Self::system_msg(&mut out, "已清空背包");
                }
            }
            Command::XpAdd(amount) => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    let total = (session.xp_total + amount).max(0);
                    let (progress, level, total) = xp_state_for_total(total);
                    session.xp_progress = progress;
                    session.xp_level = level;
                    session.xp_total = total;
                    session.last_xp_sent = (progress, level, total);
                    out.push((
                        PACKET_SET_EXPERIENCE,
                        set_experience_payload(progress, level, total),
                    ));
                    drop(players);
                    Self::system_msg(
                        &mut out,
                        &format!("经验已变更（{amount:+}）：等级 {level}，累计 {total}"),
                    );
                }
            }
            Command::XpSet(level) => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(session) = players.get_mut(uuid) {
                    let target = level.clamp(0, 1000);
                    let mut total = 0i32;
                    for lvl in 0..target {
                        total = total.saturating_add(xp_needed_for_level(lvl));
                    }
                    let (progress, lvl, total) = xp_state_for_total(total);
                    session.xp_progress = progress;
                    session.xp_level = lvl;
                    session.xp_total = total;
                    session.last_xp_sent = (progress, lvl, total);
                    out.push((
                        PACKET_SET_EXPERIENCE,
                        set_experience_payload(progress, lvl, total),
                    ));
                    drop(players);
                    Self::system_msg(&mut out, &format!("经验等级已设置为 {lvl}（累计 {total}）"));
                }
            }
            Command::XpQuery => {
                let (level, total, progress) = {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .get(uuid)
                        .map(|s| (s.xp_level, s.xp_total, s.xp_progress))
                        .unwrap_or((0, 0, 0.0))
                };
                Self::system_msg(
                    &mut out,
                    &format!("等级 {level}，累计经验 {total}，进度 {:.0}%", progress * 100.0),
                );
            }
            Command::Op { name } => match name {
                Some(target) => {
                    let online = self.resolve_online_player(&target);
                    let (target_uuid, target_name) = match online {
                        Some((uuid, online_name)) => (Some(uuid), online_name),
                        None => (None, target.clone()),
                    };
                    if target_name.trim().is_empty() {
                        Self::system_msg(&mut out, "用法：/op <player>");
                    } else {
                        let changed = self
                            .admin
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .set_operator(target_uuid, &target_name, true);
                        Self::system_msg(
                            &mut out,
                            &if changed {
                                format!("已将 {target_name} 设为 OP")
                            } else {
                                format!("{target_name} 已经是 OP")
                            },
                        );
                    }
                }
                None => Self::system_msg(&mut out, "用法：/op <player>"),
            },
            Command::Deop { name } => match name {
                Some(target) => {
                    let uuid = self.resolve_online_player(&target).map(|(uuid, _)| uuid);
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .set_operator(uuid, &target, false);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已取消 {target} 的 OP")
                        } else {
                            format!("{target} 不是 OP")
                        },
                    );
                }
                None => Self::system_msg(&mut out, "用法：/deop <player>"),
            },
            Command::Whitelist(action) => match action {
                commands::WhitelistAction::Add(target) => {
                    let uuid = self
                        .resolve_online_player(&target)
                        .map(|(uuid, _)| uuid)
                        .unwrap_or_else(Uuid::nil);
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .add_whitelist(Some(uuid), &target);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已将 {target} 加入白名单")
                        } else {
                            format!("{target} 已在白名单中")
                        },
                    );
                }
                commands::WhitelistAction::Remove(target) => {
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove_whitelist(&target);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已将 {target} 移出白名单")
                        } else {
                            format!("{target} 不在白名单中")
                        },
                    );
                }
                commands::WhitelistAction::List => {
                    let snapshot = self.admin_snapshot();
                    let names: Vec<String> = snapshot
                        .whitelist()
                        .iter()
                        .map(|entry| entry.name.clone())
                        .collect();
                    let state = if snapshot.whitelist_enabled() { "开启" } else { "关闭" };
                    Self::system_msg(
                        &mut out,
                        &if names.is_empty() {
                            format!("白名单（{state}）：空")
                        } else {
                            format!("白名单（{state}，{}）：{}", names.len(), names.join(", "))
                        },
                    );
                }
                commands::WhitelistAction::On => {
                    self.set_whitelist_enabled(true);
                    Self::system_msg(&mut out, "白名单已开启");
                }
                commands::WhitelistAction::Off => {
                    self.set_whitelist_enabled(false);
                    Self::system_msg(&mut out, "白名单已关闭");
                }
                commands::WhitelistAction::Usage => Self::system_msg(
                    &mut out,
                    "用法：/whitelist <add|remove|list|on|off> [player]",
                ),
            },
            Command::Ban { name, reason } => match name {
                Some(target) if !target.trim().is_empty() => {
                    let source = self.actor_name(uuid);
                    let (target_uuid, online) = match self.resolve_online_player(&target) {
                        Some((uuid, online_name)) => (Some(uuid), Some((uuid, online_name))),
                        None => (None, None),
                    };
                    self.admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .ban(target_uuid, &target, &reason, &source);
                    if let Some((target_uuid, _)) = online {
                        let message = if reason.trim().is_empty() {
                            "You are banned from this server.".to_string()
                        } else {
                            format!("You are banned from this server.\nReason: {}", reason.trim())
                        };
                        let frames = vec![(PACKET_DISCONNECT, disconnect_payload(&message))];
                        self.deliver_to_player(uuid, &target_uuid, &frames, &mut out);
                        Self::system_msg(&mut out, &format!("已封禁 {target}（在线玩家已断开）"));
                    } else {
                        Self::system_msg(&mut out, &format!("已封禁 {target}"));
                    }
                }
                _ => Self::system_msg(&mut out, "用法：/ban <player> [reason]"),
            },
            Command::Kick { name, reason } => match name {
                Some(target) if !target.trim().is_empty() => {
                    match self.resolve_online_player(&target) {
                        Some((target_uuid, _)) => {
                            let message = if reason.trim().is_empty() {
                                "Kicked by an operator.".to_string()
                            } else {
                                reason.trim().to_string()
                            };
                            let frames = vec![(PACKET_DISCONNECT, disconnect_payload(&message))];
                            self.deliver_to_player(uuid, &target_uuid, &frames, &mut out);
                            Self::system_msg(&mut out, &format!("已踢出 {target}"));
                        }
                        None => Self::system_msg(&mut out, &format!("玩家 {target} 不在线")),
                    }
                }
                _ => Self::system_msg(&mut out, "用法：/kick <player> [reason]"),
            },
            Command::Pardon { name } => match name {
                Some(target) if !target.trim().is_empty() => {
                    let changed = self
                        .admin
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .pardon(&target);
                    Self::system_msg(
                        &mut out,
                        &if changed {
                            format!("已解封 {target}")
                        } else {
                            format!("{target} 未被封禁")
                        },
                    );
                }
                _ => Self::system_msg(&mut out, "用法：/pardon <player>"),
            },
            Command::Difficulty { value } => match value {
                Some(raw) => match self.set_difficulty(&raw) {
                    Ok(name) => Self::system_msg(&mut out, &format!("难度已设置为 {name}")),
                    Err(message) => Self::system_msg(&mut out, &message),
                },
                None => {
                    let current = self.rules_snapshot().difficulty_name();
                    Self::system_msg(&mut out, &format!("当前难度：{current}"));
                }
            },
            Command::GameRule { name, value } => match (name, value) {
                (None, _) => {
                    let rules = self.rules_snapshot();
                    for rule in ServerRules::GAMERULES {
                        let value = rules.get_gamerule(rule).unwrap_or(false);
                        Self::system_msg(&mut out, &format!("{rule} = {value}"));
                    }
                    Self::system_msg(
                        &mut out,
                        &format!("randomTickSpeed = {}", rules.random_tick_speed),
                    );
                }
                (Some(name), None) => {
                    let rules = self.rules_snapshot();
                    if name.trim().eq_ignore_ascii_case("randomTickSpeed") {
                        Self::system_msg(
                            &mut out,
                            &format!("randomTickSpeed = {}", rules.random_tick_speed),
                        );
                    } else {
                        match rules.get_gamerule(&name) {
                            Some(value) => {
                                Self::system_msg(&mut out, &format!("{name} = {value}"));
                            }
                            None => Self::system_msg(&mut out, &format!("未知游戏规则：{name}")),
                        }
                    }
                }
                (Some(name), Some(value)) => match self.set_gamerule_value(&name, value) {
                    Ok(()) => {
                        let text = match value {
                            commands::RuleValue::Bool(v) => v.to_string(),
                            commands::RuleValue::Int(v) => v.to_string(),
                        };
                        Self::system_msg(&mut out, &format!("{name} 已设置为 {text}"));
                    }
                    Err(message) => Self::system_msg(&mut out, &message),
                },
            },
            Command::Effect(action) => match action {
                commands::EffectAction::Give {
                    player,
                    effect,
                    seconds,
                    amplifier,
                } => {
                    let Some(id) = effects::effect_id(&effect) else {
                        Self::system_msg(&mut out, &format!("未知状态效果：{effect}"));
                        return out;
                    };
                    let target = match player {
                        Some(name) => match self.resolve_online_player(&name) {
                            Some((uuid, _)) => uuid,
                            None => {
                                Self::system_msg(&mut out, &format!("玩家 {name} 不在线"));
                                return out;
                            }
                        },
                        None => *uuid,
                    };
                    let frames = self.apply_effect(&target, id, amplifier, seconds * 20);
                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                    Self::system_msg(
                        &mut out,
                        &format!(
                            "已给予 {} 状态效果 {}（{} 秒，等级 {}）",
                            self.actor_name(&target),
                            effects::effect_name(id).unwrap_or("?"),
                            seconds,
                            amplifier
                        ),
                    );
                }
                commands::EffectAction::Clear(player) => {
                    let target = match player {
                        Some(name) => match self.resolve_online_player(&name) {
                            Some((uuid, _)) => uuid,
                            None => {
                                Self::system_msg(&mut out, &format!("玩家 {name} 不在线"));
                                return out;
                            }
                        },
                        None => *uuid,
                    };
                    let frames = self.clear_effects(&target);
                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                    Self::system_msg(&mut out, &format!("已清除 {} 的状态效果", self.actor_name(&target)));
                }
                commands::EffectAction::Usage => Self::system_msg(
                    &mut out,
                    "用法：/effect give <effect> [seconds] [amplifier] | /effect clear [player]",
                ),
            },
            Command::Enchant {
                target,
                enchantment: name,
                level,
            } => {
                let target_uuid = match target {
                    Some(name) => match self.resolve_online_player(&name) {
                        Some((uuid, _)) => uuid,
                        None => {
                            Self::system_msg(&mut out, &format!("玩家 {name} 不在线"));
                            return out;
                        }
                    },
                    None => *uuid,
                };
                if self.enchant_selected(&target_uuid, &name, level) {
                    let frames = {
                        let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                        players
                            .get(&target_uuid)
                            .map(|session| Self::inventory_frames(&session.inventory))
                            .unwrap_or_default()
                    };
                    self.deliver_to_player(uuid, &target_uuid, &frames, &mut out);
                    Self::system_msg(
                        &mut out,
                        &format!(
                            "已为 {} 的选中物品附加 {name} {level}",
                            self.actor_name(&target_uuid)
                        ),
                    );
                } else {
                    Self::system_msg(
                        &mut out,
                        &format!("无法将 {name} 应用到 {} 的选中物品", self.actor_name(&target_uuid)),
                    );
                }
            }
            Command::WorldBorder(action) => {
                self.apply_world_border_action(uuid, action, &mut out);
            }
            Command::SpawnPoint { position } => {
                let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                let Some(session) = players.get_mut(uuid) else {
                    return out;
                };
                let invalid = position.is_some_and(|(x, y, z)| {
                    !x.is_finite() || !y.is_finite() || !z.is_finite()
                });
                if invalid {
                    Self::system_msg(&mut out, "坐标无效");
                } else {
                    let (x, y, z) = position.unwrap_or((
                        session.position.0.floor(),
                        session.position.1.floor(),
                        session.position.2.floor(),
                    ));
                    let (x, y, z) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                    let dimension = session.dimension.clone();
                    session.spawn_point = Some((dimension, x, y, z));
                    Self::system_msg(
                        &mut out,
                        &format!("已将重生点设置为 ({x}, {y}, {z})"),
                    );
                }
            }
            Command::Weather { kind, duration } => {
                out.extend(self.set_weather_for(uuid, kind, duration));
                Self::system_msg(&mut out, &format!("天气已设为 {}", kind.as_str()));
            }
            Command::Summon { name, position } => {
                let Some((entity_type, hostile, max_health)) = spawning::mob_kind_by_name(&name)
                else {
                    Self::system_msg(&mut out, &format!("未知生物：{name}"));
                    return out;
                };
                let (x, y, z) = position.unwrap_or_else(|| {
                    let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
                    players
                        .get(uuid)
                        .map(|s| {
                            let yaw = (s.yaw as f64).to_radians();
                            (
                                s.position.0 + yaw.sin() * 3.0,
                                s.position.1,
                                s.position.2 - yaw.cos() * 3.0,
                            )
                        })
                        .unwrap_or((8.5, 64.0, 8.5))
                });
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    Self::system_msg(&mut out, "坐标无效");
                    return out;
                }
                let bx = x.floor() as i32;
                let bz = z.floor() as i32;
                let entity_id = self.natural_mobs.allocate_id();
                let bucket = region_tick_bucket(OVERWORLD, bx, bz);
                let mob = spawning::NaturalMob {
                    entity_id,
                    uuid: spawning::NaturalMobStore::stable_uuid(entity_id),
                    dimension: OVERWORLD.to_string(),
                    entity_type,
                    hostile,
                    x: x + 0.5,
                    y,
                    z: z + 0.5,
                    yaw: 0.0,
                    pitch: 0.0,
                    health: max_health,
                    max_health,
                    bucket,
                };
                let spawn = mob.spawn_frames();
                self.natural_mobs.insert(mob);
                self.broadcast_global_frames(uuid, &spawn, &mut out);
                Self::system_msg(&mut out, &format!("已生成 {name} (#{entity_id})"));
            }
            Command::Unknown(message) => {
                Self::system_msg(&mut out, &message);
            }
        }
        out
    }

    pub(super) fn teleport_for(&self, uuid: &Uuid, x: f64, y: f64, z: f64) -> ReplyFrames {
        let (yaw, pitch, cx, cz) = {
            let mut players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            let Some(session) = players.get_mut(uuid) else {
                return Vec::new();
            };
            session.position = (x, y, z);
            session.pending_dig = None;
            session.survival.fall_start_y = None;
            let cx = i32::try_from((x.floor() as i64).div_euclid(16)).unwrap_or(0);
            let cz = i32::try_from((z.floor() as i64).div_euclid(16)).unwrap_or(0);
            (session.yaw, session.pitch, cx, cz)
        };
        let mut out = vec![(
            PACKET_PLAYER_POSITION,
            player_position_payload(x, y, z, yaw, pitch),
        )];
        out.extend(self.update_center_for(uuid, cx, cz));
        out
    }
}
