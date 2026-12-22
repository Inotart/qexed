use qexed_packet_macros::{packet_id, versioned};

versioned! {
    #[codec]
    pub struct LegacyMode(pub u8);
    #[codec]
    pub struct ModernMode { pub id: u32 }

    #[codec]
    pub A {
        #[version(end = "1.20.4")] mode: LegacyMode,
        #[version(start = "1.21.0")] mode: ModernMode,
        #[version(start = "1.21.0")] flags: u8,
    }

    pub B { a: A }

    pub Nested {
        items: Vec<A>,
        maybe: Option<A>,
        pair: (A, u8),
        fixed: [A; 2],
    }

    pub packet Ping<Clientbound, Configuration> {
        time: i64,
        #[version(start = "1.12.1")] value: A,
    }

    pub packet KeepAlive<Clientbound, Configuration> {
        value: u8,
    }

    pub Tail {
        #[version(start = "1.21.5", end = "-1")] modern: u8,
    }

    pub TwoSeg {
        #[version(start = "1.21", end = "1.21")] a: u8,
        #[version(start = "26.1", end = "-1")] b: u16,
    }

    pub TwoSegExplicit {
        #[version(start = "26.1", end = "26.4")] b: u16,
    }

    pub TwoSegNested {
        inner: TwoSeg,
    }

    pub SingleMinor {
        #[version(start = "26.1", end = "26.1")] a: u8,
    }
}

#[test]
fn a_has_two_layouts_at_expected_boundaries() {
    let _: A1_7_2 = A1_7_2 {
        mode: LegacyMode(1),
    };
    let _: A1_20_4 = A1_20_4 {
        mode: LegacyMode(2),
    };
    let _: A1_21_5 = A1_21_5 {
        mode: ModernMode { id: 3 },
        flags: 7,
    };
    assert_eq!(a_layout("1.20.4"), Some(ALayout::V1));
    assert_eq!(a_layout("v1_20_4"), Some(ALayout::V1));
    assert_eq!(a_layout("1.20.5"), None);
    assert_eq!(a_layout("1.21"), Some(ALayout::V2));
    assert_eq!(a_layout("1.21.5"), Some(ALayout::V2));
    assert_eq!(a_layout("26.4.1"), Some(ALayout::V2));
    assert_eq!(a_layout("9.9.9"), None);
}

#[test]
fn layout_equivalence_classes_are_deduplicated() {
    // 同一字段集合的多个版本共用同一个具体布局类型。
    let a: A1_21_5 = A1_21_5 {
        mode: ModernMode { id: 1 },
        flags: 0,
    };
    let b: A1_21_6 = a;
    assert_eq!(b.flags, 0);
    assert_eq!(ping_layout("1.21.5"), Some(PingLayout::V2));
    assert_eq!(ping_layout("1.21.6"), Some(PingLayout::V2));
}

#[test]
fn nested_types_share_current_version() {
    let b: B1_20_4 = B1_20_4 {
        a: A1_20_4 {
            mode: LegacyMode(4),
        },
    };
    assert_eq!(b.a.mode.0, 4);
    let b: B1_21_5 = B1_21_5 {
        a: A1_21_5 {
            mode: ModernMode { id: 5 },
            flags: 1,
        },
    };
    assert_eq!(b.a.mode.id, 5);
}

#[test]
fn vec_option_tuple_array_nesting() {
    let n: Nested1_21_5 = Nested1_21_5 {
        items: vec![A1_21_5 {
            mode: ModernMode { id: 1 },
            flags: 0,
        }],
        maybe: Some(A1_21_5 {
            mode: ModernMode { id: 2 },
            flags: 0,
        }),
        pair: (
            A1_21_5 {
                mode: ModernMode { id: 3 },
                flags: 0,
            },
            9,
        ),
        fixed: [
            A1_21_5 {
                mode: ModernMode { id: 4 },
                flags: 0,
            },
            A1_21_5 {
                mode: ModernMode { id: 5 },
                flags: 0,
            },
        ],
    };
    assert_eq!(n.items.len(), 1);
    assert!(n.maybe.is_some());
}

#[test]
fn packet_nests_a_and_has_per_version_ids() {
    let p: Ping1_21_5 = Ping1_21_5 {
        time: 42,
        value: A1_21_5 {
            mode: ModernMode { id: 6 },
            flags: 2,
        },
    };
    assert_eq!(p.time, 42);
    assert_eq!(ping_id("1.21.5"), Some(5));
    assert_eq!(ping_id("v1_20_2"), Some(4));
    assert_eq!(PING_ID_1_21_5, 5);
    assert_eq!(PING_ID_1_20_2, 4);
}

#[test]
fn same_layout_different_versions_have_different_ids() {
    assert_eq!(keep_alive_id("1.20.4"), Some(3));
    assert_eq!(keep_alive_id("1.20.5"), Some(4));
    assert_eq!(KEEP_ALIVE_ID_1_20_4, 3);
    assert_eq!(KEEP_ALIVE_ID_1_21_5, 4);
    assert_eq!(keep_alive_layout("1.20.4"), Some(KeepAliveLayout::V1));
    assert_eq!(keep_alive_layout("1.21.5"), Some(KeepAliveLayout::V1));
}

#[test]
fn two_segment_ranges_cover_all_actual_patches() {
    // 二段粒度按 (major, minor) 比较，覆盖该 minor 下全部真实 patch。
    assert_eq!(two_seg_layout("1.21"), Some(TwoSegLayout::V1));
    assert_eq!(two_seg_layout("1.21.1"), Some(TwoSegLayout::V1));
    assert_eq!(two_seg_layout("1.21.11"), Some(TwoSegLayout::V1));
    assert_eq!(two_seg_layout("1.20.6"), None);
    // end="-1" 在二段粒度下取到最新正式版 26.4.1。
    assert_eq!(two_seg_layout("26.1"), Some(TwoSegLayout::V2));
    assert_eq!(two_seg_layout("26.1.2"), Some(TwoSegLayout::V2));
    assert_eq!(two_seg_layout("26.4"), Some(TwoSegLayout::V2));
    assert_eq!(two_seg_layout("26.4.1"), Some(TwoSegLayout::V2));
    assert_eq!(two_seg_layout("9.9"), None);
    // 显式二段上界 26.4 同样覆盖到最新 patch 26.4.1。
    assert_eq!(two_seg_explicit_layout("26.1"), Some(TwoSegExplicitLayout::V1));
    assert_eq!(two_seg_explicit_layout("26.4"), Some(TwoSegExplicitLayout::V1));
    assert_eq!(two_seg_explicit_layout("26.4.1"), Some(TwoSegExplicitLayout::V1));
    let _: TwoSeg1_21_11 = TwoSeg1_21_11 { a: 1 };
    let _: TwoSeg26_4_1 = TwoSeg26_4_1 { b: 2 };
    let _: TwoSegExplicit26_4_1 = TwoSegExplicit26_4_1 { b: 3 };

    // 嵌套类型在二段边界版本选到正确的具体布局。
    let n: TwoSegNested1_21_11 = TwoSegNested1_21_11 {
        inner: TwoSeg1_21_11 { a: 4 },
    };
    assert_eq!(n.inner.a, 4);
    let n: TwoSegNested26_4_1 = TwoSegNested26_4_1 {
        inner: TwoSeg26_4_1 { b: 5 },
    };
    assert_eq!(n.inner.b, 5);

    // 单个 minor 不得泄漏到后续 minor（patch 上界不能用 u32::MAX 编码）。
    assert_eq!(single_minor_layout("26.1"), Some(SingleMinorLayout::V1));
    assert_eq!(single_minor_layout("26.1.1"), Some(SingleMinorLayout::V1));
    assert_eq!(single_minor_layout("26.1.2"), Some(SingleMinorLayout::V1));
    assert_eq!(single_minor_layout("26.2"), None);
    assert_eq!(single_minor_layout("26.3"), None);
    assert_eq!(single_minor_layout("26.4"), None);
    assert_eq!(single_minor_layout("26.4.1"), None);
}

#[test]
fn end_minus_one_and_packet_id_literal() {
    let _: Tail1_21_5 = Tail1_21_5 { modern: 1 };
    let _: Tail26_4_1 = Tail26_4_1 { modern: 2 };
    assert_eq!(tail_layout("1.21.4"), None);
    assert_eq!(tail_layout("26.4.1"), Some(TailLayout::V1));

    const ID: i32 = packet_id!("minecraft:ping", Clientbound, Configuration, 1.21.5);
    assert_eq!(ID, 5);
    const ID2: i32 = packet_id!("keep_alive", Client, Configuration, v1_20_2);
    assert_eq!(ID2, 3);
    const ID3: i32 = packet_id!("minecraft:ping_request", Serverbound, Play, "1.21.5");
    assert_eq!(ID3, 36);
}

#[test]
fn codec_types_and_legacy_packet_roundtrip() {
    use bytes::{Buf as _, Bytes, BytesMut};
    use qexed_packet::{Packet, PacketCodec, PacketReader, PacketWriter};

    fn assert_packet<T: Packet>() {}
    fn assert_codec<T: PacketCodec>() {}

    // 传统包声明 `pub packet Ping` 的布局实现 Packet；嵌套的 #[codec] 类型实现 PacketCodec。
    assert_packet::<Ping1_21_5>();
    assert_codec::<A1_20_4>();
    assert_codec::<A1_21_5>();
    assert_codec::<LegacyMode>();
    assert_codec::<ModernMode>();

    // 嵌套版本化 codec 类型 + 多字段顺序的往返。
    let packet = Ping1_21_5 {
        time: 0x0102_0304_0506_0708,
        value: A1_21_5 {
            mode: ModernMode { id: 0xA1B2_C3D4 },
            flags: 0x5A,
        },
    };
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&packet).unwrap();
    assert_eq!(
        buf.as_ref(),
        &[
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0xA1, 0xB2, 0xC3, 0xD4, 0x5A
        ]
    );

    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: Ping1_21_5 = reader.deserialize().unwrap();
    assert_eq!(decoded.time, 0x0102_0304_0506_0708);
    assert_eq!(decoded.value.mode.id, 0xA1B2_C3D4);
    assert_eq!(decoded.value.flags, 0x5A);
    assert_eq!(reader.buf.remaining(), 0);

    // 旧版布局：字段类型为 #[codec] 普通元组 struct。
    let old = A1_20_4 {
        mode: LegacyMode(0x42),
    };
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&old).unwrap();
    assert_eq!(buf.as_ref(), &[0x42]);
    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: A1_20_4 = reader.deserialize().unwrap();
    assert_eq!(decoded.mode.0, 0x42);

    // 普通命名 struct 的 #[codec]。
    let mut buf = BytesMut::new();
    let mut writer = PacketWriter::new(&mut buf);
    writer.serialize(&ModernMode { id: 0x1122_3344 }).unwrap();
    assert_eq!(buf.as_ref(), &[0x11, 0x22, 0x33, 0x44]);
    let mut bytes = Bytes::copy_from_slice(&buf);
    let mut reader = PacketReader::new(&mut bytes);
    let decoded: ModernMode = reader.deserialize().unwrap();
    assert_eq!(decoded.id, 0x1122_3344);
}
