//! Codec roundtrip tests for the consolidated implementation.
use qexed_nbt::named::{from_slice, to_vec};
use qexed_nbt::net::NetNbtIo;
use qexed_nbt::{Tag, tag_id};
use std::collections::HashMap;
use std::sync::Arc;

fn sample() -> Tag {
    let mut root = HashMap::new();
    root.insert("byte".into(), Tag::Byte(-1));
    root.insert("short".into(), Tag::Short(300));
    root.insert("int".into(), Tag::Int(-70000));
    root.insert("long".into(), Tag::Long(i64::MIN));
    root.insert("float".into(), Tag::Float(1.5));
    root.insert("double".into(), Tag::Double(-2.25));
    root.insert("string".into(), Tag::String(Arc::from("hello nbt")));
    root.insert(
        "bytes".into(),
        Tag::byte_array_from_u8_slice(&[0, 1, 2, 255]),
    );
    root.insert(
        "list".into(),
        Tag::string_list(vec!["a".into(), "b".into(), "c".into()]).unwrap(),
    );
    let mut nested = HashMap::new();
    nested.insert("inner".into(), Tag::Int(42));
    root.insert("nested".into(), Tag::Compound(Arc::new(nested)));
    Tag::Compound(Arc::new(root))
}

#[test]
fn named_roundtrip() {
    let tag = sample();
    let bytes = to_vec("root", &tag).unwrap();
    let (name, back) = from_slice(&bytes).unwrap();
    assert_eq!(name, "root");
    assert_eq!(back, tag);
}

#[test]
fn network_roundtrip() {
    let tag = sample();
    let mut buf = Vec::new();
    NetNbtIo::to_writer(&mut buf, &tag, false).unwrap();
    let named = to_vec("root", &tag).unwrap();
    assert_eq!(buf.len() + 2 + 4, named.len());
    let mut cur = std::io::Cursor::new(buf);
    let back = NetNbtIo::from_reader(&mut cur, false).unwrap();
    assert_eq!(back, tag);
}

#[test]
fn network_null_is_end() {
    let mut buf = Vec::new();
    NetNbtIo::to_writer(&mut buf, &Tag::End, false).unwrap();
    assert_eq!(buf, vec![tag_id::END]);
}

#[test]
fn large_arrays_roundtrip() {
    // Sizes deliberately cross the internal 8 KiB scratch chunk boundary.
    let bytes: Vec<u8> = (0..20_000u32).map(|i| (i * 31) as u8).collect();
    let ints: Vec<i32> = (0..5_000i32).map(|i| i.wrapping_mul(2654435761u32 as i32)).collect();
    let longs: Vec<i64> = (0..5_000i64).map(|i| i.wrapping_mul(-7046029254386353131)).collect();

    let mut root = HashMap::new();
    root.insert("bytes".into(), Tag::byte_array_from_u8_slice(&bytes));
    root.insert("ints".into(), Tag::IntArray(Arc::from(ints.clone())));
    root.insert("longs".into(), Tag::LongArray(Arc::from(longs.clone())));
    let tag = Tag::Compound(Arc::new(root));

    let encoded = to_vec("root", &tag).unwrap();
    let (name, back) = from_slice(&encoded).unwrap();
    assert_eq!(name, "root");
    assert_eq!(back, tag);
    match &back {
        Tag::Compound(map) => match map.get("bytes").unwrap() {
            Tag::ByteArray(v) => assert_eq!(v.len(), 20_000),
            other => panic!("unexpected {other:?}"),
        },
        _ => unreachable!(),
    }

    let mut net = Vec::new();
    NetNbtIo::to_writer(&mut net, &tag, false).unwrap();
    let back = NetNbtIo::from_reader(std::io::Cursor::new(net), false).unwrap();
    assert_eq!(back, tag);
}

#[test]
fn file_roundtrip_plain_and_gzip() {
    let dir = std::env::temp_dir().join(format!("qexed_nbt_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let plain = dir.join("plain.dat");
    let gz = dir.join("gz.dat");

    let tag = sample();
    qexed_nbt::to_file(&plain, "root", &tag, false).unwrap();
    qexed_nbt::to_file(&gz, "root", &tag, true).unwrap();

    let raw = std::fs::read(&plain).unwrap();
    assert_eq!(&raw[..2], &[tag_id::COMPOUND, 0]); // root name length high byte
    let gz_bytes = std::fs::read(&gz).unwrap();
    assert_eq!(&gz_bytes[..2], &[0x1F, 0x8B]);

    assert_eq!(qexed_nbt::from_file(&plain).unwrap(), ("root".to_string(), tag.clone()));
    assert_eq!(qexed_nbt::from_file(&gz).unwrap(), ("root".to_string(), tag));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lossy_string_decoding() {
    // Named NBT: Compound("r") { "s": String([0xFF, 0xFE]) }
    let mut raw = Vec::new();
    raw.push(tag_id::COMPOUND);
    raw.extend_from_slice(&1u16.to_be_bytes());
    raw.push(b'r');
    raw.push(tag_id::STRING);
    raw.extend_from_slice(&1u16.to_be_bytes());
    raw.push(b's');
    raw.extend_from_slice(&2u16.to_be_bytes());
    raw.extend_from_slice(&[0xFF, 0xFE]);
    raw.push(tag_id::END);

    assert!(from_slice(&raw).is_err());
    let (name, tag) = qexed_nbt::from_slice_lossy(&raw).unwrap();
    assert_eq!(name, "r");
    let Tag::Compound(map) = tag else { unreachable!() };
    let Tag::String(s) = map.get("s").unwrap() else { unreachable!() };
    assert_eq!(s.chars().count(), 2);
    assert!(s.chars().all(|c| c == '\u{FFFD}'));
}

#[test]
fn serde_roundtrip() {
    use qexed_nbt::nbt_serde::{from_tag, to_tag};
    use serde::{Deserialize, Serialize};
    use std::sync::Arc;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    enum Kind {
        Normal,
        Named(String),
        Struct { a: i32, b: bool },
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Player {
        name: String,
        health: f32,
        level: i32,
        tags: Vec<String>,
        maybe: Option<i32>,
        kind: Kind,
    }

    let p = Player {
        name: "Steve".into(),
        health: 20.0,
        level: 42,
        tags: vec!["a".into(), "b".into()],
        maybe: None,
        kind: Kind::Struct { a: 7, b: true },
    };
    let tag = to_tag(&p).unwrap();
    let back: Player = from_tag(&tag).unwrap();
    assert_eq!(back, p);

    let named = Kind::Named("x".into());
    let tag = to_tag(&named).unwrap();
    let back: Kind = from_tag(&tag).unwrap();
    assert_eq!(back, named);

    // String field over a borrowed compound key should not disturb decoding.
    let tag = to_tag(&"hello".to_string()).unwrap();
    assert_eq!(tag, Tag::String(Arc::from("hello")));
}

