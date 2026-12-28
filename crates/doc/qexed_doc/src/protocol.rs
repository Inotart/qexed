//! 协议数据包文档模型与渲染。
//!
//! `qexed_protocol` 通过 `packet_docs::PACKET_DOCS_JSON`（由
//! `tools/gen_packets.py` 生成的 `packet_docs.json`）提供机器可读的协议数据包目录；
//! 本模块将其反序列化为 [`ProtocolCatalog`]，并可输出 JSON 或 Markdown 文档页面。
//!
//! 数据模型只描述线协议事实（协议号、版本、阶段、方向、包 ID、布局 tier、字段与版本区间、
//! 说明），不依赖 `qexed_protocol`，因此 `qexed_doc` 仍保持为独立的文档基础库。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// `packet_docs.json` 的当前 schema 版本。
pub const PROTOCOL_DOCS_SCHEMA_VERSION: u32 = 1;

/// 协议数据包文档目录（`packet_docs.json` 的 Rust 模型）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolCatalog {
    /// schema 版本，目前为 [`PROTOCOL_DOCS_SCHEMA_VERSION`]。
    #[serde(default)]
    pub schema_version: u32,
    /// 生成来源标注（例如 `qexed_protocol/tools/gen_packets.py`）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub generated_by: String,
    /// 全部受支持协议及对应游戏版本名（升序）。
    pub protocols: Vec<ProtocolVersionInfo>,
    /// 阶段顺序（`handshake` / `status` / `login` / `configuration` / `play`）。
    pub stages: Vec<String>,
    /// 方向列表（`clientbound` / `serverbound`）。
    pub directions: Vec<String>,
    /// 汇总统计。
    pub stats: ProtocolDocStats,
    /// partial opaque（typed 组合中的 `RestBuffer` 尾字段）清单。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partial_opaque: Vec<PartialOpaqueDoc>,
    /// 全部 `(包名, stage, direction)` 组合，按 `(name, stage, direction)` 升序。
    pub packets: Vec<PacketDoc>,
}

/// 单个协议号与它包含的全部发布版本名。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolVersionInfo {
    /// 协议号，例如 779。
    pub protocol: i32,
    /// 该协议对应的游戏版本名列表，例如 `["26.4.1"]`。
    pub versions: Vec<String>,
}

/// 协议数据包目录的汇总统计。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolDocStats {
    /// 协议数量（当前 54）。
    pub protocols: usize,
    /// 发布版本轴长度（当前 85）。
    pub release_versions: usize,
    /// `(包名, stage, direction)` 组合总数。
    pub combos: usize,
    /// 包声明模块数。
    pub modules: usize,
    /// 已逐字段建模（typed）的组合数。
    pub typed: usize,
    /// 真空包（empty）组合数。
    pub empty: usize,
    /// 整包 opaque（`payload: RestBuffer`）组合数。
    pub opaque: usize,
    /// 字段声明总数。
    pub field_decls: usize,
    /// partial opaque 字段数量。
    #[serde(default)]
    pub partial_opaque: usize,
}

/// 一个 partial opaque 字段：整体 typed，但其中某些版本段以 `RestBuffer` 保留尾字节。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialOpaqueDoc {
    /// 包名，例如 `minecraft:swing_animation`。
    pub name: String,
    /// 阶段。
    pub stage: String,
    /// 方向。
    pub direction: String,
    /// 字段名。
    pub field: String,
}

/// 单个 `(包名, stage, direction)` 组合的文档。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketDoc {
    /// 完整包名，例如 `minecraft:login`。
    pub name: String,
    /// 生成模块名（`src/packets/<module>.rs`）。
    pub module: String,
    /// 阶段：`handshake` / `status` / `login` / `configuration` / `play`。
    pub stage: String,
    /// 方向：`clientbound` / `serverbound`。
    pub direction: String,
    /// 布局分档：`typed` / `empty` / `opaque`。
    pub tier: String,
    /// 包级说明（来自人工维护的 `protocol_docs_overrides.json`，可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// opaque 原因（仅 opaque 组合非空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// 该组合存在的协议号列表（升序）。
    pub protocols: Vec<i32>,
    /// 每个协议下的包 ID。
    pub ids: Vec<PacketIdDoc>,
    /// 字段声明（保留源注释与生效版本区间）。
    #[serde(default)]
    pub fields: Vec<PacketFieldDoc>,
}

/// 一个协议下的包 ID。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketIdDoc {
    /// 协议号。
    pub protocol: i32,
    /// 包 ID。
    pub id: i32,
}

/// 字段声明文档。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketFieldDoc {
    /// 线字段名。
    pub name: String,
    /// 生成的 Rust 类型字符串。
    pub ty: String,
    /// 该字段生效的起始版本（含）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// 该字段生效的结束版本（含）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// 字段说明/来源注释。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
}

impl PacketFieldDoc {
    /// 版本区间的可读标签。
    pub fn range_label(&self) -> String {
        match (&self.start, &self.end) {
            (Some(start), Some(end)) if start == end => start.clone(),
            (Some(start), Some(end)) => format!("{start}..={end}"),
            (Some(start), None) => format!(">={start}"),
            (None, Some(end)) => format!("<={end}"),
            (None, None) => "all".to_string(),
        }
    }
}

impl PacketDoc {
    /// 返回该包在指定版本下的字段（按字段声明顺序；版本区间包含判断）。
    pub fn fields_at_version(&self, version: &str) -> Vec<&PacketFieldDoc> {
        self.fields
            .iter()
            .filter(|field| field_active_at(field, version))
            .collect()
    }
}

fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let trimmed = s.trim().trim_start_matches(['v', 'V']).replace('_', ".");
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn field_active_at(field: &PacketFieldDoc, version: &str) -> bool {
    let Some(v) = parse_version(version) else {
        return false;
    };
    let start_ok = field
        .start
        .as_deref()
        .and_then(parse_version)
        .is_none_or(|start| v >= start);
    let end_ok = field
        .end
        .as_deref()
        .and_then(parse_version)
        .is_none_or(|end| v <= end);
    start_ok && end_ok
}

impl ProtocolCatalog {
    /// 从 `packet_docs.json` 文本反序列化。
    pub fn from_json_str(input: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(input)
    }

    /// 序列化为格式化 JSON。
    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// 检查基础一致性（schema 版本与 packet/ID 数量）。
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != PROTOCOL_DOCS_SCHEMA_VERSION {
            return Err(format!(
                "unsupported protocol docs schema_version {} (expected {PROTOCOL_DOCS_SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        for packet in &self.packets {
            if packet.ids.len() != packet.protocols.len() {
                return Err(format!(
                    "{} {}/{}: protocols/ids 数量不一致",
                    packet.name, packet.stage, packet.direction
                ));
            }
        }
        Ok(())
    }

    /// 按协议号查版本列表。
    pub fn protocol_versions(&self) -> BTreeMap<i32, &ProtocolVersionInfo> {
        self.protocols
            .iter()
            .map(|info| (info.protocol, info))
            .collect()
    }

    /// 渲染单文件 Markdown 文档（概览 + 协议目录 + 全部数据包）。
    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Qexed 协议数据包文档");
        let _ = writeln!(out);
        if !self.generated_by.is_empty() {
            let _ = writeln!(
                out,
                "> 生成来源：`{}` · schema v{}",
                self.generated_by, self.schema_version
            );
            let _ = writeln!(out);
        }
        self.push_overview_markdown(&mut out);
        self.push_protocol_table_markdown(&mut out);
        let _ = writeln!(out, "## 数据包");
        let _ = writeln!(out);
        for packet in &self.packets {
            self.push_packet_markdown(&mut out, packet, "###", None);
        }
        out
    }

    /// 渲染索引页内容（带指向 `packets/<slug>.md` 的链接）。
    pub fn render_index_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Qexed 协议数据包文档");
        let _ = writeln!(out);
        if !self.generated_by.is_empty() {
            let _ = writeln!(
                out,
                "> 生成来源：`{}` · schema v{}",
                self.generated_by, self.schema_version
            );
            let _ = writeln!(out);
        }
        self.push_overview_markdown(&mut out);
        self.push_protocol_table_markdown(&mut out);
        let _ = writeln!(out, "## 数据包索引");
        let _ = writeln!(out);
        for stage in &self.stages {
            let stage_packets: Vec<&PacketDoc> = self
                .packets
                .iter()
                .filter(|packet| &packet.stage == stage)
                .collect();
            if stage_packets.is_empty() {
                continue;
            }
            let _ = writeln!(out, "### {stage}");
            let _ = writeln!(out);
            for direction in &self.directions {
                let dir_packets: Vec<&&PacketDoc> = stage_packets
                    .iter()
                    .filter(|packet| &packet.direction == direction)
                    .collect();
                if dir_packets.is_empty() {
                    continue;
                }
                let _ = writeln!(out, "#### {direction}");
                let _ = writeln!(out);
                for packet in dir_packets {
                    let slug = packet_slug(packet);
                    let fields_note = if packet.fields.is_empty() {
                        String::new()
                    } else {
                        format!("，{} 字段", packet.fields.len())
                    };
                    let _ = writeln!(
                        out,
                        "- [`{}`](packets/{}.md) — tier `{}`，{} 协议{}",
                        packet.name,
                        slug,
                        packet.tier,
                        packet.protocols.len(),
                        fields_note
                    );
                }
                let _ = writeln!(out);
            }
        }
        out
    }

    /// 渲染单个数据包 Markdown 片段。
    pub fn render_packet_markdown(&self, packet: &PacketDoc) -> String {
        let mut out = String::new();
        self.push_packet_markdown(&mut out, packet, "##", None);
        out
    }

    /// 渲染站点用的多页面 Markdown 集合：`index.md` + 每个数据包 `packets/<slug>.md`。
    pub fn render_markdown_pages(&self) -> Vec<(String, String)> {
        let mut pages = Vec::with_capacity(self.packets.len() + 1);
        pages.push(("index.md".to_string(), self.render_index_markdown()));
        for packet in &self.packets {
            let slug = packet_slug(packet);
            let mut content = String::new();
            let _ = writeln!(content, "# `{}`", packet.name);
            let _ = writeln!(content);
            let _ = writeln!(content, "[← 返回索引](../index.md)");
            let _ = writeln!(content);
            self.push_packet_markdown(&mut content, packet, "##", None);
            pages.push((format!("packets/{slug}.md"), content));
        }
        pages
    }

    fn push_overview_markdown(&self, out: &mut String) {
        let _ = writeln!(out, "## 概览");
        let _ = writeln!(out);
        let min_proto = self.protocols.iter().map(|p| p.protocol).min();
        let max_proto = self.protocols.iter().map(|p| p.protocol).max();
        let protocol_range = match (min_proto, max_proto) {
            (Some(min), Some(max)) => format!("{min}..={max}"),
            _ => "-".to_string(),
        };
        let _ = writeln!(
            out,
            "- 支持协议：{} 个（协议号 {protocol_range}），发布版本轴 {} 个",
            self.stats.protocols, self.stats.release_versions
        );
        let _ = writeln!(
            out,
            "- 数据包组合：{} 个，模块 {} 个，字段声明 {} 个",
            self.stats.combos, self.stats.modules, self.stats.field_decls
        );
        let _ = writeln!(
            out,
            "- 布局分档：`typed` {} / `empty` {} / `opaque` {}，partial opaque {}",
            self.stats.typed, self.stats.empty, self.stats.opaque, self.stats.partial_opaque
        );
        let _ = writeln!(out);
        if !self.partial_opaque.is_empty() {
            let _ = writeln!(out, "### partial opaque 字段");
            let _ = writeln!(out);
            for item in &self.partial_opaque {
                let _ = writeln!(
                    out,
                    "- `{}`（{}/{}）字段 `{}`",
                    item.name, item.stage, item.direction, item.field
                );
            }
            let _ = writeln!(out);
        }
    }

    fn push_protocol_table_markdown(&self, out: &mut String) {
        let _ = writeln!(out, "## 协议目录");
        let _ = writeln!(out);
        let _ = writeln!(out, "| 协议 | 游戏版本 |");
        let _ = writeln!(out, "| --- | --- |");
        for info in &self.protocols {
            let _ = writeln!(
                out,
                "| {} | {} |",
                info.protocol,
                md_cell(&info.versions.join(", "))
            );
        }
        let _ = writeln!(out);
    }

    fn push_packet_markdown(
        &self,
        out: &mut String,
        packet: &PacketDoc,
        heading: &str,
        nav_link: Option<&str>,
    ) {
        let _ = writeln!(out, "{heading} `{}`", packet.name);
        let _ = writeln!(out);
        if let Some(link) = nav_link {
            let _ = writeln!(out, "[← 返回索引]({link})");
            let _ = writeln!(out);
        }
        let _ = writeln!(out, "- 模块：`{}`", packet.module);
        let _ = writeln!(out, "- 阶段 / 方向：`{}` / `{}`", packet.stage, packet.direction);
        let _ = writeln!(out, "- tier：`{}`", packet.tier);
        if let Some(reason) = &packet.reason {
            let _ = writeln!(out, "- opaque 原因：{}", md_cell(reason));
        }
        let _ = writeln!(out, "- 协议：{}", format_protocol_list(&packet.protocols));
        let _ = writeln!(out);
        if let Some(description) = &packet.description {
            let _ = writeln!(out, "{}", md_cell(description));
            let _ = writeln!(out);
        }

        if !packet.ids.is_empty() {
            let _ = writeln!(out, "#### 包 ID");
            let _ = writeln!(out);
            let _ = writeln!(out, "| 协议 | 游戏版本 | 包 ID |");
            let _ = writeln!(out, "| --- | --- | --- |");
            let protocol_map = self.protocol_versions();
            for id in &packet.ids {
                let versions = protocol_map
                    .get(&id.protocol)
                    .map(|info| info.versions.join(", "))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "| {} | {} | {} |",
                    id.protocol,
                    md_cell(&versions),
                    id.id
                );
            }
            let _ = writeln!(out);
        }

        if !packet.fields.is_empty() {
            let _ = writeln!(out, "#### 字段");
            let _ = writeln!(out);
            let _ = writeln!(out, "| 字段 | 类型 | 版本区间 | 说明 |");
            let _ = writeln!(out, "| --- | --- | --- | --- |");
            for field in &packet.fields {
                let doc = field.doc.as_deref().unwrap_or("");
                let _ = writeln!(
                    out,
                    "| `{}` | `{}` | {} | {} |",
                    field.name,
                    md_cell(&field.ty),
                    field.range_label(),
                    md_cell(doc)
                );
            }
            let _ = writeln!(out);
        } else {
            let note = match packet.tier.as_str() {
                "opaque" => "Opaque 包：载荷以 `payload: RestBuffer` 无损承载原始字节。",
                "empty" => "真空包：无载荷字段。",
                _ => "无字段。",
            };
            let _ = writeln!(out, "{note}");
            let _ = writeln!(out);
        }
    }
}

/// 生成稳定的数据包页面 slug：`<stage>_<direction>_<name>`。
pub fn packet_slug(packet: &PacketDoc) -> String {
    let short = packet.name.strip_prefix("minecraft:").unwrap_or(&packet.name);
    let sanitized: String = short
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    format!("{}_{}_{}", packet.stage, packet.direction, sanitized)
}

fn format_protocol_list(protocols: &[i32]) -> String {
    if protocols.is_empty() {
        return "-".to_string();
    }
    let contiguous = protocols
        .windows(2)
        .all(|pair| pair[1] == pair[0] + 1);
    if contiguous && protocols.len() > 2 {
        format!("{}..={}", protocols[0], protocols[protocols.len() - 1])
    } else {
        protocols
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn md_cell(text: &str) -> String {
    text.replace('|', "\\|")
        .replace('\r', "")
        .replace('\n', " ")
}
