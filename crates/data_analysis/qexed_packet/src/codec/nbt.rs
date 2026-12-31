use std::{collections::HashMap, sync::Arc};

use bytes::Buf;
use qexed_nbt::{ListHeader, Tag, tag_id};

use crate::{PacketCodec, PacketReader, PacketWriter, error::PacketError};

impl PacketCodec for Tag {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        w.buf.put_u8(self.tag_id());
        write_tag_value(w.buf, self)
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        if !r.buf.has_remaining() {
            return Err(PacketError::MissingNbtTagId);
        }

        let tag_id = r.buf.get_u8();
        *self = read_tag_value(r.buf, tag_id)?;
        Ok(())
    }
}

fn write_tag_value(buf: &mut dyn bytes::BufMut, tag: &Tag) -> Result<(), PacketError> {
    match tag {
        Tag::End => Ok(()),
        Tag::Byte(v) => {
            buf.put_i8(*v);
            Ok(())
        }
        Tag::Short(v) => {
            buf.put_i16(*v);
            Ok(())
        }
        Tag::Int(v) => {
            buf.put_i32(*v);
            Ok(())
        }
        Tag::Long(v) => {
            buf.put_i64(*v);
            Ok(())
        }
        Tag::Float(v) => {
            buf.put_f32(*v);
            Ok(())
        }
        Tag::Double(v) => {
            buf.put_f64(*v);
            Ok(())
        }
        Tag::String(v) => write_string(buf, v.as_bytes()),
        Tag::ByteArray(v) => {
            write_len_i32(buf, v.len(), "NBT byte array")?;
            for value in v.as_ref() {
                buf.put_i8(*value);
            }
            Ok(())
        }
        Tag::IntArray(v) => {
            write_len_i32(buf, v.len(), "NBT int array")?;
            for value in v.as_ref() {
                buf.put_i32(*value);
            }
            Ok(())
        }
        Tag::LongArray(v) => {
            write_len_i32(buf, v.len(), "NBT long array")?;
            for value in v.as_ref() {
                buf.put_i64(*value);
            }
            Ok(())
        }
        Tag::List(header, items) => {
            if header.length >= 0 && header.length as usize != items.len() {
                return Err(PacketError::NbtListHeaderMismatch {
                    header_length: header.length,
                    items_len: items.len(),
                });
            }

            buf.put_u8(header.tag_id);
            write_len_i32(buf, items.len(), "NBT list")?;
            for item in items.as_ref() {
                write_tag_value(buf, item)?;
            }
            Ok(())
        }
        Tag::Compound(map) => {
            for (name, tag) in map.as_ref() {
                buf.put_u8(tag.tag_id());
                write_string(buf, name.as_bytes())?;
                write_tag_value(buf, tag)?;
            }
            buf.put_u8(tag_id::END);
            Ok(())
        }
    }
}

fn ensure(buf: &dyn Buf, len: usize) -> Result<(), PacketError> {
    if buf.remaining() < len {
        Err(PacketError::IncompletePacket)
    } else {
        Ok(())
    }
}

fn read_tag_value(buf: &mut dyn Buf, id: u8) -> Result<Tag, PacketError> {
    match id {
        tag_id::END => Ok(Tag::End),
        tag_id::BYTE => {
            ensure(buf, 1)?;
            Ok(Tag::Byte(buf.get_i8()))
        }
        tag_id::SHORT => {
            ensure(buf, 2)?;
            Ok(Tag::Short(buf.get_i16()))
        }
        tag_id::INT => {
            ensure(buf, 4)?;
            Ok(Tag::Int(buf.get_i32()))
        }
        tag_id::LONG => {
            ensure(buf, 8)?;
            Ok(Tag::Long(buf.get_i64()))
        }
        tag_id::FLOAT => {
            ensure(buf, 4)?;
            Ok(Tag::Float(buf.get_f32()))
        }
        tag_id::DOUBLE => {
            ensure(buf, 8)?;
            Ok(Tag::Double(buf.get_f64()))
        }
        tag_id::STRING => {
            let bytes = read_string(buf)?;
            Ok(Tag::String(Arc::from(String::from_utf8(bytes)?)))
        }
        tag_id::BYTE_ARRAY => {
            let len = read_len_i32(buf, "NBT byte array")?;
            ensure(buf, len)?;
            let mut values = Vec::with_capacity(len);
            for _ in 0..len {
                values.push(buf.get_i8());
            }
            Ok(Tag::ByteArray(Arc::from(values)))
        }
        tag_id::INT_ARRAY => {
            let len = read_len_i32(buf, "NBT int array")?;
            ensure(buf, len.saturating_mul(4))?;
            let mut values = Vec::with_capacity(len);
            for _ in 0..len {
                values.push(buf.get_i32());
            }
            Ok(Tag::IntArray(Arc::from(values)))
        }
        tag_id::LONG_ARRAY => {
            let len = read_len_i32(buf, "NBT long array")?;
            ensure(buf, len.saturating_mul(8))?;
            let mut values = Vec::with_capacity(len);
            for _ in 0..len {
                values.push(buf.get_i64());
            }
            Ok(Tag::LongArray(Arc::from(values)))
        }
        tag_id::LIST => {
            ensure(buf, 1)?;
            let item_id = buf.get_u8();
            let len = read_len_i32(buf, "NBT list")?;
            if item_id == tag_id::END && len != 0 {
                // END 元素不消耗字节：长度 > 0 的 END 列表会循环 push len 个
                // Tag::End（最大 2^31-1 个）导致 OOM abort，直接判为畸形。
                return Err(PacketError::NbtListOfEnd(len.min(i32::MAX as usize) as i32));
            }
            // 列表元素最少 1 字节（END 除外），据此限制预分配并尽早发现截断。
            if item_id != tag_id::END {
                ensure(buf, len)?;
            }
            let mut values = Vec::with_capacity(len.min(4096));
            for _ in 0..len {
                values.push(read_tag_value(buf, item_id)?);
            }
            Ok(Tag::List(
                ListHeader {
                    tag_id: item_id,
                    length: len as i32,
                },
                Arc::from(values),
            ))
        }
        tag_id::COMPOUND => {
            let mut values = HashMap::new();
            loop {
                ensure(buf, 1)?;
                let item_id = buf.get_u8();
                if item_id == tag_id::END {
                    break;
                }

                let name = String::from_utf8(read_string(buf)?)?;
                let value = read_tag_value(buf, item_id)?;
                values.insert(name, value);
            }
            Ok(Tag::Compound(Arc::new(values)))
        }
        _ => Err(PacketError::UnknownNbtTagId(id)),
    }
}

/// 写一个带名字的 NBT 标签（类型字节 + u16 名长/名 + 值）。
///
/// 匿名根 compound 的字段顺序对字节敏感时（如文本组件探针），用本函数按调用顺序写入字段，
/// 避免 `Tag::Compound` 的 `HashMap` 迭代顺序不确定。
pub fn write_named_tag(
    buf: &mut dyn bytes::BufMut,
    name: &str,
    tag: &Tag,
) -> Result<(), PacketError> {
    buf.put_u8(tag.tag_id());
    write_string(buf, name.as_bytes())?;
    write_tag_value(buf, tag)
}

/// 写 NBT 字符串（u16 大端长度 + UTF-8 字节）。
pub fn write_nbt_string(buf: &mut dyn bytes::BufMut, bytes: &[u8]) -> Result<(), PacketError> {
    write_string(buf, bytes)
}

fn write_string(buf: &mut dyn bytes::BufMut, bytes: &[u8]) -> Result<(), PacketError> {
    if bytes.len() > u16::MAX as usize {
        return Err(PacketError::NbtStringTooLong(bytes.len()));
    }

    buf.put_u16(bytes.len() as u16);
    buf.put_slice(bytes);
    Ok(())
}

fn read_string(buf: &mut dyn Buf) -> Result<Vec<u8>, PacketError> {
    ensure(buf, 2)?;
    let len = buf.get_u16() as usize;
    if buf.remaining() < len {
        return Err(PacketError::LengthExceedsRemaining {
            name: "NBT string",
            len,
            remaining: buf.remaining(),
        });
    }

    Ok(buf.copy_to_bytes(len).to_vec())
}

fn write_len_i32(
    buf: &mut dyn bytes::BufMut,
    len: usize,
    name: &'static str,
) -> Result<(), PacketError> {
    if len > i32::MAX as usize {
        return Err(PacketError::LengthExceedsI32Max { name, len });
    }

    buf.put_i32(len as i32);
    Ok(())
}

fn read_len_i32(buf: &mut dyn Buf, name: &'static str) -> Result<usize, PacketError> {
    ensure(buf, 4)?;
    let len = buf.get_i32();
    if len < 0 {
        return Err(PacketError::NegativeLength { name, value: len });
    }

    Ok(len as usize)
}

#[cfg(test)]
mod fuzz_regression_tests {
    use super::*;
    use crate::PacketReader;

    /// 回归：`LIST(END, len>0)` 曾循环 push `len`（最大 2^31-1）个 `Tag::End`
    /// （END 元素不消耗字节）导致 OOM abort；现应立即报 `NbtListOfEnd`。
    #[test]
    fn list_of_end_with_nonzero_length_is_rejected() {
        let data: [u8; 6] = [0x09, 0x00, 0x7F, 0xFF, 0xFF, 0xFF];
        let mut rest = &data[..];
        let mut reader = PacketReader::new(&mut rest);
        let mut tag = Tag::default();
        let err = tag.deserialize(&mut reader).unwrap_err();
        assert!(matches!(
            err,
            crate::error::PacketError::NbtListOfEnd(_)
        ));
    }

    /// 回归（fuzz 实际发现）：`read_len_i32` 在读取 i32 长度前未 `ensure(buf, 4)`，
    /// 截断的 NBT（如 `LIST` 头只剩 1 字节）会触发 bytes crate
    /// "advance out of bounds" panic（远程可触发）。`read_string` 的 u16 长度同理。
    #[test]
    fn truncated_length_fields_fail_gracefully() {
        // LIST：元素类型字节后只剩 1 字节长度（get_i32 需要 4 字节）。
        let data: [u8; 3] = [0x09, 0x00, 0x01];
        let mut rest = &data[..];
        let mut reader = PacketReader::new(&mut rest);
        let mut tag = Tag::default();
        assert!(tag.deserialize(&mut reader).is_err());

        // STRING：类型字节后只剩 1 字节长度（get_u16 需要 2 字节）。
        let data: [u8; 2] = [0x08, 0x00];
        let mut rest = &data[..];
        let mut reader = PacketReader::new(&mut rest);
        let mut tag = Tag::default();
        assert!(tag.deserialize(&mut reader).is_err());
    }
}

