//! `qexed-bench-playworld`：真实 `PlayWorld` 链路首批基准工具（M35 P0 / M32 P2-4）。
//!
//! 用法：
//! ```text
//! qexed-bench-playworld [all|chunk-encode|chunk-stream|block-edit-persist|play-tick|entity-sync|external-bridge] [选项]
//!   --players 1,4        玩家规模列表（chunk-stream 默认 1,4；play-tick 默认 1,8,20；其余默认 20）
//!   --entities 100,1000  受管实体规模列表（entity-sync 默认 100,1000）
//!   --chunks 1,10,100    编辑分布区块数列表（block-edit-persist 默认 1,10,100）
//!   --ticks N            模拟 tick 数（play-tick 默认 600；其余默认 200）
//!   --edits N            单方块编辑次数（默认 10000）
//!   --count N            区块编码样本总数（默认 64，均分 4 种典型区块）
//!   --iterations N       每块编码轮数（默认 100）
//!   --warmup N           预热轮数（默认 5）
//!   --view-radius N      视距（chunk-stream 默认 3；其余默认 0）
//!   --latency-ms N       mock 外部桥注入延迟（默认 0）
//!   --error-every N      每 N 次 RPC 注入一次错误（默认 0，不注入）
//!   --spread             入服时分散玩家至不同区块（兴趣裁剪/追踪距离）
//!   --workers N          play-tick 并行连接 worker 数（默认 1；Folia 式多连接分摊对照）
//!   --cold-start         play-tick 跳过区块预热（对照冷启动首次生成峰值）
//!   --strict             计数/行为不变量硬断言 + 宽松 smoke 时间门禁
//!   --json               单行 JSON 输出（可配合 --out 落盘）
//!   --out PATH           写入 JSON 行到指定文件
//! ```
//!
//! 口径：`chunk-encode` 为直接 codec 调用；其余场景经 `PlayWorld` 公开 API + `MockPacketSink` /
//! `MockRemoteService` 模拟驱动，不含真实 TCP 压缩/加密与子进程管道开销。严禁把本工具数据
//! 表述为 5 服真服性能；时间阈值只是首轮基线的宽松 smoke 线，P1 优化后再按实测收紧。

use std::fs::File;
use std::io::{self, Write};
use std::process;

use qexed_bench_plugins::playworld_bench::{alloc, options::Options, scenarios};

#[global_allocator]
static ALLOC: alloc::CountingAlloc = alloc::CountingAlloc;

/// 独立 CLI 的结构化输出直通标准流（无日志前缀），保持 `--json` 机器可解析。
fn emit_stdout(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn emit_stderr(msg: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{msg}");
    let _ = err.flush();
}

fn main() {
    let opt = match Options::parse() {
        Ok(opt) => opt,
        Err(err) => {
            emit_stderr(&err);
            process::exit(2);
        }
    };
    qexed_play_world::external_bridge::uninstall();
    let reports = match scenarios::run_all(&opt) {
        Ok(reports) => reports,
        Err(err) => {
            emit_stderr(&format!("bench error: {err}"));
            process::exit(1);
        }
    };
    let mut out_file = opt.out.as_ref().map(|path| {
        File::create(path).unwrap_or_else(|err| {
            emit_stderr(&format!("cannot create --out file `{path}`: {err}"));
            process::exit(2);
        })
    });
    let mut failed = 0_usize;
    for report in &reports {
        emit_stdout(&report.format_line(opt.json));
        if !report.pass {
            failed += 1;
        }
        if let Some(file) = out_file.as_mut()
            && let Err(err) = writeln!(file, "{}", report.json_line())
        {
            emit_stderr(&format!("cannot write --out file: {err}"));
            process::exit(1);
        }
    }
    if opt.strict && failed > 0 {
        emit_stderr(&format!("strict failure: {failed}/{} scenarios failed", reports.len()));
        process::exit(1);
    }
}
