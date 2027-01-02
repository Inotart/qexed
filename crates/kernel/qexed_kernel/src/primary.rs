//! 单主接口启动选择机制：每个接口只允许一个主提供者，第三方可通过清单顶替默认内置插件。
//!
//! 规则（按优先级）：
//! 1. `QEXED_PRIMARY_<INTERFACE>` 环境变量显式指定（接口 ID 大写、`.`/`-` 转 `_`），
//!    且必须属于候选集，否则返回清晰错误；
//! 2. 候选多于一个且 stdin 为交互 TTY 时，经可注入的 [`PrimarySelector`] 询问用户
//!    （列出候选与默认内置项，非法输入有界重问）；
//! 3. 非 TTY / 测试 / 交互放弃或超时则回退到默认内置插件并产生告警，绝不阻塞无人值守。
//!
//! 库内不直接写 stdout/stderr：交互提示只写调用方注入的 [`std::io::Write`]，
//! 告警以 [`PrimaryResolution::warnings`] 返回给宿主决定输出通道。

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, IsTerminal, Write};
use std::sync::Arc;

use crate::error::KernelError;
use crate::manifest::{INTERFACE_CHUNK_READER, INTERFACE_CHUNK_SOURCE};

/// 默认区块读取插件 id（`qexed.chunk_reader` 接口）。
pub const DEFAULT_CHUNK_READER_PLUGIN: &str = "qexed.chunk.reader";
/// 默认区块生成插件 id（`qexed.chunk_source` 接口）。
pub const DEFAULT_CHUNK_SOURCE_PLUGIN: &str = "qexed.world.vanilla";
/// 单主接口环境变量前缀。
pub const PRIMARY_ENV_PREFIX: &str = "QEXED_PRIMARY_";
/// 交互选择的默认最大重试次数。
pub const DEFAULT_INTERACTIVE_ATTEMPTS: usize = 3;

/// 生成单主接口对应的环境变量名：`qexed.chunk_reader` → `QEXED_PRIMARY_QEXED_CHUNK_READER`。
#[must_use]
pub fn env_key(interface: &str) -> String {
    let mut out = String::with_capacity(PRIMARY_ENV_PREFIX.len() + interface.len());
    out.push_str(PRIMARY_ENV_PREFIX);
    for c in interface.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
        } else {
            out.push('_');
        }
    }
    out
}

/// 描述一个「只允许一个主插件」的接口及其默认内置提供者。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimarySlot {
    /// 接口 ID（与清单 `provides` 声明的 ID 一致）。
    pub interface: String,
    /// 默认内置插件 id（优先回退目标）。
    pub default_provider: String,
}

impl PrimarySlot {
    /// 构造并校验接口槽。
    pub fn new(
        interface: impl Into<String>,
        default_provider: impl Into<String>,
    ) -> Result<Self, KernelError> {
        let interface = interface.into();
        let default_provider = default_provider.into();
        if interface.trim().is_empty() || interface.contains('\0') {
            return Err(KernelError::InvalidManifest(
                "primary interface id must be non-empty".into(),
            ));
        }
        if default_provider.trim().is_empty() || default_provider.contains('\0') {
            return Err(KernelError::InvalidManifest(format!(
                "primary interface `{interface}` requires a non-empty default provider"
            )));
        }
        Ok(Self {
            interface,
            default_provider,
        })
    }

    /// 该接口对应的显式覆盖环境变量名。
    #[must_use]
    pub fn env_var(&self) -> String {
        env_key(&self.interface)
    }
}

/// 可扩展的单主接口槽集合（默认注册 `qexed.chunk_reader` 与 `qexed.chunk_source`）。
#[derive(Debug, Clone)]
pub struct PrimarySlots {
    slots: BTreeMap<String, PrimarySlot>,
}

impl Default for PrimarySlots {
    fn default() -> Self {
        let mut slots = Self::new();
        let reader = PrimarySlot::new(INTERFACE_CHUNK_READER, DEFAULT_CHUNK_READER_PLUGIN)
            .expect("static default slot");
        let source = PrimarySlot::new(INTERFACE_CHUNK_SOURCE, DEFAULT_CHUNK_SOURCE_PLUGIN)
            .expect("static default slot");
        slots.register(reader);
        slots.register(source);
        slots
    }
}

impl PrimarySlots {
    /// 创建空槽集合。
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: BTreeMap::new(),
        }
    }

    /// 注册/替换一个单主接口槽，返回旧槽。
    pub fn register(&mut self, slot: PrimarySlot) -> Option<PrimarySlot> {
        self.slots.insert(slot.interface.clone(), slot)
    }

    /// 查询接口槽。
    #[must_use]
    pub fn get(&self, interface: &str) -> Option<&PrimarySlot> {
        self.slots.get(interface)
    }

    /// 按接口 ID 升序遍历所有槽。
    pub fn iter(&self) -> impl Iterator<Item = &PrimarySlot> {
        self.slots.values()
    }

    /// 接口 ID 列表（已排序）。
    pub fn interfaces(&self) -> impl Iterator<Item = &str> {
        self.slots.keys().map(String::as_str)
    }

    /// 槽数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// 交互选择请求（传给 [`PrimarySelector`]）。
#[derive(Debug, Clone)]
pub struct PrimarySelectionRequest<'a> {
    /// 待选择主提供者的接口 ID。
    pub interface: &'a str,
    /// 候选插件 id（已去重、按 ID 排序）。
    pub candidates: &'a [String],
    /// 默认内置插件 id（若存在于候选集）。
    pub default_provider: Option<&'a str>,
    /// 显式覆盖环境变量名。
    pub env_var: String,
    /// 非法输入的最大重问次数。
    pub max_attempts: usize,
}

/// 可注入的交互选择器：仅在多候选 + 交互 TTY 下被调用。
///
/// 实现者只能通过传入的 `output`/`input` 与用户交互，不得直写 stdout/stderr。
pub trait PrimarySelector: Send + Sync {
    /// 返回选中的候选插件 id；`Ok(None)` 表示放弃交互，交给宿主回退默认内置插件。
    fn select(
        &self,
        request: &PrimarySelectionRequest<'_>,
        output: &mut dyn Write,
        input: &mut dyn BufRead,
    ) -> Result<Option<String>, KernelError>;
}

/// 默认交互选择器：列出候选与默认内置项，支持序号或插件 id，空行选择默认，非法输入有界重问。
#[derive(Debug, Default, Clone, Copy)]
pub struct InteractivePrimarySelector;

impl InteractivePrimarySelector {
    /// 构造默认交互选择器。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl PrimarySelector for InteractivePrimarySelector {
    fn select(
        &self,
        request: &PrimarySelectionRequest<'_>,
        output: &mut dyn Write,
        input: &mut dyn BufRead,
    ) -> Result<Option<String>, KernelError> {
        writeln!(
            output,
            "multiple plugins provide primary interface `{}`:",
            request.interface
        )?;
        for (index, candidate) in request.candidates.iter().enumerate() {
            let marker = if request.default_provider == Some(candidate.as_str()) {
                " (default builtin)"
            } else {
                ""
            };
            writeln!(output, "  {}. {}{}", index + 1, candidate, marker)?;
        }
        writeln!(
            output,
            "hint: set {}=<plugin_id> to override non-interactively",
            request.env_var
        )?;

        for attempt in 0..request.max_attempts.max(1) {
            write!(
                output,
                "select primary [1..{}] or id (empty = default): ",
                request.candidates.len()
            )?;
            output.flush()?;
            let mut line = String::new();
            if input.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            let answer = line.trim();
            if answer.is_empty() {
                return Ok(request.default_provider.map(str::to_string));
            }
            if let Ok(index) = answer.parse::<usize>()
                && (1..=request.candidates.len()).contains(&index)
            {
                return Ok(Some(request.candidates[index - 1].clone()));
            }
            if request
                .candidates
                .iter()
                .any(|candidate| candidate == answer)
            {
                return Ok(Some(answer.to_string()));
            }
            let left = request.max_attempts.max(1) - attempt - 1;
            if left > 0 {
                writeln!(
                    output,
                    "invalid selection `{answer}`, {left} attempt(s) left"
                )?;
            } else {
                writeln!(
                    output,
                    "invalid selection `{answer}`, falling back to default"
                )?;
            }
        }
        Ok(None)
    }
}

/// 永不交互的选择器（无人值守/测试默认）。
#[derive(Debug, Default, Clone, Copy)]
pub struct NonInteractiveSelector;

impl PrimarySelector for NonInteractiveSelector {
    fn select(
        &self,
        _request: &PrimarySelectionRequest<'_>,
        _output: &mut dyn Write,
        _input: &mut dyn BufRead,
    ) -> Result<Option<String>, KernelError> {
        Ok(None)
    }
}

/// 单主接口选择的依赖注入配置（环境变量、选择器、TTY 判断与重试上限）。
#[derive(Clone)]
pub struct PrimaryConfig {
    /// 自定义环境变量读取器；`None` 时使用 [`std::env::var`]。
    pub env: Option<Arc<dyn Fn(&str) -> Option<String> + Send + Sync>>,
    /// 交互选择器；`None` 表示禁用交互询问。
    pub selector: Option<Arc<dyn PrimarySelector>>,
    /// 覆盖 TTY 判断；`None` 时自动检测 `stdin().is_terminal()`。
    pub interactive_tty: Option<bool>,
    /// 非法输入重问次数上限。
    pub max_attempts: usize,
}

impl Default for PrimaryConfig {
    fn default() -> Self {
        Self {
            env: None,
            selector: Some(Arc::new(InteractivePrimarySelector::new())),
            interactive_tty: None,
            max_attempts: DEFAULT_INTERACTIVE_ATTEMPTS,
        }
    }
}

impl PrimaryConfig {
    /// 进程默认配置（真实环境变量 + 真实 TTY 检测 + 交互选择器）。
    #[must_use]
    pub fn from_process() -> Self {
        Self::default()
    }

    /// 无人值守配置（不询问、直接回退默认）。
    #[must_use]
    pub fn non_interactive() -> Self {
        Self {
            env: None,
            selector: Some(Arc::new(NonInteractiveSelector)),
            interactive_tty: Some(false),
            max_attempts: 1,
        }
    }

    /// 读取环境变量。
    #[must_use]
    pub fn env_lookup(&self, key: &str) -> Option<String> {
        match &self.env {
            Some(lookup) => lookup(key),
            None => std::env::var(key).ok(),
        }
    }

    /// 是否处于交互 TTY。
    #[must_use]
    pub fn is_interactive_tty(&self) -> bool {
        self.interactive_tty
            .unwrap_or_else(|| std::io::stdin().is_terminal())
    }
}

/// 主提供者选中来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimarySource {
    /// 唯一候选自动选中。
    SingleCandidate,
    /// 环境变量显式指定。
    Env,
    /// 交互选择器选定。
    Interactive,
    /// 回退到默认内置插件（或默认缺失时的首个候选）。
    DefaultFallback,
}

/// 单主接口的最终选择结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimaryChoice {
    /// 接口 ID。
    pub interface: String,
    /// 选中的主提供者插件 id。
    pub provider: String,
    /// 选中来源。
    pub source: PrimarySource,
}

/// 选择结果与待宿主输出的告警。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimaryResolution {
    /// 最终主提供者。
    pub choice: PrimaryChoice,
    /// 需要由宿主记录的告警（库内不写 stdout/stderr）。
    pub warnings: Vec<String>,
}

/// 从清单集合中收集声明 `interface` 的候选插件 id（去重、按 ID 排序）。
#[must_use]
pub fn candidates_from_manifests<'a>(
    manifests: impl IntoIterator<Item = &'a crate::manifest::PluginManifest>,
    interface: &str,
) -> Vec<String> {
    manifests
        .into_iter()
        .filter(|manifest| {
            manifest
                .provided_interfaces()
                .iter()
                .any(|id| id == interface)
        })
        .map(|manifest| manifest.id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// 按单主接口规则解析唯一主提供者。
///
/// `output`/`input` 为仅用于交互提示的注入通道；非交互场景传入 `io::sink()`/`io::empty()` 即可。
/// 显式环境变量非法时返回 [`KernelError`]（不崩溃、不静默降级），其余分支均产生确定结果。
pub fn resolve_primary(
    slot: &PrimarySlot,
    candidates: &[String],
    config: &PrimaryConfig,
    output: &mut dyn Write,
    input: &mut dyn BufRead,
) -> Result<PrimaryResolution, KernelError> {
    let sorted: Vec<String> = candidates
        .iter()
        .filter(|id| !id.trim().is_empty())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if sorted.is_empty() {
        return Err(KernelError::PluginNotFound(format!(
            "no plugin provides primary interface `{}`",
            slot.interface
        )));
    }

    let env_var = slot.env_var();
    if let Some(raw) = config.env_lookup(&env_var) {
        let chosen = raw.trim();
        if chosen.is_empty() {
            return Err(KernelError::InvalidManifest(format!(
                "{env_var} is empty; expected one of [{}]",
                sorted.join(", ")
            )));
        }
        if !sorted.iter().any(|candidate| candidate == chosen) {
            return Err(KernelError::InvalidManifest(format!(
                "{env_var} specifies `{chosen}` which does not provide `{}` (candidates: [{}])",
                slot.interface,
                sorted.join(", ")
            )));
        }
        return Ok(PrimaryResolution {
            choice: PrimaryChoice {
                interface: slot.interface.clone(),
                provider: chosen.to_string(),
                source: PrimarySource::Env,
            },
            warnings: Vec::new(),
        });
    }

    if sorted.len() == 1 {
        return Ok(PrimaryResolution {
            choice: PrimaryChoice {
                interface: slot.interface.clone(),
                provider: sorted[0].clone(),
                source: PrimarySource::SingleCandidate,
            },
            warnings: Vec::new(),
        });
    }

    let mut warnings = Vec::new();
    let selected = if config.is_interactive_tty() {
        if let Some(selector) = &config.selector {
            let request = PrimarySelectionRequest {
                interface: &slot.interface,
                candidates: &sorted,
                default_provider: Some(slot.default_provider.as_str()),
                env_var: slot.env_var(),
                max_attempts: config.max_attempts,
            };
            match selector.select(&request, output, input) {
                Ok(Some(provider)) if sorted.contains(&provider) => Some(provider),
                Ok(Some(provider)) => {
                    let _ = writeln!(
                        output,
                        "primary selector returned non-candidate `{provider}`, falling back to default"
                    );
                    None
                }
                Ok(None) => None,
                Err(err) => {
                    let _ = writeln!(output, "primary selector error: {err}");
                    None
                }
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some(provider) = selected {
        return Ok(PrimaryResolution {
            choice: PrimaryChoice {
                interface: slot.interface.clone(),
                provider,
                source: PrimarySource::Interactive,
            },
            warnings,
        });
    }

    let fallback = if sorted.contains(&slot.default_provider) {
        slot.default_provider.clone()
    } else {
        sorted[0].clone()
    };
    warnings.push(format!(
        "primary interface `{}` fell back to `{}` without interactive selection (candidates: [{}]); set {}=<plugin_id> to choose explicitly",
        slot.interface,
        fallback,
        sorted.join(", "),
        env_var
    ));
    Ok(PrimaryResolution {
        choice: PrimaryChoice {
            interface: slot.interface.clone(),
            provider: fallback,
            source: PrimarySource::DefaultFallback,
        },
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot() -> PrimarySlot {
        PrimarySlot::new(INTERFACE_CHUNK_READER, DEFAULT_CHUNK_READER_PLUGIN).unwrap()
    }

    #[test]
    fn env_key_replaces_dots_and_hyphens() {
        assert_eq!(
            env_key(INTERFACE_CHUNK_READER),
            "QEXED_PRIMARY_QEXED_CHUNK_READER"
        );
        assert_eq!(
            env_key("acme.my-interface"),
            "QEXED_PRIMARY_ACME_MY_INTERFACE"
        );
    }

    #[test]
    fn default_slots_cover_both_core_interfaces() {
        let slots = PrimarySlots::default();
        assert_eq!(slots.len(), 2);
        assert_eq!(
            slots.get(INTERFACE_CHUNK_READER).unwrap().default_provider,
            DEFAULT_CHUNK_READER_PLUGIN
        );
        assert_eq!(
            slots.get(INTERFACE_CHUNK_SOURCE).unwrap().default_provider,
            DEFAULT_CHUNK_SOURCE_PLUGIN
        );
    }

    #[test]
    fn single_candidate_selected_without_warnings() {
        let candidates = vec!["acme.reader".to_string()];
        let mut config = PrimaryConfig::non_interactive();
        config.env = Some(Arc::new(|_| None));
        let resolution = resolve_primary(
            &slot(),
            &candidates,
            &config,
            &mut std::io::sink(),
            &mut std::io::empty(),
        )
        .unwrap();
        assert_eq!(resolution.choice.provider, "acme.reader");
        assert_eq!(resolution.choice.source, PrimarySource::SingleCandidate);
        assert!(resolution.warnings.is_empty());
    }

    #[test]
    fn invalid_env_is_a_clear_error() {
        let candidates = vec!["qexed.chunk.reader".to_string(), "acme.reader".to_string()];
        let mut config = PrimaryConfig::non_interactive();
        config.env = Some(Arc::new(|key| {
            assert_eq!(key, "QEXED_PRIMARY_QEXED_CHUNK_READER");
            Some("acme.missing".to_string())
        }));
        let err = resolve_primary(
            &slot(),
            &candidates,
            &config,
            &mut std::io::sink(),
            &mut std::io::empty(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("QEXED_PRIMARY_QEXED_CHUNK_READER"));
        assert!(err.to_string().contains("acme.missing"));
    }
}
