//! `qexed_server` 启动配置解析：`<QEXED_ROOT>/server.properties`（Paper 语义）
//! 为默认值，`QEXED_*` 环境变量优先覆盖。
//!
//! 映射关系：
//! | 配置项 | server.properties | 环境变量（优先） |
//! |---|---|---|
//! | 监听地址 | `server-ip` + `server-port` | `QEXED_BIND` |
//! | MOTD | `motd` | `QEXED_MOTD` |
//! | 正版验证 | `online-mode` | `QEXED_ONLINE_MODE` |
//! | 压缩阈值 | `network-compression-threshold` | `QEXED_COMPRESSION_THRESHOLD` |
//! | 最大玩家数 | `max-players` | `QEXED_MAX_PLAYERS` |
//! | RCON 开关 | `enable-rcon` | `QEXED_RCON_ENABLED` |
//! | RCON 地址 | `server-ip`（空为 `0.0.0.0`） | `QEXED_RCON_HOST` |
//! | RCON 端口 | `rcon.port` | `QEXED_RCON_PORT` |
//! | RCON 密码 | `rcon.password` | `QEXED_RCON_PASSWORD` |
//! | Velocity 转发 | `<root>/config/paper-global.yml` `proxies.velocity.*` | `QEXED_VELOCITY_ENABLED` / `QEXED_VELOCITY_SECRET` / `QEXED_VELOCITY_SECRET_FILE` |
//!
//! Velocity 派生自 Paper 的 `proxies.velocity` 配置：`enabled: true` +
//! `forwarding-mode: modern` + 非空 `secret`。仅实现 `modern` 转发；启用后若
//! `forwarding-mode` 非 `modern` 或 `secret` 为空则启动报错（避免误退化为离线裸服）。
//! 密钥优先级：`QEXED_VELOCITY_SECRET` > `QEXED_VELOCITY_SECRET_FILE`（相对 root）>
//! `paper-global.yml` 的 `secret`。

use std::path::{Path, PathBuf};
use qexed_properties::{Properties, PropertiesError};
use qexed_rcon::RconConfig;
use qexed_status::VelocityForwarding;

/// 实际生效的配置。
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// 游戏监听地址（`host:port`）。
    pub bind: String,
    /// MOTD。
    pub motd: String,
    /// 正版在线验证。
    pub online_mode: bool,
    /// 压缩阈值。
    pub compression_threshold: i32,
    /// 最大玩家数。
    pub max_players: u32,
    /// 最小受支持协议。
    pub min_protocol: i32,
    /// 最大受支持协议。
    pub max_protocol: i32,
    /// 进入 Configuration 阶段被拒时的踢出文案。
    pub kick_message: String,
    /// 服务器根目录（`QEXED_ROOT`，默认 `.`）。
    pub root: PathBuf,
    /// 插件清单目录。
    pub plugins_dir: PathBuf,
    /// 实时 tick 间隔（毫秒；`<= 0` 关闭）。
    pub tick_interval_ms: i32,
    /// RCON 配置。
    pub rcon: RconConfig,
    /// `server.properties` 中的 `level-name`（非空时用于默认存档目录）。
    pub level_name: Option<String>,
    /// Velocity modern forwarding 配置（未启用为 `None`）。
    pub velocity: Option<VelocityForwarding>,
}

/// 解析服务器配置。`env` 返回环境变量值（`None` 表示未设置），`props` 为可选的
/// `server.properties` 内容，`paper_global` 为可选的 `config/paper-global.yml` 内容。
pub fn resolve(
    env: impl Fn(&str) -> Option<String>,
    props: Option<&Properties>,
    paper_global: Option<&str>,
) -> Result<ServerConfig, String> {
    let defaults = qexed_status::ServerSettings::default();

    let bind = match env("QEXED_BIND") {
        Some(raw) => raw,
        None => match props {
            Some(props) if props.contains_key("server-ip") || props.contains_key("server-port") => {
                let host = props.get("server-ip").unwrap_or("").trim();
                let host = if host.is_empty() { "0.0.0.0" } else { host };
                let port = prop_i32(props, "server-port")?.unwrap_or(25565);
                if !(1..=65535).contains(&port) {
                    return Err(format!("invalid server-port `{port}` in server.properties"));
                }
                format!("{host}:{port}")
            }
            _ => "0.0.0.0:25565".to_string(),
        },
    };
    let motd = resolve_string(&env, props, "QEXED_MOTD", "motd", &defaults.motd);
    // 与 ServerSettings::default() / 原版及 Paper 语义一致：缺省 `online-mode=true`；
    // `server.properties` 的 `online-mode` 或 `QEXED_ONLINE_MODE` 可显式关闭（如 Velocity 后端）。
    let online_mode = resolve_bool(&env, props, "QEXED_ONLINE_MODE", "online-mode", true)?;
    let compression_threshold = resolve_i32(
        &env,
        props,
        "QEXED_COMPRESSION_THRESHOLD",
        "network-compression-threshold",
        defaults.compression_threshold,
    )?;
    let max_players = resolve_u32(&env, props, "QEXED_MAX_PLAYERS", "max-players", 20)?;
    // 未启用外部字节插件时服务端仅支持最新 779；QEXED_MIN_PROTOCOL 可显式放宽。
    let min_protocol = env_i32(&env, "QEXED_MIN_PROTOCOL", 779)?;
    let max_protocol = env_i32(&env, "QEXED_MAX_PROTOCOL", 779)?;
    let kick_message = resolve_string(
        &env,
        props,
        "QEXED_KICK_MESSAGE",
        "",
        &defaults.kick_message,
    );
    let root = env("QEXED_ROOT").unwrap_or_else(|| ".".to_string());
    let plugins_dir = match env("QEXED_PLUGINS_DIR") {
        Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(&root).join("plugins"),
    };
    let tick_interval_ms = env_i32(&env, "QEXED_TICK_INTERVAL_MS", 50)?;

    let rcon_enabled = resolve_bool(&env, props, "QEXED_RCON_ENABLED", "enable-rcon", false)?;
    let rcon_host = match env("QEXED_RCON_HOST") {
        Some(raw) => raw,
        None => props
            .and_then(|p| p.get("server-ip"))
            .unwrap_or("")
            .trim()
            .to_string(),
    };
    let rcon_port = resolve_u32(&env, props, "QEXED_RCON_PORT", "rcon.port", 25575)?;
    if rcon_port > u16::MAX as u32 {
        return Err(format!("invalid rcon.port `{rcon_port}` (must be 0..=65535)"));
    }
    let rcon_password = resolve_string(&env, props, "QEXED_RCON_PASSWORD", "rcon.password", "");
    let level_name = props
        .and_then(|p| p.get_non_empty("level-name"))
        .map(str::to_string);
    let velocity = resolve_velocity(&env, &root, paper_global)?;

    Ok(ServerConfig {
        bind,
        motd,
        online_mode,
        compression_threshold,
        max_players,
        min_protocol,
        max_protocol,
        kick_message,
        root: PathBuf::from(root),
        plugins_dir,
        tick_interval_ms,
        rcon: RconConfig {
            enabled: rcon_enabled && !rcon_password.is_empty(),
            host: rcon_host,
            port: rcon_port as u16,
            password: rcon_password,
        },
        level_name,
        velocity,
    })
}

/// 读取 `<root>/config/paper-global.yml`（不存在返回 `None`）。
pub fn load_paper_global(root: &Path) -> Result<Option<String>, String> {
    let path = root.join("config").join("paper-global.yml");
    match std::fs::read_to_string(&path) {
        Ok(content) => Ok(Some(content)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("failed to read {}: {err}", path.display())),
    }
}

/// 从 `paper-global.yml` 中按缩进提取 `proxies.velocity.{enabled, forwarding-mode, secret}`
/// （仅支持简单缩进映射，不引入 YAML 依赖）。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct VelocityYaml {
    enabled: Option<String>,
    forwarding_mode: Option<String>,
    secret: Option<String>,
}

fn split_yaml_key_value(line: &str) -> Option<(&str, String)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    let value = value.trim();
    let value = strip_yaml_comment(value);
    Some((key, unquote_yaml(value)))
}

fn strip_yaml_comment(value: &str) -> &str {
    if value.starts_with('\'') || value.starts_with('"') {
        return value;
    }
    let bytes = value.as_bytes();
    for i in 1..bytes.len() {
        if bytes[i] == b'#' && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            return value[..i].trim_end();
        }
    }
    value
}

fn unquote_yaml(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 {
        if value.starts_with('\'') && value.ends_with('\'') {
            return value[1..value.len() - 1].replace("''", "'");
        }
        if value.starts_with('"') && value.ends_with('"') {
            return value[1..value.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\");
        }
    }
    value.to_string()
}

fn parse_paper_global_velocity(yaml: &str) -> VelocityYaml {
    let mut out = VelocityYaml::default();
    let mut in_proxies = false;
    let mut in_velocity = false;
    let mut velocity_indent = 0usize;

    for raw_line in yaml.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - trimmed.len();
        let Some((key, value)) = split_yaml_key_value(trimmed) else {
            continue;
        };

        if indent == 0 {
            in_velocity = false;
            in_proxies = key == "proxies" && value.is_empty();
            continue;
        }
        if !in_proxies {
            continue;
        }
        if in_velocity {
            if indent > velocity_indent {
                match key {
                    "enabled" => out.enabled = Some(value),
                    "forwarding-mode" | "forwarding_mode" => out.forwarding_mode = Some(value),
                    "secret" => out.secret = Some(value),
                    _ => {}
                }
                continue;
            }
            in_velocity = false;
        }
        if key == "velocity" && value.is_empty() {
            in_velocity = true;
            velocity_indent = indent;
        }
    }
    out
}

fn resolve_velocity(
    env: &impl Fn(&str) -> Option<String>,
    root: &str,
    paper_global: Option<&str>,
) -> Result<Option<VelocityForwarding>, String> {
    let yaml = paper_global
        .map(parse_paper_global_velocity)
        .unwrap_or_default();
    let enabled_raw = env("QEXED_VELOCITY_ENABLED").or(yaml.enabled);
    let enabled = match enabled_raw {
        Some(raw) => parse_bool(&raw).ok_or_else(|| {
            format!("invalid proxies.velocity.enabled `{raw}` (expected true/false)")
        })?,
        None => false,
    };
    if !enabled {
        return Ok(None);
    }
    let mode = yaml
        .forwarding_mode
        .unwrap_or_else(|| "modern".to_string());
    if !mode.eq_ignore_ascii_case("modern") {
        return Err(format!(
            "unsupported proxies.velocity.forwarding-mode `{mode}` (only `modern` is supported)"
        ));
    }
    let secret = if let Some(secret) = env("QEXED_VELOCITY_SECRET") {
        secret
    } else if let Some(file) = env("QEXED_VELOCITY_SECRET_FILE") {
        let path = Path::new(&file);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            Path::new(root).join(path)
        };
        let content = std::fs::read_to_string(&path)
            .map_err(|err| format!("failed to read QEXED_VELOCITY_SECRET_FILE {}: {err}", path.display()))?;
        content.trim_end_matches(['\r', '\n']).to_string()
    } else {
        yaml.secret.unwrap_or_default()
    };
    if secret.trim().is_empty() {
        return Err(
            "proxies.velocity.enabled=true requires a non-empty secret (proxies.velocity.secret, QEXED_VELOCITY_SECRET or QEXED_VELOCITY_SECRET_FILE)"
                .to_string(),
        );
    }
    Ok(Some(VelocityForwarding { secret }))
}

/// 读取并解析 `<root>/server.properties`（不存在返回 `None`）。
pub fn load_server_properties(root: &std::path::Path) -> Result<Option<Properties>, PropertiesError> {
    Properties::load_if_exists(&root.join("server.properties"))
}

fn resolve_string(
    env: &impl Fn(&str) -> Option<String>,
    props: Option<&Properties>,
    env_name: &str,
    prop_name: &str,
    default: &str,
) -> String {
    if let Some(value) = env(env_name) {
        return value;
    }
    if let Some(props) = props
        && let Some(value) = props.get(prop_name) {
            return value.to_string();
        }
    default.to_string()
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" | "" => Some(false),
        _ => None,
    }
}

fn resolve_bool(
    env: &impl Fn(&str) -> Option<String>,
    props: Option<&Properties>,
    env_name: &str,
    prop_name: &str,
    default: bool,
) -> Result<bool, String> {
    if let Some(raw) = env(env_name) {
        return parse_bool(&raw)
            .ok_or_else(|| format!("invalid {env_name} `{raw}` (expected true/false)"));
    }
    if let Some(props) = props
        && let Some(raw) = props.get(prop_name) {
            return parse_bool(raw)
                .ok_or_else(|| format!("invalid {prop_name} `{raw}` in server.properties"));
        }
    Ok(default)
}

fn resolve_i32(
    env: &impl Fn(&str) -> Option<String>,
    props: Option<&Properties>,
    env_name: &str,
    prop_name: &str,
    default: i32,
) -> Result<i32, String> {
    if let Some(raw) = env(env_name) {
        return raw
            .trim()
            .parse::<i32>()
            .map_err(|err| format!("invalid {env_name} `{raw}`: {err}"));
    }
    if let Some(props) = props
        && let Some(value) = prop_i32(props, prop_name)? {
            return Ok(value);
        }
    Ok(default)
}

fn resolve_u32(
    env: &impl Fn(&str) -> Option<String>,
    props: Option<&Properties>,
    env_name: &str,
    prop_name: &str,
    default: u32,
) -> Result<u32, String> {
    if let Some(raw) = env(env_name) {
        return raw
            .trim()
            .parse::<u32>()
            .map_err(|err| format!("invalid {env_name} `{raw}`: {err}"));
    }
    if let Some(props) = props
        && let Some(raw) = props.get(prop_name) {
            return raw
                .trim()
                .parse::<u32>()
                .map_err(|err| format!("invalid {prop_name} `{raw}` in server.properties: {err}"));
        }
    Ok(default)
}

fn prop_i32(props: &Properties, key: &str) -> Result<Option<i32>, String> {
    match props.get(key) {
        Some(raw) => raw
            .trim()
            .parse::<i32>()
            .map(Some)
            .map_err(|err| format!("invalid {key} `{raw}` in server.properties: {err}")),
        None => Ok(None),
    }
}

fn env_i32(env: &impl Fn(&str) -> Option<String>, name: &str, default: i32) -> Result<i32, String> {
    match env(name) {
        Some(raw) => raw
            .trim()
            .parse::<i32>()
            .map_err(|err| format!("invalid {name} `{raw}`: {err}")),
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn defaults_without_server_properties_match_vanilla_online_mode() {
        let config = resolve(no_env, None, None).unwrap();
        assert_eq!(config.bind, "0.0.0.0:25565");
        assert_eq!(config.motd, "A Qexed Server");
        assert!(config.online_mode);
        assert_eq!(config.compression_threshold, 256);
        assert_eq!(config.max_players, 20);
        assert_eq!(config.min_protocol, 779);
        assert_eq!(config.max_protocol, 779);
        assert_eq!(config.root, PathBuf::from("."));
        assert_eq!(config.plugins_dir, PathBuf::from("./plugins"));
        assert_eq!(config.tick_interval_ms, 50);
        assert!(!config.rcon.enabled);
        assert_eq!(config.rcon.port, 25575);
        assert_eq!(config.level_name, None);
        assert!(config.velocity.is_none());
    }

    const LOBBY_PAPER_GLOBAL: &str = r#"
# This is the main configuration file for Paper.
_version: 29
proxies:
  proxy-protocol: false
  velocity:
    enabled: true
    online-mode: false
    secret: 'test-forwarding-secret'
    forwarding-mode: modern
  bungee-cord:
    online-mode: false
"#;

    #[test]
    fn reads_velocity_modern_forwarding_from_paper_global_yml() {
        let config = resolve(no_env, None, Some(LOBBY_PAPER_GLOBAL)).unwrap();
        let velocity = config.velocity.expect("velocity forwarding enabled");
        assert_eq!(velocity.secret, "test-forwarding-secret");
    }

    #[test]
    fn velocity_env_and_secret_file_override_paper_global() {
        let env = |key: &str| match key {
            "QEXED_VELOCITY_SECRET" => Some("env-secret".to_string()),
            _ => None,
        };
        let config = resolve(env, None, Some(LOBBY_PAPER_GLOBAL)).unwrap();
        assert_eq!(config.velocity.unwrap().secret, "env-secret");

        let dir = std::env::temp_dir().join(format!(
            "qexed_velocity_secret_file_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let secret_path = dir.join("forwarding.secret");
        std::fs::write(&secret_path, "file-secret\n").unwrap();
        let dir_str = dir.to_string_lossy().to_string();
        let env = move |key: &str| match key {
            "QEXED_ROOT" => Some(dir_str.clone()),
            "QEXED_VELOCITY_SECRET_FILE" => Some("forwarding.secret".to_string()),
            _ => None,
        };
        let config = resolve(env, None, Some(LOBBY_PAPER_GLOBAL)).unwrap();
        assert_eq!(config.velocity.unwrap().secret, "file-secret");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn velocity_disabled_or_explicit_env_overrides_yaml() {
        let yaml = "proxies:\n  velocity:\n    enabled: true\n    secret: abc\n    forwarding-mode: modern\n";
        let env = |key: &str| match key {
            "QEXED_VELOCITY_ENABLED" => Some("false".to_string()),
            _ => None,
        };
        let config = resolve(env, None, Some(yaml)).unwrap();
        assert!(config.velocity.is_none());

        // YAML 未启用时 env 可显式开启（需提供 secret）。
        let env = |key: &str| match key {
            "QEXED_VELOCITY_ENABLED" => Some("true".to_string()),
            "QEXED_VELOCITY_SECRET" => Some("env-secret".to_string()),
            _ => None,
        };
        let config = resolve(env, None, None).unwrap();
        assert_eq!(config.velocity.unwrap().secret, "env-secret");
    }

    #[test]
    fn velocity_enabled_requires_modern_mode_and_non_empty_secret() {
        let no_secret = "proxies:\n  velocity:\n    enabled: true\n    forwarding-mode: modern\n    secret:\n";
        assert!(resolve(no_env, None, Some(no_secret)).is_err());

        let legacy_mode = "proxies:\n  velocity:\n    enabled: true\n    forwarding-mode: legacy\n    secret: abc\n";
        assert!(resolve(no_env, None, Some(legacy_mode)).is_err());

        let invalid_enabled = "proxies:\n  velocity:\n    enabled: maybe\n    secret: abc\n";
        assert!(resolve(no_env, None, Some(invalid_enabled)).is_err());
    }

    #[test]
    fn online_mode_is_enabled_by_property_and_overridable_by_env() {
        let props = Properties::parse("online-mode=true\n").unwrap();
        assert!(resolve(no_env, Some(&props), None).unwrap().online_mode);

        let env = |key: &str| match key {
            "QEXED_ONLINE_MODE" => Some("false".to_string()),
            _ => None,
        };
        assert!(!resolve(env, Some(&props), None).unwrap().online_mode);
    }

    #[test]
    fn reads_paper_server_properties_when_env_absent() {
        let props = Properties::parse(
            r#"
server-ip=127.0.0.1
server-port=20006
motd=Qexed Boss Game
online-mode=false
network-compression-threshold=128
max-players=16
enable-rcon=true
rcon.port=25596
rcon.password=qexedbg1
level-name=world
view-distance=4
"#,
        )
        .unwrap();
        let env = |key: &str| match key {
            "QEXED_ROOT" => Some(r"E:\浅屿闲游\server\bossgame".to_string()),
            _ => None,
        };
        let config = resolve(env, Some(&props), None).unwrap();
        assert_eq!(config.bind, "127.0.0.1:20006");
        assert_eq!(config.motd, "Qexed Boss Game");
        assert!(!config.online_mode);
        assert_eq!(config.compression_threshold, 128);
        assert_eq!(config.max_players, 16);
        assert!(config.rcon.enabled);
        assert_eq!(config.rcon.host, "127.0.0.1");
        assert_eq!(config.rcon.port, 25596);
        assert_eq!(config.rcon.password, "qexedbg1");
        assert_eq!(
            config.plugins_dir,
            PathBuf::from(r"E:\浅屿闲游\server\bossgame").join("plugins")
        );
        assert_eq!(config.level_name.as_deref(), Some("world"));
    }

    #[test]
    fn env_overrides_properties() {
        let props = Properties::parse(
            "server-ip=127.0.0.1\nserver-port=20000\nmotd=From File\nonline-mode=true\nmax-players=200\nenable-rcon=true\nrcon.port=25575\nrcon.password=filepass\n",
        )
        .unwrap();
        let env = |key: &str| match key {
            "QEXED_BIND" => Some("0.0.0.0:25591".to_string()),
            "QEXED_MOTD" => Some("From Env".to_string()),
            "QEXED_ONLINE_MODE" => Some("false".to_string()),
            "QEXED_MAX_PLAYERS" => Some("7".to_string()),
            "QEXED_RCON_ENABLED" => Some("false".to_string()),
            "QEXED_RCON_PORT" => Some("25000".to_string()),
            "QEXED_RCON_PASSWORD" => Some("envpass".to_string()),
            _ => None,
        };
        let config = resolve(env, Some(&props), None).unwrap();
        assert_eq!(config.bind, "0.0.0.0:25591");
        assert_eq!(config.motd, "From Env");
        assert!(!config.online_mode);
        assert_eq!(config.max_players, 7);
        assert!(!config.rcon.enabled);
        assert_eq!(config.rcon.port, 25000);
        assert_eq!(config.rcon.password, "envpass");
    }

    #[test]
    fn rejects_invalid_property_values() {
        let props = Properties::parse("server-port=notanumber\n").unwrap();
        assert!(resolve(no_env, Some(&props), None).is_err());
        let props = Properties::parse("online-mode=maybe\n").unwrap();
        assert!(resolve(no_env, Some(&props), None).is_err());
        let props = Properties::parse("rcon.port=99999\n").unwrap();
        assert!(resolve(no_env, Some(&props), None).is_err());
    }
}
