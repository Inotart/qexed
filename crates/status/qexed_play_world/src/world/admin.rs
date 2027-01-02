//! 世界边界动作、难度/游戏规则与 OP/白名单/封禁（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    pub(super) fn broadcast_global_frames(
        &self,
        actor: &Uuid,
        frames: &ReplyFrames,
        out: &mut ReplyFrames,
    ) {
        if frames.is_empty() {
            return;
        }
        out.extend(frames.iter().cloned());
        let targets: Vec<Uuid> = self.players.fold_shards(Vec::new(), |mut out, players| {
            out.extend(players.keys().copied().filter(|id| id != actor));
            out
        });
        if targets.is_empty() {
            return;
        }
        self.broadcasts
            .broadcast_to_targets(&targets, frames.to_vec());
    }

    pub(super) fn apply_world_border_action(
        &self,
        uuid: &Uuid,
        action: WorldBorderAction,
        out: &mut ReplyFrames,
    ) {
        let mut frames = ReplyFrames::new();
        let message = {
            let mut border = self.border.lock().unwrap_or_else(|e| e.into_inner());
            match action {
                WorldBorderAction::Query => Some(format!(
                    "世界边界：中心 ({:.1}, {:.1})，大小 {:.1}，伤害 {:.2}/方块（缓冲 {:.1}），警告 {} 格/{} 秒",
                    border.center_x,
                    border.center_z,
                    border.size,
                    border.damage_per_block,
                    border.damage_buffer,
                    border.warning_blocks,
                    border.warning_time
                )),
                WorldBorderAction::Set { size, seconds } => {
                    if !size.is_finite() || size <= 0.0 || !seconds.is_finite() || seconds < 0.0 {
                        Some("无效的边界大小或时间".to_string())
                    } else {
                        border.set_size(size, seconds);
                        border.save(self.admin_dir.as_deref());
                        frames.push(border.initialize_frame());
                        Some(format!(
                            "世界边界大小已设为 {:.1}{}",
                            border.target_size,
                            if border.lerp_total > 0 {
                                format!("（{:.1} 秒内）", seconds)
                            } else {
                                String::new()
                            }
                        ))
                    }
                }
                WorldBorderAction::Center { x, z } => {
                    if !x.is_finite() || !z.is_finite() {
                        Some("坐标无效".to_string())
                    } else {
                        border.set_center(x, z);
                        border.save(self.admin_dir.as_deref());
                        frames.push(border.initialize_frame());
                        Some(format!("世界边界中心已设为 ({x:.1}, {z:.1})"))
                    }
                }
                WorldBorderAction::Damage { amount, buffer } => {
                    if !amount.is_finite() || amount < 0.0 || !buffer.is_finite() || buffer < 0.0 {
                        Some("无效的伤害或缓冲值".to_string())
                    } else {
                        border.set_damage(amount, buffer);
                        border.save(self.admin_dir.as_deref());
                        Some(format!(
                            "世界边界伤害已设为 {:.2}/方块（缓冲 {:.1}）",
                            border.damage_per_block, border.damage_buffer
                        ))
                    }
                }
                WorldBorderAction::Warning { distance, time } => {
                    border.set_warning(distance, time);
                    border.save(self.admin_dir.as_deref());
                    frames.push(border.initialize_frame());
                    Some(format!(
                        "世界边界警告：{} 格 / {} 秒",
                        border.warning_blocks, border.warning_time
                    ))
                }
                WorldBorderAction::Usage => Some(
                    "用法：/worldborder get|set <size> [seconds]|center <x> <z>|damage <amount> [buffer]|warning <distance> [time]".to_string(),
                ),
            }
        };
        if !frames.is_empty() {
            self.broadcast_global_frames(uuid, &frames, out);
        }
        if let Some(message) = message {
            Self::system_msg(out, &message);
        }
    }

    /// 设置难度并持久化，返回规范化名称。
    pub fn set_difficulty(&self, raw: &str) -> Result<&'static str, String> {
        let mut rules = self.rules.lock().unwrap_or_else(|e| e.into_inner());
        let name = rules.set_difficulty(raw)?;
        rules.save(self.admin_dir.as_deref());
        Ok(name)
    }

    /// 设置游戏规则值并持久化。
    pub fn set_gamerule_value(&self, name: &str, value: commands::RuleValue) -> Result<(), String> {
        let mut rules = self.rules.lock().unwrap_or_else(|e| e.into_inner());
        rules.set_gamerule_value(name, value)?;
        rules.save(self.admin_dir.as_deref());
        Ok(())
    }

    /// 注入宿主统一权限后端（`qexed_permission`），使 OP 判定与命令门控共用同一来源。
    pub fn set_permission_bridge(&self, bridge: std::sync::Arc<dyn crate::admin::PermissionBridge>) {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_permission_bridge(bridge);
    }

    /// 设置/取消 OP（`uuid` 为 `None` 时按名字预授权）。返回状态是否变化。
    pub fn set_operator_for(&self, uuid: Option<Uuid>, name: &str, op: bool) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_operator(uuid, name, op)
    }

    /// 加入白名单。返回是否新增。
    pub fn add_whitelist_for(&self, uuid: &Uuid, name: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .add_whitelist(Some(*uuid), name)
    }

    /// 移出白名单。返回是否移除。
    pub fn remove_whitelist_for(&self, name: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove_whitelist(name)
    }

    /// 封禁玩家。返回是否记录。
    pub fn ban_for(&self, uuid: &Uuid, name: &str, reason: &str, source: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ban(Some(*uuid), name, reason, source)
    }

    /// 解除封禁。返回是否移除。
    pub fn pardon_for(&self, name: &str) -> bool {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pardon(name)
    }

    /// 切换运行时白名单开关。
    pub fn set_whitelist_enabled(&self, enabled: bool) {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_whitelist_enabled(enabled);
    }

    /// 登录准入检查：封禁优先，其次白名单（OP 可绕过白名单）。`None` 允许登录。
    pub fn login_rejection(&self, uuid: &Uuid, username: &str) -> Option<String> {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .login_rejection(uuid, username)
    }

    pub(super) fn is_operator_player(&self, uuid: &Uuid) -> bool {
        if uuid.is_nil() {
            return true;
        }
        let name = self
            .players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.username.clone())
            .unwrap_or_default();
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_operator(uuid, &name)
    }

    /// 玩家聊天命令门控：注入统一权限后端时经 `PermissionHook` 判定；
    /// 否则回退到 OP 身份判定（独立世界/测试）。控制台（`uuid.is_nil()`）始终放行。
    pub(super) fn check_command_permission(&self, uuid: &Uuid, command: &str) -> bool {
        if uuid.is_nil() {
            return true;
        }
        let name = self
            .players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.username.clone())
            .unwrap_or_default();
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_command(uuid, &name, command)
    }

    pub(super) fn resolve_online_player(&self, name: &str) -> Option<(Uuid, String)> {
        self.players.fold_shards(None, |found, players| {
            found.or_else(|| {
                players
                    .iter()
                    .find(|(_, session)| session.username.eq_ignore_ascii_case(name))
                    .map(|(uuid, session)| (*uuid, session.username.clone()))
            })
        })
    }

    pub(super) fn actor_name(&self, uuid: &Uuid) -> String {
        if uuid.is_nil() {
            return "Server".to_string();
        }
        self.players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.username.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Server".to_string())
    }

}
