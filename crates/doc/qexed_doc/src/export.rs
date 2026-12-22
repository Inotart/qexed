//! 基于 [`inventory`] 的配置文档自注册与导出。
//!
//! 旧版文档生成器用手工清单列出所有配置类型（每新增一个配置 crate 都要改
//! 清单），现在各配置 crate 用一行 `qexed_doc::register_doc_config!(MyConfig, order);`
//! 在编译期自注册，生成器只需调用 [`export_items`] 即可拿到按 `(order, path, name)`
//! 稳定排序的全部导出项。

use crate::DocSchema;

/// 一个已导出的配置文档项（旧版生成器中 `ExportItem` 的下沉版本）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExportItem {
    /// 相对配置根目录的路径，与 `<T as qexed_config::Config>::PATH` 一致。
    pub path: &'static str,
    /// 末段路由名（不含扩展名），与 `<T as qexed_config::Config>::NAME` 一致。
    pub name: &'static str,
    /// 由 `Doc` 派生宏生成的 schema。
    pub schema: DocSchema,
    /// 默认配置序列化出的 TOML 文本。
    pub data: String,
}

impl ExportItem {
    /// 从同时实现 `qexed_config::Config` 与 `DocSchemaOf` 的类型构造导出项。
    ///
    /// 语义与旧版生成器中的 `ExportItem::of::<T>()` 完全一致。
    pub fn of<T>() -> Result<Self, ::qexed_config::error::ConfigError>
    where
        T: ::qexed_config::Config + crate::DocSchemaOf,
    {
        Ok(Self {
            path: T::PATH,
            name: T::NAME,
            schema: T::schema(),
            data: T::to_toml_string(&T::default())?,
        })
    }
}

/// 一个静态注册项：保存构造 [`ExportItem`] 所需的元数据与函数指针。
///
/// 由 [`register_doc_config!`](crate::register_doc_config) 宏提交到
/// `inventory` 注册表，调用方通常不直接构造。
pub struct DocExport {
    /// 显式排序键；`inventory::iter` 顺序不稳定，靠它保持应用列表顺序稳定。
    pub order: i32,
    /// 与 `<T as qexed_config::Config>::PATH` 一致。
    pub path: &'static str,
    /// 与 `<T as qexed_config::Config>::NAME` 一致。
    pub name: &'static str,
    /// 取 schema 的函数指针（等价于 `<T as DocSchemaOf>::schema`）。
    pub schema: fn() -> DocSchema,
    /// 取默认配置 TOML 文本的函数指针。
    pub data: fn() -> Result<String, ::qexed_config::error::ConfigError>,
}

inventory::collect!(DocExport);

/// 注册一个配置类型，使其出现在 [`export_items`] 的结果中。
///
/// # 用法
///
/// ```ignore
/// // 默认 order = 0
/// qexed_doc::register_doc_config!(qexed_language::config::LanguageConfig);
/// // 显式顺序（数值越小越靠前）
/// qexed_doc::register_doc_config!(qexed_log::config::LogConfig, 10);
/// ```
///
/// 宏展开为 [`inventory::submit!`]，全部路径使用前导 `::` 或 `$crate::`
/// 保证 hygiene，调用方无需自己声明 `inventory` 依赖。
///
/// # 注意：配置 crate 必须被链接进最终二进制
///
/// [`inventory::submit!`] 只收集「已链接进最终二进制」的配置 crate 注册项。
/// 因此消费者（如文档生成器）必须把声明了 `register_doc_config!` 的对应配置 crate
/// 加入自己的依赖、使其真正被链接进最终二进制；否则这些注册项不会出现，
/// [`export_items`] 也就不会产生对应的导出项。仅把配置 crate 列在 workspace 中、
/// 但没有被目标二进制依赖，是不够的。
#[macro_export]
macro_rules! register_doc_config {
    ($ty:ty, $order:expr) => {
        $crate::inventory::submit! {
            $crate::DocExport {
                order: $order,
                path: <$ty as ::qexed_config::Config>::PATH,
                name: <$ty as ::qexed_config::Config>::NAME,
                schema: <$ty as $crate::DocSchemaOf>::schema,
                data: || <$ty as ::qexed_config::Config>::to_toml_string(
                    &<$ty as ::std::default::Default>::default(),
                ),
            }
        }
    };
    ($ty:ty) => {
        $crate::register_doc_config!($ty, 0);
    };
}

/// 遍历所有已链接进当前二进制的 [`DocExport`] 注册项。
///
/// 顺序不保证稳定；需要稳定顺序请用 [`export_items`]。
pub fn registrations() -> impl Iterator<Item = &'static DocExport> {
    inventory::iter::<DocExport>.into_iter()
}

/// [`export_items`] 的错误类型。
#[derive(Debug)]
pub enum ExportError {
    /// 构造某个导出项时（如默认配置序列化为 TOML）失败。
    Config(::qexed_config::error::ConfigError),
    /// 两个注册项配置了相同的 `(path, name)`，会产生重复路由。
    DuplicateRoute {
        /// 冲突的相对配置路径。
        path: &'static str,
        /// 冲突的末段路由名。
        name: &'static str,
    },
}

impl ::std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            ExportError::Config(err) => write!(f, "config error: {err}"),
            ExportError::DuplicateRoute { path, name } => {
                write!(f, "duplicate doc route: {path}/{name}")
            }
        }
    }
}

impl ::std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            ExportError::Config(err) => Some(err),
            ExportError::DuplicateRoute { .. } => None,
        }
    }
}

impl From<::qexed_config::error::ConfigError> for ExportError {
    fn from(err: ::qexed_config::error::ConfigError) -> Self {
        ExportError::Config(err)
    }
}

/// 按 `(order, path, name)` 稳定排序后构造全部导出项。
///
/// 取代旧版生成器中的手工 `export_items()` 清单：新增配置 crate 只需调用
/// `qexed_doc::register_doc_config!(MyConfig, order);`，生成器直接调用本函数。
///
/// # 注意：只收集已链接进最终二进制的配置 crate
///
/// 底层 [`inventory::submit!`] 仅收集「已链接进最终二进制」的配置 crate 注册项。
/// 消费者必须把声明了 `register_doc_config!` 的对应配置 crate 加入依赖、使其真正被链接，
/// 否则这些配置不会产生任何导出项。
///
/// # 错误
///
/// 排序后若存在相同 `(path, name)` 的相邻项（旧版生成器会拒绝的重复路由），
/// 返回 [`ExportError::DuplicateRoute`]；构造导出项失败时返回 [`ExportError::Config`]。
pub fn export_items() -> Result<Vec<ExportItem>, ExportError> {
    let mut regs: Vec<&'static DocExport> = registrations().collect();
    regs.sort_by(|a, b| {
        a.order
            .cmp(&b.order)
            .then_with(|| a.path.cmp(b.path))
            .then_with(|| a.name.cmp(b.name))
    });

    // 排序后同一 (path, name) 必然相邻，检测相邻重复即等价于旧版生成器的重复路由保护。
    for pair in regs.windows(2) {
        if pair[0].path == pair[1].path && pair[0].name == pair[1].name {
            return Err(ExportError::DuplicateRoute {
                path: pair[0].path,
                name: pair[0].name,
            });
        }
    }

    regs.into_iter()
        .map(|reg| {
            Ok(ExportItem {
                path: reg.path,
                name: reg.name,
                schema: (reg.schema)(),
                data: (reg.data)()?,
            })
        })
        .collect()
}
