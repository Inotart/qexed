//! qexed_server：插件化服务端入口。
//!
//! 在 `qexed_door` 入口基础上接入插件运行时（T0 静态插件）：
//! 1. 创建 [`StaticLoader`]，注册内建默认原版世界插件 `qexed.world.vanilla`
//!    （`QEXED_WORLD_*` 环境变量透传；默认 `minecraft:normal` / `minecraft:overworld` /
//!    seed `12345` / 官方 26.4.1 数据包）与内建示例插件 `qexed.example`（同时支持
//!    `<plugins_dir>/<dir>/plugin.toml` 发现的静态插件，需代码内注册对应工厂）；
//! 2. [`PluginManager::load_all`] 发现 → 加载 → 按依赖拓扑启用 → 钩子注册；
//!    加载失败仅记录日志，不中断服务；
//! 4. 将 [`PluginManager::hooks`] 与 `PlayWorldHooks`（779 原生方块放置/破坏）
//!    叠加后交给 `Door::bind_with_hooks`；
//! 4. 服务退出时 [`PluginManager::shutdown`] 逆序禁用/卸载插件并清理钩子。
//!
//! 环境变量：
//! - `QEXED_BIND`（默认 `0.0.0.0:25565`）
//! - `QEXED_MOTD`（默认 `A Qexed Server`）
//! - `QEXED_ONLINE_MODE`（默认 `false`；`true`/`1` 启用正版校验）
//! - `QEXED_COMPRESSION_THRESHOLD`（默认 `256`；负数关闭压缩）
//! - `QEXED_KICK_MESSAGE`（默认 `This server is not accepting players yet.`）
//! - `QEXED_MIN_PROTOCOL`（默认 `4`）
//! - `QEXED_MAX_PROTOCOL`（默认 `779`）
//! - `QEXED_ROOT`（默认 `.`；插件数据/配置根目录，插件目录默认为 `<root>/plugins`）
//! - `QEXED_PLUGINS_DIR`（可选；覆盖插件清单扫描目录，相对路径按当前工作目录解析）
//! - `QEXED_WORLD_SEED`（默认 `12345`；原版世界种子）
//! - `QEXED_WORLD_PRESET`（默认 `minecraft:normal`；世界预设）
//! - `QEXED_WORLD_DIMENSION`（默认 `minecraft:overworld`；维度）
//! - `QEXED_WORLD_DATA`（可选；覆盖内嵌的官方 26.4.1 数据包根目录）
//! - `QEXED_PLAY_SPAWN_RADIUS` / `QEXED_PLAY_VIEW_RADIUS`（默认 `0`/`3`；779 Play 视距半径，0..=3）
//! - `QEXED_PLAY_SAVE_DIR` / `QEXED_SAVE_DIR`（可选；779 玩家数据与 `.mca` 存档目录。
//!   未设置时若 `QEXED_ROOT` 已显式设置则使用 `<root>/world`，否则纯内存不落盘）
//! - `QEXED_TICK_INTERVAL_MS`（默认 `50`，即 20 TPS；`<= 0` 关闭实时插件 tick 驱动。
//!   每个 tick 运行 `PluginManager::run_tick`：全部阶段系统 + 冷事件 `TickEvent`）
//! - `QEXED_WORLD_SEED`（默认 `12345`；原版世界种子）

use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use bytes::BytesMut;
use qexed_auth::{AuthConfig, Authenticator};
use qexed_door::{ConnectionHooks, Door};
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_play_world::{PlayWorld, PlayWorldHooks};
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_plugin_example::ExamplePlugin;
use qexed_status::ServerSettings;
use qexed_world_plugin::VanillaWorldPlugin;
use tokio::sync::watch;

/// 叠加插件连接钩子与 779 原生 Play 世界钩子的连接入口。
struct ServerHooks {
    plugin: Arc<dyn ConnectionHooks>,
    play_world: PlayWorldHooks,
}

impl ConnectionHooks for ServerHooks {
    fn on_connection_open(&self, peer: SocketAddr) {
        self.plugin.on_connection_open(peer);
    }

    fn on_handshake(&self, peer: SocketAddr, protocol: i32, next_state: i32) {
        self.plugin.on_handshake(peer, protocol, next_state);
    }

    fn on_connection_close(&self, peer: SocketAddr) {
        self.plugin.on_connection_close(peer);
    }

    fn packet_hook(&self) -> Option<Arc<dyn qexed_network::PacketHook>> {
        self.plugin.packet_hook()
    }

    fn status_hooks(&self) -> Option<&dyn qexed_status::StatusHooks> {
        self.plugin.status_hooks()
    }

    fn login_hooks(&self) -> Option<&dyn qexed_login::LoginHooks> {
        self.plugin.login_hooks()
    }

    fn configuration_hooks(&self) -> Option<&dyn qexed_configuration::ConfigurationHooks> {
        self.plugin.configuration_hooks()
    }

    fn play_hooks(&self) -> Option<&dyn PlayHooks> {
        Some(self)
    }
}

impl PlayHooks for ServerHooks {
    fn on_play_enter(
        &self,
        protocol: i32,
        profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        if let Some(hooks) = self.plugin.play_hooks() {
            hooks.on_play_enter(protocol, profile, baseline);
        }
        self.play_world.on_play_enter(protocol, profile, baseline);
    }

    fn tick_interval(&self) -> Option<std::time::Duration> {
        let plugin = self
            .plugin
            .play_hooks()
            .and_then(|hooks| hooks.tick_interval());
        let world = self.play_world.tick_interval();
        match (plugin, world) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn on_tick(
        &self,
        protocol: i32,
        tick: u64,
        profile: &GameProfile,
    ) -> Vec<(&'static str, Vec<u8>)> {
        let mut frames = self
            .plugin
            .play_hooks()
            .map(|hooks| hooks.on_tick(protocol, tick, profile))
            .unwrap_or_default();
        frames.extend(self.play_world.on_tick(protocol, tick, profile));
        frames
    }

    fn on_clientbound(&self, protocol: i32, name: &str, payload: &mut Vec<u8>) -> bool {
        self.plugin
            .play_hooks()
            .is_none_or(|hooks| hooks.on_clientbound(protocol, name, payload))
    }

    fn on_serverbound(&self, protocol: i32, frame: &mut BytesMut) -> bool {
        self.plugin
            .play_hooks()
            .is_none_or(|hooks| hooks.on_serverbound(protocol, frame))
    }

    fn on_serverbound_reply(
        &self,
        protocol: i32,
        profile: &GameProfile,
        frame: &mut BytesMut,
    ) -> Vec<(&'static str, Vec<u8>)> {
        self.play_world
            .on_serverbound_reply(protocol, profile, frame)
    }

    fn on_play_exit_profile(&self, protocol: i32, profile: &GameProfile) {
        if let Some(hooks) = self.plugin.play_hooks() {
            hooks.on_play_exit_profile(protocol, profile);
        }
        self.play_world.on_play_exit_profile(protocol, profile);
    }

    fn on_play_exit(&self, protocol: i32) {
        if let Some(hooks) = self.plugin.play_hooks() {
            hooks.on_play_exit(protocol);
        }
    }

    fn pending_work(&self) -> bool {
        self.play_world.pending_work()
            || self
                .plugin
                .play_hooks()
                .is_some_and(|hooks| hooks.pending_work())
    }
}

fn env_string(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn env_i32(name: &str, default: i32) -> Result<i32, Box<dyn Error>> {
    match std::env::var(name) {
        Ok(raw) => raw
            .trim()
            .parse::<i32>()
            .map_err(|err| format!("invalid {name} `{raw}`: {err}").into()),
        Err(_) => Ok(default),
    }
}

fn env_bool(name: &str, default: bool) -> Result<bool, Box<dyn Error>> {
    match std::env::var(name) {
        Ok(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" | "" => Ok(false),
            other => Err(format!("invalid {name} `{other}` (expected true/false)").into()),
        },
        Err(_) => Ok(default),
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let defaults = ServerSettings::default();
    let bind = env_string("QEXED_BIND", "0.0.0.0:25565");
    let motd = env_string("QEXED_MOTD", &defaults.motd);
    let online_mode = env_bool("QEXED_ONLINE_MODE", false)?;
    let compression_threshold =
        env_i32("QEXED_COMPRESSION_THRESHOLD", defaults.compression_threshold)?;
    let kick_message = env_string("QEXED_KICK_MESSAGE", &defaults.kick_message);
    let min_protocol = env_i32("QEXED_MIN_PROTOCOL", 4)?;
    let max_protocol = env_i32("QEXED_MAX_PROTOCOL", 779)?;
    let root = env_string("QEXED_ROOT", ".");
    let tick_interval_ms = env_i32("QEXED_TICK_INTERVAL_MS", 50)?;
    let plugins_dir = match std::env::var("QEXED_PLUGINS_DIR") {
        Ok(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(&root).join("plugins"),
    };

    let settings = ServerSettings {
        motd,
        online_mode,
        compression_threshold,
        supported_protocols: min_protocol..=max_protocol,
        kick_message,
        ..defaults
    };

    // ── 插件运行时：发现 / 加载 / 启用 ──
    // 默认原版世界插件：`VanillaWorldPlugin::new()` 从 `QEXED_WORLD_*` 读取配置。
    let loader = StaticLoader::new();
    loader.register_builtin(VanillaWorldPlugin::manifest(), || {
        Box::new(VanillaWorldPlugin::new())
    })?;
    loader.register_builtin(ExamplePlugin::manifest(), || Box::new(ExamplePlugin::new()))?;
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins_dir).clone();
    for failure in &report.failures {
        eprintln!("qexed_server plugin error: {failure}");
    }
    println!(
        "qexed_server plugins: discovered={} enabled={} failed={}",
        report.discovered.len(),
        report.enabled.len(),
        report.failures.len()
    );

    // Mojang 认证器：即使 online_mode=false 也构造（只生成 RSA 密钥，不发网络请求）。
    let authenticator = Arc::new(Authenticator::new_mojang(AuthConfig::default())?);
    let play_world = PlayWorld::new(manager.core());
    let hooks: Arc<dyn ConnectionHooks> = Arc::new(ServerHooks {
        plugin: Arc::new(manager.hooks()),
        play_world: PlayWorldHooks::new(play_world),
    });
    let door = Door::bind_with_hooks(&bind, settings, authenticator, hooks).await?;
    let local_addr = door.local_addr()?;
    println!("qexed_server listening on {local_addr}");

    // 全局实时 tick 驱动：固定间隔运行插件阶段系统并发布 TickEvent 冷事件。
    // 与每个连接各自的 Play tick 循环解耦（多连接不会重复驱动同一系统）。
    let tick_task = if tick_interval_ms > 0 {
        let shared = manager.shared();
        let interval = std::time::Duration::from_millis(tick_interval_ms as u64);
        Some(tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            // 消费第一次立即到期的 tick，使首个真实 tick 在一个间隔之后。
            ticker.tick().await;
            loop {
                ticker.tick().await;
                let _report = shared.run_live_tick();
            }
        }))
    } else {
        None
    };

    // 发送端保持存活：服务一直运行直到进程被终止。
    let (_shutdown_tx, shutdown_rx) = watch::channel(false);
    let result = door.run(shutdown_rx).await;
    if let Some(task) = tick_task {
        task.abort();
    }

    // 退出清理：逆依赖顺序卸载插件并清理钩子。
    for (id, err) in manager.shutdown() {
        eprintln!("qexed_server plugin shutdown error: {id}: {err}");
    }
    result?;
    Ok(())
}
