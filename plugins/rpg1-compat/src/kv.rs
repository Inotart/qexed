//! `qexed_plugin_api` 在根导出中未 re-export `bridge::KvValue`，
//! 这里按 `bridge.rs` 的 JSON 形状构造等价的 `KvValue` 值（由目标字段类型推断）。

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[must_use]
pub fn kv_int(value: i64) -> Value {
    json!({"Int": value})
}

#[must_use]
pub fn kv_str(value: impl AsRef<str>) -> Value {
    json!({"String": value.as_ref()})
}

/// 反序列化为 `SetEntityMeta`/`SetPlayerMeta` 的 `value` 字段类型（`Option<KvValue>`）。
pub fn kv_opt<T: DeserializeOwned>(value: Value) -> Option<T> {
    serde_json::from_value(value).ok()
}
