use crate::{
    PacketCodec,
    error::PacketError,
    net_types::{VarInt, VarLong},
};

impl PacketCodec for VarInt {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        let mut val = self.0 as u32;
        loop {
            let mut temp = (val & 0x7F) as u8;
            val >>= 7;
            if val != 0 {
                temp |= 0x80;
            }
            temp.serialize(w)?;
            if val == 0 {
                return Ok(());
            }
        }
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        let mut value = 0_i32;
        for position in 0..5 {
            if !r.buf.has_remaining() {
                return Err(PacketError::IncompletePacket);
            }
            let byte = r.buf.get_u8();
            let payload = byte & 0x7F;
            // 第 5 字节仅有低 4 位属于 i32，高位非零即溢出。
            if position == 4 && payload > 0x0F {
                return Err(PacketError::InvalidVarInt);
            }
            value |= (payload as i32) << (7 * position);
            if (byte & 0x80) == 0 {
                self.0 = value;
                return Ok(());
            }
        }
        Err(PacketError::InvalidVarInt)
    }
}

impl PacketCodec for VarLong {
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        let mut val = self.0 as u64;
        loop {
            let mut temp = (val & 0x7F) as u8;
            val >>= 7;
            if val != 0 {
                temp |= 0x80;
            }
            temp.serialize(w)?;
            if val == 0 {
                return Ok(());
            }
        }
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        let mut value = 0_i64;
        for position in 0..10 {
            if !r.buf.has_remaining() {
                return Err(PacketError::IncompletePacket);
            }
            let byte = r.buf.get_u8();
            value |= ((byte & 0x7F) as i64) << (7 * position);
            if (byte & 0x80) == 0 {
                self.0 = value;
                return Ok(());
            }
        }

        Err(PacketError::InvalidVarLong)
    }
}
