# crash 输入记录

libFuzzer 会把 crash 原始字节存为二进制（`crash-<sha1>`）；回退驱动把触发输入的
十六进制写为 `<target>.<seed>.<iter>.hex`。本目录**不提交任何二进制文件**。

## 记录格式（模板）

```markdown
### <hex 文件名>
- 目标：fuzz_xxx
- 发现方式：driver --seed <N> / cargo fuzz run
- 现象：panic / OOM / 无限循环（附 panic 消息）
- 根因：<一句话>
- 修复：<提交/PR 号 + 一句话>
- 状态：已修复 ✅ / 待修 ❌
```

## 已修复（本目录建立前通过代码审查 + 回归测试确认，hex 由复现脚本生成）

- VarInt 长度前缀 `0x7FFFFFFF` → `Vec<T>::deserialize` 无界 `reserve`（OOM abort）
  — 修复：`crates/data_analysis/qexed_packet/src/codec/vec.rs` 按剩余字节封顶。
- NBT `LIST(END, len>0)` → 循环 push `len` 个 `Tag::End`（END 不耗字节，OOM abort）
  — 修复：`crates/data_analysis/qexed_packet/src/codec/nbt.rs` + `crates/data_analysis/qexed_nbt/src/codec.rs` 直接报错。
- NBT `ByteArray/IntArray/LongArray` 声明超大长度 → 无界 `Vec::with_capacity`（5 字节头部触发分配失败 abort）
  — 修复：`crates/data_analysis/qexed_nbt/src/codec.rs` 预分配按读取块大小封顶。

回归测试：上述三个 crate 内 `fuzz_regression_tests` / `deterministic_tests` 模块。
