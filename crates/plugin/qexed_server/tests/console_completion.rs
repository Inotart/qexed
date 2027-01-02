//! 真实命令表 / 插件注册表 / 在线玩家与真实 `qexed_server` 进程驱动的补全与降级测试。
//!
//! 注意：`console.rs` 属于 bin crate（`src/main.rs`），集成测试不能直接 `use`；
//! 这里用与 `console.rs` 相同的真实数据源组装 [`CompletionSpec`]：
//! `qexed_play_world::commands::suggestions_for`、`qexed_sdk_core::CoreSdk::server_commands`、
//! `HookRegistry::online_players`，以及真实 `qexed_server` 子进程验证非 TTY 降级。

use std::io::{self, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use qexed_cmd_api::BUILTIN_COMMANDS;
use qexed_kernel::{EventBus, PluginId};
use qexed_line_editor::{
    ByteQueue, CompletionSpec, LineEditor, MemoryReader, MemoryWriter, ReadOutcome, TermReader,
    TermWriter, filter_candidates, format_candidates, tokenize_prefix,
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
/// `interactive_env=None` 表示完全移除交互开关，验证 TTY 缺省逻辑在非 TTY 下安全降级。
fn start_isolated_server(label: &str, interactive_env: Option<&str>) -> (ChildGuard, PathBuf) {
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
    let mut command = Command::new(env!("CARGO_BIN_EXE_qexed_server"));
    command
        .current_dir(&root)
        .env("QEXED_ROOT", &root)
        .env("QEXED_CONFIG_ROOT", &root)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "0")
        .env_remove("QEXED_INTERACTIVE");
    match interactive_env {
        Some(value) => {
            command.env("QEXED_CONSOLE_INTERACTIVE", value);
        }
        None => {
            command.env_remove("QEXED_CONSOLE_INTERACTIVE");
        }
    }
    let mut child = command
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
        let env = if opt_in { Some("1") } else { Some("0") };
        let (mut guard, stdout_path) = start_isolated_server(label, env);
        let status = guard.0.wait().unwrap();
        assert!(status.success(), "{label} exited with {status}");
        let output = std::fs::read_to_string(&stdout_path).unwrap();
        assert!(output.contains("Done ("), "{label}: {output}");
        assert!(output.contains("System chat: /help "), "{label}: {output}");
        assert!(output.contains("console requested stop"), "{label}: {output}");
    }
}

#[test]
fn real_process_default_interactive_switch_degrades_safely_on_non_tty_pipe() {
    // 真实 TTY 时默认启用交互模式；本测试 stdin 是管道，应安全降级到 pipe_loop。
    let (mut guard, stdout_path) = start_isolated_server("pipe_env_unset", None);
    let status = guard.0.wait().unwrap();
    assert!(status.success(), "non-TTY default exited with {status}");
    let output = std::fs::read_to_string(&stdout_path).unwrap();
    assert!(output.contains("console ready (type `help` or `stop`)"), "{output}");
    assert!(!output.contains("interactive console ready"), "{output}");
    assert!(output.contains("System chat: /help "), "{output}");
    assert!(output.contains("console requested stop"), "{output}");
}

#[test]
fn tab_unique_candidate_completes_and_redraws_prompt() {
    let completer = real_completer(&["lobby"], &registered_plugin_commands(), &online_player_names());
    let (output, lines) = drive("gamem\t\r", Arc::clone(&completer));
    assert_eq!(lines, vec!["gamemode "]);
    assert!(output.contains("\r\x1b[2K> gamemode "), "{output:?}");
    assert!(output.ends_with("\r\x1b[2K> gamemode \r\n"), "{output:?}");

    // tokenize_prefix / filter_candidates 的真实候选过滤路径。
    let ctx = tokenize_prefix("/server lo", 10);
    assert_eq!(ctx.completed, vec!["server"]);
    assert_eq!(ctx.current, "lo");
    assert_eq!(filter_candidates(["lobby", "rpg-1", "local"], "lo"), vec!["lobby", "local"]);
}

#[test]
fn tab_multiple_candidates_extends_common_prefix_and_lists_options() {
    let completer = real_completer(&["lobby", "rpg-1"], &registered_plugin_commands(), &online_player_names());
    let (output, lines) = drive("ga\t\r", Arc::clone(&completer));
    // gamemode 与 gamerule 的公共前缀为 `game`，并列出真实命令表候选。
    assert_eq!(lines, vec!["game"]);
    assert!(output.contains("\r\x1b[2K> game"), "{output:?}");
    assert!(output.contains("gamemode  gamerule"), "{output:?}");
    assert!(format_candidates(&["gamemode".into(), "gamerule".into()], 80)
        == vec!["gamemode  gamerule".to_string()]);
}

/// 模拟 `RawTermWriter` + `qexed_log::interactive_terminal_write` 的无前缀原始终端通道（纯内存）。
/// 按帧缓冲，flush 时原样追加，不插入日志前缀/时间/换行。
#[derive(Default)]
struct RawTerminalSink {
    pending: Vec<u8>,
    output: Vec<u8>,
}

impl TermWriter for RawTerminalSink {
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.pending.extend_from_slice(bytes);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            self.output.extend_from_slice(&std::mem::take(&mut self.pending));
        }
        Ok(())
    }

    fn supports_ansi(&self) -> bool {
        true
    }
}

#[test]
fn raw_terminal_channel_redraws_in_place_without_log_prefix_or_duplicates() {
    let completer = real_completer(&["lobby"], &registered_plugin_commands(), &online_player_names());
    let mut editor = LineEditor::new(
        MemoryReader::from_text("h\t\r"),
        RawTerminalSink::default(),
        "> ",
    )
    .with_completer(completer);
    assert_eq!(editor.read_line(), ReadOutcome::Line("help ".to_string()));
    // 命令响应按 log::info! 输出后恢复提示符。
    editor.redraw_prompt();
    let output = String::from_utf8(std::mem::take(&mut editor.writer_mut().output)).unwrap();
    assert_eq!(
        output,
        "\r\x1b[2K> h\r\x1b[2K> help \r\n\r\x1b[2K> ",
        "Tab 唯一候选应原位重绘一次，命令响应前后各有明确换行/提示符重绘"
    );
    assert!(!output.contains("12:"), "TUI 帧不得包含日志时间前缀: {output:?}");
    assert!(!output.contains("[INFO"), "TUI 帧不得包含日志级别前缀: {output:?}");
    assert_eq!(output.matches("\r\x1b[2K> help ").count(), 1, "不得重复重绘候选行");
}

#[test]
fn raw_terminal_channel_lists_candidates_once_then_restores_prompt() {
    let completer = real_completer(&["lobby"], &registered_plugin_commands(), &online_player_names());
    let mut editor = LineEditor::new(
        MemoryReader::from_text("ga\t\r"),
        RawTerminalSink::default(),
        "> ",
    )
    .with_completer(completer);
    assert_eq!(editor.read_line(), ReadOutcome::Line("game".to_string()));
    editor.redraw_prompt();
    let output = String::from_utf8(std::mem::take(&mut editor.writer_mut().output)).unwrap();
    assert!(output.contains("\r\x1b[2K> game\r\n"), "{output:?}");
    assert!(output.contains("gamemode  gamerule\r\n"), "{output:?}");
    assert!(output.ends_with("\r\x1b[2K> "), "{output:?}");
    assert!(!output.contains("[INFO"), "{output:?}");
    assert_eq!(output.matches("gamemode  gamerule").count(), 1, "候选列表不得重复打印");
}

#[test]
fn windows_raw_mode_byte_stream_reaches_line_editor_tab_and_ansi_keys() {
    // Windows raw mode（ENABLE_LINE_INPUT / ECHO / PROCESSED 关闭 + VT 输入）下，
    // Tab -> 0x09、方向键 -> \x1b[A 等序列逐字节送达 parse_key。
    let mut queue = ByteQueue::new();
    // 模拟一次底层读取返回 `"gamem\t\t\x1b[A\r"`（含 Tab 与 VT 方向键）。
    queue.push(b"gamem\t\t\x1b[A\r");
    let mut bytes = Vec::new();
    while let Some(byte) = queue.pop() {
        bytes.push(byte);
    }
    assert_eq!(bytes, b"gamem\t\t\x1b[A\r".to_vec());

    let mut reader = MemoryReader::new(bytes);
    let expected_keys = [
        qexed_line_editor::Key::Char('g'),
        qexed_line_editor::Key::Char('a'),
        qexed_line_editor::Key::Char('m'),
        qexed_line_editor::Key::Char('e'),
        qexed_line_editor::Key::Char('m'),
        qexed_line_editor::Key::Tab,
        qexed_line_editor::Key::Tab,
        qexed_line_editor::Key::Up,
        qexed_line_editor::Key::Enter,
    ];
    for expected in expected_keys {
        assert_eq!(reader.read_key(), Some(expected));
    }

    // 通过真实 LineEditor 状态机验证同一字节流触发 Tab 补全。
    let completer = real_completer(&["lobby"], &registered_plugin_commands(), &online_player_names());
    let (_, lines) = drive("gamem\t\t\r", completer);
    assert_eq!(lines, vec!["gamemode "]);
}

#[test]
fn buffered_stdin_byte_read_avoids_wait_for_single_object_timeout() {
    // 修复前 Windows 逐字节 read(1) 无缓冲，WaitForSingleObject 在连续 ANSI 序列中
    // 可能白等 30ms 导致 Esc 超时；ByteQueue 保证仅缓冲区空时才触发底层读取。
    let mut queue = ByteQueue::new();
    let mut fill_calls = 0_usize;
    let mut stream = b"\x1b[1;5C\t\r".iter().copied();
    let mut collected = Vec::new();
    for _ in 0..8 {
        let byte = queue.pop_or_fill(|chunk| {
            fill_calls += 1;
            let mut count = 0;
            for slot in chunk.iter_mut() {
                match stream.next() {
                    Some(b) => {
                        *slot = b;
                        count += 1;
                    }
                    None => break,
                }
            }
            (count > 0).then_some(count)
        });
        collected.push(byte);
    }
    let expected: Vec<Option<u8>> = b"\x1b[1;5C\t\r".iter().map(|byte| Some(*byte)).collect();
    assert_eq!(collected, expected);
    assert_eq!(fill_calls, 1, "8 个字节应由一次底层读取缓冲，避免等待控制台句柄");
    assert!(queue.is_empty());
    assert_eq!(queue.pop_or_fill(|_| None), None);
}

#[test]
fn console_response_complies_with_no_println_red_line() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let sources = [
        "crates/plugin/qexed_server/src/console.rs",
        "crates/plugin/qexed_server/src/main.rs",
        "crates/cli/qexed_line_editor/src/term.rs",
        "crates/cli/qexed_line_editor/src/editor.rs",
        "crates/cli/qexed_line_editor/src/complete.rs",
        "crates/cli/qexed_line_editor/src/keys.rs",
    ];
    // 动态拼接禁止 token，避免本测试文件自身触发 no-println.yml 扫描。
    let forbidden = [
        format!("{}ln!(", "print"),
        format!("{}ln!(", "eprint"),
        format!("{}!(", "print"),
        format!("{}!(", "eprint"),
        format!("std::io::{}", "stdout"),
        format!("std::io::{}", "stderr"),
        "stdout_line".to_string(),
        "stdout_write".to_string(),
        "stderr_line".to_string(),
        "stderr_write".to_string(),
    ];
    for relative in sources {
        let path = root.join(relative);
        let text = std::fs::read_to_string(&path).unwrap();
        for (lineno, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for token in &forbidden {
                assert!(
                    !code.contains(token.as_str()),
                    "{}:{} contains forbidden direct output token: {token}",
                    path.display(),
                    lineno + 1
                );
            }
        }
    }
    // 交互 TUI 原始终端通道集中在 qexed_log 门面，命名避开 stdout_/stderr_。
    let log_facade = std::fs::read_to_string(root.join("crates/log/qexed_log/src/lib.rs")).unwrap();
    assert!(log_facade.contains("pub fn interactive_terminal_write"));
}
