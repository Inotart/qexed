//! 真实 `ProtocolStep` 实现集合。

mod legacy_mappings;
mod legacy_play;
mod protocol_340;
mod protocol_772;
mod protocol_legacy;
mod protocol_legacy_play;
mod wire;

pub use protocol_340::{CLIENTBOUND_PROJECTORS, ProtocolStep340, SERVERBOUND_UPGRADERS};
pub use protocol_legacy_play::{
    CLIENTBOUND_PROJECTORS as LEGACY_PLAY_CLIENTBOUND_PROJECTORS,
    G1_G2_SERVERBOUND_UPGRADERS, LEGACY_PLAY_PROTOCOLS, ProtocolStepLegacyPlay,
    SERVERBOUND_UPGRADERS as LEGACY_PLAY_SERVERBOUND_UPGRADERS,
};

pub use protocol_772::{
    DROP_CONFIGURATION_CLIENTBOUND, DROP_PLAY_CLIENTBOUND, DROP_PLAY_SERVERBOUND,
    ProtocolStep772To773,
};
pub use protocol_legacy::{
    LEGACY_PROTOCOLS, ProtocolStepLegacy, pack_version_for_protocol, registries_doc, tags_doc,
};
