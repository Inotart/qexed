# `qexed_chunk_reader`：默认区块读取插件契约

MIT 许可的根 workspace 普通成员（无需修改根 `Cargo.toml`，由 `crates/plugin/*` 自动纳入），
声明单主接口 `qexed.chunk_reader`。

## 清单

```toml
id = "qexed.chunk.reader"
version = "0.1.0"
api = "0.1"
runtime = "static"
provides = ["qexed.chunk_reader"]
```

## 公开契约

- `ChunkReader` trait：`read_chunk(dimension, cx, cz) -> Result<Option<Vec<u8>>, ChunkReaderError>`、
  `exists(...)`、`region_path(...)`；按维度读取已持久化的解压区块 NBT 字节。
- `AnvilChunkReader`：默认 Anvil `.mca` 实现，只读复用 `qexed_play_env::dimension`
  的存档目录映射与 `qexed_world::region::read_chunk` / `region_path`。
- `ChunkReaderPlugin`：静态 `qexed_kernel::Plugin` 实现，在 `on_register` 中以
  `Arc<dyn ChunkReader>` 注册内核服务；`QEXED_SAVE_DIR` 可覆盖默认 `<root>/world`。

## 单主接口顶替规则

启动时 `PluginManager` 收集所有 `provides` 含 `qexed.chunk_reader` 的候选（去重、按 ID 排序）：

1. `QEXED_PRIMARY_QEXED_CHUNK_READER=<plugin_id>` 显式指定且必须在候选集中，否则报错；
2. 多候选 + 交互 TTY：经注入的 `PrimarySelector` 询问用户；
3. 非 TTY / 放弃 / 超时：回退默认内置 `qexed.chunk.reader` 并记录 `log::warn!`，绝不阻塞无人值守。

其余提供同接口的插件仍作为普通插件加载，但不会成为主提供者。

## 接线状态（重要）

**本次交付仅包含契约、默认 Anvil 实现与清单，尚未接入 `PlayWorld::load_chunk_in`。**
主会话将在并行 actor 收尾后统一接线：把 `PluginManager::primary_provider("qexed.chunk_reader")`
对应的 `Arc<dyn ChunkReader>` 服务交给 `PlayWorld`，替代现有直接读取路径。

## 验证

```bash
cargo test -p qexed_chunk_reader --offline
cargo clippy -p qexed_chunk_reader --all-targets --offline -- -D warnings
```
