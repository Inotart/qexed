//! Named (disk) NBT codec: compound root WITH a name; optional gzip via flate2.
use crate::codec::{Decoder, Encoder};
use crate::{NbtError, Tag, tag_id};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::sync::Arc;

/// Named-format NBT reader/writer (root id + root name + compound).
pub struct NbtIo;

fn decode_root<R: Read + ?Sized>(r: &mut R, lossy: bool) -> Result<(String, Tag), NbtError> {
    let mut dec = Decoder::new(r, lossy);
    let id = dec.read_u8()?;
    if id != tag_id::COMPOUND {
        return Err(NbtError::Deserialize(format!(
            "named NBT root must be Compound, got 0x{id:02X}"
        )));
    }
    let name = dec.read_string()?;
    let map = dec.read_compound_content()?;
    Ok((name, Tag::Compound(Arc::new(map))))
}

impl NbtIo {
    pub fn from_reader<R: Read>(mut reader: R) -> Result<(String, Tag), NbtError> {
        decode_root(&mut reader, false)
    }

    /// [`NbtIo::from_reader`] 的宽松版本：字符串含非法 UTF-8 时用 U+FFFD 替换，
    /// 而不是整体失败（真实世界存档里的实体名等字段可能出现这种情况）。
    /// 注意：宽松读取的数据再写回会永久替换掉原始字节。
    pub fn from_reader_lossy<R: Read>(mut reader: R) -> Result<(String, Tag), NbtError> {
        decode_root(&mut reader, true)
    }

    pub fn to_writer<W: Write>(mut writer: W, name: &str, tag: &Tag) -> Result<(), NbtError> {
        let Tag::Compound(map) = tag else {
            return Err(NbtError::Serialize(
                "named NBT root must be Compound".into(),
            ));
        };
        let mut enc = Encoder::new(&mut writer);
        enc.write_u8(tag_id::COMPOUND)?;
        enc.write_str(name)?;
        enc.write_compound_content(map)?;
        enc.finish()
    }
}

/// Reads a named NBT file, transparently decompressing gzip.
pub fn from_file<P: AsRef<std::path::Path>>(path: P) -> Result<(String, Tag), NbtError> {
    use flate2::bufread::GzDecoder;
    use std::fs::File;
    use std::io::ErrorKind;

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);

    // Peek the first two bytes without consuming them (no seek + re-read).
    let is_gzip = {
        let head = reader.fill_buf()?;
        if head.len() < 2 {
            return Err(
                std::io::Error::new(ErrorKind::UnexpectedEof, "failed to fill whole buffer").into(),
            );
        }
        head[0] == 0x1F && head[1] == 0x8B
    };

    if is_gzip {
        let mut decoder = GzDecoder::new(reader);
        decode_root(&mut decoder, false)
    } else {
        decode_root(&mut reader, false)
    }
}

/// Writes a named NBT file, optionally gzip-compressed.
pub fn to_file<P: AsRef<std::path::Path>>(
    path: P,
    name: &str,
    tag: &Tag,
    compress: bool,
) -> Result<(), NbtError> {
    use flate2::{Compression, write::GzEncoder};
    use std::fs::File;

    let file = File::create(path)?;
    let mut writer = BufWriter::with_capacity(64 * 1024, file);
    let mut writer = if compress {
        let mut encoder = GzEncoder::new(writer, Compression::default());
        NbtIo::to_writer(&mut encoder, name, tag)?;
        // Explicit finish/flush so trailer and write errors are never swallowed.
        encoder.finish()?
    } else {
        NbtIo::to_writer(&mut writer, name, tag)?;
        writer
    };
    writer.flush()?;
    Ok(())
}

pub fn from_slice(data: &[u8]) -> Result<(String, Tag), NbtError> {
    let mut slice = data;
    decode_root(&mut slice, false)
}

/// [`from_slice`] 的宽松版本（非法 UTF-8 字符串以 U+FFFD 替换）。见 [`NbtIo::from_reader_lossy`]。
pub fn from_slice_lossy(data: &[u8]) -> Result<(String, Tag), NbtError> {
    let mut slice = data;
    decode_root(&mut slice, true)
}

pub fn to_vec(name: &str, tag: &Tag) -> Result<Vec<u8>, NbtError> {
    let Tag::Compound(map) = tag else {
        return Err(NbtError::Serialize(
            "named NBT root must be Compound".into(),
        ));
    };
    let mut enc = Encoder::owned();
    enc.write_u8(tag_id::COMPOUND)?;
    enc.write_str(name)?;
    enc.write_compound_content(map)?;
    Ok(enc.finish_owned())
}
