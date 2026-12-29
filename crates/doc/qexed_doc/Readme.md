# qexed_doc

[![Documentation](https://docs.rs/qexed_doc/badge.svg)](https://docs.rs/qexed_doc)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)

配置文档 schema 类型 + 派生宏 + 基于 [`inventory`](https://crates.io/crates/inventory) 的编译期自注册与自动链接。

下游**只需依赖 `qexed_doc` 一个包**，即可获得：

- `#[derive(qexed_doc::Doc)]` / `#[derive(qexed_doc::DocValue)]`：从 doc comment 中的 ````autodoc```` 块生成 schema、TypeScript 与值校验；
- `qexed_doc::register_doc_config!(Type, order)`：把配置类型注册进文档导出表；
- `qexed_doc::export_items()`：拿到按 `(order, path, name)` 稳定排序的全部导出项；
- `qexed_doc::force_link!()`：一行解决「注册 crate 没被链接进最终二进制导致导出为空」的问题，无需 `build.rs`。

配套的 [`qexed_config`](../../config/qexed_config/README.md) 提供 `#[qexed_config::app_config(PATH, NAME)]` 属性宏生成 `impl Config`，与 `Doc` 派生宏协同从同一处 autodoc 标签推导 `SECRETS`。

## 包结构

| 包 | 角色 |
| --- | --- |
| `qexed_doc` | 门面包：schema 数据类型、导出 API，重导出派生宏与 `force_link!` |
| `qexed_doc_macros` | 过程宏实现：`Doc`、`DocValue`、`force_link!`（含 workspace 扫描与锚点生成内部模块） |

`Doc` / `DocValue` 的完整 autodoc 语法见 [`qexed_doc_macros/Readme.md`](../qexed_doc_macros/Readme.md)。

## 安装

```toml
[dependencies]
qexed_config = "0.3"
qexed_doc = "1.0"
serde = { version = "1", features = ["derive"] }
```

不再需要单独依赖 `qexed_doc_macros`。

### Features

- `autolink`（**默认启用**）：重导出 `qexed_doc::force_link!()`，过程宏展开期用 `cargo_metadata` 扫描 workspace 生成锚点。
  若不需要自动链接（例如自行控制链接或追求最小编译依赖），可关闭：
  ```toml
  qexed_doc = { version = "1.0", default-features = false }
  ```
  此时 `Doc` / `DocValue` 派生宏与 `export_items()` 照常可用，且不引入 `cargo_metadata`。

## 配置 crate 中注册

```rust
use qexed_doc::Doc;
use serde::{Deserialize, Serialize};

#[qexed_config::app_config("/", "tcp_connect")]
#[derive(Debug, Default, Serialize, Deserialize, Doc)]
pub struct AConfig {
    /// ```autodoc
    /// <Name>钱</Name>
    /// ```
    pub money: i32,
}

// 第二个参数 order 为排序键（默认 0，数值越小越靠前）
qexed_doc::register_doc_config!(AConfig, 20);
```

`register_doc_config!` 展开为 `inventory::submit!`，因此**注册类型必须是 crate 顶层可见的 pub 类型**，宏才能生成 `::<crate>::<Type>` 的引用。

## 在文档生成器 / 最终二进制中导出

`inventory::submit!` 依赖静态初始化段（`.init_array` / `__DATA,__mod_init_func` / `.CRT$XCU`），只有在目标文件被链接器加载时才会执行。Cargo 中仅把配置 crate 写进 `[dependencies]` **不足以**让它被链接：若没有任何符号引用，链接器会跳过 rlib 中未被引用的归档成员，`export_items()` 返回 `Ok([])`。

在消费方 crate 根（如 `main.rs` / `lib.rs` 顶层）调用一次 `qexed_doc::force_link!();` 即可：

```rust
qexed_doc::force_link!();

fn main() {
    println!("{:?}", qexed_doc::export_items());
}
```

`force_link!` 是过程宏，展开时：

1. 以调用方的 `CARGO_MANIFEST_DIR` 定位所属 workspace 根（经 `cargo metadata`）；
2. 扫描 workspace 成员中依赖 `qexed_doc` 且源码写有 `register_doc_config!` 的类型；
3. 为每个类型生成 `<::crate::Type as ::qexed_doc::DocSchemaOf>::schema` 的函数指针，放进 `#[used]` + `#[link_section]` 静态初始化器，与 `inventory` 使用同一套机制；
4. 附带 `include_str!` 依赖，让 rustc 跟踪工作区源文件，修改/新增注册项会自动重新展开。

因此消费方**不需要** `build.rs`、不需要 `include!`、不需要操作 `OUT_DIR`。注意锚点代码在消费方编译单元内生成，所以消费方的 `Cargo.toml` 仍需把要导出的配置 crate 列在 `[dependencies]` 中（以支持 `::a::AConfig` 这类路径解析）。

## 导出结果

`export_items() -> Result<Vec<ExportItem>, ExportError>`；`ExportItem` 包含 `path`、`name`、`schema`（`DocSchema`）与该配置默认序列化出的 TOML 文本 `data`。若两个配置声明了相同的 `(path, name)`，返回 `Err(ExportError::DuplicateRoute { path, name })`。

排序键可通过 `register_doc_config!(Type, order)` 显式指定；未指定时默认为 0，相同键按 `(path, name)` 稳定排序。

## 协议数据包文档

`qexed_doc::protocol` 提供与配置文档并列的**协议数据包文档**模型与渲染器，不依赖 `qexed_protocol`：

- `ProtocolCatalog`：解析 `qexed_protocol` 生成的 `packet_docs.json`（schema v1），包含：
  - `protocols`（协议号与对应游戏版本列表）、`stages` / `directions` 顺序；
  - `stats`（组合数、模块数、`typed`/`empty`/`opaque` 分档、字段声明数、partial opaque 数）；
  - `packets`：每个 `(name, stage, direction)` 的 tier、opaque 原因、协议号列表、每个协议的包 ID、
    字段声明（字段名、Rust 类型、生效版本区间、说明），按 `(name, stage, direction)` 排序；
  - `partial_opaque` 字段清单。
- `ProtocolCatalog::from_json_str` / `to_json_pretty`：JSON 往返；
- `ProtocolCatalog::validate`：schema 版本与 protocols/ids 一致性校验；
- `ProtocolCatalog::render_markdown` / `render_index_markdown` / `render_packet_markdown`：
  单文件或索引页 Markdown；
- `ProtocolCatalog::render_markdown_pages`：`index.md` + `packets/<slug>.md` 多页面输出；
- `PacketDoc::fields_at_version("26.4.1")`：按版本过滤生效字段；`PacketFieldDoc::range_label`
  输出 `1.20.1..=26.4.1` / `26.4.1` 等区间标签。

`qexed_protocol` 的生成器 `tools/gen_packets.py` 会在 `--apply`/`--check` 中同步维护
`qexed_protocol/src/packet_docs.json`（`qexed_protocol::packet_docs::PACKET_DOCS_JSON` 可直接引用）。

### CLI：`qexed_doc_protocol`

随包提供，读取 `packet_docs.json` 生成 Markdown 或 JSON：

```bash
# 生成单文件 Markdown
cargo run -p qexed_doc --bin qexed_doc_protocol -- \
  --input crates/protocol/qexed_protocol/src/packet_docs.json \
  --format markdown --out docs/protocol.md

# 生成站点多页面（index.md + packets/*.md）
cargo run -p qexed_doc --bin qexed_doc_protocol -- \
  --input crates/protocol/qexed_protocol/src/packet_docs.json \
  --out-dir docs/protocol

# 从 stdin 生成格式化 JSON
cargo run -p qexed_doc --bin qexed_doc_protocol -- --input - --format json
```

`--input` 也可省略（首个非选项参数即输入路径）或使用 `-` 读 stdin；`--out` 省略时写 stdout。
`--out-dir` 仅支持 Markdown，且会写入 `index.md` 与全部 `packets/*.md` 页面。

## Minecraft 数据注册表文档

`qexed_doc::minecraft` 提供物品、方块、方块状态、实体、群系、状态效果、药水、附魔、
菜单类型、数据组件等 26.4.1 注册表目录的模型与渲染器，不依赖 `qexed_play_world`：

- `MinecraftCatalog` / `MinecraftCategory` / `MinecraftColumn`：JSON 模型，
  `from_json_str`、`to_json_pretty`、`validate()`、`stats()`、`category(id)`；
- `render_markdown()`（单文件）、`render_index_markdown()`、`render_category_markdown()`、
  `render_markdown_pages()`（`index.md` + 每个分类 `<id>.md`）。

数据由 `qexed_play_world` 的 `tools/gen_minecraft_docs.py` 从官方 26.4.1 报告与
`data/779/*.tsv` 生成 `minecraft_docs.json`（`--check` 做漂移校验），并通过
`qexed_play_world::registry_docs::MINECRAFT_DOCS_JSON` 暴露；`qexed_doc` 的测试
与 `cargo test -p qexed_play_world` 校验行宽、分类唯一与各表计数/内容一致。

### CLI：`qexed_doc_minecraft`

```bash
# 生成多页面站点（index.md + 101 个分类页）
cargo run -p qexed_doc --bin qexed_doc_minecraft -- \
  --input crates/status/qexed_play_world/data/779/minecraft_docs.json \
  --out-dir docs/minecraft

# 单文件 Markdown
cargo run -p qexed_doc --bin qexed_doc_minecraft -- \
  --input crates/status/qexed_play_world/data/779/minecraft_docs.json \
  --out docs/minecraft.md

# JSON 重新格式化（stdin 用 -）
cargo run -p qexed_doc --bin qexed_doc_minecraft -- --input - --format json
```

## MSRV

Rust 1.85+（edition 2024）。

## License

MIT — 见 [LICENSE](./LICENSE)。
