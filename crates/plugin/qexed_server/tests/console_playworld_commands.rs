//! RCON 与 stdin 控制台统一执行 `qexed_play_world` 命令的端到端验证。
//!
//! 分别在两个全新 `qexed_server` 进程上执行同一批命令（一个走 RCON，一个走 stdin），
//! 对比响应文本，确认 `~` 相对坐标与 `@a` 等选择器经同一 handler 执行，
//! 且内置命令保持 Paper 文案不变。

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use qexed_rcon::{
    RconPacket, TYPE_AUTH, TYPE_AUTH_RESPONSE, TYPE_EXEC, read_packet, write_packet,
};
use tokio::net::TcpStream as AsyncTcpStream;

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
    listener.local_addr().unwrap().port()
}

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_console_playworld_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn wait_for_done(stdout_path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(stdout_path).unwrap_or_default();
        if text.contains("Done (") {
            return;
        }
        if Instant::now() >= deadline {
            panic!("server did not log Done within {timeout:?}; stdout:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn console_lines(stdout_path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(stdout_path).unwrap_or_default();
    let Some((_, rest)) = text.split_once("Done (") else {
        return Vec::new();
    };
    rest.lines()
        .filter_map(|line| line.split_once("[qexed_server] ").map(|(_, text)| text.to_string()))
        .filter(|line| !line.starts_with("qexed_server ") && !line.starts_with("Done ("))
        .collect()
}

fn wait_for_console_lines(stdout_path: &Path, expected: usize, timeout: Duration) -> Vec<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let lines = console_lines(stdout_path);
        if lines.len() >= expected {
            return lines;
        }
        if Instant::now() >= deadline {
            panic!(
                "console produced {} / {expected} lines; stdout:\n{}",
                lines.len(),
                std::fs::read_to_string(stdout_path).unwrap_or_default()
            );
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_console_line(stdout_path: &Path, needle: &str, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if console_lines(stdout_path).iter().any(|line| line.contains(needle)) {
            return;
        }
        if Instant::now() >= deadline {
            panic!(
                "console did not emit `{needle}` within {timeout:?}; stdout:\n{}",
                std::fs::read_to_string(stdout_path).unwrap_or_default()
            );
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn start_server(label: &str, ops_json: Option<&str>) -> (ChildGuard, Option<ChildStdin>, PathBuf, u16, u16) {
    let root = temp_root(label);
    if let Some(ops) = ops_json {
        std::fs::write(root.join("ops.json"), ops).unwrap();
    }
    let game_port = free_port();
    let rcon_port = free_port();
    std::fs::write(
        root.join("server.properties"),
        format!(
            "server-ip=127.0.0.1\nserver-port={game_port}\nonline-mode=false\nmax-players=20\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password=consolepass\n"
        ),
    )
    .unwrap();
    let stdout_path = root.join("server.out.log");
    let stderr_path = root.join("server.err.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(&root)
        .env("QEXED_ROOT", &root)
        .env("QEXED_CONFIG_ROOT", &root)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    let stdin = child.stdin.take();
    let guard = ChildGuard(child);
    assert!(
        wait_for_port(game_port, Duration::from_secs(20)),
        "server did not bind {game_port}"
    );
    wait_for_done(&stdout_path, Duration::from_secs(20));
    (guard, stdin, stdout_path, game_port, rcon_port)
}

async fn rcon_call(port: u16, password: &str, commands: &[&str]) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match AsyncTcpStream::connect(("127.0.0.1", port)).await {
            Ok(stream) => break stream,
            Err(err) if Instant::now() < deadline => {
                let _ = err;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(err) => panic!("connect rcon 127.0.0.1:{port}: {err}"),
        }
    };
    write_packet(
        &mut stream,
        &RconPacket {
            id: 1,
            kind: TYPE_AUTH,
            body: password.to_string(),
        },
    )
    .await
    .unwrap();
    let auth = read_packet(&mut stream).await.unwrap().expect("auth response");
    assert_eq!(auth.kind, TYPE_AUTH_RESPONSE);
    assert_eq!(auth.id, 1, "rcon auth must succeed");
    let mut outputs = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        let id = index as i32 + 2;
        write_packet(
            &mut stream,
            &RconPacket {
                id,
                kind: TYPE_EXEC,
                body: (*command).to_string(),
            },
        )
        .await
        .unwrap();
        let response = read_packet(&mut stream)
            .await
            .unwrap()
            .expect("command response");
        assert_eq!(response.id, id);
        outputs.push(response.body);
    }
    outputs
}

#[tokio::test]
async fn rcon_and_stdin_console_share_playworld_commands() {
    let commands = [
        "help",
        "list",
        "version",
        "plugins",
        "tps",
        "/summon zombie ~ ~1 ~",
        "/effect give @a resistance 10 0",
        "/tp @a ~5 ~ ~",
        "/setblock ~ ~-1 ~ stone",
        "/give @a diamond 3",
        "/kill @e[type=zombie]",
    ];

    // ── 通道一：RCON ──
    let (_rcon_guard, _rcon_stdin, _rcon_stdout, _rcon_game, rcon_port) =
        start_server("rcon", None);
    let rcon_outputs = rcon_call(rcon_port, "consolepass", &commands).await;

    for name in [
        "help", "list", "version", "plugins", "tps", "op", "deop", "say", "reload", "stop",
    ] {
        assert!(
            rcon_outputs[0].contains(&format!("System chat: /{name} ")),
            "missing `/{name}` in {:?}",
            rcon_outputs[0]
        );
    }
    assert!(rcon_outputs[1].starts_with("There are 0 of a max of 20 players online:"));
    assert!(rcon_outputs[2].contains("This server is running qexed version"));
    assert!(rcon_outputs[3].starts_with("Server Plugins ("));
    assert!(rcon_outputs[4].starts_with("TPS from last 1m, 5m, 15m:"));
    assert!(rcon_outputs[5].starts_with("已生成 zombie (#"), "{:?}", rcon_outputs[5]);
    assert_eq!(rcon_outputs[6], "没有匹配的玩家");
    assert_eq!(rcon_outputs[7], "没有匹配的玩家");
    assert_eq!(rcon_outputs[8], "已将 (8, 63, 8) 设置为 minecraft:stone");
    assert_eq!(rcon_outputs[9], "没有匹配的玩家");
    assert!(
        rcon_outputs[10].contains("已清除 1 个生物"),
        "{}",
        rcon_outputs[10]
    );
    let expected_console_lines: Vec<String> = rcon_outputs
        .iter()
        .flat_map(|output| output.lines().map(str::to_string))
        .collect();

    // ── 通道二：stdin 控制台（全新世界，执行同一批命令） ──
    let (_stdin_guard, mut stdin, stdin_stdout, _stdin_game, _stdin_rcon) =
        start_server("stdin", None);
    let mut stdin = stdin.take().expect("child stdin");
    for command in commands {
        writeln!(stdin, "{command}").unwrap();
        stdin.flush().unwrap();
    }
    let console_lines = wait_for_console_lines(
        &stdin_stdout,
        expected_console_lines.len(),
        Duration::from_secs(10),
    );
    assert_eq!(
        console_lines[..expected_console_lines.len()],
        expected_console_lines[..]
    );

    let _ = std::fs::remove_dir_all(temp_root_of(&_rcon_stdout));
    let _ = std::fs::remove_dir_all(temp_root_of(&stdin_stdout));
}

fn temp_root_of(stdout_path: &Path) -> &Path {
    stdout_path.parent().unwrap_or(stdout_path)
}

/// 验证 10 个 `qexed.cmd.*` 内建插件经 RCON 与 stdin 统一分发（含真实 `ops.json`、
/// 全服广播回调、`reload`、`stop` 优雅关闭）。
#[tokio::test]
async fn rcon_and_stdin_console_dispatch_builtin_command_plugins() {
    const OPS_JSON: &str =
        r#"[{"uuid":"","name":"Steve","level":4,"bypassesPlayerLimit":false}]"#;

    // ── 通道一：RCON ──
    let (mut rcon_guard, _rcon_stdin, rcon_stdout, _rcon_game, rcon_port) =
        start_server("cmd_rcon", Some(OPS_JSON));
    let rcon_outputs = rcon_call(
        rcon_port,
        "consolepass",
        &[
            "help",
            "help say",
            "list",
            "version",
            "plugins",
            "tps",
            "say hello everyone",
            "deop Steve",
            "deop Steve",
            "op Steve",
            "reload",
            "stop",
        ],
    )
    .await;
    assert!(
        rcon_outputs[0].contains("System chat: /help "),
        "{:?}",
        rcon_outputs[0]
    );
    for name in [
        "help", "list", "version", "plugins", "tps", "op", "deop", "say", "reload", "stop",
    ] {
        assert!(
            rcon_outputs[0].contains(&format!("System chat: /{name} ")),
            "missing `/{name}` in {:?}",
            rcon_outputs[0]
        );
    }
    assert!(
        rcon_outputs[1].starts_with("System chat: /say <message>"),
        "{:?}",
        rcon_outputs[1]
    );
    assert_eq!(
        rcon_outputs[2],
        "There are 0 of a max of 20 players online:"
    );
    assert_eq!(
        rcon_outputs[3],
        "This server is running qexed version 0.0.1 (Minecraft 26.4.1 / protocol 779)"
    );
    // 内建 21 个 = 原 17 个 + perf.report / permission / code_of_conduct / language。
    assert!(rcon_outputs[4].starts_with("Server Plugins (21):"), "{}", rcon_outputs[4]);
    for id in [
        "qexed.chat",
        "qexed.chat.console",
        "qexed.cmd.api",
        "qexed.cmd.help",
        "qexed.cmd.list",
        "qexed.cmd.version",
        "qexed.cmd.plugins",
        "qexed.cmd.tps",
        "qexed.cmd.op",
        "qexed.cmd.say",
        "qexed.cmd.reload",
        "qexed.cmd.stop",
        "qexed.perf.report",
        "qexed.permission",
        "qexed.code_of_conduct",
        "qexed.language",
    ] {
        assert!(rcon_outputs[4].contains(id), "missing `{id}` in {}", rcon_outputs[4]);
    }
    assert_eq!(
        rcon_outputs[5],
        "TPS from last 1m, 5m, 15m: 0.0, 0.0, 0.0"
    );
    assert_eq!(rcon_outputs[6], "[Server] hello everyone");
    assert_eq!(rcon_outputs[7], "Made Steve no longer a server operator");
    assert_eq!(rcon_outputs[8], "Unknown player `Steve`");
    assert_eq!(rcon_outputs[9], "Unknown player `Steve`");
    assert_eq!(rcon_outputs[10], "Reload complete");
    assert_eq!(rcon_outputs[11], "Stopping the server");
    let exit = rcon_guard.0.wait().unwrap();
    assert!(exit.success(), "RCON /stop must exit cleanly: {exit}");
    assert_eq!(
        std::fs::read_to_string(rcon_stdout.parent().unwrap().join("ops.json"))
            .unwrap_or_default()
            .trim(),
        "[]"
    );
    let _ = std::fs::remove_dir_all(temp_root_of(&rcon_stdout));

    // ── 通道二：stdin 控制台（全新进程，同一批命令） ──
    let (mut stdin_guard, stdin, stdin_stdout, _stdin_game, _stdin_rcon) =
        start_server("cmd_stdin", Some(OPS_JSON));
    let mut stdin = stdin.expect("child stdin");
    for command in [
        "help",
        "list",
        "version",
        "plugins",
        "tps",
        "say from stdin",
        "deop Steve",
        "deop Steve",
        "op Steve",
        "reload",
        "stop",
    ] {
        writeln!(stdin, "{command}").unwrap();
        stdin.flush().unwrap();
    }
    for line in [
        "System chat: /help [command]",
        "There are 0 of a max of 20 players online:",
        "This server is running qexed version 0.0.1 (Minecraft 26.4.1 / protocol 779)",
        // 内建 21 个 = 原 17 个 + perf.report / permission / code_of_conduct / language。
        "Server Plugins (21):",
        "TPS from last 1m, 5m, 15m: 0.0, 0.0, 0.0",
        "[Server] from stdin",
        "Made Steve no longer a server operator",
        "Unknown player `Steve`",
        "Unknown player `Steve`",
        "Reload complete",
        "Stopping the server",
    ] {
        wait_for_console_line(&stdin_stdout, line, Duration::from_secs(15));
    }
    let exit = stdin_guard.0.wait().unwrap();
    assert!(exit.success(), "stdin /stop must exit cleanly: {exit}");
    let stdout = std::fs::read_to_string(&stdin_stdout).unwrap_or_default();
    assert_eq!(
        stdout.matches("console requested stop").count(),
        1,
        "plugin /stop shutdown callback must fire once (no console fallback): {stdout}"
    );
    let _ = std::fs::remove_dir_all(temp_root_of(&stdin_stdout));
}
