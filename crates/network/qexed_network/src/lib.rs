mod bind;
pub mod config;
pub mod error;
mod packet_read;
mod packet_write;

use qexed_packet::net_types::VarInt;

pub use bind::bind;
pub use packet_read::PacketStream;
pub use packet_write::{PacketSend, PacketSink};
pub struct Animate {
    pub entity_id: VarInt,
    pub action_id: u8,
}
