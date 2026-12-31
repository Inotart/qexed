//! qexed_server：插件化服务端入口。
//!
//! 在 `qexed_hand` 入口基础上接入插件运行时（T0 静态插件）：
//! 1. 读取 `<QEXED_ROOT>/server.properties`（Paper 语义）作为默认配置，
//!    `QEXED_*` 环境变量优先覆盖（映射见 [`server_config`]）；
//! 2. 创建 [`StaticLoader`]，注册内建默认原版世界插件 `qexed.world.vanilla`
//!    （`QEXED_WORLD_*` 环境变量透传；默认 `minecraft:normal` / `minecraft:overworld` /
//!    seed `12345` / 官方 26.4.1 数据包）与内建示例插件 `qexed.example`（同时支持
//!    `<plugins_dir>/<dir>/plugin.toml` 发现的静态插件，需代码内注册对应工厂）；
//! 3. [`PluginManager::load_all`] 发现 → 加载 → 按依赖拓扑启用 → 钩子注册；
//!    加载失败仅记录日志，不中断服务；
//! 4. 将 [`PluginManager::hooks`] 交给 `Hand::bind_with_hooks`（Play 层 26.4.1
//!    原生世界逻辑由内建 T0 插件 `qexed.play.26_4_1`（[`PlayWorldPlugin`]）注册；
//!    未加载该插件时仅保留 `qexed_play` 最小 Play 基线）；
//! 5. 若 `enable-rcon=true`（`rcon.password` 非空），启动 Source RCON 服务
//!    （`list`/`version`/`plugins`/`tps` + 原生 Play 世界命令 + 插件命令钩子）；
//! 6. 监听就绪后输出 `Done (Xs)!`（`stack_ctl.py` 就绪判定），服务退出时
//!    [`PluginManager::shutdown`] 逆序禁用/卸载插件并清理钩子。
//!
//! 环境变量（均优先于 `server.properties`）：
//! - `QEXED_BIND`（默认取 `server-ip:server-port`，否则 `0.0.0.0:25565`）
//! - `QEXED_MOTD`（默认取 `motd`，否则 `A Qexed Server`）
//! - `QEXED_ONLINE_MODE`（默认取 `online-mode`，否则 `false`；`true`/`1` 启用正版校验）
//! - `QEXED_COMPRESSION_THRESHOLD`（默认取 `network-compression-threshold`，否则 `256`；负数关闭压缩）
//! - `QEXED_MAX_PLAYERS`（默认取 `max-players`，否则 `20`）
//! - `QEXED_KICK_MESSAGE`（默认 `This server is not accepting players yet.`）
//! - `QEXED_MIN_PROTOCOL`（默认 `4`）
//! - `QEXED_MAX_PROTOCOL`（默认 `779`）
//! - `QEXED_ROOT`（默认 `.`；插件数据/配置根目录，插件目录默认为 `<root>/plugins`）
//! - `QEXED_PLUGINS_DIR`（可选；覆盖插件清单扫描目录，相对路径按当前工作目录解析）
//! - `QEXED_RCON_ENABLED` / `QEXED_RCON_HOST` / `QEXED_RCON_PORT` / `QEXED_RCON_PASSWORD`
//!   （默认取 `enable-rcon` / `server-ip` / `rcon.port` / `rcon.password`）
//! - `QEXED_VELOCITY_ENABLED` / `QEXED_VELOCITY_SECRET` / `QEXED_VELOCITY_SECRET_FILE`
//!   （默认取 `<QEXED_ROOT>/config/paper-global.yml` 的 `proxies.velocity.*`；
//!   仅支持 `forwarding-mode: modern`，启用时 `secret` 必填）
//! - `QEXED_WORLD_SEED`（默认 `12345`；原版世界种子）
//! - `QEXED_WORLD_PRESET`（默认 `minecraft:normal`；世界预设）
//! - `QEXED_WORLD_DIMENSION`（默认 `minecraft:overworld`；维度）
//! - `QEXED_WORLD_DATA`（可选；覆盖内嵌的官方 26.4.1 数据包根目录）
//! - `QEXED_PLAY_SPAWN_RADIUS` / `QEXED_PLAY_VIEW_RADIUS`（默认 `0`/`3`；Play 视距半径，0..=3）
//! - `QEXED_PLAY_SAVE_DIR` / `QEXED_SAVE_DIR`（可选；玩家数据与 `.mca` 存档目录。
//!   未设置时若 `QEXED_ROOT` 已显式设置则使用 `<root>/<level-name 或 world>`）
//! - `QEXED_TICK_INTERVAL_MS`（默认 `50`，即 20 TPS；`<= 0` 关闭实时插件 tick 驱动）

mod console;
mod rcon_commands;
mod server_config;

use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_hand::{ConnectionHooks, Hand};
use qexed_play_plugin::PlayWorldPlugin;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_plugin_example::ExamplePlugin;
use qexed_rcon::RconServer;
use qexed_status::ServerSettings;
use qexed_world_plugin::VanillaWorldPlugin;
use server_config::{load_paper_global, load_server_properties, resolve};
use tokio::sync::watch;

#[cfg(feature = "console-subscriber")]
#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    console_subscriber::init();
    run().await
}

#[cfg(not(feature = "console-subscriber"))]
#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    run().await
}

async fn run() -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    // 全局日志服务：配置来自 <QEXED_CONFIG_ROOT>/log.toml（默认当前目录），
    // 同时输出到控制台与轮转文件；项目内禁用 println!/print!。
    qexed_log::init().await?;
    let env = |key: &str| std::env::var(key).ok();
    let root_hint = env("QEXED_ROOT").unwrap_or_else(|| ".".to_string());
    let properties = load_server_properties(std::path::Path::new(&root_hint))?;
    let paper_global = load_paper_global(std::path::Path::new(&root_hint))
        .map_err(|err| -> Box<dyn Error> { err.into() })?;
    let config = resolve(env, properties.as_ref(), paper_global.as_deref())
        .map_err(|err| -> Box<dyn Error> { err.into() })?;
    if let Some(level) = &config.level_name {
        log::info!("qexed_server level-name: {level}");
    }
    if config.velocity.is_some() {
        log::info!("qexed_server velocity forwarding: modern");
    }

    // ── 插件运行时：发现 / 加载 / 启用 ──
    // 默认原版世界插件：`VanillaWorldPlugin::new()` 从 `QEXED_WORLD_*` 读取配置。
    let loader = StaticLoader::new();
    loader.register_builtin(VanillaWorldPlugin::manifest(), || {
        Box::new(VanillaWorldPlugin::new())
    })?;
    // 26.4.1（协议 779）原生 Play 世界逻辑作为内建 T0 插件：可禁用/卸载，缺失时
    // 自动退化到 `qexed_play` 最小 Play 基线。
    loader.register_builtin(PlayWorldPlugin::manifest(), || Box::new(PlayWorldPlugin::new()))?;
    loader.register_builtin(ExamplePlugin::manifest(), || Box::new(ExamplePlugin::new()))?;
    // T3 JVM 子进程桥（opt-in）：仅当 `<QEXED_ROOT>/plugins/bukkit-bridge/` 存在或
    // `QEXED_BUKKIT_BRIDGE_ENABLED=1` 时注册内建插件；默认零行为变化，
    // 且宿主依赖图不引入任何 jni/wasmtime/GPL 库。
    let bridge_root = config.root.clone();
    if qexed_bukkit_host::should_register(&bridge_root) {
        loader.register_builtin(qexed_bukkit_host::manifest(), move || {
            Box::new(qexed_bukkit_host::BukkitBridgePlugin::new(&bridge_root))
        })?;
    }
    let mut manager = PluginManager::new(&config.root);
    manager.add_loader(Box::new(loader));
    let defaults = ServerSettings::default();
    let settings = ServerSettings {
        motd: config.motd.clone(),
        max_players: config.max_players,
        online_mode: config.online_mode,
        compression_threshold: config.compression_threshold,
        supported_protocols: config.min_protocol..=config.max_protocol,
        kick_message: config.kick_message.clone(),
        velocity_forwarding: config.velocity.clone(),
        // 与 `CoreSdk` 共享同一主版本句柄：插件修改主版本后 Status 同步反映。
        server_version: manager.core().server_version(),
        ..defaults
    };
    let report = manager.load_all(&config.plugins_dir).clone();
    for failure in &report.failures {
        log::error!("qexed_server plugin error: {failure}");
    }
    log::info!(
        "qexed_server plugins: discovered={} enabled={} failed={}",
        report.discovered.len(),
        report.enabled.len(),
        report.failures.len()
    );

    // 中性外部事件桥接（opt-in）：仅当 `<QEXED_ROOT>/plugins/` 下的进程插件
    // 声明提供 `qexed.play.events` 服务时启用；服务端本体不含任何具体插件实现或依赖。
    let external_bridge_active = qexed_play_plugin::install_external_bridge(&manager.core());
    if external_bridge_active {
        log::info!("qexed_server external event bridge active");
    }

    // 钩子聚合表：既交给 Hand，也供 RCON 查询在线玩家。
    let hook_registry = manager.hooks();
    let hooks: Arc<dyn ConnectionHooks> = Arc::new(hook_registry.clone());

    // Mojang 认证器：即使 online_mode=false 也构造（只生成 RSA 密钥，不发网络请求）。
    let authenticator = Arc::new(Authenticator::new_mojang(AuthConfig::default())?);
    let hand = Hand::bind_with_hooks(&config.bind, settings.clone(), authenticator, hooks).await?;
    let local_addr = hand.local_addr()?;
    log::info!("qexed_server listening on {local_addr}");

    // 命令上下文同时供 RCON 与交互控制台使用。
    let plugins: Vec<rcon_commands::PluginEntry> = manager
        .host()
        .list()
        .into_iter()
        .filter_map(|id| {
            let manifest = manager.host().manifest(&id)?;
            let enabled = manager.host().plugin_state(&id)
                == Some(qexed_kernel::PluginState::Enabled);
            Some(rcon_commands::PluginEntry {
                id: manifest.id.clone(),
                version: manifest.version.clone(),
                enabled,
            })
        })
        .collect();
    let command_handler = rcon_commands::handler(rcon_commands::RconContext {
        core: manager.core(),
        hooks: hook_registry.clone(),
        shared: manager.shared(),
        max_players: settings.max_players,
        plugins,
        started,
        world: qexed_play_plugin::active_world(),
    });
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let console_task = console::spawn(command_handler.clone(), shutdown_tx.clone());

    // ── Source RCON（Paper `enable-rcon` 语义） ──
    let rcon_task = if config.rcon.is_usable() {
        let server = RconServer::bind(&config.rcon, command_handler).await?;
        log::info!("qexed_server rcon listening on {}", server.local_addr());
        Some(tokio::spawn(server.serve()))
    } else {
        if config.rcon.enabled && config.rcon.password.is_empty() {
            log::warn!("qexed_server rcon enabled but rcon.password is empty; RCON not started");
        }
        None
    };

    // 全局实时 tick 驱动：固定间隔运行插件阶段系统并发布 TickEvent 冷事件。
    // 与每个连接各自的 Play tick 循环解耦（多连接不会重复驱动同一系统）。
    let tick_task = if config.tick_interval_ms > 0 {
        let shared = manager.shared();
        let interval = std::time::Duration::from_millis(config.tick_interval_ms as u64);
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

    // Paper / stack_ctl.py 就绪判定日志（`Done (Xs)!`）。
    log::info!(
        "Done ({:.3}s)! For help, type \"help\"",
        started.elapsed().as_secs_f64()
    );

    // 发送端保持存活：服务一直运行直到进程被终止或控制台执行 stop。
    let result = hand.run(shutdown_rx).await;
    if let Some(task) = rcon_task {
        task.abort();
    }
    if let Some(task) = tick_task {
        task.abort();
    }
    console_task.abort();

    // 退出清理：逆依赖顺序卸载插件并清理钩子。
    for (id, err) in manager.shutdown() {
        log::error!("qexed_server plugin shutdown error: {id}: {err}");
    }
    result?;
    Ok(())
}
