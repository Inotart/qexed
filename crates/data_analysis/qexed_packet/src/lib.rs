pub mod error;
use bytes::{Buf, BytesMut};

use crate::error::PacketError;

pub mod codec;
pub mod net_types;

pub trait Packet: std::fmt::Debug + Send + Sync + Clone + Default {
    const ID: i32;
    fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError>;
    fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError>;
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
    pub fn deserialize<T: PacketCodec>(&mut self) -> Result<T, PacketError> {
        let mut t: T = Default::default();
        t.deserialize(self)?;
        Ok(t)
    }
}
pub struct PacketWriter<'a> {
    pub buf: &'a mut BytesMut,
}

impl<'a> PacketWriter<'a> {
    pub fn new(buf: &'a mut BytesMut) -> Self {
        Self { buf }
    }
    pub fn serialize<T: PacketCodec>(&mut self, value: &T) -> Result<(), PacketError> {
        return value.serialize(self);
    }
}

// mod demo {
//     use crate::PacketCodec;
//     use crate::PacketError;
//     use crate::PacketReader;
//     use crate::PacketWriter;
//     pub trait Packet: PacketCodec + std::fmt::Debug + Send + Sync + Clone + Default {
//         const ID: i32;
//     }
//     pub trait PacketVersion: std::fmt::Debug + Send + Sync + Clone + Default {
//         fn version(version: i32) -> i32;
//     }
//     #[derive(Debug, Default, PartialEq, Clone)]
//     pub struct Ping {
//         pub time: i64,
//     }
//     impl Packet for Ping {
//         const ID: i32 = 0x01;
//     }
//     impl PacketCodec for Ping {
//         fn serialize(&self, w: &mut PacketWriter) -> Result<(), PacketError> {
//             self.time.serialize(w)?;
//             Ok(())
//         }

//         fn deserialize(&mut self, r: &mut PacketReader) -> Result<(), PacketError> {
//             self.time.deserialize(r)?;
//             Ok(())
//         }
//     }

//     #[packet(version(base = 0x01, v26_3 = 0x01, v26_4_1 = 0x02))]
//     pub struct Ping {
//         pub time: i64,

//         #[packet(version(start = 0,[114,115]=false,[250]=false,[26.1]=false,end = 21434))]
//         pub test: i32,

//         #[packet(version(start = 21435,end = -1))]
//         pub test: i32,

//         #[packet(version(start = 114,end = 115))]
//         pub test: i64,

//         #[packet(version(start = 1.21.3,end = 1.21.4))]
//         pub test: i64,        
//     }
// }
