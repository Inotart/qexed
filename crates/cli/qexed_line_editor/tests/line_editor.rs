//! 纯内存字节序列驱动的完整行编辑 / 补全 / 历史测试（不依赖真实终端）。

use std::sync::Arc;

use qexed_line_editor::{
    CompletionSpec, History, Key, LineEditor, MemoryReader, MemoryWriter, ReadOutcome,
};

fn editor(bytes: &str, writer: MemoryWriter) -> LineEditor<MemoryReader, MemoryWriter> {
    let commands = vec!["help", "list", "gamemode", "gm", "tps", "stop", "say", "time"];
    let completer = Arc::new(CompletionSpec {
        commands: commands.into_iter().map(str::to_string).collect(),
        arg_provider: Some(Arc::new(|completed, prefix| {
            let cmd = completed.first().map(String::as_str).unwrap_or("");
            let options: &[&str] = match (cmd, completed.get(1).map(String::as_str)) {
                ("gamemode" | "gm", None) => &["survival", "creative", "adventure", "spectator"],
                ("time", None) => &["set", "add", "query"],
                ("time", Some("set")) => &["day", "noon", "night", "midnight"],
                ("say", _) => &["Alice", "Bob"],
                _ => &[],
            };
            options
                .iter()
                .filter(|option| option.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase()))
                .map(|option| (*option).to_string())
                .collect()
        })),
    });
    LineEditor::new(MemoryReader::from_text(bytes), writer, "> ").with_completer(completer)
}

#[test]
fn tab_completes_command_then_lists_arguments_and_redraws() {
    let mut ed = editor("ga\t\t\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("gamemode ".to_string()));
    let output = ed.writer().text();
    assert!(output.contains("\r\x1b[2K> gamemode "), "{output:?}");
    assert!(output.contains("adventure  creative  spectator  survival"), "{output:?}");
    // 列出候选后重新绘制当前行。
    assert!(output.ends_with("\r\x1b[2K> gamemode \r\n"), "{output:?}");
}

#[test]
fn tab_unique_candidate_appends_space_and_second_level_completes() {
    let mut ed = editor("time\tse\tn\t\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("time set n".to_string()));
    let output = ed.writer().text();
    assert!(output.contains("\r\x1b[2K> time set n"), "{output:?}");
    assert!(output.contains("night  noon"), "{output:?}");
    assert!(output.ends_with("\r\x1b[2K> time set n\r\n"), "{output:?}");
}

#[test]
fn tab_lists_common_prefix_and_multiple_presses() {
    let mut ed = editor("g\t\t\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("g".to_string()));
    let output = ed.writer().text();
    assert!(output.contains("gamemode  gm"), "{output:?}");
    assert_eq!(output.matches("gamemode  gm").count(), 2, "两次 Tab 应各列出一次: {output:?}");
}

#[test]
fn line_editing_keys_work() {
    // 行内移动与删除：Left 两次至 'b' 前，Delete 删除 'b'，插入 'C'。
    let mut ed = editor("ab\x1b[D\x1b[3~C\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("aC".to_string()));

    // Home / End / 插入 / Ctrl+C。
    let mut ed = editor("lie\x7fs\x1b[Hgaf\x1b[FC\x03", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Interrupted);
    assert_eq!(ed.line(), "");

    // Ctrl+A / Ctrl+E / Ctrl+K / Ctrl+Y / Ctrl+U。
    let mut ed = editor("hello world\x01\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C\x0b", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Eof);
    assert_eq!(ed.line(), "hello ");
    assert_eq!(ed.feed_key(Key::Ctrl('y')), None);
    assert_eq!(ed.line(), "hello world");
    assert_eq!(ed.feed_key(Key::Ctrl('e')), None);
    assert_eq!(ed.feed_key(Key::Ctrl('u')), None);
    assert_eq!(ed.line(), "");

    // Ctrl+W 删除前一个词。
    let mut ed = editor("say hello  \x17abc\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("say abc".to_string()));
    assert!(!ed.writer().text().contains("\x1b[2J\x1b[H"));
}

#[test]
fn ctrl_l_clears_screen() {
    let mut ed = editor("\x0clist\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("list".to_string()));
    assert!(ed.writer().text().contains("\x1b[2J\x1b[H"));
}

#[test]
fn history_navigation_dedup_and_persistence() {
    let dir = std::env::temp_dir().join(format!(
        "qexed_line_editor_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let path = dir.join("history.txt");

    let mut ed = editor("list\rlist\rhelp\r\x1b[A\x1b[A\x1b[B\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("list".to_string()));
    assert_eq!(ed.read_line(), ReadOutcome::Line("list".to_string()));
    assert_eq!(ed.read_line(), ReadOutcome::Line("help".to_string()));
    // 上上 -> list，下 -> help
    assert_eq!(ed.read_line(), ReadOutcome::Line("help".to_string()));
    assert_eq!(ed.history().entries(), &["list", "help"]);
    ed.history().save(&path).unwrap();
    assert_eq!(History::load(&path).unwrap().entries(), &["list", "help"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_c_and_ctrl_d_safety() {
    let mut ed = editor("abc\x03def\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Interrupted);
    assert_eq!(ed.read_line(), ReadOutcome::Line("def".to_string()));
    assert!(ed.writer().text().contains("^C\r\n"));

    let mut ed = editor("\x04", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Eof);

    let mut ed = editor("hel\x1b[D\x04o\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("heo".to_string()));

    let mut ed = editor("", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Eof);
}

#[test]
fn quoted_completion_replaces_inner_token() {
    let mut ed = editor("say \"Al\t\r", MemoryWriter::ansi());
    assert_eq!(ed.read_line(), ReadOutcome::Line("say \"Alice ".to_string()));
}

#[test]
fn non_ansi_sink_emits_plain_lines_without_escape_codes() {
    let mut ed = editor("ga\t\t\r", MemoryWriter::line_only());
    assert_eq!(ed.read_line(), ReadOutcome::Line("gamemode ".to_string()));
    let output = ed.writer().text();
    assert!(!output.contains('\x1b'), "{output:?}");
    assert!(output.contains("adventure  creative  spectator  survival"), "{output:?}");
    assert!(output.ends_with("> gamemode \n"), "{output:?}");
}
