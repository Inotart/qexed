# qexed_bukkit_bridge（opt-in T3 宿主接线）

把隔离 JVM 子进程桥 `plugins/bukkit-bridge`（`qexed.bridge.Main`）接入 qexed 宿主的**进程插件适配层**。服务端本体、PlayWorld 与外部事件桥接均无需修改：通过既有的 `runtime = "process"` 清单发现与 `CoreSdk::call_remote` 派发，零 JVM/GPL 依赖进入服务端本体。

## 链路

```
qexed_play_world::external_bridge::dispatch_batch(EventBatch)
  -> CoreSdk::call_remote("qexed.play.events", "dispatch", EventBatch JSON)
  -> ProcessRemotePlugin (qexed_plugin::process, v1 帧协议)
  -> qexed-bukkit-bridge-host (本 crate)
  -> qexed.bridge.Main (隔离 JVM 子进程，加载 plugins/bukkit-bridge/build/classes)
  -> ActionBatch JSON 回传宿主
```

## 启用方式（opt-in）

1. 编译 Java 桥：`plugins/bukkit-bridge/build.ps1`（或 `build.sh`），产物 `plugins/bukkit-bridge/build/classes`。
2. 编译本 crate 的二进制 `qexed-bukkit-bridge-host`，与 `plugin.toml` 一起放到 `<QEXED_ROOT>/plugins/qexed-bukkit-bridge/`。
3. 重启服务端：`qexed_server` 发现清单后注册 `[provides] services = ["qexed.play.events"]`，`qexed_play_plugin::install_external_bridge` 自动接管事件派发。
4. 将需要加载的 Bukkit/Paper jar 放入 `QEXED_BUKKIT_BRIDGE_PLUGINS` 指向的目录。

未放置该插件目录时，整条链路不启用，保持默认原版行为与 54 协议矩阵零回归。

## 环境变量

| 变量 | 默认值 | 说明 |
|---|---|---|
| `QEXED_BUKKIT_BRIDGE_JAVA` | `JAVA_HOME/bin/java` 或 `java` | JVM 可执行文件 |
| `QEXED_BUKKIT_BRIDGE_CLASSES` | `plugins/bukkit-bridge/build/classes` | Java 桥 classes 目录 |
| `QEXED_BUKKIT_BRIDGE_PLUGINS` | `qexed-bukkit-bridge-tests/plugins` | 待加载 Java 插件目录 |
| `QEXED_BUKKIT_BRIDGE_TIMEOUT_MS` | `8000` | 单次 JVM 往返超时（毫秒） |
| `QEXED_BUKKIT_BRIDGE_XMX` | `512m` | JVM 堆上限 |

## 验证与限制

- `cargo test -p qexed_bukkit_bridge`：清单声明校验 + 帧编解码单测 + 进程插件到真实 JVM 的 `dispatch` 端到端回合（无 JDK/classes 时优雅 `SKIP`）。
- 明确不做同进程 JNI、不兼容 NMS（`net.minecraft.*` / `org.bukkit.craftbukkit.*`）；B1 真实 jar 门禁 8/12 结果见 `plugins/bukkit-bridge/docs/COMPATIBILITY.md`，SI-1 尚未宣布解决。
