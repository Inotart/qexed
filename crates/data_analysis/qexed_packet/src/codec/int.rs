// Int 类型的 解析

use crate::{PacketCodec, error::PacketError};

impl PacketCodec for u8 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_u8(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(1)?;
        Ok(*self = r.buf.get_u8())
    }
}

impl PacketCodec for u16 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_u16(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(2)?;
        Ok(*self = r.buf.get_u16())
    }
}

impl PacketCodec for u32 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_u32(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(4)?;
        Ok(*self = r.buf.get_u32())
    }
}

impl PacketCodec for u64 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_u64(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(8)?;
        Ok(*self = r.buf.get_u64())
    }
}

impl PacketCodec for i8 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_i8(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(1)?;
        Ok(*self = r.buf.get_i8())
    }
}

impl PacketCodec for i16 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_i16(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(2)?;
        Ok(*self = r.buf.get_i16())
    }
}

impl PacketCodec for i32 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_i32(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(4)?;
        Ok(*self = r.buf.get_i32())
    }
}

impl PacketCodec for i64 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        Ok(w.buf.put_i64(*self))
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(8)?;
        Ok(*self = r.buf.get_i64())
    }
}
