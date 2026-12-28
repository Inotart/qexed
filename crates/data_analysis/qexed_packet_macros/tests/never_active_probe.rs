//! 恒不活跃字段告警探针。
//!
//! 本文件**故意**包含恒不活跃字段声明，用于展示宏生成的 deprecated 标记。
//! 由于 CI 门禁要求 `RUSTFLAGS="-D warnings" cargo build --workspace --all-targets`
//! 零警告，此处在 crate 级允许 deprecated；并未修改宏生成的弃用语义，
//! `tests/packet_syntax.rs` 会在隔离的临时 crate（不带 allow）中重新编译同一声明，
//! 断言告警真实产生且在 `-D deprecated` 下编译失败。

// 仅允许本探针 target 在零警告门禁下通过；宏仍生成真实的 deprecated 常量与告警。
#![allow(deprecated)]

use qexed_packet_macros::versioned;

versioned! {
    #[packet(name = "minecraft:status_response", stage = Status, direction = Clientbound)]
    pub struct ProbeNeverActive {
        json_response: String,
        /// struct 只声明 Clientbound，此字段收窄到 Serverbound -> 恒不活跃。
        #[packet(Serverbound)] never_active: u8,
    }
}

#[test]
fn probe_compiles() {
    let _: ProbeNeverActive1_21_5StatusClientbound = ProbeNeverActive1_21_5StatusClientbound {
        json_response: "{}".to_string(),
    };
}
