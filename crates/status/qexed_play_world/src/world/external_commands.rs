//! 系统消息/标题、命令执行与传送（`PlayWorld` 分片实现，零行为变更）。

use std::any::Any;
use std::sync::OnceLock;

use super::*;

/// 宿主注入的玩家命令执行者作用域守卫桥接函数类型。
/// 守卫必须以 `Drop` 恢复线程局部先前值；由 `qexed_server` 桥接到
/// `qexed_cmd_api::set_command_executor`（`qexed_play_world` 不依赖命令插件 crate）。
type CommandExecutorBridge = fn(&str) -> Box<dyn Any>;
static COMMAND_EXECUTOR_BRIDGE: OnceLock<CommandExecutorBridge> = OnceLock::new();

/// 目标选择器方括号参数原版过滤语义（`distance`、`type`、`gamemode`、`name`）。
fn selector_filters_match(
    args: &[(String, String)],
    distance: f64,
    game_mode: &'static str,
    username: &str,
) -> bool {
    for (key, value) in args {
        match key.as_str() {
            "distance" => {
                let (min, max, exact) = if let Some(rest) = value.strip_prefix("..") {
                    (0.0, rest.parse::<f64>().unwrap_or(f64::INFINITY), false)
                } else if let Some(rest) = value.strip_suffix("..") {
                    (rest.parse::<f64>().unwrap_or(0.0), f64::INFINITY, false)
                } else if let Some((min_s, max_s)) = value.split_once("..") {
                    (
                        min_s.parse::<f64>().unwrap_or(0.0),
                        max_s.parse::<f64>().unwrap_or(f64::INFINITY),
                        false,
                    )
                } else {
                    let exact = value.parse::<f64>().unwrap_or(f64::INFINITY);
                    (exact, exact, true)
                };
                if exact {
                    if (distance - min).abs() > 1e-6 {
                        return false;
                    }
                } else if !(min..=max).contains(&distance) {
                    return false;
                }
            }
            "gamemode" => {
                if !game_mode.eq_ignore_ascii_case(value) {
                    return false;
                }
            }
            "name" => {
                if let Some(prefix) = value.strip_suffix('*') {
                    if !username
                        .to_ascii_lowercase()
                        .starts_with(&prefix.to_ascii_lowercase())
                    {
                        return false;
                    }
                } else if !username.eq_ignore_ascii_case(value) {
                    return false;
                }
            }
            "type" => {
                if value != "player" && value != "minecraft:player" {
                    return false;
                }
            }
            "sort" | "limit" => {}
            _ => {}
        }
    }
    true
}

impl PlayWorld {
    /// `ExternalEvent::Chat` 派发；外部桥接返回动作时短路并返回其出站帧，
    /// 无 sink / 无动作时返回 `None` 以继续默认广播。
    pub(super) fn dispatch_external_chat(
        &self,
        uuid: &Uuid,
        message: String,
    ) -> Option<ReplyFrames> {
        if !external_bridge::has_sink() {
            return None;
        }
        let actions = self.external_player(uuid).map(|player| {
            external_bridge::dispatch(ExternalEvent::Chat { player, message })
        })?;
        if actions.is_empty() {
            None
        } else {
            Some(self.apply_external_actions(uuid, actions))
        }
    }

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

    /// 控制台/RCON 统一命令入口：与游戏内 `/` 共用 [`commands::parse_with_context`] 与
    /// [`Self::execute_command_for`]（执行者视为 Server，拥有 OP 与出生点坐标基准）。
    /// 返回系统消息文本列表，供 RCON 与交互控制台直接输出。
    pub fn execute_console_command(&self, command: &str) -> Vec<String> {
        let frames = self.execute_command_for(&Uuid::nil(), command);
        frames
            .iter()
            .filter(|(id, _)| *id == PACKET_SYSTEM_CHAT)
            .filter_map(|(_, payload)| {
                // 匿名 TAG_String：0x08 + u16 BE 长度 + UTF-8 文本。
                if payload.first() != Some(&0x08) {
                    return None;
                }
                let len = u16::from_be_bytes([*payload.get(1)?, *payload.get(2)?]) as usize;
                std::str::from_utf8(payload.get(3..3 + len)?)
                    .ok()
                    .map(str::to_string)
            })
            .collect()
    }

    /// 命令执行坐标基准：在线玩家用当前位置，控制台/无会话用出生点方块中心。
    fn command_origin(&self, uuid: &Uuid) -> (f64, f64, f64) {
        self.players
            .lock_shard(uuid)
            .get(uuid)
            .map(|session| session.position)
            .unwrap_or(commands::CONSOLE_ORIGIN)
    }

    /// 展开 `target` 参数为在线玩家 UUID 列表（原版 `@a`/`@p`/`@s`/`@e` 语义）。
    /// `None` 表示执行者自身；控制台无自身实体时返回错误。
    fn resolve_command_targets(
        &self,
        target: Option<&str>,
        executor: &Uuid,
        origin: (f64, f64, f64),
    ) -> Result<Vec<Uuid>, String> {
        let Some(raw) = target else {
            if executor.is_nil() {
                return Err("请指定目标玩家（控制台没有自身实体，可用 @a / @p 或玩家名）".into());
            }
            return Ok(if self.players.lock_shard(executor).contains_key(executor) {
                vec![*executor]
            } else {
                Vec::new()
            });
        };
        if let Some(selector) = commands::parse_selector(raw) {
            if selector.kind == commands::TargetKind::SelfEntity && executor.is_nil() {
                return Err("控制台不能执行 @s（没有自身实体），请指定玩家名或 @a/@p".into());
            }
            let infos: Vec<(Uuid, (f64, f64, f64), &'static str, String)> =
                self.players.fold_shards(Vec::new(), |mut out, players| {
                    out.extend(players.iter().map(|(uuid, session)| {
                        (
                            *uuid,
                            session.position,
                            session.game_mode.name(),
                            session.username.clone(),
                        )
                    }));
                    out
                });
            let mut candidates: Vec<(Uuid, f64)> = Vec::new();
            for (uuid, pos, game_mode, username) in infos {
                let distance = ((pos.0 - origin.0).powi(2)
                    + (pos.1 - origin.1).powi(2)
                    + (pos.2 - origin.2).powi(2))
                    .sqrt();
                if !selector_filters_match(&selector.args, distance, game_mode, &username) {
                    continue;
                }
                if selector.kind == commands::TargetKind::SelfEntity && uuid != *executor {
                    continue;
                }
                candidates.push((uuid, distance));
            }
            match selector.kind {
                commands::TargetKind::AllPlayers | commands::TargetKind::AllEntities => {
                    candidates.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                }
                commands::TargetKind::NearestPlayer => {
                    candidates.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                    candidates.truncate(1);
                }
                commands::TargetKind::SelfEntity => {}
            }
            if let Some((_, limit)) = selector.args.iter().find(|(key, _)| key == "limit")
                && let Ok(max) = limit.parse::<usize>()
            {
                candidates.truncate(max);
            }
            Ok(candidates.into_iter().map(|(uuid, _)| uuid).collect())
        } else {
            match self.resolve_online_player(raw) {
                Some((uuid, _)) => Ok(vec![uuid]),
                None => Err(format!("玩家 {raw} 不在线")),
            }
        }
    }

    /// `/kill @e` 附带清理自然生物；`type` 过滤仅保留匹配名称的生物。
    /// 匹配生物走原版死亡动画（event 3 + 死亡音效 + 掉落/经验立即结算，
    /// 尸体保留 20 tick 后由 AI tick 发送 event 60/remove_entities）。
    fn kill_mobs(
        &self,
        actor: &Uuid,
        type_filter: Option<&str>,
        out: &mut ReplyFrames,
    ) -> usize {
        let tick = self.world_tick.load(Ordering::Relaxed);
        let mut killed = 0usize;
        let mut death_frames = ReplyFrames::new();
        for mob in self.natural_mobs.alive_snapshot_all() {
            if mob.dimension != OVERWORLD {
                continue;
            }
            let name = spawning::MOB_NAME_IDS
                .iter()
                .find(|(_, id)| *id == mob.entity_type)
                .map(|(name, _)| *name);
            let matches = match type_filter {
                None => true,
                Some(filter) => {
                    let want = filter.strip_prefix("minecraft:").unwrap_or(filter);
                    name == Some(want)
                }
            };
            if !matches {
                continue;
            }
            if !self.natural_mobs.mark_dead(&mob.dimension, mob.entity_id) {
                continue;
            }
            killed += 1;
            let frames = super::combat::natural_mob_death_frames(&mob, tick);
            death_frames.extend(frames);
            if let Some((drop, xp)) =
                spawning::mob_drop(self.registry, mob.entity_type, tick, self.seed)
            {
                let inv_frames = {
                    let mut players = self.players.lock_shard(actor);
                    players.get_mut(actor).map(|session| {
                        session.inventory.add_item(drop.item, drop.count);
                        Self::inventory_frames(&session.inventory)
                    })
                };
                if let Some(frames) = inv_frames {
                    out.extend(frames);
                }
                self.spawn_xp_orb_for(actor, &mob.dimension, mob.x, mob.y, mob.z, xp, out);
            }
        }
        if !death_frames.is_empty() {
            self.broadcast_global_frames(actor, &death_frames, out);
        }
        killed
    }

    /// 安装玩家命令执行者语言桥接（进程级一次，由 `qexed_server` 在启动时调用）。
    ///
    /// 玩家命令经 [`Self::execute_command_for`] 时以玩家 UUID 设置命令执行者，
    /// 作用域守卫 `Drop` 自动恢复；控制台/RCON 走 `Uuid::nil()` 不包裹。
    pub fn install_command_executor_bridge(bridge: CommandExecutorBridge) -> bool {
        COMMAND_EXECUTOR_BRIDGE.set(bridge).is_ok()
    }

    pub(super) fn execute_command_for(&self, uuid: &Uuid, command: &str) -> ReplyFrames {
        // 玩家命令外层设置语言执行者；控制台/RCON（`Uuid::nil()`）不包裹，保持 `en_us`。
        let _executor_guard = (!uuid.is_nil()).then(|| {
            COMMAND_EXECUTOR_BRIDGE
                .get()
                .map(|bridge| bridge(&uuid.to_string()))
        });
        // 测试世界编辑器：指令导出当前区域方块为 .rs 结构文件。
        if command.trim_start().starts_with("/testworld_export") {
            let mut out = ReplyFrames::new();
            let rest = command.trim_start().trim_start_matches('/');
            let args: Vec<&str> = rest.split_whitespace().skip(1).collect();
            let msg = if !self.test_world_editor.load(std::sync::atomic::Ordering::Relaxed)
                && !self.is_operator_player(uuid)
            {
                "该命令仅在测试世界编辑器模式或 OP 下可用".to_string()
            } else {
                match self.export_test_world_rs(&args) {
                    Ok(msg) => msg,
                    Err(err) => format!("导出失败：{err}"),
                }
            };
            Self::system_msg(&mut out, &msg);
            return out;
        }
        // `/locate [structure] <结构名>`：对齐原版 `/locate structure` 的确定性结构查询。
        {
            let mut tokens = command
                .trim_start()
                .trim_start_matches('/')
                .split_whitespace();
            if tokens
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("locate"))
            {
                let mut out = ReplyFrames::new();
                let mut args: Vec<&str> = tokens.collect();
                if args
                    .first()
                    .is_some_and(|arg| arg.eq_ignore_ascii_case("structure"))
                {
                    args.remove(0);
                }
                let Some(raw) = args.first().copied() else {
                    Self::system_msg(&mut out, "用法：/locate [structure] <结构名>");
                    return out;
                };
                let Some(set_id) = crate::locate::normalize_structure_set_id(raw) else {
                    Self::system_msg(&mut out, &format!("未知结构：{raw}"));
                    return out;
                };
                let origin = self.command_origin(uuid);
                let dimension = self
                    .dimension_of(uuid)
                    .unwrap_or_else(|| OVERWORLD.to_string());
                let found = crate::locate::locate_structure(
                    self.seed_for_tests(),
                    &dimension,
                    set_id,
                    origin.0.floor() as i32,
                    origin.2.floor() as i32,
                    crate::locate::DEFAULT_SEARCH_RADIUS,
                );
                match found {
                    Some((x, z)) => {
                        let distance = ((x as f64 - origin.0).powi(2)
                            + (z as f64 - origin.2).powi(2))
                            .sqrt()
                            .floor() as i64;
                        Self::system_msg(
                            &mut out,
                            &format!("最近结构 {set_id} 位于 ({x}, ~, {z})，距离 {distance} 格"),
                        );
                    }
                    None => Self::system_msg(
                        &mut out,
                        &format!(
                            "在 {} 格范围内未找到结构 {set_id}",
                            crate::locate::DEFAULT_SEARCH_RADIUS
                        ),
                    ),
                }
                return out;
            }
        }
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
        let origin = self.command_origin(uuid);
        let parsed = commands::parse_with_context(command, origin);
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
                | Command::SetBlock { .. }
                | Command::Kill { target: Some(_) }
        );
        if requires_op && !self.check_command_permission(uuid, command) {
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
                let names: Vec<String> = self.players.fold_shards(Vec::new(), |mut out, players| {
                    out.extend(players.values().map(|session| {
                        if session.username.is_empty() {
                            "Player".to_string()
                        } else {
                            session.username.clone()
                        }
                    }));
                    out
                });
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
                        let players = self.players.lock_shard(uuid);
                        players.get(uuid).map(|s| s.game_mode.name())
                    };
                    Self::system_msg(
                        &mut out,
                        &format!("当前游戏模式：{}", current.unwrap_or("unknown")),
                    );
                }
            },
            Command::Teleport { target, x, y, z } => {
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    Self::system_msg(&mut out, "坐标无效");
                } else {
                    match self.resolve_command_targets(target.as_deref(), uuid, origin) {
                        Ok(targets) if targets.is_empty() => {
                            Self::system_msg(&mut out, "没有匹配的玩家");
                        }
                        Ok(targets) => {
                            for target in targets {
                                let frames = self.teleport_for(&target, x, y, z);
                                if frames.is_empty() {
                                    Self::system_msg(&mut out, "未找到玩家会话");
                                } else {
                                    self.deliver_to_player(uuid, &target, &frames, &mut out);
                                    if target == *uuid {
                                        Self::system_msg(
                                            &mut out,
                                            &format!("已传送至 ({x:.1}, {y:.1}, {z:.1})"),
                                        );
                                    } else {
                                        Self::system_msg(
                                            &mut out,
                                            &format!(
                                                "已将 {} 传送至 ({x:.1}, {y:.1}, {z:.1})",
                                                self.actor_name(&target)
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                        Err(message) => Self::system_msg(&mut out, &message),
                    }
                }
            }
            Command::Give { target, item, count } => {
                let name = commands::normalize_item_name(&item);
                match self.registry.item_id(&name) {
                    Some(item_id) => {
                        match self.resolve_command_targets(target.as_deref(), uuid, origin) {
                            Ok(targets) if targets.is_empty() => {
                                Self::system_msg(&mut out, "没有匹配的玩家");
                            }
                            Ok(targets) => {
                                for target in targets {
                                    let mut players = self.players.lock_shard(&target);
                                    if let Some(session) = players.get_mut(&target) {
                                        let leftover = session.inventory.add_item(item_id, count);
                                        let added = count - leftover;
                                        let frames = Self::inventory_frames(&session.inventory);
                                        drop(players);
                                        self.deliver_to_player(uuid, &target, &frames, &mut out);
                                        Self::system_msg(
                                            &mut out,
                                            &format!("已给予 {name} ×{added}（剩余未放入 {leftover}）"),
                                        );
                                    } else {
                                        Self::system_msg(&mut out, "未找到玩家会话");
                                    }
                                }
                            }
                            Err(message) => Self::system_msg(&mut out, &message),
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
            Command::Kill { target } => {
                match self.resolve_command_targets(target.as_deref(), uuid, origin) {
                    Ok(targets) => {
                        for target in targets {
                            let mut frames = ReplyFrames::new();
                            let mut death_event = None;
                            {
                                let mut players = self.players.lock_shard(&target);
                                if let Some(session) = players.get_mut(&target) {
                                    if !session.survival.dead {
                                        session.survival.damage(MAX_HEALTH);
                                    }
                                    let (sync, death) =
                                        self.prepare_survival_sync(&target, session);
                                    frames.extend(sync);
                                    death_event = death;
                                }
                            }
                            self.deliver_to_player(uuid, &target, &frames, &mut out);
                            let mut death_out = ReplyFrames::new();
                            self.apply_death_event(&target, death_event, &mut death_out);
                            self.deliver_to_player(uuid, &target, &death_out, &mut out);
                        }
                        if let Some(raw) = target.as_deref()
                            && let Some(selector) = commands::parse_selector(raw)
                            && selector.kind == commands::TargetKind::AllEntities
                        {
                            let type_filter = selector
                                .args
                                .iter()
                                .find(|(key, _)| key == "type")
                                .map(|(_, value)| value.as_str());
                            let include_mobs = match type_filter {
                                None => true,
                                Some(value) if value == "player" || value == "minecraft:player" => {
                                    false
                                }
                                Some(_) => true,
                            };
                            if include_mobs {
                                let removed = self.kill_mobs(uuid, type_filter, &mut out);
                                Self::system_msg(&mut out, &format!("已清除 {removed} 个生物"));
                            }
                        }
                    }
                    Err(message) => Self::system_msg(&mut out, &message),
                }
            }
            Command::Clear => {
                let mut players = self.players.lock_shard(uuid);
                if let Some(session) = players.get_mut(uuid) {
                    session.inventory.clear();
                    out.extend(Self::inventory_frames(&session.inventory));
                    drop(players);
                    Self::system_msg(&mut out, "已清空背包");
                }
            }
            Command::XpAdd(amount) => {
                let mut players = self.players.lock_shard(uuid);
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
                let mut players = self.players.lock_shard(uuid);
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
                    let players = self.players.lock_shard(uuid);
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
                    let targets = match self.resolve_command_targets(player.as_deref(), uuid, origin)
                    {
                        Ok(targets) => targets,
                        Err(message) => {
                            Self::system_msg(&mut out, &message);
                            return out;
                        }
                    };
                    if targets.is_empty() {
                        Self::system_msg(&mut out, "没有匹配的玩家");
                    } else {
                        for target in targets {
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
                    }
                }
                commands::EffectAction::Clear(player) => {
                    let targets = match self.resolve_command_targets(player.as_deref(), uuid, origin)
                    {
                        Ok(targets) => targets,
                        Err(message) => {
                            Self::system_msg(&mut out, &message);
                            return out;
                        }
                    };
                    if targets.is_empty() {
                        Self::system_msg(&mut out, "没有匹配的玩家");
                    } else {
                        for target in targets {
                            let frames = self.clear_effects(&target);
                            self.deliver_to_player(uuid, &target, &frames, &mut out);
                            Self::system_msg(
                                &mut out,
                                &format!("已清除 {} 的状态效果", self.actor_name(&target)),
                            );
                        }
                    }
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
                let targets = match self.resolve_command_targets(target.as_deref(), uuid, origin) {
                    Ok(targets) => targets,
                    Err(message) => {
                        Self::system_msg(&mut out, &message);
                        return out;
                    }
                };
                if targets.is_empty() {
                    Self::system_msg(&mut out, "没有匹配的玩家");
                } else {
                    for target_uuid in targets {
                        if self.enchant_selected(&target_uuid, &name, level) {
                            let frames = {
                                let players = self.players.lock_shard(&target_uuid);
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
                                &format!(
                                    "无法将 {name} 应用到 {} 的选中物品",
                                    self.actor_name(&target_uuid)
                                ),
                            );
                        }
                    }
                }
            }
            Command::WorldBorder(action) => {
                self.apply_world_border_action(uuid, action, &mut out);
            }
            Command::SpawnPoint { position } => {
                let mut players = self.players.lock_shard(uuid);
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
            Command::Summon { name, position, relative } => {
                let Some((entity_type, hostile, max_health)) = spawning::mob_kind_by_name(&name)
                else {
                    Self::system_msg(&mut out, &format!("未知生物：{name}"));
                    return out;
                };
                // 显式绝对方块坐标 +0.5 对齐方块中心（兼容既有语义）；
                // 含 `~` 的相对坐标按原版精确世界坐标生成，不再额外偏移。
                let ((x, y, z), center_offset) = match position {
                    Some(pos) => (pos, if relative { 0.0 } else { 0.5 }),
                    None => {
                        let pos = {
                            let players = self.players.lock_shard(uuid);
                            players.get(uuid).map(|s| {
                                let yaw = (s.yaw as f64).to_radians();
                                (
                                    s.position.0 + yaw.sin() * 3.0,
                                    s.position.1,
                                    s.position.2 - yaw.cos() * 3.0,
                                )
                            })
                        };
                        (pos.unwrap_or((8.5, 64.0, 8.5)), 0.0)
                    }
                };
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
                    x: x + center_offset,
                    y,
                    z: z + center_offset,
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
            Command::SetBlock { x, y, z, block } => {
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    Self::system_msg(&mut out, "坐标无效");
                    return out;
                }
                let name = commands::normalize_block_name(&block);
                let Some(state_id) = self.registry.block_state_id(&name) else {
                    Self::system_msg(&mut out, &format!("未知方块：{name}"));
                    return out;
                };
                let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                // `set_block_in` 返回 None 既可能是坐标/区块无效，也可能是目标已是同一方块
                // （set_block_raw 无变更返回 false）。先按世界高度与区块加载状态区分，
                // 使 `/setblock ... air` 清空空气格是合法无操作而非“方块坐标无效”。
                let in_height = (crate::codec::MIN_Y..crate::codec::MIN_Y + crate::codec::CHUNK_HEIGHT)
                    .contains(&by);
                if !in_height
                    || self
                        .chunk_in(OVERWORLD, bx.div_euclid(16), bz.div_euclid(16))
                        .is_err()
                    || self.get_block_in(OVERWORLD, bx, by, bz).is_none()
                {
                    Self::system_msg(&mut out, "方块坐标无效");
                    return out;
                }
                let _ = self.set_block_in(OVERWORLD, bx, by, bz, state_id);
                let frames = vec![(
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((bx, by, bz), state_id),
                )];
                self.deliver_frames_in_dimension(uuid, OVERWORLD, &frames, &mut out);
                Self::system_msg(&mut out, &format!("已将 ({bx}, {by}, {bz}) 设置为 {name}"));
            }
            Command::Unknown(message) => {
                Self::system_msg(&mut out, &message);
            }
        }
        out
    }

    pub(super) fn teleport_for(&self, uuid: &Uuid, x: f64, y: f64, z: f64) -> ReplyFrames {
        let (yaw, pitch, cx, cz) = {
            let mut players = self.players.lock_shard(uuid);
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

#[cfg(test)]
mod tests {
    use super::*;
    use super::tests_common::{TEST_LOCK, frame_count, move_player, system_texts, test_world};
    use crate::menus::Menus;

    fn setup_players() -> (Arc<PlayWorld>, Uuid, Uuid, Uuid) {
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(901);
        let bob = Uuid::from_u128(902);
        let carol = Uuid::from_u128(903);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&carol, "Carol");
        for uuid in [alice, bob, carol] {
            let name = world.actor_name(&uuid);
            world.set_operator_for(Some(uuid), &name, true);
        }
        (world, alice, bob, carol)
    }

    fn place(world: &PlayWorld, uuid: &Uuid, x: f64, y: f64, z: f64) {
        world.handle_inbound_for(uuid, &move_player(x, y, z, true));
    }

    fn item_count(session: &PlayerSession, item_id: u32) -> i32 {
        session
            .inventory
            .slots
            .iter()
            .filter(|slot| slot.item == item_id)
            .map(|slot| slot.count)
            .sum()
    }

    fn broadcast_frames(world: &PlayWorld, uuid: &Uuid, packet: &'static str) -> Vec<Vec<u8>> {
        world
            .broadcasts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .map(|queue| {
                queue
                    .iter()
                    .flat_map(|frames| frames.iter().filter(|(id, _)| *id == packet).map(|(_, p)| p.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn relative_coordinates_use_executor_position_exactly() {
        let _guard = TEST_LOCK.lock().unwrap();
        let (world, alice, bob, _) = setup_players();
        place(&world, &alice, 10.5, 64.0, -3.25);
        place(&world, &bob, 20.5, 70.0, 5.5);
        assert_eq!(world.session_snapshot(&alice).unwrap().position, (10.5, 64.0, -3.25));
        assert_eq!(world.session_snapshot(&bob).unwrap().position, (20.5, 70.0, 5.5));

        // /tp ~1.5 ~-0.5 ~-2 在原版中精确加到执行者坐标上。
        let frames = world.execute_command_for(&alice, "/tp ~1.5 ~-0.5 ~-2");
        assert_eq!(world.session_snapshot(&alice).unwrap().position, (12.0, 63.5, -5.25));
        assert_eq!(world.session_snapshot(&bob).unwrap().position, (20.5, 70.0, 5.5));
        assert!(system_texts(&frames).iter().any(|text| text.contains("已传送至")));

        // 含 ~ 的 /summon 使用精确世界坐标，不做方块中心 +0.5 偏移。
        world.execute_command_for(&alice, "/summon zombie ~ ~ ~");
        world.execute_command_for(&alice, "/summon zombie ~2 ~ ~-1");
        // 绝对方块坐标仍保持既有 +0.5 中心对齐语义。
        world.execute_command_for(&alice, "/summon zombie 8 64 8");
        let mobs = world.natural_mobs.snapshot_all();
        assert_eq!(mobs.len(), 3);
        assert!(mobs.iter().any(|mob| (mob.x, mob.y, mob.z) == (12.0, 63.5, -5.25)));
        assert!(mobs.iter().any(|mob| (mob.x, mob.y, mob.z) == (14.0, 63.5, -6.25)));
        assert!(mobs.iter().any(|mob| (mob.x, mob.y, mob.z) == (8.5, 64.0, 8.5)));

        // /setblock ~ ~-1 ~ 以执行者坐标 (12.0, 63.5, -5.25) 取整为 (12, 62, -6)。
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let frames = world.execute_command_for(&alice, "/setblock ~ ~-1 ~ stone");
        assert_eq!(world.get_block_in(OVERWORLD, 12, 62, -6), Some(stone));
        assert_eq!(world.get_block_in(OVERWORLD, 12, 63, -6), Some(AIR_STATE_ID as u32));
        assert!(frames.iter().any(|(id, payload)| {
            *id == PACKET_BLOCK_UPDATE && *payload == block_update_payload((12, 62, -6), stone)
        }));

        // 控制台基准固定为出生点 (8.5, 64.0, 8.5)。
        world.execute_console_command("summon zombie ~ ~ ~");
        let mobs = world.natural_mobs.snapshot_all();
        assert_eq!(mobs.len(), 4);
        assert!(mobs.iter().any(|mob| (mob.x, mob.y, mob.z) == (8.5, 64.0, 8.5)));

        let mut lines = world.execute_console_command("setblock ~1.5 ~-1 ~-2 stone");
        assert!(lines.pop().unwrap().contains("(10, 63, 6)"));
        assert_eq!(world.get_block_in(OVERWORLD, 10, 63, 6), Some(stone));
    }

    #[test]
    fn selectors_expand_to_exact_player_sets_and_sync_every_player() {
        let _guard = TEST_LOCK.lock().unwrap();
        let (world, alice, bob, carol) = setup_players();
        place(&world, &alice, 8.5, 64.0, 8.5);
        place(&world, &bob, 10.5, 64.0, 8.5);
        place(&world, &carol, 20.5, 64.0, 8.5);

        let strength = effects::effect_id("strength").unwrap();
        let regen = effects::effect_id("regeneration").unwrap();
        let frames = world.execute_command_for(&alice, "/effect give @a strength 30 2");
        for uuid in [alice, bob, carol] {
            assert_eq!(
                world.effect_snapshot(&uuid),
                vec![effects::ActiveEffect {
                    effect_id: strength,
                    amplifier: 2,
                    remaining_ticks: 600,
                }],
                "player {uuid} must receive @a strength"
            );
        }
        assert_eq!(frame_count(&frames, PACKET_UPDATE_MOB_EFFECT), 1);
        assert_eq!(broadcast_frames(&world, &bob, PACKET_UPDATE_MOB_EFFECT).len(), 1);
        assert_eq!(broadcast_frames(&world, &carol, PACKET_UPDATE_MOB_EFFECT).len(), 1);
        assert_eq!(
            system_texts(&frames),
            vec![
                "已给予 Alice 状态效果 strength（30 秒，等级 2）",
                "已给予 Bob 状态效果 strength（30 秒，等级 2）",
                "已给予 Carol 状态效果 strength（30 秒，等级 2）",
            ]
        );

        // /effect clear @a 精确清除全部 3 位玩家，并向各自下发 remove_mob_effect。
        let frames = world.execute_command_for(&alice, "/effect clear @a");
        for uuid in [alice, bob, carol] {
            assert!(world.effect_snapshot(&uuid).is_empty());
        }
        assert_eq!(frame_count(&frames, PACKET_REMOVE_MOB_EFFECT), 1);
        assert_eq!(broadcast_frames(&world, &bob, PACKET_REMOVE_MOB_EFFECT).len(), 1);
        assert_eq!(broadcast_frames(&world, &carol, PACKET_REMOVE_MOB_EFFECT).len(), 1);

        // @s 只指向执行者 Bob，不波及 Alice/Carol。
        let before_alice = broadcast_frames(&world, &alice, PACKET_UPDATE_MOB_EFFECT).len();
        let before_carol = broadcast_frames(&world, &carol, PACKET_UPDATE_MOB_EFFECT).len();
        let frames = world.execute_command_for(&bob, "/effect give @s regeneration 10 1");
        assert_eq!(
            world.effect_snapshot(&bob),
            vec![effects::ActiveEffect {
                effect_id: regen,
                amplifier: 1,
                remaining_ticks: 200,
            }]
        );
        assert!(world.effect_snapshot(&alice).is_empty());
        assert!(world.effect_snapshot(&carol).is_empty());
        assert_eq!(frame_count(&frames, PACKET_UPDATE_MOB_EFFECT), 1);
        assert_eq!(broadcast_frames(&world, &alice, PACKET_UPDATE_MOB_EFFECT).len(), before_alice);
        assert_eq!(broadcast_frames(&world, &carol, PACKET_UPDATE_MOB_EFFECT).len(), before_carol);

        // /tp @a ~ ~ ~ 使用执行者 Alice 坐标 (30.5, 64.0, 8.5) 作为绝对目标。
        place(&world, &alice, 30.5, 64.0, 8.5);
        let frames = world.execute_command_for(&alice, "/tp @a ~ ~ ~");
        for uuid in [alice, bob, carol] {
            assert_eq!(world.session_snapshot(&uuid).unwrap().position, (30.5, 64.0, 8.5));
        }
        assert_eq!(frame_count(&frames, PACKET_PLAYER_POSITION), 1);
        assert_eq!(broadcast_frames(&world, &bob, PACKET_PLAYER_POSITION).len(), 1);
        assert_eq!(broadcast_frames(&world, &carol, PACKET_PLAYER_POSITION).len(), 1);

        // /give @p 从控制台出生点基准选取最近的 Bob。
        place(&world, &alice, 50.5, 64.0, 8.5);
        place(&world, &bob, 8.5, 64.0, 8.5);
        place(&world, &carol, 20.5, 64.0, 8.5);
        // 先清空默认石头背包再验证 /give @p。
        world.execute_command_for(&bob, "/clear");
        let diamond = world.registry.item_id("minecraft:diamond").unwrap();
        world.execute_console_command("give @p diamond 5");
        assert_eq!(item_count(&world.session_snapshot(&bob).unwrap(), diamond), 5);
        assert_eq!(item_count(&world.session_snapshot(&alice).unwrap(), diamond), 0);
        assert_eq!(item_count(&world.session_snapshot(&carol).unwrap(), diamond), 0);

        // 选择器参数 [distance=..2] 以执行者坐标为准，精确筛选 2 格内的 Alice(0) 与 Bob(1)，不含 Carol(10)。
        place(&world, &alice, 30.5, 64.0, 8.5);
        place(&world, &bob, 31.5, 64.0, 8.5);
        place(&world, &carol, 20.5, 64.0, 8.5);
        world.execute_command_for(&alice, "/effect give @a[distance=..2] strength 30 2");
        assert!(world.effect_snapshot(&alice).iter().any(|e| e.effect_id == strength));
        assert!(world.effect_snapshot(&bob).iter().any(|e| e.effect_id == strength));
        assert!(world.effect_snapshot(&carol).is_empty());

        // /kill @e 击杀全部在线玩家并清理自然生物，且每个玩家收到死亡同步帧。
        world.execute_command_for(&alice, "/summon zombie ~ ~ ~");
        assert_eq!(world.natural_mobs.snapshot_all().len(), 1);
        let frames = world.execute_command_for(&alice, "/kill @e");
        for uuid in [alice, bob, carol] {
            assert!(world.session_snapshot(&uuid).unwrap().survival.dead);
        }
        let dying_mobs = world.natural_mobs.snapshot_all();
        assert_eq!(dying_mobs.len(), 1);
        assert!(world.natural_mobs.is_dead(OVERWORLD, dying_mobs[0].entity_id));
        assert_eq!(
            world.natural_mobs.death_time(OVERWORLD, dying_mobs[0].entity_id),
            Some(0),
            "/kill @e 后自然生物进入 20 tick 死亡动画保留期"
        );
        assert_eq!(frame_count(&frames, PACKET_SET_HEALTH), 1);
        assert_eq!(broadcast_frames(&world, &bob, PACKET_SET_HEALTH).len(), 1);
        assert_eq!(broadcast_frames(&world, &carol, PACKET_SET_HEALTH).len(), 1);
    }

    #[test]
    fn console_and_chat_commands_share_parser_and_execution() {
        let _guard = TEST_LOCK.lock().unwrap();
        let (world, alice, bob, carol) = setup_players();
        place(&world, &alice, 12.5, 64.0, -2.25);

        // 控制台 @s 报错，游戏内 @s 只影响执行者。
        let console_self = world.execute_console_command("effect give @s strength 30 2");
        assert!(console_self.iter().any(|line| line.contains("@s")));
        let strength = effects::effect_id("strength").unwrap();
        let frames = world.execute_command_for(&alice, "/effect give @s strength 30 2");
        assert_eq!(
            world.effect_snapshot(&alice),
            vec![effects::ActiveEffect {
                effect_id: strength,
                amplifier: 2,
                remaining_ticks: 600,
            }]
        );
        assert!(world.effect_snapshot(&bob).is_empty());
        assert_eq!(frame_count(&frames, PACKET_UPDATE_MOB_EFFECT), 1);

        // 同一条相对坐标命令由控制台和玩家执行时，解析逻辑相同而基准不同。
        let console_parsed = commands::parse("summon zombie ~1.5 ~ ~-2");
        let alice_parsed =
            commands::parse_with_context("/summon zombie ~1.5 ~ ~-2", world.command_origin(&alice));
        assert_eq!(
            console_parsed,
            commands::Command::Summon {
                name: "zombie".into(),
                position: Some((10.0, 64.0, 6.5)),
                relative: true,
            }
        );
        assert_eq!(
            alice_parsed,
            commands::Command::Summon {
                name: "zombie".into(),
                position: Some((14.0, 64.0, -4.25)),
                relative: true,
            }
        );
        world.execute_console_command("summon zombie ~1.5 ~ ~-2");
        world.execute_command_for(&alice, "/summon zombie ~1.5 ~ ~-2");
        let mobs = world.natural_mobs.snapshot_all();
        assert_eq!(mobs.len(), 2);
        assert!(mobs.iter().any(|mob| (mob.x, mob.y, mob.z) == (10.0, 64.0, 6.5)));
        assert!(mobs.iter().any(|mob| (mob.x, mob.y, mob.z) == (14.0, 64.0, -4.25)));

        // 非坐标全局命令在两种入口下回显与结果完全一致。
        let console_time = world.execute_console_command("time set 1000");
        let chat_time = system_texts(&world.execute_command_for(&alice, "/time set 1000"));
        assert_eq!(console_time, chat_time);
        assert_eq!(console_time, vec!["时间已设置为 1000"]);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 1000);

        let console_rule = world.execute_console_command("gamerule keepInventory true");
        let chat_rule = system_texts(&world.execute_command_for(&alice, "/gamerule keepInventory true"));
        assert_eq!(console_rule, chat_rule);
        assert_eq!(console_rule, vec!["keepInventory 已设置为 true"]);
        assert_eq!(world.rules_snapshot().get_gamerule("keepInventory"), Some(true));

        // 控制台执行 @a 时，所有在线玩家都收到同步帧（执行者为 Server，全部走广播队列）。
        let messages = world.execute_console_command("effect give @a strength 30 2");
        assert_eq!(messages.len(), 3, "console @a messages: {messages:?}");
        assert!(messages.iter().any(|line| line.contains("Alice")));
        assert!(messages.iter().any(|line| line.contains("Bob")));
        assert!(messages.iter().any(|line| line.contains("Carol")));
        assert_eq!(broadcast_frames(&world, &alice, PACKET_UPDATE_MOB_EFFECT).len(), 1);
        assert_eq!(broadcast_frames(&world, &bob, PACKET_UPDATE_MOB_EFFECT).len(), 1);
        assert_eq!(broadcast_frames(&world, &carol, PACKET_UPDATE_MOB_EFFECT).len(), 1);
        assert_eq!(
            world.effect_snapshot(&bob),
            vec![effects::ActiveEffect {
                effect_id: strength,
                amplifier: 2,
                remaining_ticks: 600,
            }]
        );
    }

    /// 验证玩家命令外层包裹执行者守卫并在返回时回收，控制台/RCON 不包裹。
    #[test]
    fn command_executor_bridge_wraps_only_player_commands() {
        use std::sync::atomic::AtomicUsize;

        static ACTIVE: AtomicUsize = AtomicUsize::new(0);
        static LAST_CLIENT: Mutex<Option<String>> = Mutex::new(None);
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                ACTIVE.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _ = PlayWorld::install_command_executor_bridge(|client| {
            ACTIVE.fetch_add(1, Ordering::SeqCst);
            *LAST_CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(client.to_string());
            Box::new(Restore)
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(931);
        let before = ACTIVE.load(Ordering::SeqCst);
        let _ = world.execute_command_for(&alice, "version");
        assert_eq!(ACTIVE.load(Ordering::SeqCst), before);
        assert_eq!(
            LAST_CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_deref(),
            Some(alice.to_string().as_str())
        );
        let _ = world.execute_console_command("version");
        assert_eq!(ACTIVE.load(Ordering::SeqCst), before);
        assert_eq!(
            LAST_CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_deref(),
            Some(alice.to_string().as_str())
        );
    }
}
