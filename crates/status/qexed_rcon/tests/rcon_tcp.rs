//! 真实 TCP 集成测试：Source RCON 认证、命令分发、认证失败断开与多客户端。

use std::sync::Arc;

use qexed_rcon::{
    RconConfig, RconHandler, RconPacket, RconServer, TYPE_AUTH, TYPE_AUTH_RESPONSE, TYPE_EXEC,
    TYPE_RESPONSE, read_packet, write_packet,
};
use tokio::net::TcpStream;

fn config(password: &str) -> RconConfig {
    RconConfig {
        enabled: true,
        host: "127.0.0.1".to_string(),
        port: 0,
        password: password.to_string(),
    }
}

struct EchoHandler;

impl RconHandler for EchoHandler {
    fn handle(&self, command: &str) -> String {
        match command {
            "version" => "qexed test".to_string(),
            "plugins" => "Server Plugins (1):\n- test.plugin (0.1.0)".to_string(),
            other => format!("echo:{other}"),
        }
    }
}

#[tokio::test]
async fn authenticates_and_serves_commands_over_tcp() {
    let server = RconServer::bind(&config("secret"), Arc::new(EchoHandler))
        .await
        .expect("bind rcon");
    let addr = server.local_addr();
    let task = tokio::spawn(server.serve());

    let mut stream = TcpStream::connect(addr).await.expect("connect rcon");
    write_packet(
        &mut stream,
        &RconPacket {
            id: 7,
            kind: TYPE_AUTH,
            body: "secret".to_string(),
        },
    )
    .await
    .unwrap();
    let auth = read_packet(&mut stream).await.unwrap().expect("auth response");
    assert_eq!(auth.id, 7);
    assert_eq!(auth.kind, TYPE_AUTH_RESPONSE);
    assert!(auth.body.is_empty());

    for (id, command, expected) in [
        (8, "version", "qexed test"),
        (9, "/plugins", "Server Plugins (1):\n- test.plugin (0.1.0)"),
        (10, "  hello world  ", "echo:hello world"),
    ] {
        write_packet(
            &mut stream,
            &RconPacket {
                id,
                kind: TYPE_EXEC,
                body: command.to_string(),
            },
        )
        .await
        .unwrap();
        let response = read_packet(&mut stream).await.unwrap().expect("command response");
        assert_eq!(response.id, id);
        assert_eq!(response.kind, TYPE_RESPONSE);
        assert_eq!(response.body, expected);
    }
    drop(stream);

    // 第二个客户端可独立并发连接。
    let mut other = TcpStream::connect(addr).await.expect("connect second client");
    write_packet(
        &mut other,
        &RconPacket {
            id: 1,
            kind: TYPE_AUTH,
            body: "secret".to_string(),
        },
    )
    .await
    .unwrap();
    let auth = read_packet(&mut other).await.unwrap().expect("auth response");
    assert_eq!(auth.id, 1);
    write_packet(
        &mut other,
        &RconPacket {
            id: 2,
            kind: TYPE_EXEC,
            body: "ping".to_string(),
        },
    )
    .await
    .unwrap();
    let response = read_packet(&mut other).await.unwrap().expect("command response");
    assert_eq!(response.body, "echo:ping");

    task.abort();
}

#[tokio::test]
async fn wrong_password_returns_minus_one_and_closes_connection() {
    let server = RconServer::bind(&config("secret"), Arc::new(EchoHandler))
        .await
        .expect("bind rcon");
    let addr = server.local_addr();
    let task = tokio::spawn(server.serve());

    let mut stream = TcpStream::connect(addr).await.expect("connect rcon");
    write_packet(
        &mut stream,
        &RconPacket {
            id: 55,
            kind: TYPE_AUTH,
            body: "wrong".to_string(),
        },
    )
    .await
    .unwrap();
    let response = read_packet(&mut stream).await.unwrap().expect("auth response");
    assert_eq!(response.id, -1);
    assert_eq!(response.kind, TYPE_AUTH_RESPONSE);
    // 认证失败后服务端关闭连接。
    assert!(read_packet(&mut stream).await.unwrap().is_none());

    task.abort();
}

#[tokio::test]
async fn command_before_auth_is_rejected_with_minus_one() {
    let server = RconServer::bind(&config("secret"), Arc::new(EchoHandler))
        .await
        .expect("bind rcon");
    let addr = server.local_addr();
    let task = tokio::spawn(server.serve());

    let mut stream = TcpStream::connect(addr).await.expect("connect rcon");
    write_packet(
        &mut stream,
        &RconPacket {
            id: 3,
            kind: TYPE_EXEC,
            body: "version".to_string(),
        },
    )
    .await
    .unwrap();
    let response = read_packet(&mut stream).await.unwrap().expect("reject response");
    assert_eq!(response.id, -1);
    assert_eq!(response.kind, TYPE_AUTH_RESPONSE);

    task.abort();
}
