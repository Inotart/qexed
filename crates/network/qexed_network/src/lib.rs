mod bind;
pub mod config;
pub mod error;
pub mod hook;
mod packet_read;
mod packet_write;
pub mod protocol;
pub mod raw_packet_hook;
pub mod state;
pub mod translator;

use qexed_packet::net_types::VarInt;

pub use bind::bind;
pub use packet_read::{PacketStream, split_packet_id, varint_len, write_varint};
pub use packet_write::{PacketSend, PacketSink};
pub use protocol::{
    DEFAULT_GAME_VERSION, DEFAULT_PROTOCOL_VERSION, PROXY_PROTOCOL_VERSION, ProtocolVersion,
    ProtocolVersionError,
};
pub use qexed_packet_id_table::{Direction, Stage};
pub use state::ConnectionState;
pub use hook::PacketHook;
pub use raw_packet_hook::{
    CAbiRawPacketHook, MAX_RAW_HOOK_GROW, RAW_HOOK_ABI_DROP, RAW_HOOK_ABI_NEED_GROW,
    RAW_HOOK_ABI_OK, RawHookError, RawHookOutcome, RawPacketCAbiFn, RawPacketHook,
};
pub use translator::PacketTranslator;
pub struct Animate {
    pub entity_id: VarInt,
    pub action_id: u8,
}
