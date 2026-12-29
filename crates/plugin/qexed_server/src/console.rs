//! 服务端交互控制台：从 stdin 读取命令并交给与 RCON 相同的命令分派器。
//!
//! 所有输出通过 `log::info!` 写入 qexed_log 的终端/轮转文件，不使用 `println!` /
//! `eprintln!`。输入 EOF（无终端/服务模式）时任务正常退出。

use std::sync::Arc;

use qexed_rcon::RconHandler;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

/// 启动控制台读取任务；`stop`/`end` 请求触发 `shutdown_tx`。
pub fn spawn(
    handler: Arc<dyn RconHandler>,
    shutdown_tx: watch::Sender<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let stdin = tokio::io::stdin();
        let mut lines = BufReader::new(stdin).lines();
        log::info!("qexed_server console ready (type `help` or `stop`)");
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line
                .trim_start_matches('\u{feff}')
                .trim();
            if trimmed.is_empty() {
                continue;
            }
            let command = trimmed.trim_start_matches('/');
            if command.eq_ignore_ascii_case("stop") || command.eq_ignore_ascii_case("end") {
                log::info!("qexed_server console requested stop");
                let _ = shutdown_tx.send(true);
                break;
            }
            let output = handler.handle(command);
            for response_line in output.lines() {
                log::info!("[console] {response_line}");
            }
        }
    })
}
