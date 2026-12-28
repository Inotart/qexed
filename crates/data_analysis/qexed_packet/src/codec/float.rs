use crate::{PacketCodec, error::PacketError};

impl PacketCodec for f32 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_f32(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(4)?;
        let _: () = *self = r.buf.get_f32();
        Ok(())
    }
}

impl PacketCodec for f64 {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        w.buf.put_f64(*self);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        r.ensure_remaining(8)?;
        let _: () = *self = r.buf.get_f64();
        Ok(())
    }
}
