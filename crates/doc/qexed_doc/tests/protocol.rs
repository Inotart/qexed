//! 协议数据包文档模型、Markdown 渲染与 CLI 端到端测试。

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use qexed_doc::protocol::{
    PacketDoc, PacketFieldDoc, PacketIdDoc, PartialOpaqueDoc, ProtocolCatalog,
    ProtocolDocStats, ProtocolVersionInfo, packet_slug,
};

fn sample_catalog() -> ProtocolCatalog {
    ProtocolCatalog {
        schema_version: 1,
        generated_by: "unit-test".to_string(),
        protocols: vec![
            ProtocolVersionInfo {
                protocol: 763,
                versions: vec!["1.20.1".to_string()],
            },
            ProtocolVersionInfo {
                protocol: 779,
                versions: vec!["26.4.1".to_string()],
            },
        ],
        stages: vec!["play".to_string()],
        directions: vec!["clientbound".to_string()],
        stats: ProtocolDocStats {
            protocols: 2,
            release_versions: 2,
            combos: 2,
            modules: 2,
            typed: 1,
            empty: 0,
            opaque: 1,
            field_decls: 2,
            partial_opaque: 1,
        },
        partial_opaque: vec![PartialOpaqueDoc {
            name: "minecraft:sample_opaque".to_string(),
            stage: "play".to_string(),
            direction: "clientbound".to_string(),
            field: "tail".to_string(),
        }],
        packets: vec![
            PacketDoc {
                name: "minecraft:sample_typed".to_string(),
                module: "sample_typed".to_string(),
                stage: "play".to_string(),
                direction: "clientbound".to_string(),
                tier: "typed".to_string(),
                description: Some("示例数据包说明".to_string()),
                reason: None,
                protocols: vec![763, 779],
                ids: vec![
                    PacketIdDoc {
                        protocol: 763,
                        id: 10,
                    },
                    PacketIdDoc {
                        protocol: 779,
                        id: 11,
                    },
                ],
                fields: vec![
                    PacketFieldDoc {
                        name: "count".to_string(),
                        ty: "VarInt".to_string(),
                        start: Some("1.20.1".to_string()),
                        end: Some("26.4.1".to_string()),
                        doc: Some("示例字段 | 含管道".to_string()),
                    },
                    PacketFieldDoc {
                        name: "speed".to_string(),
                        ty: "LowPrecisionVector".to_string(),
                        start: Some("26.4.1".to_string()),
                        end: Some("26.4.1".to_string()),
                        doc: None,
                    },
                ],
            },
            PacketDoc {
                name: "minecraft:sample_opaque".to_string(),
                module: "sample_opaque".to_string(),
                stage: "play".to_string(),
                direction: "clientbound".to_string(),
                tier: "opaque".to_string(),
                description: None,
                reason: Some("复杂联合体无法自动映射".to_string()),
                protocols: vec![779],
                ids: vec![PacketIdDoc {
                    protocol: 779,
                    id: 12,
                }],
                fields: vec![],
            },
        ],
    }
}

#[test]
fn protocol_catalog_json_roundtrip_and_validate() {
    let catalog = sample_catalog();
    catalog.validate().expect("sample catalog valid");
    let json = catalog.to_json_pretty();
    let parsed = ProtocolCatalog::from_json_str(&json).expect("parse roundtrip");
    assert_eq!(parsed, catalog);

    let mut bad = catalog.clone();
    bad.schema_version = 999;
    assert!(bad.validate().is_err());
    bad.schema_version = 1;
    bad.packets[0].ids.pop();
    assert!(bad.validate().is_err());
}

#[test]
fn field_versions_and_markdown_rendering() {
    let catalog = sample_catalog();
    let typed = &catalog.packets[0];
    assert_eq!(
        typed.fields[0].range_label(),
        "1.20.1..=26.4.1"
    );
    assert_eq!(typed.fields[1].range_label(), "26.4.1");
    assert_eq!(typed.fields_at_version("26.4.1").len(), 2);
    assert_eq!(typed.fields_at_version("1.20.1").len(), 1);
    assert!(typed.fields_at_version("invalid").is_empty());

    let markdown = catalog.render_markdown();
    assert!(markdown.contains("# Qexed 协议数据包文档"));
    assert!(markdown.contains("## 概览"));
    assert!(markdown.contains("## 协议目录"));
    assert!(markdown.contains("| 779 | 26.4.1 |"));
    assert!(markdown.contains("### `minecraft:sample_typed`"));
    assert!(markdown.contains("示例数据包说明"));
    assert!(markdown.contains("| `count` | `VarInt` | 1.20.1..=26.4.1 | 示例字段 \\| 含管道 |"));
    assert!(markdown.contains("Opaque 包：载荷以 `payload: RestBuffer` 无损承载原始字节。"));
    assert!(markdown.contains("复杂联合体无法自动映射"));
    assert!(markdown.contains("partial opaque 字段"));

    let pages = catalog.render_markdown_pages();
    assert_eq!(pages.len(), catalog.packets.len() + 1);
    assert_eq!(pages[0].0, "index.md");
    assert!(pages[0].1.contains("[`minecraft:sample_typed`](packets/play_clientbound_sample_typed.md)"));
    assert_eq!(
        packet_slug(&catalog.packets[0]),
        "play_clientbound_sample_typed"
    );
    assert_eq!(pages[1].0, "packets/play_clientbound_sample_typed.md");
    assert!(pages[1].1.contains("[← 返回索引](../index.md)"));
    assert!(pages[1].1.contains("## `minecraft:sample_typed`"));
    assert_eq!(pages[2].0, "packets/play_clientbound_sample_opaque.md");
}

#[test]
fn protocol_docs_cli_generates_json_and_pages() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "qexed_doc_protocol_test_{}_{}",
        std::process::id(),
        unique
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    let input = dir.join("packet_docs.json");
    fs::write(&input, sample_catalog().to_json_pretty()).expect("write input");

    let exe = env!("CARGO_BIN_EXE_qexed_doc_protocol");
    let out_json = dir.join("out.json");
    let status = std::process::Command::new(exe)
        .arg("--input")
        .arg(&input)
        .arg("--format")
        .arg("json")
        .arg("--out")
        .arg(&out_json)
        .status()
        .expect("run cli json");
    assert!(status.success(), "cli json mode failed");
    let rendered = ProtocolCatalog::from_json_str(
        &fs::read_to_string(&out_json).expect("read out.json"),
    )
    .expect("parse rendered json");
    assert_eq!(rendered, sample_catalog());

    let out_dir = dir.join("pages");
    let status = std::process::Command::new(exe)
        .arg("--input")
        .arg(&input)
        .arg("--out-dir")
        .arg(&out_dir)
        .status()
        .expect("run cli pages");
    assert!(status.success(), "cli pages mode failed");
    assert!(out_dir.join("index.md").is_file());
    assert!(out_dir.join("packets/play_clientbound_sample_typed.md").is_file());
    assert!(out_dir.join("packets/play_clientbound_sample_opaque.md").is_file());
    assert!(
        fs::read_to_string(out_dir.join("index.md"))
            .expect("read index")
            .contains("## 数据包索引")
    );

    let status = std::process::Command::new(exe)
        .arg("--input")
        .arg(&input)
        .arg("--format")
        .arg("json")
        .arg("--out-dir")
        .arg(&out_dir)
        .status()
        .expect("run cli invalid");
    assert!(!status.success(), "json + out-dir must fail");

    let _ = fs::remove_dir_all(&dir);
}
