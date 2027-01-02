//! `/time set|add|query` 参数解析、原版响应文本与 Tab 候选。
//!
//! 响应文案对齐 Minecraft Java Edition `commands.time.*`：
//! - `Set the time to <ticks>`
//! - `Added <delta> to the time`
//! - `The time is <value>`

use crate::clock::{TimePreset, TimeQuery, WorldClock};

/// 命令名。
pub const COMMAND_NAME: &str = "time";
/// 用法文本（兼容既有 `commands.rs` 的 `/time` 提示并扩展 `query` 维度）。
pub const USAGE: &str =
    "/time set <day|noon|night|midnight|ticks> | add <ticks> | query [day|daytime|game]";
/// 简短描述（供 `ServerCommand` 列表展示）。
pub const DESCRIPTION: &str = "Change or query the world time";

/// 解析后的 `/time` 指令动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeAction {
    /// `/time set <preset|ticks>`
    Set(TimePreset),
    /// `/time add <delta>`
    Add(i64),
    /// `/time query [day|daytime|game]`（无参数默认 `daytime`）
    Query(TimeQuery),
    /// 参数错误，返回 [`USAGE`]。
    Usage,
}

/// 解析去命令名后的 argv。
#[must_use]
pub fn parse_args(args: &[&str]) -> TimeAction {
    let Some(subcommand) = args.first() else {
        return TimeAction::Query(TimeQuery::DayTime);
    };
    match subcommand.to_ascii_lowercase().as_str() {
        "set" => args
            .get(1)
            .and_then(|raw| TimePreset::parse(raw))
            .map_or(TimeAction::Usage, TimeAction::Set),
        "add" => args
            .get(1)
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .map_or(TimeAction::Usage, TimeAction::Add),
        "query" => match args.get(1) {
            None => TimeAction::Query(TimeQuery::DayTime),
            Some(raw) => TimeQuery::parse(raw).map_or(TimeAction::Usage, TimeAction::Query),
        },
        _ => TimeAction::Usage,
    }
}

/// 在给定时钟上执行动作并返回原版响应文本。
#[must_use]
pub fn execute(clock: &mut WorldClock, action: TimeAction) -> String {
    match action {
        TimeAction::Set(preset) => {
            let day_time = clock.set(preset);
            format!("Set the time to {day_time}")
        }
        TimeAction::Add(delta) => {
            clock.add(delta);
            format!("Added {delta} to the time")
        }
        TimeAction::Query(kind) => format!("The time is {}", clock.query(kind)),
        TimeAction::Usage => USAGE.to_string(),
    }
}

/// 便捷入口：解析并执行一行 `/time` 参数。
#[must_use]
pub fn handle(clock: &mut WorldClock, args: &[&str]) -> String {
    execute(clock, parse_args(args))
}

/// 注册到 [`qexed_sdk_core::ServerCommand::with_arg_candidates`] 的 Tab 候选函数。
///
/// `completed` 含命令名（与 `ServerCommandRegistry::suggestions` 一致），`token` 为当前
/// 输入前缀；返回按前缀过滤后的候选列表（注册表会再次过滤，幂等）。
#[must_use]
pub fn arg_candidates(completed: &[&str], token: &str, _players: &[String]) -> Vec<String> {
    let pool: &[&str] = match completed.len() {
        0 | 1 => &["set", "add", "query"],
        2 if completed[1].eq_ignore_ascii_case("set") => {
            &["day", "noon", "night", "midnight"]
        }
        2 if completed[1].eq_ignore_ascii_case("query") => &["day", "daytime", "game"],
        _ => &[],
    };
    let needle = token.trim().to_ascii_lowercase();
    pool.iter()
        .filter(|candidate| candidate.starts_with(&needle))
        .map(|candidate| (*candidate).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{PRESET_DAY, TICKS_PER_DAY};

    #[test]
    fn parses_all_subcommands() {
        assert_eq!(parse_args(&[]), TimeAction::Query(TimeQuery::DayTime));
        assert_eq!(parse_args(&["SET", "noon"]), TimeAction::Set(TimePreset::Noon));
        assert_eq!(parse_args(&["add", "-1200"]), TimeAction::Add(-1200));
        assert_eq!(parse_args(&["query", "DAY"]), TimeAction::Query(TimeQuery::Day));
        assert_eq!(parse_args(&["set"]), TimeAction::Usage);
        assert_eq!(parse_args(&["add", "x"]), TimeAction::Usage);
        assert_eq!(parse_args(&["query", "nope"]), TimeAction::Usage);
        assert_eq!(parse_args(&["unknown"]), TimeAction::Usage);
    }

    #[test]
    fn vanilla_response_text() {
        let mut clock = WorldClock::new(TICKS_PER_DAY + 6000);
        assert_eq!(handle(&mut clock, &["set", "day"]), "Set the time to 1000");
        assert_eq!(clock.game_time(), TICKS_PER_DAY + PRESET_DAY);
        assert_eq!(handle(&mut clock, &["add", "100"]), "Added 100 to the time");
        assert_eq!(handle(&mut clock, &["query"]), "The time is 1100");
        assert_eq!(handle(&mut clock, &["query", "day"]), "The time is 1");
        assert_eq!(
            handle(&mut clock, &["query", "game"]),
            format!("The time is {}", TICKS_PER_DAY + 1100)
        );
        assert_eq!(handle(&mut clock, &["bogus"]), USAGE);
    }

    #[test]
    fn tab_candidates_follow_subcommands() {
        let players = vec!["Alice".to_string()];
        assert_eq!(
            arg_candidates(&["time"], "", &players),
            vec!["set", "add", "query"]
        );
        assert_eq!(arg_candidates(&["time"], "s", &players), vec!["set"]);
        assert_eq!(
            arg_candidates(&["time", "set"], "", &players),
            vec!["day", "noon", "night", "midnight"]
        );
        assert_eq!(
            arg_candidates(&["TIME", "SET"], "n", &players),
            vec!["noon", "night"]
        );
        assert_eq!(
            arg_candidates(&["time", "query"], "", &players),
            vec!["day", "daytime", "game"]
        );
        assert!(arg_candidates(&["time", "add"], "", &players).is_empty());
    }
}
