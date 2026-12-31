//! Shared byte-level codec used by both named (disk) and network NBT formats.
//!
//! Highlights:
//! - Bulk reads/writes for arrays (ByteArray / IntArray / LongArray) using a
//!   stack scratch buffer instead of per-element `ReadBytesExt` calls.
//! - An internal buffered encoder so small scalar writes do not hit the
//!   underlying `Write` implementation one call at a time.
//! - Lossy string decoding avoids the extra copy when the bytes are valid UTF-8.

use crate::{ListHeader, NbtError, Tag, tag_id};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Arc;

const READ_CHUNK: usize = 8192;
const WRITE_BUF: usize = 16 * 1024;

pub(crate) struct Decoder<'a, R: ?Sized> {
    r: &'a mut R,
    lossy: bool,
    buf: [u8; READ_CHUNK],
}

impl<'a, R: Read + ?Sized> Decoder<'a, R> {
    pub(crate) fn new(r: &'a mut R, lossy: bool) -> Self {
        Self {
            r,
            lossy,
            buf: [0u8; READ_CHUNK],
        }
    }

    #[inline]
    pub(crate) fn read_u8(&mut self) -> Result<u8, NbtError> {
        let mut b = [0u8; 1];
        self.r.read_exact(&mut b)?;
        Ok(b[0])
    }

    #[inline]
    fn read_i8(&mut self) -> Result<i8, NbtError> {
        let mut b = [0u8; 1];
        self.r.read_exact(&mut b)?;
        Ok(b[0] as i8)
    }

    #[inline]
    fn read_i16(&mut self) -> Result<i16, NbtError> {
        let mut b = [0u8; 2];
        self.r.read_exact(&mut b)?;
        Ok(i16::from_be_bytes(b))
    }

    #[inline]
    fn read_i32(&mut self) -> Result<i32, NbtError> {
        let mut b = [0u8; 4];
        self.r.read_exact(&mut b)?;
        Ok(i32::from_be_bytes(b))
    }

    #[inline]
    fn read_i64(&mut self) -> Result<i64, NbtError> {
        let mut b = [0u8; 8];
        self.r.read_exact(&mut b)?;
        Ok(i64::from_be_bytes(b))
    }

    #[inline]
    fn read_f32(&mut self) -> Result<f32, NbtError> {
        let mut b = [0u8; 4];
        self.r.read_exact(&mut b)?;
        Ok(f32::from_be_bytes(b))
    }

    #[inline]
    fn read_f64(&mut self) -> Result<f64, NbtError> {
        let mut b = [0u8; 8];
        self.r.read_exact(&mut b)?;
        Ok(f64::from_be_bytes(b))
    }

    #[inline]
    fn read_len(&mut self) -> Result<usize, NbtError> {
        let len = self.read_i32()?;
        if len < 0 {
            return Err(NbtError::Deserialize(format!(
                "negative array length: {len}"
            )));
        }
        Ok(len as usize)
    }

    pub(crate) fn read_string(&mut self) -> Result<String, NbtError> {
        let mut lb = [0u8; 2];
        self.r.read_exact(&mut lb)?;
        let len = u16::from_be_bytes(lb) as usize;
        let mut bytes = vec![0u8; len];
        self.r.read_exact(&mut bytes)?;
        if self.lossy {
            // Fast path: valid UTF-8 needs no copy at all.
            match String::from_utf8(bytes) {
                Ok(s) => Ok(s),
                Err(e) => Ok(String::from_utf8_lossy(e.as_bytes()).into_owned()),
            }
        } else {
            String::from_utf8(bytes)
                .map_err(|e| NbtError::Deserialize(format!("invalid UTF-8 string: {e}")))
        }
    }

    pub(crate) fn read_compound_content(&mut self) -> Result<HashMap<String, Tag>, NbtError> {
        // Fast path for empty compounds: no map allocation at all.
        let id = self.read_u8()?;
        if id == tag_id::END {
            return Ok(HashMap::new());
        }
        let name = self.read_string()?;
        let value = self.read_value(id)?;
        // Small upfront capacity avoids the first few rehashes for typical NBT compounds.
        let mut map = HashMap::with_capacity(4);
        map.insert(name, value);
        loop {
            let id = self.read_u8()?;
            if id == tag_id::END {
                return Ok(map);
            }
            let name = self.read_string()?;
            let value = self.read_value(id)?;
            map.insert(name, value);
        }
    }

    #[inline]
    fn read_bytes_into_buf(&mut self, n: usize) -> Result<(), NbtError> {
        let Self { r, buf, .. } = self;
        r.read_exact(&mut buf[..n])?;
        Ok(())
    }

    pub(crate) fn read_value(&mut self, id: u8) -> Result<Tag, NbtError> {
        Ok(match id {
            tag_id::END => Tag::End,
            tag_id::BYTE => Tag::Byte(self.read_i8()?),
            tag_id::SHORT => Tag::Short(self.read_i16()?),
            tag_id::INT => Tag::Int(self.read_i32()?),
            tag_id::LONG => Tag::Long(self.read_i64()?),
            tag_id::FLOAT => Tag::Float(self.read_f32()?),
            tag_id::DOUBLE => Tag::Double(self.read_f64()?),
            tag_id::BYTE_ARRAY => {
                let len = self.read_len()?;
                // 输入本身以 READ_CHUNK 分块读取；预分配上限同样封顶，
                // 防止 5 字节头部触发数十 GB 的分配失败 abort（远程 DoS）。
                let mut v: Vec<i8> = Vec::with_capacity(len.min(READ_CHUNK));
                let mut remaining = len;
                while remaining > 0 {
                    let n = remaining.min(READ_CHUNK);
                    self.read_bytes_into_buf(n)?;
                    v.extend(self.buf[..n].iter().map(|&b| b as i8));
                    remaining -= n;
                }
                Tag::ByteArray(Arc::from(v))
            }
            tag_id::STRING => Tag::String(Arc::from(self.read_string()?)),
            tag_id::LIST => {
                let elem = self.read_u8()?;
                let len = self.read_i32()?;
                if elem == tag_id::END && len > 0 {
                    // END 元素不消耗任何字节：长度 > 0 的 END 列表要么是畸形数据，
                    // 要么会循环 push len 个 Tag::End（len 最大 2^31-1）导致 OOM abort。
                    return Err(NbtError::Deserialize(format!(
                        "list of END tags with nonzero length: {len}"
                    )));
                }
                // 每个非 END 元素至少消耗 1 字节，预分配按 4096 封顶由增量扩容兜底。
                let mut items = Vec::with_capacity(len.clamp(0, 4096) as usize);
                for _ in 0..len {
                    items.push(self.read_value(elem)?);
                }
                Tag::List(
                    ListHeader {
                        tag_id: elem,
                        length: len,
                    },
                    Arc::from(items),
                )
            }
            tag_id::COMPOUND => Tag::Compound(Arc::new(self.read_compound_content()?)),
            tag_id::INT_ARRAY => {
                let len = self.read_len()?;
                let mut v: Vec<i32> = Vec::with_capacity(len.min(READ_CHUNK / 4));
                let mut remaining = len;
                while remaining > 0 {
                    let n = remaining.min(READ_CHUNK / 4);
                    let bytes = n * 4;
                    self.read_bytes_into_buf(bytes)?;
                    v.extend(
                        self.buf[..bytes]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|c| i32::from_be_bytes(*c)),
                    );
                    remaining -= n;
                }
                Tag::IntArray(Arc::from(v))
            }
            tag_id::LONG_ARRAY => {
                let len = self.read_len()?;
                let mut v: Vec<i64> = Vec::with_capacity(len.min(READ_CHUNK / 8));
                let mut remaining = len;
                while remaining > 0 {
                    let n = remaining.min(READ_CHUNK / 8);
                    let bytes = n * 8;
                    self.read_bytes_into_buf(bytes)?;
                    v.extend(
                        self.buf[..bytes]
                            .as_chunks::<8>()
                            .0
                            .iter()
                            .map(|c| i64::from_be_bytes(*c)),
                    );
                    remaining -= n;
                }
                Tag::LongArray(Arc::from(v))
            }
            other => {
                return Err(NbtError::Deserialize(format!(
                    "unknown tag id 0x{other:02X}"
                )));
            }
        })
    }
}

pub(crate) struct Encoder<'a> {
    w: Option<&'a mut dyn Write>,
    buf: Vec<u8>,
}

impl<'a> Encoder<'a> {
    pub(crate) fn new<W: Write>(w: &'a mut W) -> Self {
        Self {
            w: Some(w),
            buf: Vec::with_capacity(WRITE_BUF),
        }
    }

    /// Owned mode: collect the whole encoding in `buf`, no intermediate flush/copy.
    pub(crate) fn owned() -> Self {
        Self {
            w: None,
            buf: Vec::new(),
        }
    }

    #[inline]
    fn is_stream(&self) -> bool {
        self.w.is_some()
    }

    #[inline]
    fn flush_buf(&mut self) -> Result<(), NbtError> {
        if let Some(w) = self.w.as_deref_mut()
            && !self.buf.is_empty()
        {
            w.write_all(&self.buf)?;
            self.buf.clear();
        }
        Ok(())
    }

    #[inline]
    fn maybe_flush(&mut self) -> Result<(), NbtError> {
        if self.w.is_some() && self.buf.len() >= WRITE_BUF {
            self.flush_buf()?;
        }
        Ok(())
    }

    #[inline]
    fn push_raw(&mut self, bytes: &[u8]) -> Result<(), NbtError> {
        self.buf.extend_from_slice(bytes);
        self.maybe_flush()
    }

    #[inline]
    pub(crate) fn write_u8(&mut self, v: u8) -> Result<(), NbtError> {
        self.buf.push(v);
        self.maybe_flush()
    }

    #[inline]
    fn write_i16(&mut self, v: i16) -> Result<(), NbtError> {
        self.push_raw(&v.to_be_bytes())
    }

    #[inline]
    fn write_i32(&mut self, v: i32) -> Result<(), NbtError> {
        self.push_raw(&v.to_be_bytes())
    }

    #[inline]
    fn write_i64(&mut self, v: i64) -> Result<(), NbtError> {
        self.push_raw(&v.to_be_bytes())
    }

    #[inline]
    fn write_f32(&mut self, v: f32) -> Result<(), NbtError> {
        self.push_raw(&v.to_be_bytes())
    }

    #[inline]
    fn write_f64(&mut self, v: f64) -> Result<(), NbtError> {
        self.push_raw(&v.to_be_bytes())
    }

    pub(crate) fn write_str(&mut self, s: &str) -> Result<(), NbtError> {
        let bytes = s.as_bytes();
        if bytes.len() > u16::MAX as usize {
            return Err(NbtError::Serialize(format!(
                "string too long: {} bytes",
                bytes.len()
            )));
        }
        self.push_raw(&(bytes.len() as u16).to_be_bytes())?;
        self.push_raw(bytes)
    }

    fn write_i8_slice(&mut self, v: &[i8]) -> Result<(), NbtError> {
        let mut idx = 0;
        while idx < v.len() {
            if self.is_stream() {
                let space = self.buf.capacity().saturating_sub(self.buf.len());
                if space == 0 {
                    self.flush_buf()?;
                    continue;
                }
                let n = space.min(v.len() - idx);
                let start = self.buf.len();
                self.buf.resize(start + n, 0);
                for (dst, &src) in self.buf[start..].iter_mut().zip(&v[idx..idx + n]) {
                    *dst = src as u8;
                }
                idx += n;
                if self.buf.len() >= WRITE_BUF {
                    self.flush_buf()?;
                }
            } else {
                self.buf.extend(v[idx..].iter().map(|&b| b as u8));
                idx = v.len();
            }
        }
        Ok(())
    }

    fn write_i32_slice(&mut self, v: &[i32]) -> Result<(), NbtError> {
        let mut idx = 0;
        while idx < v.len() {
            let n = if self.is_stream() {
                let space_bytes = self.buf.capacity().saturating_sub(self.buf.len());
                if space_bytes < 4 {
                    self.flush_buf()?;
                    continue;
                }
                (space_bytes / 4).min(v.len() - idx)
            } else {
                v.len() - idx
            };
            let start = self.buf.len();
            self.buf.resize(start + n * 4, 0);
            for (dst, x) in self.buf[start..]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&v[idx..idx + n])
            {
                *dst = x.to_be_bytes();
            }
            idx += n;
            if self.is_stream() && self.buf.len() >= WRITE_BUF {
                self.flush_buf()?;
            }
        }
        Ok(())
    }

    fn write_i64_slice(&mut self, v: &[i64]) -> Result<(), NbtError> {
        let mut idx = 0;
        while idx < v.len() {
            let n = if self.is_stream() {
                let space_bytes = self.buf.capacity().saturating_sub(self.buf.len());
                if space_bytes < 8 {
                    self.flush_buf()?;
                    continue;
                }
                (space_bytes / 8).min(v.len() - idx)
            } else {
                v.len() - idx
            };
            let start = self.buf.len();
            self.buf.resize(start + n * 8, 0);
            for (dst, x) in self.buf[start..]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(&v[idx..idx + n])
            {
                *dst = x.to_be_bytes();
            }
            idx += n;
            if self.is_stream() && self.buf.len() >= WRITE_BUF {
                self.flush_buf()?;
            }
        }
        Ok(())
    }

    pub(crate) fn write_compound_content(
        &mut self,
        map: &HashMap<String, Tag>,
    ) -> Result<(), NbtError> {
        for (name, tag) in map {
            self.write_u8(tag.tag_id())?;
            self.write_str(name)?;
            self.write_value(tag)?;
        }
        self.write_u8(tag_id::END)
    }

    /// 按 key 字典序输出 compound，保证同一 NBT 树序列化为逐字节一致的结果。
    pub(crate) fn write_compound_content_canonical(
        &mut self,
        map: &HashMap<String, Tag>,
    ) -> Result<(), NbtError> {
        let mut keys: Vec<&String> = map.keys().collect();
        keys.sort();
        for name in keys {
            let tag = &map[name];
            self.write_u8(tag.tag_id())?;
            self.write_str(name)?;
            self.write_value_canonical(tag)?;
        }
        self.write_u8(tag_id::END)
    }

    fn write_value_canonical(&mut self, tag: &Tag) -> Result<(), NbtError> {
        match tag {
            Tag::Compound(map) => self.write_compound_content_canonical(map),
            Tag::List(header, items) => {
                self.write_u8(header.tag_id)?;
                self.write_i32(items.len() as i32)?;
                for item in items.iter() {
                    self.write_value_canonical(item)?;
                }
                Ok(())
            }
            other => self.write_value(other),
        }
    }

    pub(crate) fn write_value(&mut self, tag: &Tag) -> Result<(), NbtError> {
        match tag {
            Tag::End => Ok(()),
            Tag::Byte(v) => self.push_raw(&v.to_be_bytes()),
            Tag::Short(v) => self.write_i16(*v),
            Tag::Int(v) => self.write_i32(*v),
            Tag::Long(v) => self.write_i64(*v),
            Tag::Float(v) => self.write_f32(*v),
            Tag::Double(v) => self.write_f64(*v),
            Tag::String(v) => self.write_str(v),
            Tag::ByteArray(v) => {
                self.write_i32(v.len() as i32)?;
                self.write_i8_slice(v)
            }
            Tag::IntArray(v) => {
                self.write_i32(v.len() as i32)?;
                self.write_i32_slice(v)
            }
            Tag::LongArray(v) => {
                self.write_i32(v.len() as i32)?;
                self.write_i64_slice(v)
            }
            Tag::List(header, items) => {
                self.write_u8(header.tag_id)?;
                self.write_i32(items.len() as i32)?;
                for item in items.iter() {
                    self.write_value(item)?;
                }
                Ok(())
            }
            Tag::Compound(map) => self.write_compound_content(map),
        }
    }

    pub(crate) fn finish(&mut self) -> Result<(), NbtError> {
        self.flush_buf()
    }

    pub(crate) fn finish_owned(mut self) -> Vec<u8> {
        debug_assert!(self.w.is_none());
        std::mem::take(&mut self.buf)
    }
}

#[cfg(test)]
mod fuzz_regression_tests {
    use crate::named::from_slice;

    /// 回归：网络/磁盘 NBT 中 `LIST(END, len>0)` 曾会循环 push `len`（最大 2^31-1）个
    /// `Tag::End`（END 元素不消耗字节）导致 OOM abort；现应立即报错。
    #[test]
    fn list_of_end_with_nonzero_length_is_rejected() {
        // 命名 NBT：根 compound，字段 "x" 为 LIST(END, 0x0FFFFFFF)。
        let mut data = vec![0x0a, 0x00, 0x00, 0x09, 0x00, 0x01, 0x00];
        data.extend_from_slice(&0x0FFF_FFFF_i32.to_be_bytes());
        assert!(from_slice(&data).is_err());

        // len == 0 的 END 空列表是合法写法，必须继续支持。
        let mut empty = vec![0x0a, 0x00, 0x00, 0x09, 0x00, 0x01, b'x', 0x00];
        empty.extend_from_slice(&0_i32.to_be_bytes());
        empty.push(0x00); // compound 结束符
        assert!(from_slice(&empty).is_ok());
    }

    /// 回归：`ByteArray/IntArray/LongArray` 声明的超大长度曾直接
    /// `Vec::with_capacity(len)`（最大 2^31 × 元素大小），5 字节头部即可触发
    /// 分配失败 abort；现应因数据不足而优雅报错。
    #[test]
    fn oversized_array_lengths_fail_gracefully() {
        // ByteArray: tag 7, len = 0x7FFFFFFF，但只有 0 字节内容。
        let mut data = vec![0x0a, 0x00, 0x00, 0x07, 0x00, 0x01];
        data.extend_from_slice(&0x7FFF_FFFF_i32.to_be_bytes());
        assert!(from_slice(&data).is_err());

        // IntArray: tag 11, len = 0x10000000（需要 1GB 输入，实际 0 字节）。
        let mut data = vec![0x0a, 0x00, 0x00, 0x0b, 0x00, 0x01];
        data.extend_from_slice(&0x1000_0000_i32.to_be_bytes());
        assert!(from_slice(&data).is_err());
    }
}
