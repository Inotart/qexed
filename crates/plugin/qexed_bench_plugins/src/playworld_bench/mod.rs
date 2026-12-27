//! 真实 `PlayWorld` 链路基准工具库（供 `qexed-bench-playworld` bin 与集成测试复用）。

pub mod alloc;
pub mod bridge;
pub mod fast_chunk;
pub mod harness;
pub mod options;
pub mod report;
pub mod scenarios;
