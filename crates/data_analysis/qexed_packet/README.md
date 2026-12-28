# qexed_packet

[![Documentation](https://docs.rs/qexed_packet/badge.svg)](https://docs.rs/qexed_packet)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)

Minecraft Java Edition 包编解码框架：`Packet` / `PacketCodec` trait、`PacketReader` / `PacketWriter` 读写原语、常见线格式类型，以及基于版本数据表的编译期版本化包布局宏。

下游**只需依赖 `qexed_packet` 一个包**，即可获得 `versioned!` / `packet_glue!` / `packet_id!` 三个过程宏（重导出自 `qexed_packet_macros`）。

## 包结构

| 包 | 角色 |
| --- | --- |
| `qexed_packet` | 门面包：trait、读写器、`codec` / `net_types` 线格式实现，重导出三个宏 |
| `qexed_packet_macros` | 过程宏实现：`versioned!`、`packet_glue!`、`packet_id!` |
| `qexed_packet_id_table` | 版本轴与全版本协议包 ID 数据表 |

`qexed_packet_macros` 的完整宏语法见 [`qexed_packet_macros/README.md`](../qexed_packet_macros/README.md)。

## 安装

```toml
[dependencies]
qexed_packet = "0.2"
bytes = "1"
```

不再需要单独依赖 `qexed_packet_macros`。

## 核心 API

| 项 | 说明 |
| --- | --- |
| `Packet` | 标记 trait：`Debug + Send + Sync + Clone + Default + PacketCodec`，由 `versioned!` 的 `#[packet]` 布局自动实现 |
| `PacketCodec` | `serialize(&self, &mut PacketWriter)` / `deserialize(&mut self, &mut PacketReader)` |
| `PacketReader<'a>` / `PacketWriter<'a>` | 基于 `dyn Buf` / `dyn BufMut + Send` 的读写器，`ensure_remaining` 防止越界 panic |
| `codec` | 线格式实现：`VarInt` / `VarLong`、字符串、整数、浮点数、bool、`Vec` / `Option`、NBT、JSON、UUID、`BitSet`、`Position`、`RestBuffer` |
| `net_types` | 上述线格式对应的值类型 |
| `error::PacketError` | 统一错误类型（如 `IncompletePacket`） |
| `versioned!` / `packet_glue!` / `packet_id!` | 重导出的过程宏（`qexed_packet::versioned` 等） |

## 快速上手

### 手写 codec

```rust
use bytes::{Buf, BufMut};
use qexed_packet::{PacketCodec, PacketError, PacketReader, PacketWriter};

#[derive(Debug, Default, Clone)]
struct Ping {
    time: i64,
}

impl PacketCodec for Ping {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        w.buf.put_i64(self.time);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(8)?;
        self.time = r.buf.get_i64();
        Ok(())
    }
}

let mut bytes = bytes::BytesMut::new();
PacketWriter::new(&mut bytes).serialize(&Ping { time: 42 })?;
let mut reader = PacketReader::new(&mut bytes.as_ref());
let ping: Ping = reader.deserialize()?;
```

### 版本化包布局

```rust
use qexed_packet::{versioned, Packet, PacketReader, PacketWriter};

versioned! {
    #[packet(name = "minecraft:keep_alive", stage = [Play, Configuration], direction = [Clientbound, Serverbound])]
    pub struct KeepAlivePacket {
        value: u8,
    }
}

// 按具体版本与组合生成布局类型：
let mut bytes = bytes::BytesMut::new();
PacketWriter::new(&mut bytes).serialize(&KeepAlivePacket1_21_5PlayClientbound { value: 7 })?;
```

- `#[packet(name = "minecraft:<id>", stage = ..., direction = ...)]` 自动生成 `impl Packet` + `impl PacketCodec`；
- `#[codec]` 只生成 `PacketCodec`（用于普通 struct 或非 packet 版本化类型）；
- 字段级 `#[version(start = "...", end = "...")]` 控制各版本 Active 字段；
- 同一编译单元内所有 `versioned!` 之后调用一次 `qexed_packet::packet_glue!();`，生成全量组合的占位类型与 `PACKET_COMBOS`；
- 编译期包 ID 可直接取常量：`const ID: i32 = qexed_packet::packet_id!("minecraft:ping", Clientbound, Configuration, 1.21.5);`。

包名、阶段、方向、版本区间在展开期对照数据表校验，拼错或版本越界会直接编译报错。

## MSRV

Rust 1.85+（edition 2024）。

## License

MIT — 见 [LICENSE](./LICENSE)。
