//! Minecraft 数据注册表文档模型与渲染（物品、方块、实体、群系、效果等）。
//!
//! `qexed_play_world` 通过 `registry_docs::MINECRAFT_DOCS_JSON`（由
//! `tools/gen_minecraft_docs.py` 从官方 26.4.1 报告与 `data/779` TSV 生成）提供
//! 机器可读目录；本模块将其反序列化为 [`MinecraftCatalog`] 并渲染 JSON / Markdown。
//! 与 [`crate::protocol`] 一样不依赖具体数据 crate，保持 `qexed_doc` 独立。

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// `minecraft_docs.json` 的当前 schema 版本。
pub const MINECRAFT_DOCS_SCHEMA_VERSION: u32 = 1;

/// Minecraft 数据目录（`minecraft_docs.json` 的 Rust 模型）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinecraftCatalog {
    /// schema 版本，目前为 [`MINECRAFT_DOCS_SCHEMA_VERSION`]。
    #[serde(default)]
    pub schema_version: u32,
    /// 生成来源标注（例如 `qexed_play_world/tools/gen_minecraft_docs.py`）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub generated_by: String,
    /// 游戏版本，例如 `26.4.1`。
    pub game_version: String,
    /// 权威协议号，例如 `779`。
    pub protocol: i32,
    /// 全部分类（按展示顺序）。
    pub categories: Vec<MinecraftCategory>,
}

/// 单个游戏数据分类（物品、方块、方块状态、实体等）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinecraftCategory {
    /// 分类短标识（用于路由，如 `items` / `block_states`）。
    pub id: String,
    /// 人类可读标题（如 `物品`）。
    pub title: String,
    /// 对应游戏注册表键（如 `minecraft:item`）；派生分类可为空。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub registry: String,
    /// 分类说明。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// 数据来源说明。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// 列定义。
    pub columns: Vec<MinecraftColumn>,
    /// 表行；每行与 `columns` 等长（值以字符串保存，便于通用渲染）。
    pub entries: Vec<Vec<String>>,
}

/// 分类表格的一列。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinecraftColumn {
    /// 列键（如 `id` / `name`）。
    pub key: String,
    /// 列标题（如 `ID` / `标识符`）。
    pub title: String,
    /// 列说明。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// 是否按行内代码渲染（标识符/状态名/属性）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub code: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// 目录汇总统计。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinecraftDocStats {
    /// 分类数量。
    pub categories: usize,
    /// 全部条目数。
    pub entries: usize,
    /// 全部列定义数。
    pub columns: usize,
}

impl MinecraftCatalog {
    /// 从 `minecraft_docs.json` 文本反序列化。
    pub fn from_json_str(input: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(input)
    }

    /// 序列化为格式化 JSON。
    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// 检查基础一致性（schema 版本、分类唯一、列/行宽一致）。
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != MINECRAFT_DOCS_SCHEMA_VERSION {
            return Err(format!(
                "unsupported minecraft docs schema_version {} (expected {MINECRAFT_DOCS_SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.game_version.trim().is_empty() {
            return Err("minecraft docs game_version is empty".to_string());
        }
        if self.protocol <= 0 {
            return Err(format!(
                "minecraft docs protocol must be positive, got {}",
                self.protocol
            ));
        }
        let mut seen = BTreeSet::new();
        for category in &self.categories {
            if category.id.trim().is_empty() {
                return Err("category id is empty".to_string());
            }
            if !seen.insert(category.id.as_str()) {
                return Err(format!("duplicate category id: {}", category.id));
            }
            if category.columns.is_empty() {
                return Err(format!("category {} has no columns", category.id));
            }
            let mut keys = BTreeSet::new();
            for column in &category.columns {
                if column.key.trim().is_empty() {
                    return Err(format!("category {} has a column with empty key", category.id));
                }
                if !keys.insert(column.key.as_str()) {
                    return Err(format!(
                        "category {} has duplicate column key {}",
                        category.id, column.key
                    ));
                }
            }
            for (row_index, row) in category.entries.iter().enumerate() {
                if row.len() != category.columns.len() {
                    return Err(format!(
                        "category {} row {} has {} cells, expected {}",
                        category.id,
                        row_index,
                        row.len(),
                        category.columns.len()
                    ));
                }
            }
        }
        Ok(())
    }

    /// 汇总统计。
    pub fn stats(&self) -> MinecraftDocStats {
        MinecraftDocStats {
            categories: self.categories.len(),
            entries: self.categories.iter().map(|c| c.entries.len()).sum(),
            columns: self.categories.iter().map(|c| c.columns.len()).sum(),
        }
    }

    /// 按分类 id 查找。
    pub fn category(&self, id: &str) -> Option<&MinecraftCategory> {
        self.categories.iter().find(|category| category.id == id)
    }

    /// 渲染全部内容的单文件 Markdown。
    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        self.push_header(&mut out, 1);
        let _ = writeln!(out, "## 分类");
        let _ = writeln!(out);
        self.push_index_table(&mut out, "");
        for category in &self.categories {
            let _ = writeln!(out);
            self.push_category(&mut out, category, 2, None);
        }
        out
    }

    /// 渲染多页面入口 `index.md`。
    pub fn render_index_markdown(&self) -> String {
        let mut out = String::new();
        self.push_header(&mut out, 1);
        let _ = writeln!(out, "## 分类");
        let _ = writeln!(out);
        self.push_index_table(&mut out, "");
        out
    }

    /// 渲染单个分类页面。
    pub fn render_category_markdown(&self, category: &MinecraftCategory) -> String {
        let mut out = String::new();
        self.push_category(&mut out, category, 1, Some("index.md"));
        out
    }

    /// 渲染站点用的多页面 Markdown 集合：`index.md` + 每个分类 `<id>.md`。
    pub fn render_markdown_pages(&self) -> Vec<(String, String)> {
        let mut pages = Vec::with_capacity(self.categories.len() + 1);
        pages.push(("index.md".to_string(), self.render_index_markdown()));
        for category in &self.categories {
            pages.push((
                format!("{}.md", category.id),
                self.render_category_markdown(category),
            ));
        }
        pages
    }

    fn push_header(&self, out: &mut String, level: usize) {
        let _ = writeln!(out, "{} Qexed Minecraft 数据文档", "#".repeat(level));
        let _ = writeln!(out);
        let stats = self.stats();
        let mut meta = format!(
            "游戏版本 `{}` · 协议 `{}` · {} 个分类 / {} 条数据",
            self.game_version, self.protocol, stats.categories, stats.entries
        );
        if !self.generated_by.is_empty() {
            let _ = write!(meta, " · 生成来源 `{}`", self.generated_by);
        }
        let _ = writeln!(out, "> {meta} · schema v{}", self.schema_version);
        let _ = writeln!(out);
    }

    fn push_index_table(&self, out: &mut String, prefix: &str) {
        let _ = writeln!(out, "| 分类 | 标识 | 条目数 | 说明 |");
        let _ = writeln!(out, "| --- | --- | ---: | --- |");
        for category in &self.categories {
            let _ = writeln!(
                out,
                "| [{}]({prefix}{}.md) | `{}` | {} | {} |",
                md_cell(&category.title),
                category.id,
                category.id,
                category.entries.len(),
                md_cell(&category.description)
            );
        }
        let _ = writeln!(out);
    }

    fn push_category(
        &self,
        out: &mut String,
        category: &MinecraftCategory,
        level: usize,
        back_link: Option<&str>,
    ) {
        let _ = writeln!(out, "{} {}（`{}`）", "#".repeat(level), category.title, category.id);
        let _ = writeln!(out);
        if let Some(link) = back_link {
            let _ = writeln!(out, "[← 返回索引]({link})");
            let _ = writeln!(out);
        }
        if !category.description.is_empty() {
            let _ = writeln!(out, "{}", category.description);
            let _ = writeln!(out);
        }
        if !category.registry.is_empty() {
            let _ = writeln!(out, "- 注册表：`{}`", category.registry);
        }
        if !category.source.is_empty() {
            let _ = writeln!(out, "- 数据来源：`{}`", category.source);
        }
        let _ = writeln!(out, "- 条目数：{}", category.entries.len());
        let _ = writeln!(out, "- 字段：");
        for column in &category.columns {
            let _ = write!(out, "  - `{}`（{}）", column.key, md_cell(&column.title));
            if !column.description.is_empty() {
                let _ = write!(out, "：{}", md_cell(&column.description));
            }
            let _ = writeln!(out);
        }
        let _ = writeln!(out);

        let mut header = String::from("|");
        let mut separator = String::from("|");
        for column in &category.columns {
            let _ = write!(header, " {} |", md_cell(&column.title));
            let _ = write!(separator, " --- |");
        }
        let _ = writeln!(out, "{header}");
        let _ = writeln!(out, "{separator}");
        for row in &category.entries {
            let mut line = String::from("|");
            for (column, value) in category.columns.iter().zip(row.iter()) {
                let cell = if column.code && !value.is_empty() && value != "—" {
                    format!("`{}`", md_cell(value).replace('`', "\\`"))
                } else {
                    md_cell(value)
                };
                let _ = write!(line, " {cell} |");
            }
            let _ = writeln!(out, "{line}");
        }
        let _ = writeln!(out);
    }
}

fn md_cell(text: &str) -> String {
    text.replace('|', "\\|")
        .replace('\r', "")
        .replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> MinecraftCatalog {
        MinecraftCatalog {
            schema_version: MINECRAFT_DOCS_SCHEMA_VERSION,
            generated_by: "test".to_string(),
            game_version: "26.4.1".to_string(),
            protocol: 779,
            categories: vec![MinecraftCategory {
                id: "items".to_string(),
                title: "物品".to_string(),
                registry: "minecraft:item".to_string(),
                description: "物品表".to_string(),
                source: "items.tsv".to_string(),
                columns: vec![
                    MinecraftColumn {
                        key: "id".to_string(),
                        title: "ID".to_string(),
                        description: "物品 ID".to_string(),
                        code: false,
                    },
                    MinecraftColumn {
                        key: "name".to_string(),
                        title: "标识符".to_string(),
                        description: String::new(),
                        code: true,
                    },
                ],
                entries: vec![
                    vec!["0".to_string(), "minecraft:air".to_string()],
                    vec!["1".to_string(), "minecraft:stone".to_string()],
                ],
            }],
        }
    }

    #[test]
    fn validate_and_stats_work() {
        let catalog = sample();
        assert!(catalog.validate().is_ok());
        let stats = catalog.stats();
        assert_eq!(stats.categories, 1);
        assert_eq!(stats.entries, 2);
        assert_eq!(stats.columns, 2);
        assert!(catalog.category("items").is_some());
        assert!(catalog.category("blocks").is_none());
    }

    #[test]
    fn validate_rejects_bad_rows_and_duplicate_ids() {
        let mut catalog = sample();
        catalog.categories[0].entries.push(vec!["2".to_string()]);
        assert!(catalog.validate().unwrap_err().contains("has 1 cells"));

        let mut catalog = sample();
        catalog.categories.push(catalog.categories[0].clone());
        assert!(catalog.validate().unwrap_err().contains("duplicate category id"));
    }

    #[test]
    fn markdown_pages_render_index_and_category_tables() {
        let catalog = sample();
        let pages = catalog.render_markdown_pages();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].0, "index.md");
        assert!(pages[0].1.contains("[物品](items.md)"));
        assert_eq!(pages[1].0, "items.md");
        assert!(pages[1].1.contains("| `minecraft:stone` |"));
        assert!(pages[1].1.contains("[← 返回索引](index.md)"));
        assert!(pages[1].1.contains("`id`（ID）：物品 ID"));
        let single = catalog.render_markdown();
        assert!(single.contains("## 物品（`items`）"));
    }

    #[test]
    fn json_roundtrip_preserves_catalog() {
        let catalog = sample();
        let json = catalog.to_json_pretty();
        let parsed = MinecraftCatalog::from_json_str(&json).unwrap();
        assert_eq!(parsed, catalog);
    }
}
