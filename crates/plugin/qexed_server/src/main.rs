//! qexed_server：插件化服务端入口。
//!
//! 在 `qexed_hand` 入口基础上接入插件运行时（T0 静态插件）：
//! 1. 读取 `<QEXED_ROOT>/server.properties`（Paper 语义）作为默认配置，
//!    `QEXED_*` 环境变量优先覆盖（映射见 [`server_config`]）；
//! 2. 创建 [`StaticLoader`]，注册内建默认原版世界插件 `qexed.world.vanilla`
//!    （`QEXED_WORLD_*` 环境变量透传；默认 `minecraft:normal` / `minecraft:overworld` /
//!    seed `12345` / 官方 26.4.1 数据包）、内建默认区块读取插件 `qexed.chunk.reader`
//!    （单主接口 `qexed.chunk_reader`，清单 `provides` 声明，第三方可顶替）、内建示例插件
//!    `qexed.example`（同时支持 `<plugins_dir>/<dir>/plugin.toml` 发现的静态插件，需代码内
//!    注册对应工厂）与内建默认 MIT 品牌插件 `qexed.brand`（`QEXED_BRAND` 可覆盖品牌串，
//!    默认 `"qexed"`；清单依赖 `qexed.example` 确保默认品牌覆盖示例品牌，第三方插件仍可顶替）；
//!    另外在加载前注入真实 [`ServerCommandContext`] 并注册 12 个内建功能插件
//!    （`qexed.chat` + `qexed.chat.console` + 10 个 `qexed.cmd.*`），再注册 4 个内建
//!    MIT 基础插件（`qexed.perf.report` `/perf` 采样与 `perf_snapshot()`、
//!    `qexed.permission` 权限门、`qexed.code_of_conduct` 26.4.1 行为准则、
//!    `qexed.language` 本地多语言与 `LanguageService`），内建插件总数 5 → 17 → 21；
//!    `qexed_language::attach_client_locales` 注入核心 `client_locales()` 桥接，
//!    使 `LanguageService::t_for_client` 能按客户端语言渲染；
//! 3. [`PluginManager::load_all_with_io`] 发现 → 单主选择 → 加载 → 按依赖拓扑启用 → 钩子注册；
//!    单主接口 `QEXED_PRIMARY_<INTERFACE>` 显式指定优先，其次多候选 + TTY 经可注入
//!    [`InteractivePrimarySelector`] 询问（提示逐行经 `log::info!` → `qexed_log`，不直写
//!    stdout/stderr），非 TTY / EOF / 放弃则回退默认内置，绝不阻塞无人值守；加载失败仅记录
//!    日志，不中断服务；
//! 4. 将 [`PluginManager::hooks`] 交给 `Hand::bind_with_hooks`（Play 层 26.4.1
//!    原生世界逻辑由内建 T0 插件 `qexed.play.26_4_1`（[`PlayWorldPlugin`]）注册；
//!    未加载该插件时仅保留 `qexed_play` 最小 Play 基线）；
//! 5. 若 `enable-rcon=true`（`rcon.password` 非空），启动 Source RCON 服务
//!    （`help`/`list`/`version`/`plugins`/`tps`/`op`/`deop`/`say`/`reload`/`stop` 由插件
//!    经 `CoreSdk::invoke_server_command` 统一分发，原生 Play 世界命令作回退）；
//! 6. 监听就绪后输出 `Done (Xs)!`（`stack_ctl.py` 就绪判定），服务退出时
//!    [`PluginManager::shutdown`] 逆序禁用/卸载插件并清理钩子。
//!
//! 环境变量（均优先于 `server.properties`）：
//! - `QEXED_BIND`（默认取 `server-ip:server-port`，否则 `0.0.0.0:25565`）
//! - `QEXED_MOTD`（默认取 `motd`，否则 `A Qexed Server`）
//! - `QEXED_ONLINE_MODE`（默认取 `online-mode`，否则 `true`；`false`/`0` 关闭正版校验）
//! - `QEXED_COMPRESSION_THRESHOLD`（默认取 `network-compression-threshold`，否则 `256`；负数关闭压缩）
//! - `QEXED_MAX_PLAYERS`（默认取 `max-players`，否则 `20`）
//! - `QEXED_KICK_MESSAGE`（默认 `This server is not accepting players yet.`）
//! - `QEXED_MIN_PROTOCOL`（默认 `779`；Login/Configuration/Play 仅放行 779 最新权威协议，
//!   其它协议需外部裸字节插件/代理承担）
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
//! - `QEXED_BRAND`（默认 `qexed`；内建 `qexed.brand` 插件的 Configuration / Play 品牌串，
//!   第三方插件仍可在运行时顶替）
//! - `QEXED_CONSOLE_INTERACTIVE`（或 `QEXED_INTERACTIVE`，默认开启交互式行编辑，
//!   需 stdin 为 TTY；设为 `0`/`false` 显式关闭，管道 / 非 TTY 自动保持原 `stdin stop` 行为；
//!   可选 `QEXED_CONSOLE_HISTORY` 历史文件、`QEXED_SERVERS` 子服名列表）
//! - `QEXED_PRIMARY_QEXED_CHUNK_READER` / `QEXED_PRIMARY_QEXED_CHUNK_SOURCE`
//!   （单主接口显式主提供者插件 ID；未设置且多候选 + TTY 时交互询问，否则默认内置回退）

mod console;
mod rcon_commands;
mod server_config;

use std::error::Error;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_brand::QexedBrandPlugin;
use qexed_chat::QexedChatPlugin;
use qexed_chat_console::QexedChatConsolePlugin;
use qexed_chunk_reader::{ChunkReaderPlugin, manifest as chunk_reader_manifest};
use qexed_cmd_api::{CallbackBroadcast, PluginInfo, ServerCommandContext};
use qexed_cmd_help::HelpPlugin;
use qexed_cmd_list::ListPlugin;
use qexed_cmd_op::OpPlugin;
use qexed_cmd_plugins::PluginsPlugin;
use qexed_cmd_reload::ReloadPlugin;
use qexed_cmd_say::SayPlugin;
use qexed_cmd_stop::StopPlugin;
use qexed_cmd_tps::TpsPlugin;
use qexed_cmd_version::VersionPlugin;
use qexed_code_of_conduct::QexedCodeOfConductPlugin;
use qexed_hand::{ConnectionHooks, Hand};
use qexed_kernel::primary::{InteractivePrimarySelector, PrimaryConfig};
use qexed_language::ClientLocaleLookup;
use qexed_perf_report::plugin::QexedPerfReportPlugin;
use qexed_permission::{FilePermissionStore, PermissionRegistry, QexedPermissionPlugin};
use qexed_play_plugin::PlayWorldPlugin;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_plugin_example::ExamplePlugin;
use qexed_rcon::RconServer;
use qexed_status::ServerSettings;
use qexed_world_plugin::VanillaWorldPlugin;
use server_config::{load_paper_global, load_server_properties, resolve};
use tokio::sync::watch;

/// 核心客户端语言表 → `qexed_language::ClientLocaleLookup` 桥接。
///
/// `qexed_language` 位于 `qexed_log → qexed_protocol → qexed_configuration` 下游，
/// 直接依赖核心配置栈会造成 cargo 依赖环；由宿主以 trait 对象注入 `client_locales()`。
struct CoreClientLocales;

impl ClientLocaleLookup for CoreClientLocales {
    fn client_locale_opt(&self, client: &str) -> Option<String> {
        qexed_configuration::client_locales()
            .client_locale_opt(qexed_configuration::ClientLocaleKey::uuid(client))
    }
}

/// 单主询问提示的合规输出通道：逐行转交 `log::info!`（`qexed_log` 门面），
/// 不调用 `println!` 系宏、不直写 stdout/stderr、不使用 `qexed_log::stdout_*`。
/// 交互仅在「多候选 + `stdin().is_terminal()`」时发生；非 TTY 不读取 stdin。
#[derive(Default)]
struct LogLineWriter {
    pending: String,
}

impl Write for LogLineWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.pending.push_str(&String::from_utf8_lossy(buf));
        while let Some(pos) = self.pending.find('\n') {
            let line: String = self.pending.drain(..=pos).collect();
            let line = line.trim_end_matches(['\r', '\n']);
            if !line.is_empty() {
                log::info!("[primary] {line}");
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let line = std::mem::take(&mut self.pending);
        let line = line.trim();
        if !line.is_empty() {
            log::info!("[primary] {line}");
        }
        Ok(())
    }
}

#[cfg(feature = "console-subscriber")]
#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    console_subscriber::init();
    finish_main(run().await).await
}

#[cfg(not(feature = "console-subscriber"))]
#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    finish_main(run().await).await
}

/// 优雅关闭已经完成（`run()` 返回）；冲刷异步日志后立即结束进程。
///
/// `qexed_log` 的 `tklog::ASYNC_LOG` 持有常驻 tokio 后台任务，RCON/控制台 `stop`
/// 回包后若依赖 `#[tokio::main]` 退出时的 runtime drop，可能挂起在后台任务收尾上；
/// 这里在 `manager.shutdown()` 与钩子清理完成后显式退出，保证 RCON 正常回包并退出。
async fn finish_main(outcome: Result<(), Box<dyn Error>>) -> Result<(), Box<dyn Error>> {
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    match outcome {
        Ok(()) => std::process::exit(0),
        Err(err) => {
            log::error!("qexed_server fatal: {err}");
            std::process::exit(1);
        }
    }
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

    // ── 统一权限源：`qexed_permission` + 唯一 `ops.json` 后端 ──
    // 预提供共享 `PermissionRegistry`，`QexedPermissionPlugin` 将复用它并注册默认 hook；
    // `UnifiedPermissionService` 同时作为 `/op` 后端、世界 OP/命令门控桥与控制台门控源。
    let permission_registry = Arc::new(PermissionRegistry::default());
    let file_store = Arc::new(FilePermissionStore::open(config.root.join("ops.json"))
        .map_err(|err| -> Box<dyn Error> { err.into() })?);
    let unified_permission = Arc::new(rcon_commands::UnifiedPermissionService::new(
        (*permission_registry).clone(),
        file_store.clone(),
    ));

    // ── 插件运行时：发现 / 加载 / 启用 ──
    // 注入核心客户端语言桥接，供 `LanguageService::t_for_client` 按客户端语言渲染。
    qexed_language::attach_client_locales(Arc::new(CoreClientLocales));
    // 默认原版世界插件：`VanillaWorldPlugin::new()` 从 `QEXED_WORLD_*` 读取配置。
    let loader = StaticLoader::new();
    loader.register_builtin(VanillaWorldPlugin::manifest(), || {
        Box::new(VanillaWorldPlugin::new())
    })?;
    // 默认区块读取插件：清单声明 `provides = ["qexed.chunk_reader"]`，在 `on_register`
    // 注册 `Arc<dyn ChunkReader>` 服务；`QEXED_PRIMARY_QEXED_CHUNK_READER` 或交互选择
    // 可被第三方顶替，主提供者卸载/禁用后 PlayWorld 回退默认 Anvil 读取路径。
    let reader_manifest = chunk_reader_manifest()?;
    loader.register_builtin(reader_manifest, || Box::new(ChunkReaderPlugin::new()))?;
    // 26.4.1（协议 779）原生 Play 世界逻辑作为内建 T0 插件：可禁用/卸载，缺失时
    // 自动退化到 `qexed_play` 最小 Play 基线。
    loader.register_builtin(PlayWorldPlugin::manifest(), || Box::new(PlayWorldPlugin::new()))?;
    loader.register_builtin(ExamplePlugin::manifest(), || Box::new(ExamplePlugin::new()))?;
    // 默认 MIT 品牌插件：清单依赖 `qexed.example`，内核依赖拓扑保证 ExamplePlugin 先启用，
    // 使 HookRegistry 的后注册品牌聚合确定性地把 Configuration 品牌设为 "qexed"
    //（可用 QEXED_BRAND 覆盖）；第三方插件仍可在 Configuration 品牌或 Play custom_payload
    // hook 上顶替。
    let brand = std::env::var("QEXED_BRAND")
        .unwrap_or_else(|_| qexed_brand::DEFAULT_BRAND.to_string());
    loader.register_builtin(QexedBrandPlugin::manifest(), move || {
        Box::new(QexedBrandPlugin::with_brand(brand.clone()))
    })?;
    // 默认 MIT 聊天插件：注册默认 custom_payload / chat hook，由 `bind_play_world` 同步到原生世界。
    loader.register_builtin(QexedChatPlugin::manifest(), || {
        Box::new(QexedChatPlugin::new())
    })?;
    // 默认 MIT 聊天控制台扩展插件：把聊天与系统消息经普通 `System chat: ...` 系统消息
    // 镜像到终端控制台；配置可禁用，游戏内广播零回归。
    loader.register_builtin(QexedChatConsolePlugin::manifest(), || {
        Box::new(QexedChatConsolePlugin::new())
    })?;
    // 内建 10 个命令插件（qexed.cmd.*）：上下文服务由下方 `services().provide` 注入，
    // 各插件在 `on_register` 中经 `CoreSdk::register_server_command` 注册命令。
    loader.register_builtin(qexed_cmd_api::CommandApiPlugin::manifest(), || {
        Box::new(qexed_cmd_api::CommandApiPlugin::new())
    })?;
    loader.register_builtin(HelpPlugin::manifest(), || Box::new(HelpPlugin))?;
    loader.register_builtin(ListPlugin::manifest(), || Box::new(ListPlugin))?;
    loader.register_builtin(VersionPlugin::manifest(), || Box::new(VersionPlugin))?;
    loader.register_builtin(PluginsPlugin::manifest(), || Box::new(PluginsPlugin))?;
    loader.register_builtin(TpsPlugin::manifest(), || Box::new(TpsPlugin))?;
    loader.register_builtin(OpPlugin::manifest(), || Box::new(OpPlugin))?;
    loader.register_builtin(SayPlugin::manifest(), || Box::new(SayPlugin))?;
    loader.register_builtin(ReloadPlugin::manifest(), || Box::new(ReloadPlugin))?;
    loader.register_builtin(StopPlugin::manifest(), || Box::new(StopPlugin))?;
    // 4 个内建 MIT 基础插件：/perf 真实采样与 perf_snapshot()、权限门、行为准则与本地多语言。
    // `qexed.language` 在依赖 `LanguageService` 的第三方插件启用前注册并提供服务。
    loader.register_builtin(QexedPerfReportPlugin::manifest(), || {
        Box::new(QexedPerfReportPlugin::new())
    })?;
    let permission_store = file_store.clone();
    loader.register_builtin(QexedPermissionPlugin::manifest(), move || {
        Box::new(QexedPermissionPlugin::new().with_store(permission_store.clone()))
    })?;
    loader.register_builtin(QexedCodeOfConductPlugin::manifest(), || {
        Box::new(QexedCodeOfConductPlugin::new())
    })?;
    loader.register_builtin(qexed_language::QexedLanguagePlugin::manifest(), || {
        Box::new(qexed_language::QexedLanguagePlugin::new())
    })?;
    // 区块源插件由 `PluginManager` 默认的 T2 WASM / T1 Native 加载器在内核进程内承载。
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
    // 优雅关闭广播通道：控制台、插件 `/stop` 与 RCON 共用同一发送端。
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    // ── 命令上下文服务：必须在 load_all_with_io 之前注入内核服务表 ──
    // 以主会话真实对象包装 `DefaultCommandState` 作为实时数据源；
    // `/op` / `/deop` 经 `UnifiedPermissionService` → `qexed_permission` 统一读写 `ops.json`；
    // `/say` 经 PlayWorld 全服广播；`/reload` 重读 server.properties；
    // `/stop` 触发真实优雅关闭（send shutdown_tx）。
    let live_state = Arc::new(rcon_commands::LiveCommandState::new(
        manager.core(),
        manager.hooks(),
        manager.shared(),
        settings.max_players,
        started,
    ));
    let plugin_snapshot = live_state.plugins_cell();
    let op_storage = unified_permission.clone();
    let broadcast = Arc::new(CallbackBroadcast::new(|text: &str| {
        let line = format!("[Server] {text}");
        if let Some(world) = qexed_play_plugin::active_world() {
            let _ = world.broadcast_system_chat(None, &line);
        }
        line
    }));
    let reload_root = config.root.clone();
    let shutdown_tx_cmd = shutdown_tx.clone();
    let command_context = Arc::new(
        ServerCommandContext::default()
            .with_state(live_state)
            .with_backend(op_storage)
            .with_broadcast(broadcast)
            .with_reload(move || {
                match load_server_properties(std::path::Path::new(&reload_root)) {
                    Ok(_) => {
                        log::info!("qexed_server reload: server.properties re-read");
                        "Reload complete".to_string()
                    }
                    Err(err) => format!("Reload failed: {err}"),
                }
            })
            .with_shutdown(move || {
                log::info!("qexed_server console requested stop");
                let _ = shutdown_tx_cmd.send(true);
                "Stopping the server".to_string()
            }),
    );
    manager
        .shared()
        .services()
        .provide(command_context)
        .map_err(|err| -> Box<dyn Error> { err.into() })?;

    manager
        .shared()
        .services()
        .provide(permission_registry)
        .map_err(|err| -> Box<dyn Error> { err.into() })?;
    manager
        .shared()
        .services()
        .provide(unified_permission.clone() as Arc<dyn qexed_cmd_api::PermissionBackend>)
        .map_err(|err| -> Box<dyn Error> { err.into() })?;

    // 单主接口询问使用可注入的 `InteractivePrimarySelector`；提示经 `LogLineWriter`
    // 走 `log::info!`，输入只在交互 TTY 下从 stdin 读取（EOF/非 TTY 不阻塞）。
    let mut primary_config = PrimaryConfig::from_process();
    primary_config.selector = Some(Arc::new(InteractivePrimarySelector::new()));
    manager.set_primary_config(primary_config);
    let mut prompt = LogLineWriter::default();
    let mut stdin = std::io::stdin().lock();
    let report = manager
        .load_all_with_io(&config.plugins_dir, &mut prompt, &mut stdin)
        .clone();
    drop(stdin);
    for failure in &report.failures {
        log::error!("qexed_server plugin error: {failure}");
    }
    log::info!(
        "qexed_server plugins: discovered={} enabled={} failed={}",
        report.discovered.len(),
        report.enabled.len(),
        report.failures.len()
    );
    for (interface, provider) in manager.primary_selections() {
        log::info!("qexed_server primary interface `{interface}` -> `{provider}`");
    }

    // 中性外部事件桥接（opt-in）：仅当 `<QEXED_ROOT>/plugins/` 下的外部插件
    // 声明提供 `qexed.play.events` 服务时启用；服务端本体不含任何具体插件实现或依赖。
    let external_bridge_active = qexed_play_plugin::install_external_bridge(&manager.core());
    if external_bridge_active {
        log::info!("qexed_server external event bridge active");
        if qexed_play_world::external_bridge::is_fanout() {
            log::info!(
                "qexed_server external event bridge fanout: {}",
                qexed_play_world::external_bridge::bound_services().join(", ")
            );
        }
    }

    // 钩子聚合表：既交给 Hand，也供 RCON 查询在线玩家。
    let hook_registry = manager.hooks();
    // 把已登记的 custom_payload hook 同步到 779 原生 PlayWorld（若 PlayWorldPlugin 已启用），
    // 并注入统一权限桥，使玩家聊天命令门控 / OP 读写与 `/op` 共用同一 `qexed_permission` 源。
    if let Some(world) = qexed_play_plugin::active_world() {
        world.set_permission_bridge(unified_permission.clone());
        hook_registry.bind_play_world(world);
    }
    let hooks: Arc<dyn ConnectionHooks> = Arc::new(hook_registry.clone());

    // Mojang 认证器：即使 online_mode=false 也构造（只生成 RSA 密钥，不发网络请求）。
    let authenticator = Arc::new(Authenticator::new_mojang(AuthConfig::default())?);
    let hand = Hand::bind_with_hooks(&config.bind, settings.clone(), authenticator, hooks).await?;
    let local_addr = hand.local_addr()?;
    log::info!("qexed_server listening on {local_addr}");

    // 命令处理器同时供 RCON 与交互控制台使用；插件快照回填到实时数据源。
    let plugins: Vec<PluginInfo> = manager
        .host()
        .list()
        .into_iter()
        .filter_map(|id| {
            let manifest = manager.host().manifest(&id)?;
            let enabled = manager.host().plugin_state(&id)
                == Some(qexed_kernel::PluginState::Enabled);
            Some(PluginInfo {
                id: manifest.id.clone(),
                version: manifest.version.clone(),
                enabled,
            })
        })
        .collect();
    *plugin_snapshot
        .lock()
        .unwrap_or_else(|err| err.into_inner()) = plugins;
    let command_handler = rcon_commands::handler(rcon_commands::RconContext {
        core: manager.core(),
        world: qexed_play_plugin::active_world(),
    });
    command_handler.with_permission_registry(unified_permission.registry().clone());
    let console_task = console::spawn(
        command_handler.clone(),
        shutdown_tx.clone(),
        console::ConsoleOptions::from_env(),
    );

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
    log::debug!("qexed_server hand.run returned");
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
    log::debug!("qexed_server plugin shutdown complete");
    hook_registry.unbind_play_world();
    result?;
    log::debug!("qexed_server run finished");
    Ok(())
}
