use qexed_doc_macros::Doc;
use serde::{Deserialize, Serialize};

// autodoc <Name> 模板：crate 名去掉 qexed_ 前缀，结构体为 PascalCase + Config。
//   qexed_mojang_data -> qexed.crates.mojang_data.config.MojangDataConfig
//   qexed_a           -> qexed.crates.a.config.AConfig
//   qexed_log         -> qexed.crates.log.config.LogConfig
/// ```autodoc
/// <Name>qexed.crates.tcp_connect.config.TcpConnectConfig</Name>
/// <Attr name="writable" />
/// ```
#[qexed_config_macros::app_config("/", "tcp_connect")]
#[derive(Debug, Default, Serialize, Deserialize, Doc)]
pub struct TcpConnectConfig {}

qexed_doc::register_doc_config!(TcpConnectConfig, 20);

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_config::Config;

    #[test]
    fn registered_in_doc_export() {
        let items = qexed_doc::export_items().expect("export_items should succeed");
        let item = items
            .iter()
            .find(|it| it.path == TcpConnectConfig::PATH && it.name == "tcp_connect")
            .expect("TcpConnectConfig must be registered for doc export");
        assert_eq!(item.path, TcpConnectConfig::PATH);
        assert_eq!(item.name, "tcp_connect");
    }
}
