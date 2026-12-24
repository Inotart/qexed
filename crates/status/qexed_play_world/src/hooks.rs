//! 将 [`PlayWorld`] 接入 [`PlayHooks`]（向后兼容的即时回复钩子）。

use bytes::BytesMut;
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;

use crate::world::{PlayWorld, ReplyFrames};

/// 779 原生 Play 世界钩子；仅对协议 779 生效，旧协议保持原基线零回归。
#[derive(Clone)]
pub struct PlayWorldHooks {
    world: std::sync::Arc<PlayWorld>,
}

impl PlayWorldHooks {
    pub fn new(world: std::sync::Arc<PlayWorld>) -> Self {
        Self { world }
    }

    pub fn world(&self) -> &std::sync::Arc<PlayWorld> {
        &self.world
    }
}

impl PlayHooks for PlayWorldHooks {
    fn on_play_enter(
        &self,
        protocol: i32,
        _profile: &GameProfile,
        baseline: &mut Vec<(&'static str, Vec<u8>)>,
    ) {
        if protocol == 779 {
            baseline.extend(self.world.spawn_frames());
        }
    }

    fn on_serverbound_reply(
        &self,
        protocol: i32,
        _profile: &GameProfile,
        frame: &mut BytesMut,
    ) -> ReplyFrames {
        if protocol == 779 {
            self.world.handle_inbound(frame)
        } else {
            Vec::new()
        }
    }
}
