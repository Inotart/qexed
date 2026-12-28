// Int 类型的 解析

use crate::{PacketCodec, error::PacketError};

impl PacketCodec for u8 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_u8(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(1)?;
        let _: () = *self = r.buf.get_u8();
        Ok(())
    }
}

impl PacketCodec for u16 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_u16(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(2)?;
        let _: () = *self = r.buf.get_u16();
        Ok(())
    }
}

impl PacketCodec for u32 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_u32(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(4)?;
        let _: () = *self = r.buf.get_u32();
        Ok(())
    }
}

impl PacketCodec for u64 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_u64(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(8)?;
        let _: () = *self = r.buf.get_u64();
        Ok(())
    }
}

impl PacketCodec for i8 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_i8(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(1)?;
        let _: () = *self = r.buf.get_i8();
        Ok(())
    }
}

impl PacketCodec for i16 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_i16(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(2)?;
        let _: () = *self = r.buf.get_i16();
        Ok(())
    }
}

impl PacketCodec for i32 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_i32(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(4)?;
        let _: () = *self = r.buf.get_i32();
        Ok(())
    }
}

impl PacketCodec for i64 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_i64(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(8)?;
        let _: () = *self = r.buf.get_i64();
        Ok(())
    }
}
