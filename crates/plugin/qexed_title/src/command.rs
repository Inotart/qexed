//! `/title <targets> title|subtitle|actionbar <text> | times <fadeIn> <stay> <fadeOut> | clear | reset`
//! 解析、原版响应文案与 Tab 候选。
//!
//! 26.4.1 `net.minecraft.server.commands.TitleCommand` 结构（`javap -c -p` 核实）：
//! - `title <targets: EntityArgument.players()>`，权限 `CommandPermissionLevels.LEVEL_GAMEMASTERS`；
//! - 子命令 `title|subtitle|actionbar <title: ComponentArgument.textComponent()>`；
//! - `times <fadeIn|stay|fadeOut: TimeArgument.time(0)>`（单位 `t`/`s`/`d`，默认 `t`，非负）；
//! - `clear`（`ClientboundClearTitlesPacket(false)`）与 `reset`（`ClientboundClearTitlesPacket(true)`）。
//!
//! 响应文案来自 `assets/minecraft/lang/en_us.json` 的 `commands.title.*` 与
//! `CommandResponseTracker`（单个目标用目标名，其余用 `<n> players`）。
//! 目标选择器由 [`TargetResolver`] 占位接口委托核心目标解析展开，组件文本以
//! [`serde_json::Value`] 接收，不做富文本 GUI 渲染。

use serde_json::Value;

use crate::codec::validate_component;
use crate::title::{TitleKind, TitleTimes};

/// 命令名。
pub const COMMAND_NAME: &str = "title";
/// 用法文本。
pub const USAGE: &str =
    "/title <targets> title|subtitle|actionbar <component> | times <fadeIn> <stay> <fadeOut> | clear | reset";
/// 简短描述（供 `ServerCommand` 列表展示）。
pub const DESCRIPTION: &str = "Control the display of titles on the screen";

/// 选择器 / 玩家名目标（原版 `EntityArgument.players()` 的占位表示）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleTarget {
    /// `@a`：全部在线玩家。
    AllPlayers,
    /// `@s`：命令执行者。
    SelfPlayer,
    /// `@p`：最近玩家（无位置信息时由核心选择器解析决定）。
    NearestPlayer,
    /// `@r`：随机玩家（由核心选择器解析决定）。
    RandomPlayer,
    /// 玩家名或 `@e[...]` 等扩展选择器，原样交由核心解析。
    Named(String),
}

impl TitleTarget {
    /// 解析目标 token；拒绝空串与未知 `@` 选择器。
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        match trimmed.to_ascii_lowercase().as_str() {
            "@a" => Some(Self::AllPlayers),
            "@s" => Some(Self::SelfPlayer),
            "@p" => Some(Self::NearestPlayer),
            "@r" => Some(Self::RandomPlayer),
            _ if trimmed.starts_with('@') => {
                // 仅允许 `@e[...]` 扩展选择器交由核心目标解析，其余未知选择器拒绝。
                let trimmed_lower = trimmed.to_ascii_lowercase();
                (trimmed_lower.starts_with("@e[") && trimmed_lower.ends_with(']'))
                    .then_some(Self::Named(trimmed_lower))
            }
            _ => (!trimmed.contains(char::is_whitespace)).then(|| Self::Named(trimmed.to_string())),
        }
    }

    /// 原始目标 token（用于占位解析与响应文案）。
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::AllPlayers => "@a",
            Self::SelfPlayer => "@s",
            Self::NearestPlayer => "@p",
            Self::RandomPlayer => "@r",
            Self::Named(name) => name.as_str(),
        }
    }
}

/// 目标解析占位接口：主会话/宿主可注入核心目标解析，将 `@a`/`@s`/`@p`/玩家名展开为具体玩家。
pub trait TargetResolver: Send + Sync {
    /// 将目标解析为具体玩家名列表；占位实现直接返回原 token。
    fn resolve(&self, target: &TitleTarget) -> Vec<String>;
}

/// 默认占位解析器（直接把目标 token 作为状态机键名，供无核心选择器时测试/使用）。
#[derive(Debug, Clone, Copy, Default)]
pub struct PlaceholderTargetResolver;

impl TargetResolver for PlaceholderTargetResolver {
    fn resolve(&self, target: &TitleTarget) -> Vec<String> {
        vec![target.as_str().to_string()]
    }
}

/// 解析后的 `/title` 动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleCommand {
    /// `title|subtitle|actionbar <component>`
    Show {
        /// 文本类别。
        kind: TitleKind,
        /// 原版组件 JSON。
        component: Value,
    },
    /// `times <fadeIn> <stay> <fadeOut>`
    Times {
        /// 动画时长。
        times: TitleTimes,
    },
    /// `clear`
    Clear,
    /// `reset`
    Reset,
}

/// 指令解析错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// 语法/子命令/参数个数错误，响应 `USAGE`。
    Usage,
    /// 表示目标的 token 非法。
    InvalidTarget,
    /// 组件 JSON 非法或超限。
    InvalidComponent,
    /// 时长非法或越界。
    InvalidTimes,
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage => f.write_str(USAGE),
            Self::InvalidTarget => f.write_str("Invalid target selector"),
            Self::InvalidComponent => f.write_str("Invalid title component JSON"),
            Self::InvalidTimes => f.write_str("Invalid title time (expected 0..=2147483647 ticks)"),
        }
    }
}

/// 解析去命令名后的 argv（不含 `title` 本身）。
pub fn parse_args(args: &[&str]) -> Result<(TitleTarget, TitleCommand), CommandError> {
    let target_raw = *args.first().ok_or(CommandError::Usage)?;
    let target = TitleTarget::parse(target_raw).ok_or(CommandError::InvalidTarget)?;
    let subcommand = args.get(1).ok_or(CommandError::Usage)?.to_ascii_lowercase();
    let rest = &args[2..];
    let action = match subcommand.as_str() {
        "title" | "subtitle" | "actionbar" => TitleCommand::Show {
            kind: TitleKind::parse(&subcommand).ok_or(CommandError::Usage)?,
            component: parse_component_arg(rest).ok_or(CommandError::InvalidComponent)?,
        },
        "times" => {
            if rest.len() != 3 {
                return Err(CommandError::Usage);
            }
            let fade_in = parse_ticks(rest[0]).ok_or(CommandError::InvalidTimes)?;
            let stay = parse_ticks(rest[1]).ok_or(CommandError::InvalidTimes)?;
            let fade_out = parse_ticks(rest[2]).ok_or(CommandError::InvalidTimes)?;
            TitleCommand::Times {
                times: TitleTimes::new(fade_in, stay, fade_out).ok_or(CommandError::InvalidTimes)?,
            }
        }
        "clear" if rest.is_empty() => TitleCommand::Clear,
        "reset" if rest.is_empty() => TitleCommand::Reset,
        _ => return Err(CommandError::Usage),
    };
    Ok((target, action))
}

/// 解析组件 JSON 参数；支持单 token 以及被空白拆开的多 token JSON 文本。
fn parse_component_arg(tokens: &[&str]) -> Option<Value> {
    if tokens.is_empty() {
        return None;
    }
    let joined = tokens.join(" ");
    let value: Value = serde_json::from_str(&joined).ok()?;
    validate_component(&value).then_some(value)
}

/// 解析 `TimeArgument.time(0)` 口径的 tick 值：支持 `t`/`s`/`d` 单位与小数四舍五入。
#[must_use]
pub fn parse_ticks(raw: &str) -> Option<i32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (number, unit) = match trimmed.chars().last() {
        Some(ch) if ch.is_ascii_alphabetic() => {
            let suffix = ch.to_ascii_lowercase();
            let factor = match suffix {
                't' => 1.0_f64,
                's' => 20.0_f64,
                'd' => 24_000.0_f64,
                _ => return None,
            };
            (&trimmed[..trimmed.len() - 1], factor)
        }
        _ => (trimmed, 1.0_f64),
    };
    let value = number.parse::<f64>().ok()?;
    if !value.is_finite() {
        return None;
    }
    let ticks = (value * unit).round();
    if ticks < 0.0 || ticks > f64::from(i32::MAX) {
        return None;
    }
    Some(ticks as i32)
}

/// 26.4.1 `commands.title.*` 原版响应文案（单目标用目标名，其余用 `<n> players`）。
#[must_use]
pub fn response_text(action: &TitleCommand, targets: &[String]) -> String {
    let (single, multiple) = match action {
        TitleCommand::Show {
            kind: TitleKind::Title,
            ..
        } => ("Showing new title for ", "Showing new title for "),
        TitleCommand::Show {
            kind: TitleKind::Subtitle,
            ..
        } => ("Showing new subtitle for ", "Showing new subtitle for "),
        TitleCommand::Show {
            kind: TitleKind::ActionBar,
            ..
        } => (
            "Showing new actionbar title for ",
            "Showing new actionbar title for ",
        ),
        TitleCommand::Times { .. } => (
            "Changed title display times for ",
            "Changed title display times for ",
        ),
        TitleCommand::Clear => ("Cleared titles for ", "Cleared titles for "),
        TitleCommand::Reset => ("Reset title options for ", "Reset title options for "),
    };
    if targets.len() == 1 {
        format!("{single}{}", targets[0])
    } else {
        format!("{multiple}{} players", targets.len())
    }
}

/// 注册到 [`qexed_sdk_core::ServerCommand::with_arg_candidates`] 的 Tab 候选函数。
///
/// `completed` 含命令名（与 `ServerCommandRegistry::suggestions` 一致），`token` 为当前前缀；
/// 目标参数位返回 `@a`/`@s`/`@p`/`@r` 与在线玩家名，子命令位返回六类子命令，
/// `times` 的时间参数位返回常用时长候选。
#[must_use]
pub fn arg_candidates(completed: &[&str], token: &str, players: &[String]) -> Vec<String> {
    const SUBCOMMANDS: &[&str] = &[
        "title",
        "subtitle",
        "actionbar",
        "times",
        "clear",
        "reset",
    ];
    const SELECTORS: &[&str] = &["@a", "@s", "@p", "@r"];
    const TICKS: &[&str] = &["0t", "10t", "20t", "70t", "0s", "1s", "3s", "1d"];

    let mut pool: Vec<String> = match completed.len() {
        0 | 1 => SELECTORS
            .iter()
            .copied()
            .map(str::to_string)
            .chain(players.iter().cloned())
            .collect(),
        2 => SUBCOMMANDS.iter().copied().map(str::to_string).collect(),
        3 if completed[2].eq_ignore_ascii_case("times") => {
            TICKS.iter().copied().map(str::to_string).collect()
        }
        4 | 5 if completed.get(2).is_some_and(|s| s.eq_ignore_ascii_case("times")) => {
            TICKS.iter().copied().map(str::to_string).collect()
        }
        _ => Vec::new(),
    };
    let needle = token.trim().to_ascii_lowercase();
    pool.sort();
    pool.into_iter()
        .filter(|candidate| candidate.to_ascii_lowercase().starts_with(&needle))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_all_six_subcommands_and_targets() {
        let (target, action) = parse_args(&["@a", "title", r#"{"text":"Hi"}"#]).unwrap();
        assert_eq!(target, TitleTarget::AllPlayers);
        assert_eq!(
            action,
            TitleCommand::Show {
                kind: TitleKind::Title,
                component: json!({"text": "Hi"})
            }
        );
        assert_eq!(
            parse_args(&["@s", "SUBTITLE", r#""Sub""#]),
            Ok((
                TitleTarget::SelfPlayer,
                TitleCommand::Show {
                    kind: TitleKind::Subtitle,
                    component: json!("Sub")
                }
            ))
        );
        assert_eq!(
            parse_args(&["@p", "actionbar", r#"["A", "B"]"#]),
            Ok((
                TitleTarget::NearestPlayer,
                TitleCommand::Show {
                    kind: TitleKind::ActionBar,
                    component: json!(["A", "B"])
                }
            ))
        );
        assert_eq!(
            parse_args(&["Alice", "times", "10", "70", "20"]),
            Ok((
                TitleTarget::Named("Alice".to_string()),
                TitleCommand::Times {
                    times: TitleTimes::VANILLA
                }
            ))
        );
        assert_eq!(
            parse_args(&["@a", "clear"]),
            Ok((TitleTarget::AllPlayers, TitleCommand::Clear))
        );
        assert_eq!(
            parse_args(&["@a", "reset"]),
            Ok((TitleTarget::AllPlayers, TitleCommand::Reset))
        );
    }

    #[test]
    fn vanilla_responses_and_errors() {
        let one = vec!["Alice".to_string()];
        let many = vec!["Alice".to_string(), "Bob".to_string()];
        assert_eq!(
            response_text(
                &TitleCommand::Show {
                    kind: TitleKind::Title,
                    component: json!("Hi")
                },
                &one
            ),
            "Showing new title for Alice"
        );
        assert_eq!(response_text(&TitleCommand::Clear, &many), "Cleared titles for 2 players");
        assert_eq!(response_text(&TitleCommand::Reset, &[]), "Reset title options for 0 players");
        assert_eq!(
            response_text(
                &TitleCommand::Times {
                    times: TitleTimes::VANILLA
                },
                &one
            ),
            "Changed title display times for Alice"
        );
        assert_eq!(parse_args(&[]), Err(CommandError::Usage));
        assert_eq!(parse_args(&["@a", "bogus"]), Err(CommandError::Usage));
        assert_eq!(parse_args(&["@a", "title", "not json"]), Err(CommandError::InvalidComponent));
        assert_eq!(parse_args(&["@a", "times", "-1", "70", "20"]), Err(CommandError::InvalidTimes));
        assert_eq!(parse_args(&["@x", "clear"]), Err(CommandError::InvalidTarget));
    }

    #[test]
    fn time_units_and_tab_candidates() {
        assert_eq!(parse_ticks("10"), Some(10));
        assert_eq!(parse_ticks("3s"), Some(60));
        assert_eq!(parse_ticks("0.5d"), Some(12_000));
        assert_eq!(parse_ticks("1t"), Some(1));
        assert_eq!(parse_ticks("-1"), None);
        assert_eq!(parse_ticks("2147483648"), None);
        assert_eq!(parse_ticks("1x"), None);

        let players = vec!["Alice".to_string()];
        assert_eq!(
            arg_candidates(&["title"], "", &players),
            vec!["@a", "@p", "@r", "@s", "Alice"]
        );
        assert_eq!(arg_candidates(&["title"], "@", &players), vec!["@a", "@p", "@r", "@s"]);
        assert_eq!(
            arg_candidates(&["title", "@a"], "t", &players),
            vec!["times", "title"]
        );
        assert_eq!(
            arg_candidates(&["title", "@a", "times"], "7", &players),
            vec!["70t"]
        );
        assert!(arg_candidates(&["title", "@a", "clear"], "", &players).is_empty());
    }
}
