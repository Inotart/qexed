//! qexed_protocol：全量包类型与 ID 的 Rust 侧落点（1.7.2 / 协议 4 .. 26.4.1 / 协议 779）。
//!
//! 结构：
//! - `packets`：按包名分模块的 `versioned!` 包声明（`src/packets/<包名>.rs`），由 build.rs 按实际文件生成 `mod` 声明；
//!   全部 305 个 (name, stage, direction) 组合、260 个模块均由 `tools/gen_packets.py` 生成，**没有占位类型**：
//!   每个组合都声明了字段（`FIELDS_DECLARED = true`）并实现 `Packet` / `PacketCodec`，版本差异用字段级
//!   `#[packet(Stage? / Direction?, version(start, end))]` 区间表达。
//! - `packets_manifest`：每个组合的 layout 分档（`typed` / `empty` / `opaque`）与部分 OPAQUE 尾字段清单；
//! - `packet_docs`：协议数据包文档 JSON 元数据（`packet_docs.json`），供 `qexed_doc` 协议文档生成器消费；
//! - `net_extra`：生成代码需要的线格式小类型（`Vec3f` / `LegacyPosition` / `ShortByteArray` / `StringMap` 等）；
//! - `packets_generated`：`packet_glue!` 生成的探针别名、版本别名与每协议 × 每组合的 ID 表；
//! - `EXPECTED_COMBOS` / `coverage_probe`：build.rs 独立扫描 JSON 产出的校验数据与类型存在性证明。
//!
//! `packet_glue!` 必须在所有 `versioned!` 之后调用（宏按源码顺序展开）。
//!
//! 关于 OPAQUE：matching 无法从 minecraft-data 可靠映射的复杂包（Slot 数据组件 / 配方 / entityMetadata /
//! Particle / command_node / switch / 内联 container 等）整包退化为单个 `payload: RestBuffer` 字段——
//! 解码读走剩余全部字节、编码原样写回，字节无损，但不解释字段语义。分档见 [`packets_manifest::PACKET_TIERS`]。
//!
//! 已声明字段的布局实现 `Packet`：
//!
//! ```
//! use qexed_protocol::packets::keep_alive::KeepAliveLayout1;
//! fn assert_packet<T: qexed_packet::Packet>() {}
//! assert_packet::<KeepAliveLayout1>();
//! ```

#![allow(non_camel_case_types, dead_code)]
// md_codegen 生成的条件分支类型嵌套较深（Slot/SlotComponent/RecipeDisplay 等），提高编译期递归上限。
#![recursion_limit = "4096"]

use qexed_packet::packet_glue;

include!(concat!(env!("OUT_DIR"), "/qexed_protocol_generated.rs"));

packet_glue!();

/// 线格式小类型（`qexed_packet::net_types` 之外的补充 codec 类型）。
pub mod net_extra;

/// 由 `tools/md_codegen.py` 从 minecraft-data 类型表达式生成的具名结构/条件分支 codec。
pub mod net_md_generated;

/// 深层递归 md 类型的有界 schema 解释器（`MdDynamic` / `MdValue`）。
pub mod md_dynamic;

/// 全量包声明模块（`src/packets/<包名>.rs`；模块清单在 `src/packets/mod.rs`，build.rs 校验同步）。
pub mod packets;

/// 全量组合的 layout 分档清单（由 `tools/gen_packets.py` 生成）。
pub mod packets_manifest;

/// 协议数据包文档 JSON 元数据（由 `tools/gen_packets.py` 生成 `packet_docs.json`）。
pub mod packet_docs;

/// 独立校验：扫描 JSON 并集并逐项断言 Rust 侧类型存在。
pub mod verify;

/// 受支持协议目录与服务端主版本（动态主 MC 版本）句柄。
pub mod version;

pub use version::{
    DEFAULT_PRIMARY_PROTOCOL, MAX_PROTOCOL, MIN_PROTOCOL, PROTOCOL_COUNT, ServerVersion,
    VersionError, allowed_primary_protocols, game_version_of_protocol, is_supported_protocol,
    resolve_protocol, supported_protocols, versions_of_protocol,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_json_combo_has_a_rust_type() {
        verify::assert_full_coverage();
    }
}
