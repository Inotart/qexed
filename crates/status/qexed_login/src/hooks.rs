//! Login 阶段插件钩子。
//!
//! 默认 [`NoopLoginHooks`] 零行为变化；插件可：
//! - 在流程开始前拒绝登录（[`LoginHooks::on_login_begin`]）；
//! - 改写 `hello` 中的用户名（[`LoginHooks::on_username`]，影响后续档案解析）；
//! - 改写解析出的游戏档案（[`LoginHooks::on_profile`]，在 `login_finished` 之前）；
//! - 档案确定后准入校验并拒绝登录（[`LoginHooks::on_profile_ready`]，返回 `Err(reason)`
//!   时外层发送 `login_disconnect`）；
//! - 观测 Velocity 登录期转发的真实远端地址（[`LoginHooks::on_forwarded_address`]，
//!   仅在启用 Velocity modern forwarding 且验签成功时调用）；
//! - 观测登录成功/失败（[`LoginHooks::on_login_success`] / [`LoginHooks::on_login_error`]）。

use qexed_packet::net_types::GameProfile;

use crate::{LoginError, LoginOutcome};

/// Login 阶段钩子；默认实现全部为空操作。
pub trait LoginHooks: Send + Sync {
    /// 协议校验通过、进入登录流程前调用；返回 `Err(reason)` 可拒绝登录。
    fn on_login_begin(&self, _protocol: i32) -> Result<(), String> {
        Ok(())
    }

    /// 读取 `minecraft:hello` 解出用户名后调用；可改写用户名。
    fn on_username(&self, _protocol: i32, _username: &mut String) {}

    /// 解析出游戏档案（离线/正版）后、发送 `login_finished` 前调用；可改写档案。
    fn on_profile(&self, _protocol: i32, _profile: &mut GameProfile) {}

    /// 档案最终确定后、发送 `login_finished` 前调用；返回 `Err(reason)` 可拒绝登录
    /// （外层尽力发送 `minecraft:login_disconnect` 并回调 [`Self::on_login_error`]）。
    fn on_profile_ready(&self, _protocol: i32, _profile: &GameProfile) -> Result<(), String> {
        Ok(())
    }

    /// 启用 Velocity modern forwarding 且 `custom_query_answer` 验签通过后调用，
    /// 传递代理转发的玩家真实远端地址（`"host:port"` 或纯 host）。
    ///
    /// 在最终游戏档案确定之后、`login_finished` 之前调用；未启用 Velocity 转发时
    /// 不会调用。默认空操作，既有实现零行为变化。
    fn on_forwarded_address(&self, _protocol: i32, _profile: &GameProfile, _address: &str) {}

    /// 登录流程正常结束（返回 [`LoginOutcome`]）时调用。
    fn on_login_success(&self, _protocol: i32, _outcome: &LoginOutcome) {}

    /// 登录失败（已尽力发送 `login_disconnect`）时调用。
    fn on_login_error(&self, _protocol: i32, _error: &LoginError) {}
}

/// 空操作钩子（[`crate::handle_login`] 默认使用）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopLoginHooks;

impl LoginHooks for NoopLoginHooks {}
