//! 公开无状态 VarInt 原语的真实行为测试。

use bytes::BytesMut;
use qexed_network::error::PacketReadVarIntParseError;
use qexed_network::{split_packet_id, varint_len, write_varint};

#[test]
fn split_packet_id_covers_boundary_values() {
    let cases: &[(i32, &[u8])] = &[
        (0, &[0x00]),
        (1, &[0x01]),
        (127, &[0x7f]),
        (128, &[0x80, 0x01]),
        (300, &[0xac, 0x02]),
        (16383, &[0xff, 0x7f]),
        (16384, &[0x80, 0x80, 0x01]),
        (i32::MAX - 1, &[0xfe, 0xff, 0xff, 0xff, 0x07]),
        (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 0x07]),
        (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
        (i32::MIN + 1, &[0x81, 0x80, 0x80, 0x80, 0x08]),
        (-1, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
    ];

    for &(expected, bytes) in cases {
        let (id, header_len) = split_packet_id(bytes).unwrap();
        assert_eq!(id, expected, "decode mismatch for {bytes:?}");
        assert_eq!(header_len, bytes.len(), "header len mismatch for {bytes:?}");
    }
}

#[test]
fn split_packet_id_rejects_incomplete_and_oversized() {
    for bytes in [
        &[][..],
        &[0x80][..],
        &[0x80, 0x80][..],
        &[0x80, 0x80, 0x80][..],
        &[0x80, 0x80, 0x80, 0x80][..],
    ] {
        assert!(matches!(
            split_packet_id(bytes),
            Err(PacketReadVarIntParseError::IncompleteError)
        ));
    }

    for bytes in [
        &[0x80, 0x80, 0x80, 0x80, 0x80][..],
        &[0x80, 0x80, 0x80, 0x80, 0x80, 0x01][..],
        &[0xff, 0xff, 0xff, 0xff, 0x88][..],
        &[0xff, 0xff, 0xff, 0xff, 0x10][..],
        &[0xff, 0xff, 0xff, 0xff, 0x7f][..],
    ] {
        assert!(matches!(
            split_packet_id(bytes),
            Err(PacketReadVarIntParseError::TooLargeError)
        ), "expected TooLargeError for {bytes:?}");
    }

    // 第 5 字节低 4 位合法边界，且后续仍有包体。
    let (id, header_len) = split_packet_id(&[0xff, 0xff, 0xff, 0xff, 0x0f, 0xaa]).unwrap();
    assert_eq!(id, -1);
    assert_eq!(header_len, 5);
}

#[test]
fn write_varint_and_varint_len_roundtrip_with_split_packet_id() {
    let values = [
        0,
        1,
        127,
        128,
        144,
        300,
        16383,
        16384,
        2_097_151,
        2_097_152,
        i32::MAX - 1,
        i32::MAX,
        i32::MIN,
        i32::MIN + 1,
        -1,
        -128,
        -300,
    ];

    for value in values {
        let mut buf = BytesMut::new();
        write_varint(value, &mut buf);
        assert_eq!(varint_len(value), buf.len(), "len mismatch for {value}");
        assert!(buf.len() <= 5);
        let (decoded, header_len) = split_packet_id(&buf).unwrap();
        assert_eq!(decoded, value, "roundtrip mismatch for {value}");
        assert_eq!(header_len, buf.len());

        // 追加包体后仍能正确拆出帧头。
        buf.extend_from_slice(&[0xaa, 0xbb]);
        let (decoded, header_len) = split_packet_id(&buf).unwrap();
        assert_eq!(decoded, value);
        assert_eq!(&buf[header_len..], &[0xaa, 0xbb]);
    }
}
