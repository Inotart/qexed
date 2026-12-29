//! 真实服务端集成测试：`QEXED_ROOT/server.properties` 驱动监听/MOTD/最大玩家数/RCON，
//! 环境变量优先覆盖，启动日志输出 `Done (Xs)!`。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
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
        "qexed_server_paper_config_{label}_{}_{}",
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

fn start_server(root: &Path, extra_env: &[(&str, &str)]) -> (ChildGuard, PathBuf, PathBuf) {
    let stdout_path = root.join("server.out.log");
    let stderr_path = root.join("server.err.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_qexed_server"));
    command
        .current_dir(root)
        .env("QEXED_ROOT", root)
        .env("QEXED_CONFIG_ROOT", root)
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "20")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let child = command.spawn().expect("spawn qexed_server");
    (ChildGuard(child), stdout_path, stderr_path)
}

fn read_varint<R: Read>(reader: &mut R) -> std::io::Result<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let mut byte = [0_u8; 1];
        reader.read_exact(&mut byte)?;
        result |= ((byte[0] & 0x7f) as u32) << shift;
        if byte[0] & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift >= 35 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "varint too long",
            ));
        }
    }
    Ok(result as i32)
}

fn encode_varint(mut value: u32, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn write_string(text: &str, out: &mut Vec<u8>) {
    encode_varint(text.len() as u32, out);
    out.extend_from_slice(text.as_bytes());
}

fn status_json(port: u16) -> serde_json::Value {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect status");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut handshake = Vec::new();
    encode_varint(0, &mut handshake);
    encode_varint(779, &mut handshake);
    write_string("localhost", &mut handshake);
    handshake.extend_from_slice(&port.to_be_bytes());
    encode_varint(1, &mut handshake);
    let mut frame = Vec::new();
    encode_varint(handshake.len() as u32, &mut frame);
    frame.extend_from_slice(&handshake);
    stream.write_all(&frame).unwrap();
    stream.write_all(&[0x01, 0x00]).unwrap();
    stream.flush().unwrap();

    let len = read_varint(&mut stream).expect("read packet len") as usize;
    let mut payload = vec![0_u8; len];
    stream.read_exact(&mut payload).unwrap();
    assert_eq!(payload[0], 0, "status_response packet id");
    let mut slice = &payload[1..];
    let text_len = read_varint(&mut slice).unwrap() as usize;
    let text = std::str::from_utf8(&slice[..text_len]).unwrap();
    serde_json::from_str(text).expect("parse status json")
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
    let auth = read_packet(&mut stream)
        .await
        .unwrap()
        .expect("auth response");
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

fn wait_for_done(stdout_path: &Path, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(stdout_path).unwrap_or_default();
        if text.contains("Done (") {
            return text;
        }
        if Instant::now() >= deadline {
            panic!("server did not log Done within {timeout:?}; stdout:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn server_properties_configure_listener_status_rcon_and_done_log() {
    let root = temp_root("properties");
    let game_port = free_port();
    let rcon_port = free_port();
    std::fs::write(
        root.join("server.properties"),
        format!(
            "#Minecraft server properties\nserver-ip=127.0.0.1\nserver-port={game_port}\nmotd=Qexed Paper Config\nonline-mode=false\nmax-players=16\nnetwork-compression-threshold=128\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password=paperpass\nlevel-name=dungeon_tpl\nview-distance=6\n"
        ),
    )
    .unwrap();

    let (_guard, stdout_path, stderr_path) = start_server(&root, &[]);
    assert!(
        wait_for_port(game_port, Duration::from_secs(20)),
        "server did not bind server.properties port {game_port}; stderr:\n{}",
        std::fs::read_to_string(&stderr_path).unwrap_or_default()
    );
    let stdout = wait_for_done(&stdout_path, Duration::from_secs(20));
    let done_line = stdout
        .lines()
        .find(|line| line.contains("Done (") && line.contains("s)!"))
        .expect("Done (Xs)! line")
        .to_string();
    assert!(done_line.contains("For help, type \"help\""), "{done_line}");
    assert!(
        stdout.contains(&format!("qexed_server rcon listening on 127.0.0.1:{rcon_port}")),
        "stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("qexed_server level-name: dungeon_tpl"),
        "stdout:\n{stdout}"
    );

    // Status 反映 server.properties 的 MOTD 与最大玩家数。
    let status = status_json(game_port);
    assert_eq!(status["description"]["text"], "Qexed Paper Config");
    assert_eq!(status["players"]["max"], 16);

    // RCON 冒烟命令（与 smoke_test.py 相同集合）。
    let outputs = rcon_call(
        rcon_port,
        "paperpass",
        &["version", "plugins", "tps", "list"],
    )
    .await;
    assert!(
        outputs[0].starts_with("This server is running qexed version"),
        "{:?}",
        outputs[0]
    );
    assert!(
        outputs[1].starts_with("Server Plugins ("),
        "plugins: {}",
        outputs[1]
    );
    assert!(outputs[1].contains("qexed.play.26_4_1"), "{}", outputs[1]);
    assert!(outputs[2].starts_with("TPS from last 1m, 5m, 15m:"), "{}", outputs[2]);
    assert!(
        outputs[3].starts_with("There are 0 of a max of 16 players online:"),
        "{}",
        outputs[3]
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn env_overrides_server_properties_and_rcon_can_be_disabled() {
    let root = temp_root("env_override");
    let game_port_from_props = free_port();
    let game_port = free_port();
    let rcon_port = free_port();
    std::fs::write(
        root.join("server.properties"),
        format!(
            "server-ip=127.0.0.1\nserver-port={game_port_from_props}\nmotd=From File\nmax-players=200\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password=filepass\n"
        ),
    )
    .unwrap();
    let bind = format!("127.0.0.1:{game_port}");
    let (_guard, stdout_path, _stderr_path) = start_server(
        &root,
        &[
            ("QEXED_BIND", bind.as_str()),
            ("QEXED_MOTD", "From Env"),
            ("QEXED_MAX_PLAYERS", "7"),
            ("QEXED_RCON_ENABLED", "false"),
        ],
    );
    assert!(wait_for_port(game_port, Duration::from_secs(20)));
    wait_for_done(&stdout_path, Duration::from_secs(20));
    let status = status_json(game_port);
    assert_eq!(status["description"]["text"], "From Env");
    assert_eq!(status["players"]["max"], 7);
    assert!(
        TcpStream::connect(("127.0.0.1", rcon_port)).is_err(),
        "RCON should be disabled by QEXED_RCON_ENABLED=false"
    );
    let _ = std::fs::remove_dir_all(&root);
}
