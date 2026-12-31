# 协议层 fuzzing（qexed_packet / qexed_protocol / qexed_play_world::codec / qexed_nbt / qexed_translate）

本目录是一个**独立 workspace**（`[workspace]` 空表，cargo-fuzz 惯例），不进入服务端本体构建图，
也不影响 `qexed_packet`/`qexed_play_world` 等成员的日常构建。

## 目标清单

| 目标 | 覆盖面 |
|---|---|
| `fuzz_varint` | `qexed_packet` VarInt/VarLong 解码（溢出、>5/10 字节、负值、截断）+ 协议字符串（负长度） |
| `fuzz_split_inbound` | `qexed_play_world::codec::split_inbound` + `read_varint/read_i64_be/read_f32_be/read_string` |
| `fuzz_nbt` | `qexed_packet` 网络 NBT 与 `qexed_nbt` 命名 NBT 解码（深层嵌套、END 列表、超长数组） |
| `fuzz_outbound_roundtrip` | 出站 payload（`add_entity`/`teleport_entity`/`block_update`/`set_experience`/`set_health`/`set_time`/`level_event`/`player_position` 等）构造 → 官方布局解码 → 字段一致（含 `f64::MAX`/`u32::MAX` 等边界值） |
| `fuzz_handle_inbound` | `PlayWorld::handle_inbound_for` 全入口：2 个虚拟玩家（`spawn_frames_for`）+ 随机帧；`QEXED_PLAY_CHUNK_WORKERS=1`；结构化生成把区块坐标限制在 ±64。发现 OOM/无限区块生成即真实漏洞（libFuzzer 用 `-rss_limit_mb`、回退驱动用 `--max-secs` 兜底） |
| `fuzz_translate` | `qexed_translate` 764..=779 `NetworkTranslator` 对随机入站/出站帧不 panic |

每个目标都有两种输入策略：纯字节流 mutation（截断/超长/VarInt 边界 token）与
结构化生成（随机合法包 ID + schema 字段生成 + 随机破坏），覆盖 PR #142 修的那类
"差一个字段"布局 bug。

## 运行方式

### Windows / stable（纯 Rust 回退驱动，推荐日常使用）

```powershell
# 短跑 smoke（约 1 分钟）：6 目标 × 4 种子 × 256 迭代
cargo test --release --manifest-path fuzz/Cargo.toml --offline

# 长跑（确定性，可复现；结果写 fuzz/crashes/stats.txt，panic 输入写 fuzz/crashes/*.hex）
cargo run --release --manifest-path fuzz/Cargo.toml --bin driver -- `
  --target all --seed 1 --iters 200000 --max-secs 600
# 单目标长跑
cargo run --release --manifest-path fuzz/Cargo.toml --bin driver -- `
  --target fuzz_handle_inbound --seed 7 --iters 1000000 --max-secs 1800

# 长跑测试版本
cargo test --release --manifest-path fuzz/Cargo.toml --features long-run --offline
```

panic 的输入会以十六进制写入 `crashes/<target>.<seed>.<iter>.hex`，重放：

```powershell
cargo run --release --manifest-path fuzz/Cargo.toml --bin driver -- --input-hex crashes/fuzz_nbt.1.12.hex
```

### Linux / nightly（cargo-fuzz，libFuzzer）

```bash
cargo install cargo-fuzz
cd fuzz
cargo +nightly fuzz run fuzz_varint -F libfuzzer -- -rss_limit_mb=2048 -max_total_time=600
cargo +nightly fuzz run fuzz_handle_inbound -F libfuzzer -- -rss_limit_mb=2048 -max_len=8192 -max_total_time=600
```

注意：libFuzzer 目标声明了 `required-features = ["libfuzzer"]`，stable 构建（`cargo test`）
不会触碰 `libfuzzer-sys`，Windows 上无需 nightly 工具链。

## CI

`.github/workflows/fuzz.yml`：
- `fuzz-smoke` job：ubuntu + stable，纯 Rust 回退驱动短跑（每目标 30s 预算），发现 panic 即红；
- `fuzz-libfuzzer` job：ubuntu + nightly + cargo-fuzz，每目标 `libFuzzer -max_total_time=60`，
  crash 即红（`continue-on-error: false`）。

## crash 文件

crash 输入以十六进制文本记录在 `crashes/`（见 `crashes/README.md`），
**不提交 crash 二进制**；已确认修复的 crash 记录根因与修复提交号。
