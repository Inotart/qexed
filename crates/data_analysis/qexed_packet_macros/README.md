# qexed_packet_macros

[![Documentation](https://docs.rs/qexed_packet_macros/badge.svg)](https://docs.rs/qexed_packet_macros)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)

`versioned!` / `packet_glue!` / `packet_id!` 过程宏的内部实现包：根据版本与协议包 ID 数据表，在编译期生成 Minecraft Java Edition 版本化包布局与具体包 ID。

> 业务代码**无需直接依赖本包**：三个宏均由 [`qexed_packet`](../qexed_packet/README.md) 重导出，只需依赖 `qexed_packet` 即可。本文示例统一使用门面包路径。

## 宏一览

| 宏 | 用途 |
| --- | --- |
| `versioned!` | 块级统一展开：按真实版本裁剪字段、按字段集合求布局等价类，生成具体布局 struct、判别 enum、版本别名与 ID 常量，并为数据包生成 `impl ::qexed_packet::Packet` / `PacketCodec` |
| `packet_id!` | 函数式宏，展开为编译期 `i32` 包 ID 字面量 |
| `packet_glue!` | 粘合层：必须在同一编译单元**所有** `versioned!` 之后调用，生成全量 `(name, stage, direction)` 并集的类型存在性保证与 `PACKET_COMBOS` 落点表 |

## versioned! 用法

```rust
use bytes::{Buf as _, BytesMut};
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};
use qexed_packet::versioned;

versioned! {
    /// 标 #[codec] 的普通 struct：实现 PacketCodec，不实现 Packet。
    #[codec]
    pub struct ModernMode { pub id: u32 }

    /// 非数据包的版本化类型：按字段区间生成多个布局别名。
    #[codec]
    pub Inner {
        #[version(end = "1.20.4")] mode: u8,
        #[version(start = "1.20.5")] mode: ModernMode,
        #[version(start = "1.21.0")] flags: u8,
    }

    /// 数据包布局：自动生成 impl Packet + impl PacketCodec。
    #[packet(name = "minecraft:custom_payload", stage = [Play, Configuration], direction = [Clientbound, Serverbound])]
    pub struct PayloadPacket {
        channel: String,
        data: Vec<u8>,
        nested: Inner,
    }
}
```

- `#[packet(name = "minecraft:<id>", stage = ..., direction = ...)]`：`name` 必须带命名空间；`stage` ∈ `Handshake` / `Status` / `Login` / `Configuration` / `Play`，`direction` ∈ `Clientbound` / `Serverbound`（可写数组取并集）。
- 字段级 `#[version(start = "1.21.0", end = "1.21.5")]`：按真实版本区间裁剪；`end = "-1"` 表示开放到最新版本。
- `#[codec]`：为普通透传 struct 或非 packet 版本化类型生成 `PacketCodec`，但不实现 `Packet`（`Packet` 仅数据包布局享有）。
- 生成的布局名按具体版本与组合命名，如 `PayloadPacket1_21_5PlayClientbound`。

## packet_id! 用法

```rust
use qexed_packet::packet_id;

const ID: i32 = packet_id!("minecraft:ping", Clientbound, Configuration, 1.21.5);
```

- 第一个参数为包名，无冒号时自动补 `minecraft:`；
- 版本支持 `v` 前缀与缺段补零（如 `"1.21"`、`v1.21.5`）；
- 在 JSON 并集里查不到的包名 / 阶段 / 方向 / 版本会在展开期编译报错，防止生成永远 `None` 的死包。

## packet_glue! 顺序约束

同一编译单元内先展开所有 `versioned!`，最后调用一次 `packet_glue!();`：宏按源码顺序展开，登记表在 `versioned!` 展开时填充。详见 [`qexed_packet`](../qexed_packet/README.md)。

## 编译期校验

宏在展开期拒绝：反序 / 混粒度版本区间、越界（无任何真实版本）、非法包名或阶段/方向组合、组合覆盖冲突、同名字段槽位多命中或零命中、循环引用。错误信息直接定位到声明处。

## 依赖要求

宏展开生成 `impl ::qexed_packet::Packet` / `PacketCodec` 并引用 `::qexed_packet::PacketReader` / `PacketWriter` / `error::PacketError`，因此**使用方 crate 必须依赖 `qexed_packet`**。无需单独依赖本宏包；本包自己的 `build.rs` 在编译期生成版本轴与包 ID 静态表，调用方不需要额外配置。

## MSRV

Rust 1.85+（edition 2024）。

## License

MIT — 见 [LICENSE](./LICENSE)。
