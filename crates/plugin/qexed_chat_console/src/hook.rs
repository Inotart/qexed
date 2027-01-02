//! 只读观测钩子：默认兜底 chat hook 与 Play 出站系统聊天帧观测器。
//!
//! 两个钩子都不任何阻断游戏内广播、不产生额外出站帧：
//! - chat hook 恒返回 [`ChatOutcome::Continue`]；
//! - `PlayHooks::on_clientbound` 恒返回 `true`。

use std::sync::Arc;

use qexed_play::PlayHooks;
use qexed_play_world::chat::{ChatContext, ChatHook, ChatOutcome};
use qexed_play_world::codec::PACKET_SYSTEM_CHAT;

use crate::mirror::ConsoleMirror;

/// 构造默认兜底 chat hook：把 `<name> text` 镜像到控制台后继续原 hook 链。
#[must_use]
pub fn default_console_chat_hook(mirror: Arc<ConsoleMirror>) -> ChatHook {
    Arc::new(move |ctx: &ChatContext<'_>| {
        let text = ctx.message.trim();
        if !text.is_empty() {
            mirror.emit(&format!("<{}> {text}", ctx.name));
        }
        ChatOutcome::Continue
    })
}

/// Play 出站帧只读观测器：捕获 `PACKET_SYSTEM_CHAT`（聊天、Fame、广播、`/say` 等）并镜像到控制台。
pub struct ConsolePlayHooks {
    mirror: Arc<ConsoleMirror>,
}

impl ConsolePlayHooks {
    /// 使用共享镜像构造观测器。
    #[must_use]
    pub fn new(mirror: Arc<ConsoleMirror>) -> Self {
        Self { mirror }
    }
}

impl PlayHooks for ConsolePlayHooks {
    fn on_clientbound(&self, _protocol: i32, name: &str, payload: &mut Vec<u8>) -> bool {
        if name == PACKET_SYSTEM_CHAT
            && let Some((text, _overlay)) = decode_system_chat(payload)
        {
            self.mirror.emit(&text);
        }
        true
    }
}

/// 解码 26.4.1 `ClientboundSystemChatPacket`：匿名 NBT `TAG_String` + overlay bool。
///
/// `system_chat_payload` 的线格式为 `[0x08]` + `u16 BE` 长度 + UTF-8 文本 + `u8` overlay；
/// 畸形载荷安全返回 `None`，不影响任何游戏内帧。
#[must_use]
pub fn decode_system_chat(payload: &[u8]) -> Option<(String, bool)> {
    if payload.first() != Some(&0x08) {
        return None;
    }
    let len = u16::from_be_bytes([*payload.get(1)?, *payload.get(2)?]) as usize;
    let text = std::str::from_utf8(payload.get(3..3 + len)?).ok()?.to_string();
    let overlay = *payload.get(3 + len)? != 0;
    Some((text, overlay))
}
