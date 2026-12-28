pub mod error;
use bytes::{Buf, BufMut};

use crate::error::PacketError;

pub mod codec;
pub mod net_types;

pub trait Packet: std::fmt::Debug + Send + Sync + Clone + Default+PacketCodec {
}
pub trait PacketCodec: std::fmt::Debug + Send + Sync + Default {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError>;
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError>;
}
pub struct PacketReader<'a> {
    pub buf: &'a mut dyn Buf,
}

impl<'a> PacketReader<'a> {
    pub fn new(buf: &'a mut dyn Buf) -> Self {
        Self { buf }
    }

    /// 剩余字节不足 `len` 时返回 [`PacketError::IncompletePacket`]，避免 `Buf::get_*` 越界 panic。
    pub fn ensure_remaining(&self, len: usize) -> Result<(), PacketError> {
        if self.buf.remaining() < len {
            Err(PacketError::IncompletePacket)
        } else {
            Ok(())
        }
    }

    pub fn deserialize<T: PacketCodec>(&mut self) -> Result<T, PacketError> {
        let mut t: T = Default::default();
        t.deserialize(self)?;
        Ok(t)
    }
}
pub struct PacketWriter<'a> {
    /// 任意 `BufMut`（`BytesMut`、`Vec<u8>` 等），使调用方无需为借用临时分配缓冲区。
    pub buf: &'a mut (dyn BufMut + Send),
}

impl<'a> PacketWriter<'a> {
    pub fn new(buf: &'a mut (impl BufMut + Send)) -> Self {
        Self { buf }
    }
    pub fn serialize<T: PacketCodec>(&mut self, value: &T) -> Result<(), PacketError> {
        return value.serialize(self);
    }
}
