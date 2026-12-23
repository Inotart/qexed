# 官方 26.4.1（协议 779）Java 探针归档

来源路径：`C:/Users/12198/WorkBuddy/2026-12-23-01-30-32/.commander/20261223_0132/probe-packet/`

用途：仅作为官方 Minecraft Java Edition 26.4.1（协议 779）的协议/帧层参照证据归档，
对应日志 `probe1.log`–`probe4.log` 与 `cp.txt`（classpath 清单）。**不参与默认 `cargo test`**
构建，也不作为 Rust 测试依赖（无需 JVM/JDK）。

- `ProbePkt1.java`：枚举 238 个 `PacketType` 常量与 9 组模板，产出 `../data/779/map_*_TEMPLATE.tsv`（264 条）。
- `ProbePkt2.java`：26 条 `ProtocolInfo.codec()` / `STREAM_CODEC` 往返与黄金字节断言（31/31 PASS）。
- `ProbePkt3.java`：Varint21 长度帧、压缩阈值 256、AES/CFB8、完整 Netty 出站帧断言（8/8 PASS）。
- `ProbePkt4.java`：`Details.listPackets` ↔ `IdDispatchCodec` 对拍与未知 ID 报错断言（9/9 PASS）。

重跑前置（仅需要复现官方探针时）：
- JDK 25（实测 `C:/Users/12198/WorkBuddy/2026-12-23-01-30-32/.jdks/jdk-25`）；
- 官方 `26.4.1` client.jar（实测 `C:/Users/12198/AppData/Local/Temp/mc2641_client.jar`，59 个库见 `cp.txt`）；
- `SharedConstants.tryDetectVersion()` → `Bootstrap.bootStrap()` → `RegistryAccess` 引导（约 5.5 s）。

注：`golden_779.tsv` 中三条 `ProbePkt3` 的密文/压缩字节未在 `probe3.log` 打印，
系用同一 JDK 25 + 官方 jar 调用 `StreamCryptoUtils.getCipher` / `CompressionEncoder(256)` 实测导出后落盘。
