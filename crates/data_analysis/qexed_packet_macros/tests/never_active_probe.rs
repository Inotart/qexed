//! 恒不活跃字段告警探针。
//!
//! 本文件**故意**包含恒不活跃字段声明，编译时必须产出 `deprecated` warning。
//! 由 `tests/packet_syntax.rs` 中的 `never_active_field_emits_a_real_warning`
//! 通过捕获本 target 的编译 stderr 来断言告警确实产生（而非被 allow 抑制）。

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
