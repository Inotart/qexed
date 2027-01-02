//! 真实命令表 / 插件注册表 / 在线玩家与真实 `qexed_server` 进程驱动的补全与降级测试。
//!
//! 注意：`console.rs` 属于 bin crate（`src/main.rs`），集成测试不能直接 `use`；
//! 这里用与 `console.rs` 相同的真实数据源组装 [`CompletionSpec`]：
//! `qexed_play_world::commands::suggestions_for`、`qexed_sdk_core::CoreSdk::server_commands`、
//! `HookRegistry::online_players`，以及真实 `qexed_server` 子进程验证非 TTY 降级。

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use qexed_cmd_api::BUILTIN_COMMANDS;
use qexed_kernel::{EventBus, PluginId};
use qexed_line_editor::{
    CompletionSpec, LineEditor, MemoryReader, MemoryWriter, ReadOutcome, filter_candidates,
};
use qexed_play::PlayHooks;
use qexed_play_world::commands;
use qexed_plugin::HookRegistry;
use qexed_sdk_core::{CoreSdk, ServerCommand};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_console_completion_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 构造由真实命令表 + 插件命令注册表 + 在线玩家 + 已配置服务器名驱动的补全器。
fn real_completer(
    configured_servers: &[&str],
    plugin_commands: &[String],
    players: &[String],
) -> Arc<CompletionSpec> {
    let mut commands: Vec<String> = commands::suggestions_for("/", players)
        .2
        .into_iter()
        .map(|name| name.trim_start_matches('/').to_string())
        .collect();
    // 内建服务器命令（与 `qexed_cmd_help` 插件由 `BUILTIN_COMMANDS` 生成的 `help` 输出一致）。
    commands.extend(BUILTIN_COMMANDS.iter().map(|spec| spec.name.to_string()));
    commands.push("end".to_string());
    // 插件注册表命令（由 `CoreSdk::register_server_command` 动态注册）。
    commands.extend(plugin_commands.iter().cloned());
    let servers = Arc::new(configured_servers.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    let players = Arc::new(players.to_vec());
    let arg_servers = Arc::clone(&servers);
    let arg_players = Arc::clone(&players);
    Arc::new(CompletionSpec {
        commands: filter_candidates(commands, ""),
        arg_provider: Some(Arc::new(move |completed, prefix| {
            let cmd = completed.first().map(String::as_str).unwrap_or("");
            if cmd.eq_ignore_ascii_case("server") && completed.len() == 1 {
                return filter_candidates(arg_servers.iter().cloned(), prefix);
            }
            let raw = if !prefix.is_empty() {
                commands::suggestions_for(&format!("/{} {prefix}", completed.join(" ")), &arg_players).2
            } else {
                // `suggestions_for` 会 trim_end()，空 token 用首字符探针并集收集真实候选。
                let mut out = Vec::new();
                for probe in ('a'..='z').chain('0'..='9').chain(['@', '~', '-', '_']) {
                    out.extend(
                        commands::suggestions_for(
                            &format!("/{} {probe}", completed.join(" ")),
                            &arg_players,
                        )
                        .2,
                    );
                }
                out
            };
            filter_candidates(raw, prefix)
        })),
    })
}

fn drive(bytes: &str, completer: Arc<CompletionSpec>) -> (String, Vec<String>) {
    let mut editor = LineEditor::new(
        MemoryReader::from_text(bytes),
        MemoryWriter::ansi(),
        "> ",
    )
    .with_completer(completer);
    let mut lines = Vec::new();
    loop {
        match editor.read_line() {
            ReadOutcome::Line(line) => lines.push(line),
            ReadOutcome::Interrupted => continue,
            ReadOutcome::Eof => break,
        }
    }
    (editor.writer().text(), lines)
}

fn registered_plugin_commands() -> Vec<String> {
    let core = CoreSdk::new();
    let plugin = PluginId::new("test.plugin");
    core.register_server_command(
        &plugin,
        ServerCommand::new("echo", "echo args", |args| args.join(" ")),
    )
    .unwrap();
    core.server_commands().into_iter().map(|info| info.name).collect()
}

fn online_player_names() -> Vec<String> {
    let hooks = HookRegistry::new(EventBus::new());
    let profile = qexed_packet::net_types::GameProfile {
        uuid: uuid::Uuid::nil(),
        username: "Steve".to_string(),
        properties: Vec::new(),
    };
    hooks.on_play_enter(777, &profile, &mut Vec::new());
    hooks.online_players().iter().map(|p| p.name.clone()).collect()
}

#[test]
fn tab_completion_driven_by_real_play_world_command_table() {
    let completer = real_completer(&["lobby", "rpg-1"], &registered_plugin_commands(), &online_player_names());

    // gamem<TAB> -> "gamemode "（唯一候选；`ga` 会与真实 `gamerule` 共享前缀 `game`），
    // 再 <TAB> 列出真实 /gamemode 的四个模式并重绘当前行。
    let (output, lines) = drive("gamem\t\t\r", Arc::clone(&completer));
    assert_eq!(lines, vec!["gamemode "]);
    assert!(output.contains("\r\x1b[2K> gamemode "), "{output:?}");
    assert!(output.contains("adventure  creative  spectator  survival"), "{output:?}");
    assert!(output.ends_with("\r\x1b[2K> gamemode \r\n"), "{output:?}");

    // ga<TAB> 在真实命令表中同时命中 gamemode / gamerule：补公共前缀 `game` 并列出选项。
    let (output, lines) = drive("ga\t\r", Arc::clone(&completer));
    assert_eq!(lines, vec!["game"]);
    assert!(output.contains("gamemode  gamerule"), "{output:?}");

    // /time set <TAB> 来自真实 COMMAND_SPECS / option_candidates。
    let (output, lines) = drive("/time\tset\tn\t\r", Arc::clone(&completer));
    assert_eq!(lines, vec!["/time set n"]);
    assert!(output.contains("night  noon"), "{output:?}");

    // /dimension <TAB> 列出真实维度选项。
    let (output, lines) = drive("/dimension \t\r", Arc::clone(&completer));
    assert_eq!(lines, vec!["/dimension "]);
    assert!(output.contains("end  nether  overworld"), "{output:?}");

    // 插件命令注册表动态出现的命令名补全。
    let (_, lines) = drive("ec\t\r", Arc::clone(&completer));
    assert_eq!(lines, vec!["echo "]);

    // /tp <TAB> 包含真实在线玩家名。
    let (output, _) = drive("/tp St\t\r", Arc::clone(&completer));
    assert!(output.contains("Steve"), "{output:?}");

    // /server <TAB> 使用已配置服务器名，而非玩家名。
    let (output, _) = drive("/server lo\t\r", Arc::clone(&completer));
    assert!(output.contains("\r\x1b[2K> /server lobby "), "{output:?}");
    assert!(!output.contains("Steve"), "{output:?}");
}

#[test]
fn interactive_sequence_output_sample() {
    let completer = real_completer(&["lobby"], &registered_plugin_commands(), &online_player_names());
    let (output, lines) = drive("gamem\t\t\r", completer);
    assert_eq!(lines, vec!["gamemode "]);
    // 测试输出样例写入临时文件，便于人工检视 ANSI 重绘序列（不写 stdout）。
    let sample_path = std::env::temp_dir().join("qexed_console_completion_sample.txt");
    std::fs::write(&sample_path, &output).unwrap();
    assert!(output.contains("adventure  creative  spectator  survival"));
}

/// 在隔离临时根目录启动真实 `qexed_server` 子进程（不触碰运行中的 5 服）。
fn start_isolated_server(label: &str, interactive_opt_in: bool) -> (ChildGuard, PathBuf) {
    let root = temp_root(label);
    let game_port = free_port();
    let rcon_port = free_port();
    std::fs::write(
        root.join("server.properties"),
        format!(
            "server-ip=127.0.0.1\nserver-port={game_port}\nonline-mode=false\nmax-players=20\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password=completionpass\n"
        ),
    )
    .unwrap();
    let stdout_path = root.join("server.out.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(root.join("server.err.log")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(&root)
        .env("QEXED_ROOT", &root)
        .env("QEXED_CONFIG_ROOT", &root)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "0")
        .env("QEXED_CONSOLE_INTERACTIVE", if interactive_opt_in { "1" } else { "0" })
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(b"help\nstop\n").unwrap();
    wait_for_done(&stdout_path, Duration::from_secs(90));
    (ChildGuard(child), stdout_path)
}

fn wait_for_done(path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains("Done (") && text.contains("console requested stop") {
            return;
        }
        if Instant::now() >= deadline {
            panic!("isolated server did not finish within {timeout:?}; stdout:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn real_process_pipe_stop_works_with_and_without_interactive_opt_in() {
    for (label, opt_in) in [("pipe_default", false), ("pipe_opt_in", true)] {
        let (mut guard, stdout_path) = start_isolated_server(label, opt_in);
        let status = guard.0.wait().unwrap();
        assert!(status.success(), "{label} exited with {status}");
        let output = std::fs::read_to_string(&stdout_path).unwrap();
        assert!(output.contains("Done ("), "{label}: {output}");
        assert!(output.contains("System chat: /help "), "{label}: {output}");
        assert!(output.contains("console requested stop"), "{label}: {output}");
    }
}
