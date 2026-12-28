use crate::{PacketCodec, error::PacketError, net_types::Position};

impl PacketCodec for Position {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        self.packed().serialize(w)
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        let mut val: i64 = 0;
        val.deserialize(r)?;
        *self = Self::unpack(val);
        Ok(())
    }
}
