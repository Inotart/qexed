
use crate::{PacketCodec, PacketReader, PacketWriter, error::PacketError, net_types::RestBuffer};

impl PacketCodec for RestBuffer {
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
        w.buf.put_slice(&self.0);
        Ok(())
    }

    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
        let len = r.buf.remaining();
        let bytes = r.buf.copy_to_bytes(len);
        let _: () = *self = RestBuffer(bytes.to_vec());
        Ok(())
    }
}
