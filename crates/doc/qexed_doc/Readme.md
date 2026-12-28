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

## MSRV

Rust 1.85+（edition 2024）。

## License

MIT — 见 [LICENSE](./LICENSE)。
