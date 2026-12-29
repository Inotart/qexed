//! Play 层维度：原版三维度常量、名称规范化、维度类型注册表 ID 与存档目录映射。
//!
//! 26.4.1 客户端内置维度类型注册表顺序为 overworld(0)、the_nether(1)、the_end(2)；
//! 存档沿用原版目录布局：主世界 `<save>/region`、下界 `<save>/DIM-1/region`、
//! 末地 `<save>/DIM1/region`，插件自定义维度写 `<save>/dimensions/<ns>/<path>/region`。

use std::path::{Path, PathBuf};

/// 主世界维度键。
pub const OVERWORLD: &str = "minecraft:overworld";
/// 下界维度键。
pub const THE_NETHER: &str = "minecraft:the_nether";
/// 末地维度键。
pub const THE_END: &str = "minecraft:the_end";

/// 规范化维度名：支持别名（`overworld`/`nether`/`end` 及省略 `minecraft:` 前缀），
/// 也接受 `ns:path` 形式的自定义维度；非法输入返回 `None`。
#[must_use]
pub fn normalize(raw: &str) -> Option<String> {
    let lowered = raw.trim().to_ascii_lowercase();
    if lowered.is_empty() {
        return None;
    }
    match lowered.as_str() {
        "overworld" | "world" | OVERWORLD => Some(OVERWORLD.to_string()),
        "nether" | "the_nether" | THE_NETHER => Some(THE_NETHER.to_string()),
        "end" | "the_end" | THE_END => Some(THE_END.to_string()),
        "minecraft" => None,
        other => {
            let (namespace, path) = other.split_once(':')?;
            if namespace.is_empty() || path.is_empty() {
                return None;
            }
            Some(other.to_string())
        }
    }
}

/// 26.4.1 维度类型注册表 ID（HolderRegistry 顺序）：overworld=0、the_nether=1、
/// the_end=2；自定义维度暂映射为 0（客户端未注册对应维度类型时的保守回退）。
#[must_use]
pub fn type_id(dimension: &str) -> i32 {
    match normalize(dimension).as_deref() {
        Some(THE_NETHER) => 1,
        Some(THE_END) => 2,
        _ => 0,
    }
}

/// 是否属于 26.4.1 客户端内置的三原版维度。
#[must_use]
pub fn is_vanilla(dimension: &str) -> bool {
    matches!(
        normalize(dimension).as_deref(),
        Some(OVERWORLD | THE_NETHER | THE_END)
    )
}

/// 维度对应的区块 `.mca` 区域目录。
#[must_use]
pub fn region_dir(save: &Path, dimension: &str) -> PathBuf {
    let canonical = normalize(dimension).unwrap_or_else(|| dimension.to_string());
    match canonical.as_str() {
        OVERWORLD => save.join("region"),
        THE_NETHER => save.join("DIM-1").join("region"),
        THE_END => save.join("DIM1").join("region"),
        other => {
            let mut dir = save.join("dimensions");
            if let Some((namespace, path)) = other.split_once(':') {
                dir.push(namespace);
                for segment in path.split('/').filter(|s| !s.is_empty()) {
                    // 防止路径穿越。
                    if segment == "." || segment == ".." {
                        continue;
                    }
                    dir.push(segment);
                }
            } else {
                dir.push(other);
            }
            dir.join("region")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_aliases_and_custom_dimensions() {
        assert_eq!(normalize("overworld").as_deref(), Some(OVERWORLD));
        assert_eq!(normalize("Minecraft:Overworld").as_deref(), Some(OVERWORLD));
        assert_eq!(normalize("nether").as_deref(), Some(THE_NETHER));
        assert_eq!(normalize("minecraft:the_nether").as_deref(), Some(THE_NETHER));
        assert_eq!(normalize("end").as_deref(), Some(THE_END));
        assert_eq!(normalize("acme:arena").as_deref(), Some("acme:arena"));
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("arena"), None);
        assert_eq!(normalize("acme:"), None);
        assert_eq!(type_id(OVERWORLD), 0);
        assert_eq!(type_id(THE_NETHER), 1);
        assert_eq!(type_id(THE_END), 2);
        assert_eq!(type_id("acme:arena"), 0);
        assert!(is_vanilla("minecraft:the_end"));
        assert!(!is_vanilla("acme:arena"));
    }

    #[test]
    fn region_dirs_follow_vanilla_layout() {
        let save = Path::new("/world");
        assert_eq!(region_dir(save, OVERWORLD), PathBuf::from("/world/region"));
        assert_eq!(
            region_dir(save, THE_NETHER),
            PathBuf::from("/world/DIM-1/region")
        );
        assert_eq!(
            region_dir(save, THE_END),
            PathBuf::from("/world/DIM1/region")
        );
        assert_eq!(
            region_dir(save, "acme:arena"),
            PathBuf::from("/world/dimensions/acme/arena/region")
        );
        assert_eq!(
            region_dir(save, "acme:../../escape"),
            PathBuf::from("/world/dimensions/acme/escape/region")
        );
    }
}
