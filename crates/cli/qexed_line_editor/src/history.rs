//! 命令历史：容量限制、去重与可选文件持久化。

use std::fs;
use std::io;
use std::path::Path;

/// 历史 records（按从旧到新顺序保存）。
#[derive(Debug, Clone)]
pub struct History {
    entries: Vec<String>,
    limit: usize,
}

impl History {
    /// 默认最多保留 1000 条。
    pub const DEFAULT_LIMIT: usize = 1000;

    /// 构造空历史。
    pub fn new(limit: usize) -> Self {
        Self { entries: Vec::new(), limit: limit.max(1) }
    }

    /// 从可选历史文件加载（文件不存在时返回空历史）。
    pub fn load(path: &Path) -> io::Result<Self> {
        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::new(Self::DEFAULT_LIMIT)),
            Err(err) => return Err(err),
        };
        let mut history = Self::new(Self::DEFAULT_LIMIT);
        for line in content.lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            if !line.is_empty() {
                history.add(line);
            }
        }
        Ok(history)
    }

    /// 持久化到历史文件（自动创建父目录）。
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let mut content = String::new();
        for entry in &self.entries {
            content.push_str(entry);
            content.push('\n');
        }
        fs::write(path, content)
    }

    /// 追加一条命令；空行或与最后一条相同则忽略，超出容量丢弃最旧记录。
    pub fn add(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() || self.entries.last().is_some_and(|last| last == line) {
            return;
        }
        if self.entries.len() >= self.limit {
            let excess = self.entries.len() - self.limit + 1;
            self.entries.drain(..excess);
        }
        self.entries.push(line.to_string());
    }

    /// 历史条目（从旧到新）。
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// 条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 清空历史。
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedups_consecutive_and_caps_capacity() {
        let mut history = History::new(3);
        history.add("list");
        history.add("list");
        history.add("");
        history.add("help");
        history.add("tps");
        history.add("stop");
        assert_eq!(history.entries(), &["help", "tps", "stop"]);
    }

    #[test]
    fn persists_and_reloads() {
        let dir = std::env::temp_dir().join(format!(
            "qexed_line_editor_history_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("history.txt");
        let mut history = History::new(10);
        history.add("help");
        history.add("gamemode creative");
        history.save(&path).unwrap();
        let reloaded = History::load(&path).unwrap();
        assert_eq!(reloaded.entries(), &["help", "gamemode creative"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
