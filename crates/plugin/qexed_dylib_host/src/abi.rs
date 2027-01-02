//! `qexed_dylib_host::abi`：**直接复用既有 MIT T1 `qexed_native_abi` v1**，不定义第二套 C ABI。
//!
//! 本模块仅做类型/符号常量再导出与扩展点常量定义，任何符合
//! `qexed_native_abi` v1 的 `cdylib`（包括现有 [`qexed_native_example`] 与
//! `QEXED_PLAY_EVENT_SERVICE` 桥接 DLL）均可被 [`crate::DylibPlugin`] 直接加载。
//!
//! - 符号集、函数签名、`NativeHostApi` 布局与两段式输出约定 **完全一致**；
//! - 新增能力全部通过 **ABI v1 已有通道** 透传，不改动 `NativeHostApi` 结构体：
//!   * 宿主扩展服务（经 `NativeHostApi.call_service` 的 `service`/`method` 路由）：
//!     - [`HOST_SERVICE_EVENTS`] / `"subscribe"`：声明订阅的冷事件名；
//!     - [`HOST_SERVICE_PLAYERS`] / `"online_players"`：两段式 JSON 在线玩家数组；
//!     - [`HOST_SERVICE_LOBBY`] / `"state"`：两段式 JSON 大厅状态；
//!     - [`HOST_SERVICE_MESSAGE`] / `"send_player_message"`：JSON
//!       `{"player":"<uuid或名>","message":"..."}`（player 为空表示广播）；
//!     - [`HOST_SERVICE_BOSSBAR`] / `"set_boss_bar"` / `"remove_boss_bar"`：JSON
//!       `{"id":"...","spec":{...}}` 或 `{"id":"..."}`；
//!     - [`HOST_SERVICE_STATUS`] / `"health"`：JSON 宿主状态健康检查；
//!   * 插件方法（经 `qexed_native_call` 的 `method` 路由）：
//!     - [`METHOD_DISPATCH`]（`"dispatch"`）：`EventBatch` JSON 入 / `ActionBatch` JSON 出，
//!       与 `qexed_play_world::external_bridge` 完全同构；
//!     - [`METHOD_HEALTH`]（`"health"`）：可选健康检查，返回 JSON 状态。
//!
//! [`qexed_native_example`]: https://github.com/qexed/qexed/tree/main/crates/plugin/qexed_native_example

pub use qexed_native_abi::{
    ALIVE_FALSE, ALIVE_TRUE, LOG_LEVEL_DEBUG, LOG_LEVEL_ERROR, LOG_LEVEL_INFO, LOG_LEVEL_TRACE,
    LOG_LEVEL_WARN, NATIVE_ABI_VERSION, NATIVE_BUFFER_TOO_SMALL, NATIVE_ERR, NATIVE_OK,
    NativeAbiVersionFn, NativeCallFn, NativeCommandCallbackFn, NativeCreateFn, NativeDescribeFn,
    NativeDestroyFn, NativeEntityState, NativeEntityTickBatchFn, NativeGenerateChunkFn,
    NativeHostApi, NativeHostCallServiceFn, NativeHostConfigReadFn, NativeHostConfigWriteFn,
    NativeHostLogFn, NativeHostRegisterCommandFn, NativeHostRegisterTickFn, NativeLifecycleFn,
    NativePluginInfo, NativeTickCallbackFn, NativeTickFn, SYM_ABI_VERSION, SYM_CALL, SYM_CREATE,
    SYM_DESCRIBE, SYM_DESTROY, SYM_DISABLE, SYM_ENABLE, SYM_ENTITY_TICK_BATCH, SYM_GENERATE_CHUNK,
    SYM_REGISTER, SYM_TICK, SYM_UNLOAD, as_c_char_ptr, call_output_two_phase, describe_strings,
    slice_from_raw, str_from_raw, write_output,
};

/// 兼容别名：`DYLIB_ABI_VERSION` == [`NATIVE_ABI_VERSION`]。
pub const DYLIB_ABI_VERSION: u32 = NATIVE_ABI_VERSION;
/// 兼容别名：`DylibHostApi` == [`NativeHostApi`]。
pub type DylibHostApi = NativeHostApi;
/// 兼容别名：`DylibPluginInfo` == [`NativePluginInfo`]。
pub type DylibPluginInfo = NativePluginInfo;
/// 兼容别名：`DylibEntityState` == [`NativeEntityState`]。
pub type DylibEntityState = NativeEntityState;

/// 宿主扩展服务：事件订阅声明（经 `NativeHostApi.call_service`）。
pub const HOST_SERVICE_EVENTS: &str = "qexed.host.events";
/// 宿主扩展服务：在线玩家 JSON 数组。
pub const HOST_SERVICE_PLAYERS: &str = "qexed.host.players";
/// 宿主扩展服务：大厅状态 JSON 对象。
pub const HOST_SERVICE_LOBBY: &str = "qexed.host.lobby";
/// 宿主扩展服务：玩家消息。
pub const HOST_SERVICE_MESSAGE: &str = "qexed.host.message";
/// 宿主扩展服务：BossBar。
pub const HOST_SERVICE_BOSSBAR: &str = "qexed.host.bossbar";
/// 宿主扩展服务：宿主健康状态。
pub const HOST_SERVICE_STATUS: &str = "qexed.host.status";

/// `qexed_native_call` 方法：`EventBatch` JSON → `ActionBatch` JSON。
pub const METHOD_DISPATCH: &str = "dispatch";
/// `qexed_native_call` 可选方法：插件健康检查。
pub const METHOD_HEALTH: &str = "health";
/// 别名：与 `qexed_plugin_api::DISPATCH_METHOD` 一致。
pub const DISPATCH_METHOD: &str = METHOD_DISPATCH;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reexports_are_identical_to_native_abi_v1() {
        assert_eq!(DYLIB_ABI_VERSION, 1);
        assert_eq!(SYM_CREATE, "qexed_native_create");
        assert_eq!(SYM_DESTROY, "qexed_native_destroy");
        assert_eq!(SYM_REGISTER, "qexed_native_register");
        assert_eq!(SYM_UNLOAD, "qexed_native_unload");
        assert_eq!(SYM_TICK, "qexed_native_tick");
        assert_eq!(SYM_CALL, "qexed_native_call");
        let api = NativeHostApi::new(std::ptr::null_mut());
        assert_eq!(api.abi_version, NATIVE_ABI_VERSION);
        assert_eq!(
            usize::try_from(api.struct_size).unwrap(),
            std::mem::size_of::<NativeHostApi>()
        );
    }

    #[test]
    fn native_two_phase_output_round_trip() {
        let payload = b"qexed";
        let result = unsafe {
            call_output_two_phase(|out, cap| write_output(payload, out, cap))
        };
        assert_eq!(result.unwrap(), payload);
        assert_eq!(unsafe { str_from_raw(std::ptr::null(), 0) }, Some(""));
        assert_eq!(unsafe { str_from_raw(b"abc".as_ptr(), 3) }, Some("abc"));
        assert_eq!(unsafe { str_from_raw([0xff].as_ptr(), 1) }, None);
    }
}
