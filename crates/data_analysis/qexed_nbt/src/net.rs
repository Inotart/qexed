//! Network (Java edition protocol) NBT codec: root without a name.
use crate::codec::{Decoder, Encoder};
use crate::{NbtError, Tag, tag_id};
use std::io::{Read, Write};
use std::sync::Arc;

/// Network NBT reader/writer (root compound without a name).
pub struct NetNbtIo;

fn decode_root<R: Read + ?Sized>(r: &mut R, lossy: bool) -> Result<Tag, NbtError> {
    let mut dec = Decoder::new(r, lossy);
    let id = dec.read_u8()?;
    match id {
        tag_id::END => Ok(Tag::End),
        tag_id::COMPOUND => Ok(Tag::Compound(Arc::new(dec.read_compound_content()?))),
        other => Err(NbtError::Deserialize(format!(
            "network NBT root must be Compound or END, got 0x{other:02X}"
        ))),
    }
}

impl NetNbtIo {
    /// Reads a network NBT root: a single END byte (null) or a nameless compound.
    pub fn from_reader<R: Read>(mut reader: R, _has_length_prefix: bool) -> Result<Tag, NbtError> {
        decode_root(&mut reader, false)
    }

    /// [`NetNbtIo::from_reader`] 的宽松版本（非法 UTF-8 字符串以 U+FFFD 替换）。
    pub fn from_reader_lossy<R: Read>(
        mut reader: R,
        _has_length_prefix: bool,
    ) -> Result<Tag, NbtError> {
        decode_root(&mut reader, true)
    }

    /// Writes a network NBT root (nameless compound, or END for null).
    pub fn to_writer<W: Write>(
        mut writer: W,
        tag: &Tag,
        _has_length_prefix: bool,
    ) -> Result<(), NbtError> {
        let mut enc = Encoder::new(&mut writer);
        match tag {
            Tag::End => enc.write_u8(tag_id::END)?,
            Tag::Compound(map) => {
                enc.write_u8(tag_id::COMPOUND)?;
                enc.write_compound_content(map)?;
            }
            _ => {
                return Err(NbtError::Serialize(
                    "network NBT root must be Compound or END".into(),
                ));
            }
        }
        enc.finish()
    }
}
