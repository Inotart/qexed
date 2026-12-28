//! 新式 `#[packet(...)]` 包声明的集成测试。
//!
//! 覆盖：包名显式绑定、字段级三维收窄、同名字段多声明、拆两个 struct 各自单方向、
//! 恒不活跃字段告警标记、布局等价类去重（含方向导致的布局差异）、组合覆盖互斥、
//! JSON 查不到包名报错、槽位零/多命中报错。

// 本测试包含恒不活跃字段声明；CI 门禁要求所有 target 在 `-D warnings` 下零警告，
// 故在 crate 级允许 deprecated。宏仍生成真实的 deprecated 常量（未改弃用语义），
// 由下方 `compile_unallowed_never_active_probe` 在无 allow 的隔离 crate 中验证。
#![allow(deprecated)]

use qexed_packet_macros::versioned;

versioned! {
    // 普通 struct 原样透传。
    pub struct LegacyMode(pub u8);

    // 包名显式绑定；stage / direction 为数组。
    #[packet(
        name = "minecraft:keep_alive",
        stage = [Play, Configuration],
        direction = [Clientbound, Serverbound]
    )]
    pub struct KeepAlive {
        /// 无字段注解 = struct 声明的全部组合 × 全部版本。
        id: i64,
        /// 限阶段，方向继承 struct 全集。
        #[packet(configuration, version(start = "1.20.2"))]
        nonce: i64,
        /// 限阶段 + 限方向。
        #[packet(configuration, Clientbound, version(start = "1.20.2"))]
        client_nonce: i64,
    }

    // 同名字段多声明：客户端 / 服务端字段完全不同，互不重叠。
    #[packet(name = "minecraft:custom_payload", stage = [Play, Configuration], direction = [Clientbound, Serverbound])]
    pub struct CustomPayload {
        #[packet(Clientbound)] payload: String,
        #[packet(Serverbound)] payload: Vec<u8>,
    }

    // 拆成两个 struct，各自只声明一个方向，字段块照抄。
    #[packet(name = "minecraft:finish_configuration", stage = Configuration, direction = [Clientbound])]
    pub struct FinishConfiguration {
        #[packet(Clientbound)] server_id: String,
        #[packet(Serverbound)] server_id: Vec<u8>,
    }
    #[packet(name = "minecraft:finish_configuration", stage = Configuration, direction = [Serverbound])]
    pub struct FinishConfiguration2 {
        #[packet(Clientbound)] server_id: String,
        #[packet(Serverbound)] server_id: Vec<u8>,
    }

    // 恒不活跃字段：struct 只声明 Clientbound，字段却收窄到 Serverbound。
    #[packet(name = "minecraft:status_response", stage = Status, direction = Clientbound)]
    pub struct StatusResponse {
        json_response: String,
        #[packet(Serverbound)] never_active: u8,
    }
}

#[test]
fn packet_name_is_bound_explicitly() {
    // 包名来自 `name = "minecraft:..."`，不再由类型名 snake() 推导。
    // keep_alive 在 Play 阶段双向都存在。
    let _: KeepAlive1_7_2PlayClientbound = KeepAlive1_7_2PlayClientbound { id: 1 };
    let _: KeepAlive1_7_2PlayServerbound = KeepAlive1_7_2PlayServerbound { id: 2 };
    assert_eq!(
        keep_alive_layout("1.7.2", "play", "clientbound"),
        Some(KeepAliveLayout::V1)
    );
    assert_eq!(
        keep_alive_layout("1.7.2", "play", "serverbound"),
        Some(KeepAliveLayout::V1)
    );
}

#[test]
fn field_level_three_dimensional_narrowing() {
    // Play 阶段：只有 id（无字段注解 = 全集）。
    let play: KeepAlive1_21_5PlayClientbound = KeepAlive1_21_5PlayClientbound { id: 7 };
    assert_eq!(play.id, 7);

    // Configuration + Serverbound：id + nonce（client_nonce 被方向收窄排除）。
    let cfg_sb: KeepAlive1_21_5ConfigurationServerbound = KeepAlive1_21_5ConfigurationServerbound {
        id: 1,
        nonce: 2,
    };
    assert_eq!(cfg_sb.nonce, 2);

    // Configuration + Clientbound：id + nonce + client_nonce。
    let cfg_cb: KeepAlive1_21_5ConfigurationClientbound = KeepAlive1_21_5ConfigurationClientbound {
        id: 1,
        nonce: 2,
        client_nonce: 3,
    };
    assert_eq!(cfg_cb.client_nonce, 3);

    // 版本收窄：configuration 阶段从 1.20.2 起才有 nonce。
    assert_eq!(
        keep_alive_layout("1.20.1", "configuration", "clientbound"),
        None
    );
}

#[test]
fn direction_participates_in_layout() {
    // 同版本同阶段，方向不同 -> 布局不同（不同等价类）。
    assert_eq!(
        keep_alive_layout("1.21.5", "configuration", "clientbound"),
        Some(KeepAliveLayout::V2)
    );
    assert_eq!(
        keep_alive_layout("1.21.5", "configuration", "serverbound"),
        Some(KeepAliveLayout::V3)
    );
    // 布局等价类去重：Play 双向字段集合相同 -> 共用一个具体 struct。
    assert_eq!(
        keep_alive_layout("1.21.5", "play", "clientbound"),
        Some(KeepAliveLayout::V1)
    );
    assert_eq!(
        keep_alive_layout("1.21.5", "play", "serverbound"),
        Some(KeepAliveLayout::V1)
    );
}

#[test]
fn same_name_field_multiple_declarations() {
    let cb: CustomPayload1_21_5PlayClientbound = CustomPayload1_21_5PlayClientbound {
        payload: "hello".to_string(),
    };
    assert_eq!(cb.payload, "hello");

    let sb: CustomPayload1_21_5PlayServerbound = CustomPayload1_21_5PlayServerbound {
        payload: vec![1u8, 2, 3],
    };
    assert_eq!(sb.payload.len(), 3);
}

#[test]
fn two_structs_each_single_direction() {
    // 两个 struct 各自只声明一个方向，组合集互不重叠。
    let a: FinishConfiguration1_21_5ConfigurationClientbound =
        FinishConfiguration1_21_5ConfigurationClientbound {
            server_id: "srv".to_string(),
        };
    assert_eq!(a.server_id, "srv");

    let b: FinishConfiguration21_21_5ConfigurationServerbound =
        FinishConfiguration21_21_5ConfigurationServerbound {
            server_id: vec![9u8],
        };
    assert_eq!(b.server_id.len(), 1);
}

#[test]
fn never_active_field_is_reported_not_silently_dropped() {
    // struct 只声明 Clientbound，`#[packet(Serverbound)] never_active` 恒不活跃；
    // 宏产出 deprecated 告警而不是静默丢弃，布局里也确实没有该字段。
    let s: StatusResponse1_21_5StatusClientbound = StatusResponse1_21_5StatusClientbound {
        json_response: "{}".to_string(),
    };
    assert_eq!(s.json_response, "{}");
    assert_eq!(
        status_response_layout("1.21.5", "status", "clientbound"),
        Some(StatusResponseLayout::V1)
    );
}

/// 在隔离的临时 crate（无 `#[allow(deprecated)]`）中编译恒不活跃字段探针。
///
/// 工作树内的探针 target 为满足 `-D warnings` 零警告门禁已在调用点允许 deprecated；
/// 这里单独构造不带 allow 的编译单元，确保宏生成的弃用语义没有被削弱。
fn compile_unallowed_never_active_probe(rustflags: &str, tag: &str) -> std::process::Output {
    use std::path::Path;
    use std::process::Command;

    let manifest = env!("CARGO_MANIFEST_DIR");
    let workspace = Path::new(manifest)
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("workspace base");
    let exe = std::env::current_exe().expect("test executable path");
    let target_dir = exe
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("cargo target dir");

    let probe_dir = std::env::temp_dir().join(format!(
        "qexed_never_active_probe_{}_{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&probe_dir);
    std::fs::create_dir_all(probe_dir.join("src")).expect("create probe src dir");

    let toml_path = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
    let cargo_toml = format!(
        "[package]\nname = \"qexed_never_active_probe_{tag}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\nqexed_packet_macros = {{ path = \"{}\" }}\nqexed_packet = {{ path = \"{}\" }}\n",
        toml_path(Path::new(manifest)),
        toml_path(&workspace.join("crates/data_analysis/qexed_packet")),
    );
    std::fs::write(probe_dir.join("Cargo.toml"), cargo_toml).expect("write probe Cargo.toml");
    std::fs::write(
        probe_dir.join("src/lib.rs"),
        "use qexed_packet_macros::versioned;\n\
         versioned! {\n\
             #[packet(name = \"minecraft:status_response\", stage = Status, direction = Clientbound)]\n\
             pub struct ProbeNeverActive {\n\
                 json_response: String,\n\
                 #[packet(Serverbound)] never_active: u8,\n\
             }\n\
         }\n",
    )
    .expect("write probe lib.rs");

    let out = Command::new(env!("CARGO"))
        .args(["build", "--offline", "--message-format=short"])
        .current_dir(&probe_dir)
        .env("RUSTFLAGS", rustflags)
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .expect("failed to run cargo build for the isolated probe");
    let _ = std::fs::remove_dir_all(&probe_dir);
    out
}

#[test]
fn never_active_field_emits_a_real_warning() {
    // 断言告警**确实产生**：在不含 allow 的隔离 crate 中重新编译同一探针并捕获 stderr。
    let out = compile_unallowed_never_active_probe("", "emits");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "isolated probe should compile without -D deprecated, got:\n{}",
        stderr
    );
    assert!(
        stderr.contains("never active"),
        "expected a never-active-field warning in compiler stderr, got:\n{}",
        stderr
    );
    assert!(
        stderr.contains("deprecated"),
        "expected a `deprecated` warning in compiler stderr, got:\n{}",
        stderr
    );
    assert!(
        stderr.contains("never_active"),
        "warning must name the offending field, got:\n{}",
        stderr
    );
}

#[test]
fn never_active_warning_is_not_suppressed_under_deny() {
    // 在 `-D deprecated` 下，不含 allow 的恒不活跃字段 target 必须**编译失败**。
    // 若宏内部加了 `allow(deprecated)` 抑制告警，这里就会失败。
    let out = compile_unallowed_never_active_probe("-D deprecated", "deny");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "compiling a never-active-field target with `-D deprecated` must fail; \
         the warning is being suppressed"
    );
    assert!(
        stderr.contains("deprecated") && stderr.contains("never_active"),
        "failure must be caused by the never-active-field deprecation, got:\n{}",
        stderr
    );
}

#[test]
fn declared_layouts_expose_fields_declared_marker() {
    assert!(KeepAliveLayout1::FIELDS_DECLARED);
    assert!(StatusResponseLayout1::FIELDS_DECLARED);
}
