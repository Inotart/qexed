# `qexed_language_update`（可选非内置插件）

MIT，插件 id `qexed.language.update`，`runtime = "static"`，`capabilities.net = true`。

> **可选插件：没有安装/启用它时，内置 `qexed.language`（`id = "qexed.language"`）完全正常工作**——
> 内嵌 `zh-CN.json` / `en.json`、本地缓存读取、`LanguageService` 查询与客户端语言联动均不依赖本插件。
> 本插件只额外提供**基于 HTTP 的在线文档/翻译自动更新**。

## 选型说明：`runtime = "static"` 但非内置

- 本插件实现 `qexed_kernel::Plugin`（进程内 Rust 类型化服务 `UpdateController`），
  因此清单声明 `runtime = "static"`（T0 进程内 Rust 插件形态）；
- 它**不是** `qexed_server` 默认注册的内置插件：主仓 `qexed_server` 不依赖此 crate，
  由运营方/宿主按需把本独立 workspace 加入构建并显式注册 `QexedLanguageUpdatePlugin`；
  `capabilities.net = true` 在加载期声明网络能力；
- 如需 T1 `cdylib` 动态加载，可另加 `qexed_native_abi` C ABI 壳，不影响本 crate 的
  `qexed_kernel::Plugin` 契约与测试。

## 从 `qexed_language` 剥离的边界

| 能力 | 内置 `qexed.language` | 可选 `qexed.language.update` |
|---|---|---|
| 内嵌中英文表、按 locale/client 查询、`translate_schema` | ✅ | — |
| `LanguageService::set_translations` 内存注入点 | ✅ | 调用方 |
| `server_url` / 三级服务器配置、HTTP 拉取 | — | ✅ |
| `fetch` / `fetch_plugin` / `fetch_qexed` / `ensure_translations` | — | ✅ |
| 缓存/持久化 | 只读本地缓存 | 经 `TranslationStore` → 核心 `PluginConfigSave` |
| 依赖 `reqwest` / `tokio` | ❌ 零依赖 | ✅ 异步非阻塞 |

路由（与原 `qexed_language::service` 一致）：
- 本体：`GET {server_url}/api/v1/qexed/{commit}/{language}.json`
- 插件：`GET {base}/api/v1/{author}/{plugin}/{commit}/{language}.json`
- 插件三级回退：`plugin_server_url[plugin][language]` → `plugin_author_server_url[author]` → `server_url`

## 配置（经核心 `PluginConfigRead` JSON）

配置名 `language_update`，对应核心侧 `<root>/plugins/qexed.language.update/config/language_update.toml`；
插件只接收核心解析后的规范化 JSON，不使用 `toml`/`toml_edit`/`qexed_toml`，也不直接写文件。

```json
{
  "enable": true,
  "server_url": "https://language.qexed.com/",
  "commit": "abc1234",
  "locales": ["zh-CN", "en_us"],
  "interval_secs": 3600,
  "timeout_secs": 5,
  "plugin_author_server_url": { "author": "https://author.example.com/" },
  "plugin_server_url": { "mypkg": { "zh-CN": "https://plug.example.com/" } }
}
```

- `enable` 默认 `false`：**无配置 / 配置缺失时插件保持禁用，不启动后台任务、不发网络请求**；
- `interval_secs = 0` 时仅手动调用 `update_now(locale)`；
- `timeout_secs` 默认 5 秒；HTTP 失败、超时、网络不可达或非法 JSON 均安全降级返回 `Err`，
  不伪造更新、不清空已有翻译内存表。

## 持久化与内存注入

拉取到的语言 JSON 通过 `TranslationStore::save` 交给核心/宿主：
- 真实宿主：`CoreConfigStore` 发 `PluginConfigSave` 事件，名字由 `saved_config_name(locale)`
  生成（如 `zh-CN` → `language_zh_CN`），由核心转换为 TOML 写盘并回执 `PluginConfigRead`；
- 测试/隔离宿主：注入 `MemoryStore` 或自定义 `TranslationStore` 实现；
- 缓存命中（核心 `PluginConfigHost` 缓存或注入 store）时直接返回，不再请求网络；
- 若内核已注册 `dyn qexed_language::LanguageService`，成功拉取后同步调用
  `set_translations(locale, json)` 热更新内存表，无需重启。

## 接口与宿主接线

```rust
use std::sync::Arc;
use qexed_language_update::{QexedLanguageUpdatePlugin, UpdateController, UpdateError};

// 1) 宿主显式注册（与 QexedLanguagePlugin 一起；后者须先启用以提供 LanguageService）
loader.register_builtin(
    QexedLanguageUpdatePlugin::manifest(),
    || Box::new(QexedLanguageUpdatePlugin::new()),
)?;

// 2) 启用后从内核服务注册表取更新控制器，手动触发更新
let controller = host.shared().services().require::<UpdateController>()?;
match controller.update_now("zh-CN").await {
    Ok(entries) => log::info!("updated {entries} entries"),
    Err(UpdateError::Disabled) => { /* 无配置/未启用：安全降级 */ }
    Err(err) => log::warn!("language update failed: {err}"),
}
```

`QexedLanguageUpdatePlugin` 本身也提供 `update_now(locale)`、`update_plugin_now(author, plugin, commit, locale)`、
`apply_config(config)`、`with_store(...)`、`with_language_service(...)`。
后台轮询在独立线程运行 current-thread tokio runtime，分段休眠可被 `on_cleanup` 及时中断。

## 验证

```powershell
cargo test --offline
cargo clippy --all-targets --offline -- -D warnings
```

集成测试 `tests/mock_http.rs` 使用本地 `127.0.0.1` mock HTTP server，覆盖拉取、缓存命中、
三级回退、后台轮询、`PluginConfigSave` 核心保存、`LanguageService` 热更新与无网/超时/500 降级，
全程不访问外网。
