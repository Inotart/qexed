//! 生成布局的 `PacketCodec` / `Packet` 真实编解码集成测试。
//!
//! 覆盖：新式 `#[packet]` 布局自动实现 `Packet` + `PacketCodec`；多字段声明顺序；
//! 嵌套版本化 `#[codec]` 类型；`Vec` / `Option` / `String` / `VarInt`；空包 0 字节往返；
//! 普通透传 struct 的 `#[codec]`；非 packet 版本化类型 `#[codec]` 只实现 `PacketCodec`。

use bytes::{Buf as _, Bytes, BytesMut};
use qexed_packet::net_types::VarInt;
use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};
use qexed_packet_macros::versioned;

versioned! {
    /// 普通透传元组 struct 标 `#[codec]`：derive + PacketCodec（不实现 Packet）。
    #[codec]
    pub struct LegacyMode(pub u8);

    /// 普通透传命名 struct 标 `#[codec]`。
    #[codec]
    pub struct ModernMode { pub id: u32 }

    /// 非 packet 的版本化类型：默认不生成 codec，标 `#[codec]` 后每个布局实现 PacketCodec。
    #[codec]
    pub Inner {
        #[version(end = "1.20.4")] mode: LegacyMode,
        #[version(start = "1.20.5")] mode: ModernMode,
        #[version(start = "1.21.0")] flags: u8,
    }

    /// 多字段：String / Vec<u8> / Option<i32> / VarInt / 嵌套版本化 codec 类型。
    #[packet(name = "minecraft:custom_payload", stage = [Play, Configuration], direction = [Clientbound, Serverbound])]
    pub struct PayloadPacket {
        channel: String,
        data: Vec<u8>,
        extra: Option<i32>,
        var: VarInt,
        nested: Inner,
    }

    /// 空包：0 字段布局，线格式 0 字节。
    #[packet(name = "minecraft:keep_alive", stage = [Play, Configuration], direction = [Clientbound, Serverbound])]
    pub struct EmptyPacket {}
}

#[test]
fn payload_packet_roundtrips_in_declaration_order() {
    fn assert_packet<T: Packet>() {}
    assert_packet::<PayloadPacket1_21_5PlayClientbound>();
    assert_packet::<PayloadPacket1_21_5PlayServerbound>();
    assert_packet::<PayloadPacket1_21_5ConfigurationClientbound>();

    let value = PayloadPacket1_21_5PlayClientbound {
        channel: "hi".to_string(),
        data: vec![1, 2, 3],
        extra: Some(258),
        var: VarInt(300),
        nested: Inner1_21_5 {
            mode: ModernMode { id: 0x0A0B_0C0D },
            flags: 0x99,
        },
    };

    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&value).unwrap();

    // 字段顺序严格按声明顺序串接：
    // String "hi" = [02 68 69]
    // Vec<u8> [1,2,3] = [03 01 02 03]
    // Option<i32> Some(258) = [01 00 00 01 02]
    // VarInt(300) = [AC 02]
    // Inner1_21_5 = ModernMode.id(0A 0B 0C 0D) + flags(99)
    let expected: Vec<u8> = vec![
        0x02, b'h', b'i', //
        0x03, 0x01, 0x02, 0x03, //
        0x01, 0x00, 0x00, 0x01, 0x02, //
        0xAC, 0x02, //
        0x0A, 0x0B, 0x0C, 0x0D, 0x99,
    ];
    assert_eq!(buf.as_ref(), expected.as_slice());

    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: PayloadPacket1_21_5PlayClientbound = reader.deserialize().unwrap();
    assert_eq!(decoded.channel, "hi");
    assert_eq!(decoded.data, vec![1, 2, 3]);
    assert_eq!(decoded.extra, Some(258));
    assert_eq!(decoded.var.0, 300);
    assert_eq!(decoded.nested.mode.id, 0x0A0B_0C0D);
    assert_eq!(decoded.nested.flags, 0x99);
    assert_eq!(reader.buf.remaining(), 0);

    // Option = None、空 String / 空 Vec / VarInt(0) 的线格式。
    let empty_fields = PayloadPacket1_21_5PlayClientbound {
        channel: String::new(),
        data: Vec::new(),
        extra: None,
        var: VarInt(0),
        nested: Inner1_21_5 {
            mode: ModernMode { id: 1 },
            flags: 2,
        },
    };
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&empty_fields).unwrap();
    assert_eq!(
        buf.as_ref(),
        &[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02]
    );

    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: PayloadPacket1_21_5PlayClientbound = reader.deserialize().unwrap();
    assert_eq!(decoded.channel, "");
    assert!(decoded.data.is_empty());
    assert_eq!(decoded.extra, None);
    assert_eq!(decoded.var.0, 0);
    assert_eq!(decoded.nested.mode.id, 1);
    assert_eq!(decoded.nested.flags, 2);
    assert_eq!(reader.buf.remaining(), 0);
}

#[test]
fn empty_packet_roundtrips_with_zero_bytes() {
    fn assert_packet<T: Packet>() {}
    assert_packet::<EmptyPacketLayout1>();
    assert_packet::<EmptyPacket1_21_5PlayClientbound>();

    let value = EmptyPacket1_21_5PlayClientbound {};
    let bytes = {
        let mut buf = BytesMut::new();
        let mut writer = PacketWriter::new(&mut buf);
        writer.serialize(&value).unwrap();
        assert!(buf.is_empty(), "an empty packet must encode to zero bytes");
        buf.to_vec()
    };
    assert!(bytes.is_empty());

    let mut bytes = Bytes::copy_from_slice(&bytes);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: EmptyPacket1_21_5PlayClientbound = reader.deserialize().unwrap();
    // 解码空包不消费任何字节。
    assert_eq!(reader.buf.remaining(), 0);
    let _: EmptyPacket1_21_5PlayClientbound = decoded;
}

#[test]
fn plain_and_versioned_codec_types_roundtrip() {
    fn assert_codec<T: PacketCodec>() {}
    assert_codec::<LegacyMode>();
    assert_codec::<ModernMode>();
    assert_codec::<Inner1_20_4>();
    assert_codec::<Inner1_21_5>();

    // 普通元组 struct 的 #[codec]：单字段按声明顺序编解码。
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&LegacyMode(0x42)).unwrap();
    assert_eq!(buf.as_ref(), &[0x42]);
    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: LegacyMode = reader.deserialize().unwrap();
    assert_eq!(decoded.0, 0x42);

    // 普通命名 struct 的 #[codec]。
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&ModernMode { id: 0x1122_3344 }).unwrap();
    assert_eq!(buf.as_ref(), &[0x11, 0x22, 0x33, 0x44]);
    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: ModernMode = reader.deserialize().unwrap();
    assert_eq!(decoded.id, 0x1122_3344);

    // 非 packet 版本化类型的 #[codec]：旧版布局嵌 LegacyMode。
    let old = Inner1_20_4 {
        mode: LegacyMode(0x7F),
    };
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&old).unwrap();
    assert_eq!(buf.as_ref(), &[0x7F]);
    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: Inner1_20_4 = reader.deserialize().unwrap();
    assert_eq!(decoded.mode.0, 0x7F);

    // 新版布局：ModernMode 后跟 flags，顺序与字段声明一致。
    let new = Inner1_21_5 {
        mode: ModernMode { id: 0x0102_0304 },
        flags: 0x11,
    };
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&new).unwrap();
    assert_eq!(buf.as_ref(), &[0x01, 0x02, 0x03, 0x04, 0x11]);
    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: Inner1_21_5 = reader.deserialize().unwrap();
    assert_eq!(decoded.mode.id, 0x0102_0304);
    assert_eq!(decoded.flags, 0x11);
}
