# `qexed_language`（内置多语言插件）

MIT，插件 id `qexed.language`，`runtime = "static"`，`capabilities.net = false`。

内置插件为全服提供**本地/内存多语言查询与翻译**：编译期内嵌 `src/locales/zh-CN.json` 与
`src/locales/en.json`，可选读取本地缓存 `<config>/languages/...`，不发起任何网络请求，也不
依赖 HTTP 客户端或异步运行时。在线文档/翻译自动更新已剥离为独立可选插件
[`plugins/language-update`](../../../plugins/language-update/README.md)（`qexed.language.update`）。
**没有安装 `qexed.language.update` 时，`qexed.language` 完全正常工作。**

## 服务 API

`on_register` 通过 `ctx.provide` 注册 `Arc<dyn LanguageService>`（同时以
`Arc<LocalLanguageService>` 具体类型提供），`on_cleanup` 调用 `LocalLanguageService::reset()`
回滚运行期注入表/默认语言/客户端语言桥接，内核同时移除服务与事件订阅。

| 方法 | 说明 |
|---|---|
| `t(key, locale)` | 按语言查翻译；未命中回退 `en_us`/内嵌默认，最终回退 key 本身 |
| `t_for_client(key, client)` | 按客户端身份键查核心记录的语言；未记录回退 `en_us` |
| `set_locale(locale)` / `current_locale()` | 设置/读取默认语言（同步全局 `qexed_language::t`） |
| `available_locales()` | 已装载语言列表（含运行时注入表，排序） |
| `set_translations(locale, json)` | 注入/合并翻译 JSON，供宿主与可选更新插件刷新内存表 |
| `translate_schema(schema, locale)` / `translate_schema_for_client(schema, client)` | 回填 `qexed_doc::DocSchema` 的 `document`（含 `%{...}` 插值与递归 sub） |
| `attach_client_locales(Arc<dyn ClientLocaleLookup>)` | 注入核心客户端语言桥接 |

兼容的库级公开 API：`qexed_language::t`、`translate_schema`、`translate_schema_with`、
`translate_field(_with)`、`Translations`、`embedded_json`、`key_layout`、`config::LanguageConfig`、
`storage_dir`、`init`、`load_translations`、`ensure_plugin_translations`（后三者已改为纯本地同步实现）。
`qexed_log/src/lib.rs:81` 的 `qexed_language::t(package_name)` 零改动继续工作。

## 宿主接线（主会话/服务端）

1. 注册内置插件（在 `qexed_server` 的 `register_builtin` 列表）：

```rust
loader.register_builtin(
    qexed_language::QexedLanguagePlugin::manifest(),
    || Box::new(qexed_language::QexedLanguagePlugin::new()),
)?;
```

2. 注入核心 `qexed_configuration::client_locales()` 桥接。由于 `qexed_language` 位于
   `qexed_log → qexed_protocol → qexed_configuration` 的下游，直接依赖
   `qexed_configuration` 会造成 cargo 依赖环，因此以 `ClientLocaleLookup` 解耦：

```rust
struct CoreClientLocales;
impl qexed_language::ClientLocaleLookup for CoreClientLocales {
    fn client_locale_opt(&self, client: &str) -> Option<String> {
        qexed_configuration::client_locales()
            .client_locale_opt(qexed_configuration::ClientLocaleKey::uuid(client))
    }
}
qexed_language::attach_client_locales(std::sync::Arc::new(CoreClientLocales));
```

3. 可选：启动时装载本地缓存并设置默认语言 `qexed_language::init(commit, language_override)`。
   插件还会订阅核心 `PluginConfigRead`（`"language"`）以响应 `enable`/`language` 配置。

## 各模块接线点（本次不改这些 crate）

| 模块 | 当前状态 | 推荐接线方式 |
|---|---|---|
| `crates/log/qexed_log` | 已调用 `qexed_language::t(package_name)` 渲染日志前缀 | 保持零改动；`set_locale` 或 `PluginConfigRead` 切换语言后前缀自动跟随 |
| `crates/plugin/qexed_cmd_*`（help/list/version/tps/op/say/reload/stop/plugins） | 硬编码命令帮助/提示文本 | 启用期 `let lang = ctx.require::<dyn LanguageService>()?;`；对玩家输出时用 `lang.t_for_client("qexed.cmd.help.<key>", &uuid.to_string())`，控制台输出用 `lang.t(key, &lang.current_locale())` |
| `crates/plugin/qexed_chat` | 聊天提示/格式文案 | 同上，按发信人 UUID 调 `lang.t_for_client(...)` 渲染给该玩家，避免不同语言玩家互相看到错语言 |
| `crates/plugin/qexed_code_of_conduct` | 已有 `ClientLocaleSource` 读 `client_locales()`，未记录回退 `en_us` | 复用 `client_locales()` 语义；公共提示文案可改调 `qexed_language::t_for_client` 或 `LanguageService::t_for_client` |
| `crates/doc/qexed_doc` / 配置渲染 | 只产出结构，留 `document: None` | 渲染前调 `lang.translate_schema(&mut schema, locale)` 或 `translate_schema_for_client` |
| 第三方插件 | 无 | `ctx.require::<dyn LanguageService>()`，无需直接依赖核心配置栈 |

语言标签归一化：`zh*` → `zh-CN`（内嵌中文表），`en*` → `en_us`（内嵌英文表），其余
保留原标签并可经 `set_translations` 注入；任一表缺键时回退 `en_us`/内嵌默认，再回退 key。

## 与可选更新插件的边界

- `qexed.language`：**只**负责本地/内存查询、内嵌兜底与 `set_translations` 注入点；不写任意文件、不发网络请求。
- `qexed.language.update`：**只**负责按配置异步拉取语言 JSON、三级服务器回退与超时降级；
  拉取结果交给核心 `PluginConfigSave` 持久化，并通过 `LanguageService::set_translations` 热更新内存表。
