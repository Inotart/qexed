# qexed_config_macros

[![Crates.io](https://img.shields.io/crates/v/qexed_config_macros.svg)](https://crates.io/crates/qexed_config_macros)
[![Documentation](https://docs.rs/qexed_config_macros/badge.svg)](https://docs.rs/qexed_config_macros)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)

[`qexed_config::Config`](https://crates.io/crates/qexed_config) 的属性宏实现包：一行注解生成完整 impl，并从 autodoc 标签自动收集机密字段规则。

> 业务代码**无需直接依赖本包**：`#[app_config]` 由 [`qexed_config`](../qexed_config/README.md) 重导出，只需依赖 `qexed_config` 即可。本文示例统一使用门面包路径。

```rust
#[qexed_config::app_config("/", "log")]
struct LogConfig {
    /// 日志等级
    level: String,
    /// <Secret />
    token: String,   // 自动进入 SECRETS
}
```

等价于手写：

```rust
impl ::qexed_config::Config for LogConfig {
    const PATH: &'static str = "/";
    const NAME: &'static str = "log";
    const SECRETS: &'static [&'static str] = &["token"];
}
```

## 机密规则的两个来源

| 写法 | 效果 |
| --- | --- |
| 字段 doc 里写 `<Secret />` | 该字段（serde rename 后的键名优先）进入 `SECRETS` |
| 结构体 doc 里写 `<Secrets>a.b, list.*.key</Secrets>` | 逗号/换行分隔的嵌套与通配路径全部进入 `SECRETS` |

两处声明的模式取并集去重。没有 `secrets = [...]` 参数——机密规则只来自 autodoc 标签。

## 依赖要求

宏展开生成 `impl ::qexed_config::Config`，因此**使用方 crate 必须依赖 `qexed_config`**；`app_config` 已由它重导出，不必再单独依赖本宏包：

```toml
[dependencies]
qexed_config = "0.3"
```

> 未启用 `qexed_config` 的 `global-root` 特征（默认关闭）时，用 `ROOT = "..."` 指定根目录，
> 或改用 `*_at` 方法；见下方“参数”。

## 参数

```rust
#[app_config(PATH, NAME)]                                        // 位置形式
#[app_config(ROOT = "./cfg", PATH = "/", NAME = "log")]          // 命名形式
#[app_config(ROOT = "./cfg", "/", "log")]                        // 两者可混用
```

- `PATH`：文件所在子目录（相对配置根目录，`"/"` 表示根），必填
- `NAME`：文件名（自动补 `.toml` 后缀，仅允许字母数字与 `_`），必填
- `ROOT`：可选，覆写 `Config::ROOT`。写了就生成 `const ROOT: Option<&'static str> = Some("...")`，
  **未启用 `global-root` 特征也能直接调用 `load_file` / `save_file` 等无根方法**；
  不写则沿用 trait 默认的 `None`（此时需 `global-root` 全局根目录，或改用 `*_at` 方法）。

```rust
#[qexed_config::app_config(ROOT = "./my_config", PATH = "log", NAME = "log")]
struct LogConfig { /* ... */ }

// 等价于同时手写：
// impl ::qexed_config::Config for LogConfig {
//     const ROOT: Option<&'static str> = Some("./my_config");
//     const PATH: &'static str = "log";
//     const NAME: &'static str = "log";
//     const SECRETS: &'static [&'static str] = &[];
// }
```

## MSRV

Rust 1.85+（edition 2024）。

## License

MIT — 见 [LICENSE](./LICENSE)。
