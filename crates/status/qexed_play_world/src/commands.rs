//! 聊天命令解析（基础单机命令集，对齐旧版 v4 的常用命令）。

use crate::player::GameMode;

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Help,
    List,
    Version,
    Plugins,
    Seed,
    Spawn,
    /// `None` 表示查询当前游戏模式。
    GameMode { mode: Option<GameMode> },
    Teleport { x: f64, y: f64, z: f64 },
    Give { item: String, count: i32 },
    TimeSet(i64),
    TimeAdd(i64),
    TimeQuery,
    Kill,
    Clear,
    XpAdd(i32),
    XpSet(i32),
    XpQuery,
    /// `None` 表示查询当前维度。
    Dimension { dimension: Option<String> },
    /// `/server <name>`：经代理插件消息（`bungeecord:main`）切换到子服；
    /// `name = None` 表示缺少参数，返回用法提示。
    Server { name: Option<String> },
    /// `/op <player>`：授予 OP（在线玩家记录 UUID，离线按名字预授权）。
    Op { name: Option<String> },
    /// `/deop <player>`：取消 OP。
    Deop { name: Option<String> },
    /// `/whitelist ...`：白名单管理。
    Whitelist(WhitelistAction),
    /// `/ban <player> [reason]`：封禁玩家。
    Ban { name: Option<String>, reason: String },
    /// `/kick <player> [reason]`：踢出在线玩家。
    Kick { name: Option<String>, reason: String },
    /// `/pardon <player>`：解除封禁。
    Pardon { name: Option<String> },
    /// `/difficulty [peaceful|easy|normal|hard]`：查询/设置难度。
    Difficulty { value: Option<String> },
    /// `/gamerule [name] [true|false|int]`：列出/查询/设置游戏规则。
    GameRule { name: Option<String>, value: Option<RuleValue> },
    /// `/effect give|clear ...`：给予或清除状态效果。
    Effect(EffectAction),
    /// `/enchant [player] <enchantment> [level]`：给选中物品附魔。
    Enchant { target: Option<String>, enchantment: String, level: i32 },
    /// `/worldborder get|set|center|damage|warning ...`：世界边界管理。
    WorldBorder(WorldBorderAction),
    /// `/spawnpoint [x y z]`：设置个人重生点到当前或指定坐标。
    SpawnPoint { position: Option<(f64, f64, f64)> },
    Unknown(String),
}

/// `/worldborder` 子命令。
#[derive(Debug, Clone, PartialEq)]
pub enum WorldBorderAction {
    Query,
    Set { size: f64, seconds: f64 },
    Center { x: f64, z: f64 },
    Damage { amount: f32, buffer: f64 },
    Warning { distance: Option<i32>, time: Option<i32> },
    Usage,
}

/// `/effect` 子命令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectAction {
    Give {
        player: Option<String>,
        effect: String,
        seconds: i32,
        amplifier: i32,
    },
    Clear(Option<String>),
    Usage,
}

/// `/gamerule` 值（布尔或整数，如 `randomTickSpeed`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleValue {
    Bool(bool),
    Int(i32),
}

/// `/whitelist` 子命令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhitelistAction {
    Add(String),
    Remove(String),
    List,
    On,
    Off,
    Usage,
}

pub fn help_lines() -> Vec<String> {
    vec![
        "--- qexed 可用命令 ---".to_string(),
        "/help - 显示本帮助".to_string(),
        "/list - 列出在线玩家".to_string(),
        "/version - 显示服务端版本".to_string(),
        "/plugins - 列出世界引擎插件".to_string(),
        "/seed - 显示世界种子".to_string(),
        "/spawn - 回到世界出生点".to_string(),
        "/gamemode <survival|creative|adventure|spectator> 或 /gm".to_string(),
        "/tp <x> <y> <z> 或 /teleport".to_string(),
        "/give [player] <item> [count]".to_string(),
        "/time set <day|noon|night|midnight|ticks> | add <n> | query".to_string(),
        "/kill - 自杀".to_string(),
        "/clear - 清空背包".to_string(),
        "/xp add <n> | set <level> | query".to_string(),
        "/dimension [overworld|nether|end] - 查看或切换维度".to_string(),
        "/server <name> - 通过代理切换到指定子服".to_string(),
        "/op <player> | /deop <player> - 授予/取消 OP".to_string(),
        "/whitelist <add|remove|list|on|off> [player] - 白名单管理".to_string(),
        "/ban <player> [reason] | /pardon <player> - 封禁/解封".to_string(),
        "/kick <player> [reason] - 踢出在线玩家".to_string(),
        "/difficulty [peaceful|easy|normal|hard] - 查询或设置难度".to_string(),
        "/gamerule [name] [true|false|int] - 列出/查询/设置游戏规则".to_string(),
        "/effect give <effect> [seconds] [amplifier] | /effect clear - 给予/清除状态效果".to_string(),
        "/enchant [player] <enchantment> [level] - 给选中物品附魔".to_string(),
        "/worldborder get|set <size> [seconds]|center <x> <z>|damage <amount> [buffer]|warning <distance> [time] - 世界边界".to_string(),
        "/spawnpoint [x y z] - 设置个人重生点".to_string(),
    ]
}

pub fn parse(input: &str) -> Command {
    let trimmed = input.trim().trim_start_matches('/');
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let Some(&raw_name) = tokens.first() else {
        return Command::Unknown(String::new());
    };
    let name = raw_name.to_ascii_lowercase();
    let args = &tokens[1..];
    match name.as_str() {
        "help" | "?" => Command::Help,
        "list" => Command::List,
        "version" | "ver" => Command::Version,
        "plugins" | "pl" => Command::Plugins,
        "seed" => Command::Seed,
        "spawn" => Command::Spawn,
        "gamemode" | "gm" => {
            let mode = args.first().and_then(|raw| GameMode::from_name(raw));
            Command::GameMode { mode }
        }
        "tp" | "teleport" => {
            let coords: Vec<f64> = args
                .iter()
                .filter_map(|raw| raw.parse::<f64>().ok())
                .collect();
            if coords.len() >= 3 {
                let n = coords.len();
                Command::Teleport {
                    x: coords[n - 3],
                    y: coords[n - 2],
                    z: coords[n - 1],
                }
            } else {
                Command::Unknown("用法：/tp <x> <y> <z>".to_string())
            }
        }
        "give" => {
            let item = |raw: &str| raw.to_string();
            match args.len() {
                0 => Command::Unknown("用法：/give <item> [count]".to_string()),
                1 => Command::Give {
                    item: item(args[0]),
                    count: 1,
                },
                2 => match args[1].parse::<i32>() {
                    Ok(count) => Command::Give {
                        item: item(args[0]),
                        count: count.clamp(1, 6400),
                    },
                    Err(_) => Command::Give {
                        item: item(args[1]),
                        count: 1,
                    },
                },
                _ => {
                    let count = args
                        .last()
                        .and_then(|raw| raw.parse::<i32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 6400);
                    let item_arg = if args.len() >= 3 && args[2] != count.to_string() {
                        args[1]
                    } else {
                        args[1]
                    };
                    Command::Give {
                        item: item(item_arg),
                        count,
                    }
                }
            }
        }
        "time" => match args.first().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("set") => {
                let value = match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
                    Some("day") | Some("morning") => Some(1000),
                    Some("noon") => Some(6000),
                    Some("night") | Some("sunset") => Some(13000),
                    Some("midnight") => Some(18000),
                    Some("sunrise") => Some(23000),
                    Some(raw) => raw.parse::<i64>().ok(),
                    None => None,
                };
                match value {
                    Some(ticks) => Command::TimeSet(ticks.rem_euclid(24000)),
                    None => Command::Unknown("用法：/time set <day|noon|night|midnight|ticks>".to_string()),
                }
            }
            Some("add") => match args.get(1).and_then(|raw| raw.parse::<i64>().ok()) {
                Some(delta) => Command::TimeAdd(delta),
                None => Command::Unknown("用法：/time add <ticks>".to_string()),
            },
            Some("query") => Command::TimeQuery,
            _ => Command::TimeQuery,
        },
        "kill" => Command::Kill,
        "clear" => Command::Clear,
        "xp" | "experience" => match args.first().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("add") => match args.get(1).and_then(|raw| raw.parse::<i32>().ok()) {
                Some(n) => Command::XpAdd(n.clamp(-100_000, 100_000)),
                None => Command::Unknown("用法：/xp add <amount>".to_string()),
            },
            Some("set") => match args.get(1).and_then(|raw| raw.parse::<i32>().ok()) {
                Some(level) => Command::XpSet(level.clamp(0, 1000)),
                None => Command::Unknown("用法：/xp set <level>".to_string()),
            },
            Some("query") => Command::XpQuery,
            _ => Command::XpQuery,
        },
        "dimension" | "dim" | "world" => Command::Dimension {
            dimension: args.first().map(|raw| (*raw).to_string()),
        },
        "server" => Command::Server {
            name: args.first().map(|raw| (*raw).to_string()),
        },
        "op" => Command::Op {
            name: args.first().map(|raw| (*raw).to_string()),
        },
        "deop" => Command::Deop {
            name: args.first().map(|raw| (*raw).to_string()),
        },
        "whitelist" | "wh" => Command::Whitelist(match args.first().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("on") => WhitelistAction::On,
            Some("off") => WhitelistAction::Off,
            Some("list") => WhitelistAction::List,
            Some("add") => match args.get(1) {
                Some(name) => WhitelistAction::Add((*name).to_string()),
                None => WhitelistAction::Usage,
            },
            Some("remove") | Some("del") => match args.get(1) {
                Some(name) => WhitelistAction::Remove((*name).to_string()),
                None => WhitelistAction::Usage,
            },
            _ => WhitelistAction::Usage,
        }),
        "ban" => Command::Ban {
            name: args.first().map(|raw| (*raw).to_string()),
            reason: args.get(1..).unwrap_or(&[]).join(" "),
        },
        "kick" => Command::Kick {
            name: args.first().map(|raw| (*raw).to_string()),
            reason: args.get(1..).unwrap_or(&[]).join(" "),
        },
        "pardon" | "unban" => Command::Pardon {
            name: args.first().map(|raw| (*raw).to_string()),
        },
        "difficulty" => Command::Difficulty {
            value: args.first().map(|raw| (*raw).to_string()),
        },
        "gamerule" => match args.first() {
            None => Command::GameRule {
                name: None,
                value: None,
            },
            Some(name) => {
                let value = match args.get(1).map(|raw| raw.to_ascii_lowercase()).as_deref() {
                    None => None,
                    Some("true") => Some(RuleValue::Bool(true)),
                    Some("false") => Some(RuleValue::Bool(false)),
                    Some(raw) => match raw.parse::<i32>() {
                        Ok(number) => Some(RuleValue::Int(number)),
                        Err(_) => {
                            return Command::Unknown(
                                "用法：/gamerule <name> <true|false|int>".to_string(),
                            );
                        }
                    },
                };
                Command::GameRule {
                    name: Some((*name).to_string()),
                    value,
                }
            }
        },
        "effect" => match args.first().map(|raw| raw.to_ascii_lowercase()).as_deref() {
            Some("give") => {
                let rest = &args[1..];
                if rest.is_empty() {
                    Command::Effect(EffectAction::Usage)
                } else {
                    // 若首参是效果名则目标为命令发送者；否则首参为目标玩家名。
                    let (player, effect_raw, offset) = if crate::effects::effect_id(rest[0]).is_some() {
                        (None, rest[0], 0_usize)
                    } else if rest.len() >= 2 {
                        (Some(rest[0].to_string()), rest[1], 1_usize)
                    } else {
                        return Command::Unknown("用法：/effect give <effect> [seconds] [amplifier]".into());
                    };
                    let seconds = rest
                        .get(1 + offset)
                        .and_then(|raw| raw.parse::<i32>().ok())
                        .unwrap_or(30)
                        .clamp(1, 3600);
                    let amplifier = rest
                        .get(2 + offset)
                        .and_then(|raw| raw.parse::<i32>().ok())
                        .unwrap_or(0)
                        .clamp(0, 255);
                    Command::Effect(EffectAction::Give {
                        player,
                        effect: effect_raw.to_string(),
                        seconds,
                        amplifier,
                    })
                }
            }
            Some("clear") => Command::Effect(EffectAction::Clear(
                args.get(1).map(|raw| (*raw).to_string()),
            )),
            _ => Command::Effect(EffectAction::Usage),
        },
        "enchant" => {
            let (target, name, level) = match args.first() {
                None => return Command::Unknown("用法：/enchant [player] <enchantment> [level]".into()),
                Some(first) => {
                    if crate::enchantment::enchantment_by_name(first).is_some() {
                        (
                            None,
                            (*first).to_string(),
                            args.get(1).and_then(|raw| raw.parse::<i32>().ok()).unwrap_or(1).clamp(1, 255),
                        )
                    } else if let Some(second) = args.get(1) {
                        (
                            Some((*first).to_string()),
                            (*second).to_string(),
                            args.get(2).and_then(|raw| raw.parse::<i32>().ok()).unwrap_or(1).clamp(1, 255),
                        )
                    } else {
                        return Command::Unknown("用法：/enchant [player] <enchantment> [level]".into());
                    }
                }
            };
            Command::Enchant {
                target,
                enchantment: name,
                level,
            }
        }
        "worldborder" | "wb" => {
            let action = match args.first().map(|raw| raw.to_ascii_lowercase()).as_deref() {
                None | Some("get") | Some("query") | Some("list") => {
                    WorldBorderAction::Query
                }
                Some("set") => match args.get(1).and_then(|raw| raw.parse::<f64>().ok()) {
                    Some(size) => {
                        let seconds = args
                            .get(2)
                            .and_then(|raw| raw.parse::<f64>().ok())
                            .unwrap_or(0.0);
                        WorldBorderAction::Set { size, seconds }
                    }
                    None => WorldBorderAction::Usage,
                },
                Some("center") => match (
                    args.get(1).and_then(|raw| raw.parse::<f64>().ok()),
                    args.get(2).and_then(|raw| raw.parse::<f64>().ok()),
                ) {
                    (Some(x), Some(z)) => WorldBorderAction::Center { x, z },
                    _ => WorldBorderAction::Usage,
                },
                Some("damage") => match args.get(1).and_then(|raw| raw.parse::<f32>().ok()) {
                    Some(amount) => {
                        let buffer = args
                            .get(2)
                            .and_then(|raw| raw.parse::<f64>().ok())
                            .unwrap_or(5.0);
                        WorldBorderAction::Damage { amount, buffer }
                    }
                    None => WorldBorderAction::Usage,
                },
                Some("warning") => {
                    let distance = args.get(1).and_then(|raw| raw.parse::<i32>().ok());
                    let time = args.get(2).and_then(|raw| raw.parse::<i32>().ok());
                    if distance.is_none() && time.is_none() {
                        WorldBorderAction::Usage
                    } else {
                        WorldBorderAction::Warning { distance, time }
                    }
                }
                _ => WorldBorderAction::Usage,
            };
            Command::WorldBorder(action)
        }
        "spawnpoint" => match args.len() {
            0 => Command::SpawnPoint { position: None },
            3 => match (
                args[0].parse::<f64>(),
                args[1].parse::<f64>(),
                args[2].parse::<f64>(),
            ) {
                (Ok(x), Ok(y), Ok(z)) => Command::SpawnPoint {
                    position: Some((x, y, z)),
                },
                _ => Command::Unknown("用法：/spawnpoint [x y z]".to_string()),
            },
            _ => Command::Unknown("用法：/spawnpoint [x y z]".to_string()),
        },
        other => Command::Unknown(format!("未知命令：/{other}（输入 /help 查看帮助）")),
    }
}

/// 校验 `/server <name>` 的目标子服名：非空、长度受限、无控制/空白字符
/// （Java `writeUTF` 长度字段为 u16，且空白会破坏命令 token 语义）。
pub fn validate_server_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("服务器名无效");
    }
    if name.len() > 128 {
        return Err("服务器名过长");
    }
    Ok(())
}

/// 规范化物品名：缺省补 `minecraft:` 前缀。
pub fn normalize_item_name(raw: &str) -> String {
    let lowered = raw.trim().to_ascii_lowercase();
    if lowered.contains(':') {
        lowered
    } else {
        format!("minecraft:{lowered}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_core_commands() {
        assert_eq!(parse("/help"), Command::Help);
        assert_eq!(parse("version"), Command::Version);
        assert_eq!(
            parse("/gamemode survival"),
            Command::GameMode {
                mode: Some(GameMode::Survival)
            }
        );
        assert_eq!(parse("/gm"), Command::GameMode { mode: None });
        assert_eq!(
            parse("/tp 1 64 -3"),
            Command::Teleport {
                x: 1.0,
                y: 64.0,
                z: -3.0
            }
        );
        assert_eq!(
            parse("/give stone 32"),
            Command::Give {
                item: "stone".into(),
                count: 32
            }
        );
        assert_eq!(
            parse("/give QexedProbe minecraft:stone"),
            Command::Give {
                item: "minecraft:stone".into(),
                count: 1
            }
        );
        assert_eq!(parse("/time set noon"), Command::TimeSet(6000));
        assert_eq!(parse("/time add 100"), Command::TimeAdd(100));
        assert_eq!(parse("/xp add 10"), Command::XpAdd(10));
        assert_eq!(parse("/xp set 5"), Command::XpSet(5));
        assert_eq!(parse("/kill"), Command::Kill);
        assert_eq!(parse("/clear"), Command::Clear);
        assert_eq!(parse("/dimension"), Command::Dimension { dimension: None });
        assert_eq!(
            parse("/dim nether"),
            Command::Dimension {
                dimension: Some("nether".to_string())
            }
        );
        assert_eq!(parse("/server"), Command::Server { name: None });
        assert_eq!(
            parse("/server Lobby"),
            Command::Server {
                name: Some("Lobby".to_string())
            }
        );
        assert_eq!(
            parse("/op Alice"),
            Command::Op {
                name: Some("Alice".to_string())
            }
        );
        assert_eq!(parse("/deop"), Command::Deop { name: None });
        assert_eq!(
            parse("/whitelist add Bob"),
            Command::Whitelist(WhitelistAction::Add("Bob".to_string()))
        );
        assert_eq!(
            parse("/wh list"),
            Command::Whitelist(WhitelistAction::List)
        );
        assert_eq!(
            parse("/wh on"),
            Command::Whitelist(WhitelistAction::On)
        );
        assert_eq!(parse("/whitelist bogus"), Command::Whitelist(WhitelistAction::Usage));
        assert_eq!(
            parse("/ban Bob griefing spawn"),
            Command::Ban {
                name: Some("Bob".to_string()),
                reason: "griefing spawn".to_string()
            }
        );
        assert_eq!(
            parse("/kick Bob"),
            Command::Kick {
                name: Some("Bob".to_string()),
                reason: String::new()
            }
        );
        assert_eq!(
            parse("/pardon Bob"),
            Command::Pardon {
                name: Some("Bob".to_string())
            }
        );
        assert_eq!(
            parse("/difficulty hard"),
            Command::Difficulty {
                value: Some("hard".to_string())
            }
        );
        assert_eq!(parse("/difficulty"), Command::Difficulty { value: None });
        assert_eq!(
            parse("/gamerule keepInventory true"),
            Command::GameRule {
                name: Some("keepInventory".to_string()),
                value: Some(RuleValue::Bool(true))
            }
        );
        assert_eq!(
            parse("/gamerule randomTickSpeed 6"),
            Command::GameRule {
                name: Some("randomTickSpeed".to_string()),
                value: Some(RuleValue::Int(6))
            }
        );
        assert_eq!(
            parse("/gamerule naturalRegeneration"),
            Command::GameRule {
                name: Some("naturalRegeneration".to_string()),
                value: None
            }
        );
        assert_eq!(
            parse("/gamerule"),
            Command::GameRule {
                name: None,
                value: None
            }
        );
        assert_eq!(
            parse("/effect give regeneration 10 1"),
            Command::Effect(EffectAction::Give {
                player: None,
                effect: "regeneration".into(),
                seconds: 10,
                amplifier: 1
            })
        );
        assert_eq!(
            parse("/effect give Alice strength 30 2"),
            Command::Effect(EffectAction::Give {
                player: Some("Alice".into()),
                effect: "strength".into(),
                seconds: 30,
                amplifier: 2
            })
        );
        assert_eq!(
            parse("/effect clear Alice"),
            Command::Effect(EffectAction::Clear(Some("Alice".into())))
        );
        assert_eq!(
            parse("/enchant sharpness 5"),
            Command::Enchant {
                target: None,
                enchantment: "sharpness".into(),
                level: 5
            }
        );
        assert_eq!(
            parse("/enchant Alice unbreaking 3"),
            Command::Enchant {
                target: Some("Alice".into()),
                enchantment: "unbreaking".into(),
                level: 3
            }
        );
        // 未知命令与 /server 前缀词不混淆。
        assert!(matches!(parse("/serverlist"), Command::Unknown(_)));
        assert!(matches!(parse("/nope"), Command::Unknown(_)));

        assert_eq!(
            parse("/worldborder get"),
            Command::WorldBorder(WorldBorderAction::Query)
        );
        assert_eq!(
            parse("/wb set 100 2.5"),
            Command::WorldBorder(WorldBorderAction::Set {
                size: 100.0,
                seconds: 2.5
            })
        );
        assert_eq!(
            parse("/worldborder center 10 -20"),
            Command::WorldBorder(WorldBorderAction::Center { x: 10.0, z: -20.0 })
        );
        assert_eq!(
            parse("/worldborder damage 0.5 3"),
            Command::WorldBorder(WorldBorderAction::Damage {
                amount: 0.5,
                buffer: 3.0
            })
        );
        assert_eq!(
            parse("/worldborder warning 8 12"),
            Command::WorldBorder(WorldBorderAction::Warning {
                distance: Some(8),
                time: Some(12)
            })
        );
        assert_eq!(
            parse("/worldborder bogus"),
            Command::WorldBorder(WorldBorderAction::Usage)
        );
        assert_eq!(parse("/spawnpoint"), Command::SpawnPoint { position: None });
        assert_eq!(
            parse("/spawnpoint 1 64 -2"),
            Command::SpawnPoint {
                position: Some((1.0, 64.0, -2.0))
            }
        );
        assert!(matches!(parse("/spawnpoint 1 2"), Command::Unknown(_)));
    }

    #[test]
    fn normalizes_item_names() {
        assert_eq!(normalize_item_name("stone"), "minecraft:stone");
        assert_eq!(normalize_item_name("Minecraft:DIRT"), "minecraft:dirt");
    }

    #[test]
    fn validates_proxy_server_names() {
        assert!(validate_server_name("lobby").is_ok());
        assert!(validate_server_name("rpg-1.a").is_ok());
        assert!(validate_server_name("").is_err());
        assert!(validate_server_name("two words").is_err());
        assert!(validate_server_name("bad\nname").is_err());
        assert!(validate_server_name(&"a".repeat(129)).is_err());
    }
}
