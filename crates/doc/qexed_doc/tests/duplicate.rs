//! 验证 `export_items()` 对重复 `(path, name)` 路由的冲突检测。
//!
//! 独立文件：inventory 按测试二进制收集，避免污染 `tests/inventory.rs`。

use qexed_config::Config;
use qexed_doc::{DocSchema, DocSchemaOf, ExportError, export_items, register_doc_config};

macro_rules! test_config {
    ($ty:ident) => {
        #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq)]
        struct $ty {
            value: i32,
        }

        impl Config for $ty {
            const PATH: &'static str = "/duplicate";
            const NAME: &'static str = "same";
        }

        impl DocSchemaOf for $ty {
            fn schema() -> DocSchema {
                DocSchema {
                    name: stringify!($ty).to_string(),
                    key: format!("test.{}", stringify!($ty)),
                    secrets: Vec::new(),
                    secret_placeholder: String::new(),
                    values: Default::default(),
                    fields: Vec::new(),
                    document: None,
                }
            }
        }
    };
}

// 两个类型共用同一 PATH/NAME，模拟重复路由。
test_config!(DupA);
test_config!(DupB);

register_doc_config!(DupA, 1);
register_doc_config!(DupB, 2);

#[test]
fn duplicate_route_is_rejected() {
    match export_items() {
        Err(ExportError::DuplicateRoute { path, name }) => {
            assert_eq!(path, "/duplicate");
            assert_eq!(name, "same");
        }
        Ok(items) => panic!("期望重复路由被拒绝，却得到 {} 个导出项", items.len()),
        Err(other) => panic!("期望 DuplicateRoute，却得到 {other:?}"),
    }
}
