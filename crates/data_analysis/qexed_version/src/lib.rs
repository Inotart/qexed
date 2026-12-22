//! qexed_version：由 build.rs 在编译期从 version.json 生成版本查询表与函数。

include!(concat!(env!("OUT_DIR"), "/qexed_version_generated.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    const PATCHES_1_21: &[&str] = &[
        "1.21.0", "1.21.1", "1.21.2", "1.21.3", "1.21.4", "1.21.5", "1.21.6", "1.21.7",
        "1.21.8", "1.21.9", "1.21.10", "1.21.11",
    ];

    // 规则1：统一规范化为 x.y.z
    #[test]
    fn rule1_normalize_to_x_y_z() {
        assert_eq!(normalize_version("26.4"), Some("26.4.0".to_string()));
        assert_eq!(normalize_version("1.21"), Some("1.21.0".to_string()));
        assert_eq!(normalize_version("1.20.5"), Some("1.20.5".to_string()));
        assert_eq!(normalize_version("v26_1_0"), Some("26.1.0".to_string()));
        assert_eq!(normalize_version("v26_1"), Some("26.1.0".to_string()));
    }

    // 规则2：传 x.y 返回该 minor 下实际存在的全部 patch（x.y.z）
    #[test]
    fn rule2_minor_to_patches() {
        assert_eq!(patch_versions_of_minor("1.21"), PATCHES_1_21);
        assert_eq!(patch_versions_of_minor("26.1"), vec!["26.1.0", "26.1.1", "26.1.2"]);
    }

    // 规则3：传 x 返回该 major 下实际存在的全部 minor（x.y），0/1 亦有效
    #[test]
    fn rule3_major_to_minors() {
        assert_eq!(
            minor_versions_of_major("26"),
            vec!["26.1", "26.2", "26.3", "26.4"]
        );
        let m1 = minor_versions_of_major("1");
        assert_eq!(m1.len(), 15);
        assert_eq!(m1.first(), Some(&"1.7"));
        assert_eq!(m1.last(), Some(&"1.21"));
        assert!(minor_versions_of_major("0").is_empty());
    }

    // 规则4：协议号 -> 版本字符串（protocol-game-version 原样语义，允许区间）
    #[test]
    fn rule4_protocol_to_game() {
        assert_eq!(game_version_of_protocol(775), Some("26.1-26.1.2"));
        assert_eq!(game_version_of_protocol(774), Some("1.21.11"));
        assert_eq!(game_version_of_protocol(4), Some("1.7.2-1.7.5"));
        assert_eq!(game_version_of_protocol(99999), None);
    }

    // 规则5：版本字符串（x.y / x.y.z） -> 协议号，规范化后匹配
    #[test]
    fn rule5_version_to_protocol() {
        assert_eq!(protocol_of_version("26.1"), Some(775));
        assert_eq!(protocol_of_version("26.1.0"), Some(775));
        assert_eq!(protocol_of_version("26.1.2"), Some(775));
        assert_eq!(protocol_of_version("1.21.11"), Some(774));
        assert_eq!(protocol_of_version("9.9.9"), None);
    }

    // 规则6：vX_Y_Z -> 协议号
    #[test]
    fn rule6_v_version_to_protocol() {
        assert_eq!(protocol_of_v_version("v26_1_0"), Some(775));
        assert_eq!(protocol_of_v_version("v26_1_1"), Some(775));
        assert_eq!(protocol_of_v_version("v26_1_2"), Some(775));
        assert_eq!(protocol_of_v_version("v1_21_11"), Some(774));
    }

    // 规则7：v 前缀版本的区间查询（对应规则2/3）
    #[test]
    fn rule7_v_prefix_ranges() {
        assert_eq!(patch_versions_of_v_minor("v1_21"), PATCHES_1_21);
        assert_eq!(patch_versions_of_v_minor("v26_1_0"), vec!["26.1.0", "26.1.1", "26.1.2"]);
        assert_eq!(
            minor_versions_of_v_major("v26"),
            vec!["26.1", "26.2", "26.3", "26.4"]
        );
        assert_eq!(minor_versions_of_v_major("v1").len(), 15);
    }

    // 规则8：start/end 粒度一致，返回实际存在的连续区间
    #[test]
    fn rule8_range() {
        assert_eq!(
            versions_in_range("1.21.1", "1.21.11"),
            &PATCHES_1_21[1..]
        );
        assert_eq!(
            versions_in_range("26.1", "26.4"),
            vec!["26.1", "26.2", "26.3", "26.4"]
        );
        assert!(versions_in_range("1.21", "1.21.11").is_empty());
    }

    // 规则8 扩展：end = "-1" 表示最新正式版（LATEST_RELEASE_VERSION = 26.4.1）
    #[test]
    fn rule8_range_to_latest_release() {
        assert_eq!(LATEST_RELEASE_VERSION, "26.4.1");

        // 三段粒度：从 1.21.1 一直到最新正式版 26.4.1
        let v = versions_in_range("1.21.1", "-1");
        assert!(!v.is_empty());
        assert_eq!(v.first(), Some(&"1.21.1"));
        assert_eq!(v.last(), Some(&"26.4.1"));
        // 与显式写上界等价
        assert_eq!(v, versions_in_range("1.21.1", "26.4.1"));
        // 允许 "-1" 带空白
        assert_eq!(v, versions_in_range("1.21.1", " -1 "));

        // 二段粒度：跟随 start，取到最新 minor 26.4
        let m = versions_in_range("26.1", "-1");
        assert_eq!(m, vec!["26.1", "26.2", "26.3", "26.4"]);
        assert_eq!(m, versions_in_range("26.1", "26.4"));
    }

    // "-1" 展开结果只含正式版，不含 snapshot / pre / rc 等开发版本
    #[test]
    fn rule8_latest_range_excludes_dev_versions() {
        let v = versions_in_range("1.7.2", "-1");
        assert!(!v.is_empty());
        assert_eq!(v.first(), Some(&"1.7.2"));
        assert_eq!(v.last(), Some(&"26.4.1"));
        for x in &v {
            let lower = x.to_ascii_lowercase();
            assert!(
                !["snapshot", "pre", "rc", "alpha", "beta", "preview", "dev", "nightly"]
                    .iter()
                    .any(|m| lower.contains(m)),
                "dev version leaked into range: {}",
                x
            );
        }
    }
}
