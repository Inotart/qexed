//! 协议数据包文档元数据（`packet_docs.json`）。
//!
//! JSON 由 `tools/gen_packets.py` 与包声明同步生成并做 `--check` 漂移校验，包含：
//! 协议/游戏版本目录、全部 305 个 `(包名, stage, direction)` 组合的 tier/ID/字段声明
//! 与版本区间，以及 partial opaque 清单。供 `qexed_doc` 协议文档模块或外部文档站消费。

/// 协议数据包文档 JSON 原文（schema v1，UTF-8）。
pub const PACKET_DOCS_JSON: &str = include_str!("packet_docs.json");
