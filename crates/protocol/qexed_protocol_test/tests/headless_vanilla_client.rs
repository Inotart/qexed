//! 无头原版 Minecraft 客户端（26.4.1 / 协议 779）端到端集成测试。
//!
//! 本测试通过 `org.spongepowered.gradle.vanilla` 构建的原版客户端 jar，驱动真正的
//! `net.minecraft.network.Connection`、原版协议注册表/codec、原版 X25519/HKDF
//! 会话密钥交换与 `RegistryDataCollector`，不启动窗口/渲染器。
//! 与自研 Rust 客户端相比，这能验证服务端发出的每一个包都能被真正的原版客户端解码。

use std::sync::Arc;

use qexed_protocol_test::harness::{MockVerifier, mock_auth, mojang_auth, spawn_local_server};
use qexed_protocol_test::{
    HeadlessClientOptions, HeadlessClientReport, HeadlessMode, MatrixOptions, run_headless_client,
    run_headless_client_117, run_headless_client_118, run_headless_client_for_version,
    run_parallel_matrix,
};
use qexed_status::ServerSettings;

fn settings(online: bool, compression_threshold: i32) -> ServerSettings {
    ServerSettings {
        compression_threshold,
        online_mode: online,
        max_players: 42,
        ..ServerSettings::default()
    }
}

async fn probe(
    addr: std::net::SocketAddr,
    mode: HeadlessMode,
    username: &str,
) -> qexed_protocol_test::HeadlessClientReport {
    let options = HeadlessClientOptions {
        host: addr.ip().to_string(),
        port: addr.port(),
        username: username.to_string(),
        mode,
        timeout_ms: 25_000,
    };
    tokio::task::spawn_blocking(move || run_headless_client(&options))
        .await
        .expect("headless client thread")
        .expect("run headless vanilla client")
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_26_4_1_completes_status_and_login() {
    let server = spawn_local_server(settings(false, 256), mojang_auth())
        .await
        .expect("spawn hand");

    let status = probe(server.addr, HeadlessMode::Status, "HeadlessVanilla").await;
    assert!(status.ok, "{}", status.summary());
    assert_eq!(status.outcome, "Status");
    assert_eq!(status.vanilla_protocol, 779);
    assert_eq!(status.version_name.as_deref(), Some("26.4.1"));
    assert_eq!(status.version_protocol, Some(779));
    assert_eq!(status.motd.as_deref(), Some("A Qexed Server"));
    assert_eq!(status.ping, Some(72623859790382089));

    let login = probe(server.addr, HeadlessMode::Login, "HeadlessVanilla").await;
    assert!(login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "Play");
    assert_eq!(login.vanilla_protocol, 779);
    assert_eq!(login.encryption, "ModernX25519");
    assert_eq!(login.compression, Some(256));
    assert!(login.registries >= 19, "registries={}", login.registries);
    assert!(login.registry_entries >= 500, "entries={}", login.registry_entries);
    assert!(login.tags > 0, "tags={}", login.tags);
    assert!(login.play_packets.contains(&"handleLogin".to_string()));
    assert_eq!(login.player_id, Some(1));
    assert_eq!(login.levels, Some(1));
    assert!(
        login
            .steps
            .iter()
            .any(|s| s.contains("serverbound_key sent (X25519/HKDF)")),
        "missing vanilla key exchange step"
    );
    assert!(
        login
            .steps
            .iter()
            .any(|s| s.contains("finish_configuration")),
        "missing finish_configuration step"
    );

    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_26_4_1_online_mode_login() {
    let verifier = Arc::new(MockVerifier::accept());
    let server = spawn_local_server(settings(true, 256), mock_auth(verifier.clone()))
        .await
        .expect("spawn hand");

    let login = probe(server.addr, HeadlessMode::Login, "HeadlessOnline").await;
    assert!(login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "Play");
    assert_eq!(login.encryption, "ModernX25519");
    assert!(login.play_packets.contains(&"handleLogin".to_string()));
    assert!(verifier.calls() >= 1, "mock session verifier was not called");

    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_reports_unsupported_protocol_disconnect() {
    let mut restricted = settings(false, 256);
    restricted.supported_protocols = 769..=769;
    let server = spawn_local_server(restricted, mojang_auth())
        .await
        .expect("spawn hand");

    let login = probe(server.addr, HeadlessMode::Login, "HeadlessRejected").await;
    assert!(!login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "disconnected");
    assert!(
        login
            .disconnect_reason
            .as_deref()
            .unwrap_or_default()
            .contains("Unsupported protocol"),
        "unexpected reason: {:?}",
        login.disconnect_reason
    );

    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_26_4_1_login_without_compression() {
    let server = spawn_local_server(settings(false, -1), mojang_auth())
        .await
        .expect("spawn hand");

    let login = probe(server.addr, HeadlessMode::Login, "HeadlessNoComp").await;
    assert!(login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "Play");
    assert_eq!(login.compression, None);
    assert!(login.play_packets.contains(&"handleLogin".to_string()));

    server.stop().await;
}

/// 1.18.2（协议 758）真实原版客户端端到端回归：原版
/// `ClientboundLoginPacket` / `DimensionType.CODEC` 必须能解码服务端发出的维度 NBT。
#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_1_18_2_accepts_dimension_nbt_and_joins() {
    let server = spawn_local_server(settings(false, 256), mojang_auth())
        .await
        .expect("spawn hand");

    let options = HeadlessClientOptions {
        host: server.addr.ip().to_string(),
        port: server.addr.port(),
        username: "Headless118".to_string(),
        mode: HeadlessMode::Login,
        timeout_ms: 25_000,
    };
    let login = tokio::task::spawn_blocking(move || run_headless_client_118(&options))
        .await
        .expect("headless 1.18.2 thread")
        .expect("run headless vanilla 1.18.2 client");

    assert!(login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "Play");
    assert_eq!(login.vanilla_version.as_deref(), Some("1.18.2"));
    assert_eq!(login.vanilla_protocol, 758);
    // 离线模式不发送 ClientboundHelloPacket，因此无 RSA/AES 加密阶段。
    assert_eq!(login.encryption, "None");
    assert_eq!(login.compression, Some(256));
    assert_eq!(login.dimension_min_y, Some(-64));
    assert_eq!(login.dimension_height, Some(384));
    assert_eq!(login.dimension_logical_height, Some(384));
    assert!(login.play_packets.contains(&"handleLogin".to_string()));

    server.stop().await;
}

/// 1.17.1（协议 756）真实原版客户端端到端回归：原版
/// `ClientboundLoginPacket` / `DimensionType.CODEC` 必须能解码含 `min_y` / `height`
/// 的 1.17 维度 NBT（且 `infiniburn` 仍为无 `#` 前缀的 ResourceLocation）。
#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_1_17_1_accepts_dimension_nbt_and_joins() {
    let server = spawn_local_server(settings(false, 256), mojang_auth())
        .await
        .expect("spawn hand");

    let options = HeadlessClientOptions {
        host: server.addr.ip().to_string(),
        port: server.addr.port(),
        username: "Headless117".to_string(),
        mode: HeadlessMode::Login,
        timeout_ms: 25_000,
    };
    let login = tokio::task::spawn_blocking(move || run_headless_client_117(&options))
        .await
        .expect("headless 1.17.1 thread")
        .expect("run headless vanilla 1.17.1 client");

    assert!(login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "Play");
    assert_eq!(login.vanilla_version.as_deref(), Some("1.17.1"));
    assert_eq!(login.vanilla_protocol, 756);
    assert_eq!(login.encryption, "None");
    assert_eq!(login.compression, Some(256));
    assert_eq!(login.dimension_min_y, Some(0));
    assert_eq!(login.dimension_height, Some(256));
    assert_eq!(login.dimension_logical_height, Some(256));
    assert!(login.play_packets.contains(&"handleLogin".to_string()));

    server.stop().await;
}

/// 社区 Yarn 映射无头原版客户端（1.9.1 / 协议 108）端到端回归：
/// 1.9.1 的 Join Game `dimension` 字段由 i8 变为 i32，服务端不得沿用 1.9 的 G3 布局。
#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_community_1_9_1_accepts_int_dimension_and_joins() {
    let server = spawn_local_server(settings(false, 256), mojang_auth())
        .await
        .expect("spawn hand");

    let options = HeadlessClientOptions {
        host: server.addr.ip().to_string(),
        port: server.addr.port(),
        username: "Headless191".to_string(),
        mode: HeadlessMode::Login,
        timeout_ms: 25_000,
    };
    let login = tokio::task::spawn_blocking(move || {
        run_headless_client_for_version("1.9.1", &options)
    })
    .await
    .expect("headless 1.9.1 thread")
    .expect("run headless vanilla 1.9.1 client");

    assert!(login.ok, "{}", login.summary());
    assert_eq!(login.outcome, "Play");
    assert_eq!(login.vanilla_version.as_deref(), Some("1.9.1"));
    assert_eq!(login.vanilla_protocol, 108);
    assert_eq!(login.mapping, "community-yarn");
    assert_eq!(login.compression, Some(256));
    assert!(login.play_packets.contains(&"onGameJoin".to_string()));

    server.stop().await;
}

/// 社区 Yarn 映射无头原版客户端代际覆盖（1.7.2 / 1.13.2）回归。
#[tokio::test(flavor = "multi_thread")]
async fn headless_vanilla_community_covers_1_7_2_and_1_13_2() {
    let server = spawn_local_server(settings(false, 256), mojang_auth())
        .await
        .expect("spawn hand");

    for (version, protocol) in [("1.7.2", 4), ("1.13.2", 404)] {
        let options = HeadlessClientOptions {
            host: server.addr.ip().to_string(),
            port: server.addr.port(),
            username: "HeadlessCom".to_string(),
            mode: HeadlessMode::Login,
            timeout_ms: 25_000,
        };
        let login: HeadlessClientReport = tokio::task::spawn_blocking(move || {
            run_headless_client_for_version(version, &options)
        })
        .await
        .expect("headless community thread")
        .expect("run headless community client");

        assert!(login.ok, "{}", login.summary());
        assert_eq!(login.outcome, "Play", "{}", login.summary());
        assert_eq!(login.vanilla_version.as_deref(), Some(version));
        assert_eq!(login.vanilla_protocol, protocol);
        assert_eq!(login.mapping, "community-yarn");
        assert!(login.play_packets.contains(&"onGameJoin".to_string()));
    }

    server.stop().await;
}

/// 一次性并行全版本矩阵回归（覆盖官方映射与社区 Yarn 映射无头客户端与对应原版 codec）。
#[tokio::test(flavor = "multi_thread")]
async fn parallel_matrix_verifies_all_representative_protocols() {
    let report = run_parallel_matrix(MatrixOptions {
        protocols: vec![4, 108, 404, 755, 756, 757, 758, 779],
        jobs: 4,
        ..Default::default()
    })
    .await
    .expect("run parallel matrix");

    assert_eq!(report.total, 8);
    assert!(report.is_success(), "matrix report: {report:?}");
    for protocol in [4, 108, 404, 755, 756, 757, 758, 779] {
        let row = report.rows.iter().find(|r| r.protocol == protocol).unwrap();
        assert!(row.client_ok && row.ok, "{}", row.display());
        // oracle（ASM 反射帧回放）为诊断信息，不作为硬门槛；见 README 覆盖边界。
        qexed_log::stderr_line(&format!("diagnostic: {}", row.display()));
    }
    for protocol in [756, 758, 779] {
        let row = report.rows.iter().find(|r| r.protocol == protocol).unwrap();
        assert_eq!(row.headless_ok, Some(true), "{}", row.display());
        assert_eq!(row.headless_mapping.as_deref(), Some("mojang-official"));
    }
    for protocol in [4, 108, 404] {
        let row = report.rows.iter().find(|r| r.protocol == protocol).unwrap();
        assert_eq!(row.headless_ok, Some(true), "{}", row.display());
        assert_eq!(row.headless_mapping.as_deref(), Some("community-yarn"));
    }
}
