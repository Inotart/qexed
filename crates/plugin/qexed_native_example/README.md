# `qexed_native_example`

T1 原生 `cdylib` 插件示例，实现 `qexed_native_abi` v1。

## 构建与部署

```bash
cargo build -p qexed_native_example
```

将生成的动态库（Windows `qexed_native_example.dll` / Linux `libqexed_native_example.so` /
macOS `libqexed_native_example.dylib`）与 `plugin/plugin.toml` 放在同一插件目录：

```
plugins/native_example/
├── plugin.toml
└── libqexed_native_example.so   # entry = "qexed_native_example"，宿主自动补 lib 前缀与平台后缀
```

## 导出符号

必需：`qexed_native_abi_version`、`qexed_native_describe`、`qexed_native_create`、
`qexed_native_register`、`qexed_native_enable`、`qexed_native_disable`、
`qexed_native_unload`、`qexed_native_destroy`。

可选：`qexed_native_tick`、`qexed_native_call`、`qexed_native_entity_tick_batch`、
`qexed_native_generate_chunk`。

## 功能与远程方法

`register` 期间通过 Host API 注册服务端命令 `nativeping`（返回 `pong:<JSON 参数数组>`）、
请求 50ms tick 回调并写入 `config/state.txt`（受能力 `fs.write = ["config/**"]` 约束）。

`CoreSdk::call_remote("qexed.native.example", <method>, <payload>)` 支持：

| 方法 | 入参 | 输出 |
|---|---|---|
| `ping` | 任意 | `pong` |
| `state` | 任意 | `phase=...;ticks=...;config_writes=...;...` |
| `echo` | 任意字节 | 原样返回 |
| `write_config` | `<相对路径>\n<内容>` | `ok`（失败返回错误） |
| `read_config` | `<相对路径>`（默认 `state.txt`） | 文件内容 |
| `call_service` | `<service>\n<method>\n<payload>` | 目标远程服务响应 |
| `fail` | 任意 | 错误（错误码 `-1`） |

其他能力：导出 `qexed_native_generate_chunk` 返回 `NATIVE_CHUNK:<x>:<z>`；
`qexed_native_entity_tick_batch` 对整批实体执行 `pos[1] += 1.0`、`yaw += 1.0`。
