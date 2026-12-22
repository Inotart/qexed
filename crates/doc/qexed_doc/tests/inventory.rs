//! 验证 `inventory` 自注册、`registrations()` 收集与 `export_items()` 稳定排序。

use qexed_config::Config;
use qexed_doc::{
    DocExport, DocSchema, DocSchemaOf, ExportItem, export_items, register_doc_config, registrations,
};

// ---- 测试配置类型：手写 Config + DocSchemaOf + Default ----

macro_rules! test_config {
    ($ty:ident, $path:expr, $name:expr) => {
        #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq)]
        struct $ty {
            value: i32,
        }

        impl Config for $ty {
            const PATH: &'static str = $path;
            const NAME: &'static str = $name;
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

test_config!(Late, "/zulu", "zulu");
test_config!(Middle, "/mike", "mike");
test_config!(First, "/bravo", "bravo");
test_config!(TieA, "/alpha", "alpha");
test_config!(TieB, "/alpha", "beta");

// 故意乱序书写注册点，验证收集后按 (order, path, name) 排序。
register_doc_config!(Late, 20);
register_doc_config!(Middle, 10);
register_doc_config!(First, 0);
register_doc_config!(TieA, 0);
register_doc_config!(TieB, 0);

const TEST_PATHS: &[&str] = &["/zulu", "/mike", "/bravo", "/alpha"];

fn test_registrations() -> Vec<&'static DocExport> {
    registrations()
        .filter(|reg| TEST_PATHS.contains(&reg.path))
        .collect()
}

fn test_items() -> Vec<ExportItem> {
    export_items()
        .expect("export_items 不应失败")
        .into_iter()
        .filter(|item| TEST_PATHS.contains(&item.path))
        .collect()
}

#[test]
fn registrations_collect_all_test_configs() {
    let regs = test_registrations();
    assert_eq!(regs.len(), 5, "应收集到全部 5 个测试注册项");
    for reg in &regs {
        assert!(TEST_PATHS.contains(&reg.path));
        assert!(reg.order == 0 || reg.order == 10 || reg.order == 20);
    }
}

#[test]
fn export_items_sorted_by_order_then_path_then_name() {
    let items = test_items();
    let keys: Vec<(i32, &str, &str)> = test_registrations()
        .into_iter()
        .map(|reg| (reg.order, reg.path, reg.name))
        .collect();
    let mut expected = keys.clone();
    expected.sort();
    assert_eq!(expected, vec![
        (0, "/alpha", "alpha"),
        (0, "/alpha", "beta"),
        (0, "/bravo", "bravo"),
        (10, "/mike", "mike"),
        (20, "/zulu", "zulu"),
    ]);

    let items_by_key: Vec<(&str, &str)> = items.iter().map(|item| (item.path, item.name)).collect();
    let expected_by_key: Vec<(&str, &str)> = expected
        .iter()
        .map(|(_, path, name)| (*path, *name))
        .collect();
    assert_eq!(items_by_key, expected_by_key);
}

#[test]
fn export_items_match_of_for_each_type() {
    let items = test_items();

    let cases: Vec<(&str, &str, ExportItem)> = vec![
        ("/alpha", "alpha", ExportItem::of::<TieA>().unwrap()),
        ("/alpha", "beta", ExportItem::of::<TieB>().unwrap()),
        ("/bravo", "bravo", ExportItem::of::<First>().unwrap()),
        ("/mike", "mike", ExportItem::of::<Middle>().unwrap()),
        ("/zulu", "zulu", ExportItem::of::<Late>().unwrap()),
    ];

    for (path, name, expected) in cases {
        let item = items
            .iter()
            .find(|item| item.path == path && item.name == name)
            .unwrap_or_else(|| panic!("缺少导出项 {path}/{name}"));
        assert_eq!(item.path, expected.path);
        assert_eq!(item.name, expected.name);
        assert_eq!(item.schema, expected.schema);
        assert_eq!(item.data, expected.data);
    }
}

#[test]
fn registrations_and_export_items_are_consistent() {
    let mut regs = test_registrations();
    // registrations() 顺序不稳定，需按与 export_items() 相同的键排序后再比对。
    regs.sort_by(|a, b| {
        a.order
            .cmp(&b.order)
            .then_with(|| a.path.cmp(b.path))
            .then_with(|| a.name.cmp(b.name))
    });
    let items = test_items();
    assert_eq!(regs.len(), items.len());

    for (reg, item) in regs.iter().zip(items.iter()) {
        assert_eq!(reg.path, item.path);
        assert_eq!(reg.name, item.name);
        assert_eq!((reg.schema)(), item.schema);
        assert_eq!((reg.data)().unwrap(), item.data);
    }
}
