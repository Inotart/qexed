//! 严格战斗版本枚举 `CombatVersion`。
//!
//! **本插件不接受自定义公式字符串或未知版本**：`combat_version` 只接受
//! [`CombatVersion::VALID_KEYS`] 中明确列出的版本键（区分大小写）。
//! 任何未知值一律返回 [`UnknownCombatVersion`] 错误（内含合法取值列表），
//! 并由配置层安全回退到默认 [`CombatVersion::Now`] 且记录 `log::warn!`。

use std::fmt;

/// 有 MC Wiki 依据的 Java Edition 战斗时代，默认 [`Self::Now`]（26.4.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CombatVersion {
    /// 26.4.1（默认）：现代原版，`blocks_attacks` 数据组件、`sweeping_damage_ratio` 属性、DamageType 标签。
    #[default]
    Now,
    /// 1.9–1.20.6：Combat Update 新战斗（攻击冷却、盾牌、横扫边缘、属性系统、护甲韧性）。
    V19,
    /// 1.0.0–1.8.9：旧战斗（无攻击冷却、固定武器伤害表、跳落暴击 +50%、剑格挡 50%、固定击退）。
    V18,
    /// Beta 1.8–Beta 1.8.1：最早可考的旧战斗口径（Indev/Alpha 史料不足以精确重建，按此实现）。
    Beta18,
    /// Indev 20100218-0011 – Beta 1.7.3：仅按 Wiki 明确记载的早期护甲公式与「无暴击/无剑格挡」实现。
    Indev,
}

impl CombatVersion {
    /// 配置中合法的版本键（区分大小写，顺序即时代由新到旧）。
    pub const VALID_KEYS: &'static [&'static str] = &["Now", "1.9", "1.8", "Beta 1.8", "Indev"];

    /// 默认版本键（26.4.1）。
    pub const DEFAULT_KEY: &'static str = "Now";

    /// 严格按字面值解析；未知值返回含合法取值列表的错误。
    pub fn parse(value: &str) -> Result<Self, UnknownCombatVersion> {
        match value {
            "Now" => Ok(Self::Now),
            "1.9" => Ok(Self::V19),
            "1.8" => Ok(Self::V18),
            "Beta 1.8" => Ok(Self::Beta18),
            "Indev" => Ok(Self::Indev),
            other => Err(UnknownCombatVersion {
                input: other.to_string(),
            }),
        }
    }

    /// 配置中的规范字面值。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Now => "Now",
            Self::V19 => "1.9",
            Self::V18 => "1.8",
            Self::Beta18 => "Beta 1.8",
            Self::Indev => "Indev",
        }
    }

    /// 对应的 Java Edition 版本区间。
    #[must_use]
    pub const fn versions(self) -> &'static str {
        match self {
            Self::Now => "26.4.1（现代原版，1.21.2+ / 26.x）",
            Self::V19 => "1.9–1.20.6",
            Self::V18 => "1.0.0–1.8.9",
            Self::Beta18 => "Beta 1.8–Beta 1.8.1",
            Self::Indev => "Indev 20100218-0011 – Beta 1.7.3",
        }
    }

    /// 机制核对所用的 MC Wiki 页面。
    #[must_use]
    pub const fn wiki_pages(self) -> &'static [&'static str] {
        match self {
            Self::Now => &[
                "https://minecraft.wiki/w/Damage",
                "https://minecraft.wiki/w/Melee_attack",
                "https://minecraft.wiki/w/Armor",
                "https://minecraft.wiki/w/Shield",
            ],
            Self::V19 => &[
                "https://minecraft.wiki/w/Java_Edition_1.9",
                "https://minecraft.wiki/w/Combat#History",
                "https://minecraft.wiki/w/Armor",
            ],
            Self::V18 => &[
                "https://minecraft.wiki/w/Sword_blocking",
                "https://minecraft.wiki/w/Armor/Old",
                "https://minecraft.wiki/w/Melee_attack#History",
            ],
            Self::Beta18 => &[
                "https://minecraft.wiki/w/Java_Edition_Beta",
                "https://minecraft.wiki/w/Sword_blocking",
                "https://minecraft.wiki/w/Combat#History",
            ],
            Self::Indev => &[
                "https://minecraft.wiki/w/Java_Edition_Indev",
                "https://minecraft.wiki/w/Armor#History",
                "https://minecraft.wiki/w/Melee_attack#History",
            ],
        }
    }

    /// 是否为 1.9+ 新战斗体系（有攻击冷却、盾牌、横扫）。
    #[must_use]
    pub const fn is_modern(self) -> bool {
        matches!(self, Self::Now | Self::V19)
    }

    /// 是否存在剑右键格挡（Beta 1.8 引入，1.9 移除）。
    #[must_use]
    pub const fn has_sword_block(self) -> bool {
        matches!(self, Self::V18 | Self::Beta18)
    }

    /// 是否存在 1.9+ 盾牌。
    #[must_use]
    pub const fn has_shield(self) -> bool {
        self.is_modern()
    }
}

impl fmt::Display for CombatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// `combat_version` 收到不支持的版本键时的明确错误，附带全部合法取值列表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCombatVersion {
    /// 配置中的原始字面值。
    pub input: String,
}

impl UnknownCombatVersion {
    /// 合法取值列表的展示文本（例如 `"Now", "1.9", "1.8", "Beta 1.8", "Indev"`）。
    #[must_use]
    pub fn valid_keys_list() -> String {
        CombatVersion::VALID_KEYS
            .iter()
            .map(|key| format!("\"{key}\""))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl fmt::Display for UnknownCombatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown combat_version \"{}\"; valid values: {}",
            self.input,
            Self::valid_keys_list()
        )
    }
}

impl std::error::Error for UnknownCombatVersion {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_parse_accepts_only_declared_version_keys() {
        for (key, expected) in [
            ("Now", CombatVersion::Now),
            ("1.9", CombatVersion::V19),
            ("1.8", CombatVersion::V18),
            ("Beta 1.8", CombatVersion::Beta18),
            ("Indev", CombatVersion::Indev),
        ] {
            assert_eq!(CombatVersion::parse(key), Ok(expected));
            assert_eq!(expected.key(), key);
        }
        for bad in [
            "now",
            "NOW",
            "1.9.1",
            "1.8.9",
            "beta 1.8",
            "Alpha",
            "Classic",
            "CustomRPG",
            "",
            "Now ",
        ] {
            let err = CombatVersion::parse(bad).unwrap_err();
            assert_eq!(err.input, bad);
            assert!(err.to_string().contains(&UnknownCombatVersion::valid_keys_list()));
        }
    }
}
