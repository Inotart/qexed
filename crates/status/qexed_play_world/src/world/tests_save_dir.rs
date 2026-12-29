//! 存档目录与 server.properties 解析单元测试（原样迁移）。

    use super::level_name_from_properties;
    use std::fs;
    use std::path::PathBuf;

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qexed_play_world_level_name_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_level_name_from_server_properties() {
        let root = temp_root("read");
        fs::write(root.join("server.properties"), "level-name=dungeon_tpl\n").unwrap();
        assert_eq!(
            level_name_from_properties(&root).as_deref(),
            Some("dungeon_tpl")
        );
        // 空值回退默认 world。
        fs::write(root.join("server.properties"), "level-name=\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        // 路径穿越/分隔符拒绝。
        fs::write(root.join("server.properties"), "level-name=../escape\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        // Windows 分隔符（properties 中需 `\\` 转义）同样拒绝。
        fs::write(root.join("server.properties"), "level-name=sub\\\\dir\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        fs::write(root.join("server.properties"), "level-name=sub/dir\n").unwrap();
        assert_eq!(level_name_from_properties(&root), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_properties_returns_none() {
        let root = temp_root("missing");
        assert_eq!(level_name_from_properties(&root), None);
        let _ = fs::remove_dir_all(&root);
    }
