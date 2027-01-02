//! Configuration 阶段插件钩子。
//!
//! 默认 [`NoopConfigurationHooks`] 零行为变化；插件可在 779 权威语义上：
//! - 改写服务器品牌（[`ConfigurationHooks::server_brand`]）；
//! - 改写/观测任意出站 Configuration 帧载荷（[`ConfigurationHooks::on_outbound_frame`]，
//!   例如向 `registry_data` 追加自定义注册表条目、向 `update_tags` 追加标签）；
//! - 观测客户端入站 Configuration 帧（[`ConfigurationHooks::on_inbound_frame`]）；
//! - 订阅客户端语言（[`ConfigurationHooks::on_client_information`]）并提供连接级
//!   语言表（[`ConfigurationHooks::client_locales`]）。
//!
//! 帧名与载荷均使用 779 基准语义；764..=778 的版本转译仍由 `qexed_translate` 完成，
//! 因此 hook 无需关心目标协议差异。

/// Configuration 阶段钩子；默认实现全部为空操作。
pub trait ConfigurationHooks: Send + Sync {
    /// 服务器品牌（`minecraft:custom_payload` 的 `minecraft:brand` 值）。
    ///
    /// 返回 [`Cow`] 以便多插件聚合层返回合成后的品牌字符串；
    /// 默认 `"qexed"`（零行为变化）。
    fn server_brand(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed("qexed")
    }

    /// 发送任一 Configuration 帧前调用；`name` 为 779 包名，`payload` 为 779 权威载荷。
    fn on_outbound_frame(&self, _name: &str, _payload: &mut Vec<u8>) {}

    /// 收到客户端 Configuration 帧时调用；`name` 为 779 包名，`payload` 为 779 权威载荷。
    fn on_inbound_frame(&self, _name: &str, _payload: &[u8]) {}

    /// 解析到 779 `minecraft:serverbound_client_information` 的 `locale` 后调用。
    ///
    /// `locale` 已经过安全归一化（空/非法回退为 [`crate::DEFAULT_CLIENT_LOCALE`]）；
    /// 截断或字段非法的旁路帧不会触发本回调。默认空实现，不影响既有钩子行为。
    fn on_client_information(&self, _locale: &str) {}

    /// 可选的客户端语言记录表；核心解析到 `client_information` 时会写入此表。
    ///
    /// 返回 `None` 时写入 [`crate::client_locales()`] 进程级默认表；
    /// 插件可通过返回自有表实现隔离的按连接/玩家语言查询与订阅。
    fn client_locales(&self) -> Option<&crate::ClientLocaleRegistry> {
        None
    }
}

/// 空操作钩子（[`crate::handle_configuration`] 默认使用）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopConfigurationHooks;

impl ConfigurationHooks for NoopConfigurationHooks {}
