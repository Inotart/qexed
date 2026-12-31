use crate::{PacketCodec, error::PacketError, net_types::VarInt};

impl<T> PacketCodec for Vec<T>
where
    T: PacketCodec,
{
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        if self.len() > i32::MAX as usize {
            return Err(PacketError::LengthExceedsVarIntMax {
                name: "vec",
                len: self.len(),
            });
        }

        VarInt(self.len() as i32).serialize(w)?;
        for prop in self {
            prop.serialize(w)?;
        }
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        let mut len = VarInt::default();
        len.deserialize(r)?;
        if len.0 < 0 {
            return Err(PacketError::NegativeLength {
                name: "vec",
                value: len.0,
            });
        }

        self.clear();
        // 每个成功解析的元素至少消耗 1 字节，按剩余字节封顶预分配，
        // 防止 VarInt(0x7FFFFFFF) 长度前缀触发无界 reserve（OOM abort）。
        self.reserve((len.0 as usize).min(r.buf.remaining()));
        for _ in 0..len.0 {
            let mut value = T::default();
            value.deserialize(r)?;
            self.push(value);
        }
        Ok(())
    }
}

impl<const N: usize> PacketCodec for [u8; N]
where
    [u8; N]: Default,
{
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        for value in self {
            value.serialize(w)?
        }
        Ok(())
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        for value in self {
            value.deserialize(r)?;
        }
        Ok(())
    }
}

impl<T> PacketCodec for Box<T>
where
    T: PacketCodec + Default,
{
    fn serialize(&self, w: &mut crate::PacketWriter) -> Result<(), PacketError> {
        self.as_ref().serialize(w)
    }

    fn deserialize(&mut self, r: &mut crate::PacketReader) -> Result<(), PacketError> {
        let mut value = T::default();
        value.deserialize(r)?;
        **self = value;
        Ok(())
    }
}

#[cfg(test)]
mod fuzz_regression_tests {
    use super::*;
    use crate::{PacketReader, net_types::VarInt};

    /// 回归：`Vec<T>::deserialize` 曾对 `VarInt(0x7FFFFFFF)` 长度前缀直接
    /// `reserve(0x7FFFFFFF)`（× `size_of::<T>`），仅数字节输入即可触发分配失败
    /// abort；现按剩余字节封顶并优雅报错。
    #[test]
    fn oversized_vec_length_fails_gracefully() {
        // VarInt(0x7FFFFFFF) = 0xFF 0xFF 0xFF 0xFF 0x07
        let data: [u8; 5] = [0xFF, 0xFF, 0xFF, 0xFF, 0x07];
        let mut rest = &data[..];
        let mut reader = PacketReader::new(&mut rest);
        let mut values: Vec<VarInt> = Vec::new();
        let err = values.deserialize(&mut reader).unwrap_err();
        assert!(matches!(err, crate::error::PacketError::IncompletePacket));
    }
}
