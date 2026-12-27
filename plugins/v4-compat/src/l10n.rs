//! v4 插件本地化宿主函数兼容层。
//! 优先复用 r1 `qexed_language` 内嵌翻译表；未命中时返回 None，由插件自行回退。

pub fn localize(key: &str, _language: &str) -> Option<String> {
    let value = qexed_language::t(key);
    if value == key {
        None
    } else {
        Some(value)
    }
}

pub fn localize_entity(_key: &str, _language: &str) -> Option<String> {
    None
}

pub fn localize_enchantment(_key: &str, _language: &str) -> Option<String> {
    None
}
