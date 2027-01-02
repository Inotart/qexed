//! 纯内存字节序列驱动的完整行编辑 / 补全 / 历史测试（不依赖真实终端）。

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};

use qexed_line_editor::{
    ByteQueue, Completer, CompletionSpec, FALLBACK_COLUMNS, History, Key, LineEditor, MemoryReader,
    MemoryWriter, ReadOutcome, TermReader, display_width, format_candidates_for_width,
    minecraft_to_ansi, strip_ansi, strip_formatting_codes, terminal_size,
    truncate_to_width, visible_width,
};

fn editor(bytes: &str, writer: MemoryWriter) -> LineEditor<MemoryReader, MemoryWriter> {
    editor_with_width(bytes, writer, FALLBACK_COLUMNS)
}

fn editor_with_width(
    bytes: &str,
    writer: MemoryWriter,
    cols: u16,
) -> LineEditor<MemoryReader, MemoryWriter> {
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
    LineEditor::new(MemoryReader::from_text(bytes), writer, "> ")
        .with_completer(completer)
        .with_width_provider(move || Some((cols, 24)))
}

/// 不按前缀过滤的固定候选补全器，便于精确控制 Tab 列举场景。
struct FixedCompleter(Vec<String>);

impl Completer for FixedCompleter {
    fn complete(&self, _line: &str, cursor: usize) -> qexed_line_editor::Completion {
        qexed_line_editor::Completion { start: 0, end: cursor, candidates: self.0.clone() }
    }
}

fn fixed_completer(names: &[&str]) -> Arc<FixedCompleter> {
    Arc::new(FixedCompleter(names.iter().map(|name| (*name).to_string()).collect()))
}

/// 在读取指定按键时改变窗口列宽的测试输入源，模拟「等待按键期间窗口缩放」。
struct ResizingReader {
    events: VecDeque<(Key, Option<u16>)>,
    width: Arc<AtomicU16>,
}

impl ResizingReader {
    fn new(events: impl IntoIterator<Item = (Key, Option<u16>)>, width: Arc<AtomicU16>) -> Self {
        Self { events: events.into_iter().collect(), width }
    }
}

impl TermReader for ResizingReader {
    fn read_byte(&mut self) -> Option<u8> {
        None
    }

    fn read_key(&mut self) -> Option<Key> {
        let (key, new_width) = self.events.pop_front()?;
        if let Some(cols) = new_width {
            // 返回不触发重绘的按键，使读循环下一轮的 resize 检测负责清理旧行并重绘。
            self.width.store(cols, Ordering::Relaxed);
        }
        Some(key)
    }
}

fn resize_editor(
    events: impl IntoIterator<Item = (Key, Option<u16>)>,
    width: Arc<AtomicU16>,
    color: bool,
    candidates: &[&str],
) -> LineEditor<ResizingReader, MemoryWriter> {
    let completer = fixed_completer(candidates);
    let provider_width = Arc::clone(&width);
    LineEditor::new(ResizingReader::new(events, width), MemoryWriter::ansi(), "> ")
        .with_completer(completer)
        .with_color_enabled(color)
        .with_width_provider(move || Some((provider_width.load(Ordering::Relaxed), 24)))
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

#[test]
fn byte_queue_preserves_tab_ansi_and_utf8_byte_order() {
    // Windows raw mode 一次读取可返回 Tab / ANSI 序列 / UTF-8 多字节，
    // ByteQueue 必须按原字节序逐字节交付 parse_key，且仅在缓冲区空时补充。
    let chunk = b"g\t\x1b[A\xe4\xbd\xa0\r";
    let mut queue = ByteQueue::new();
    queue.push(chunk);
    assert_eq!(queue.len(), chunk.len());
    let mut bytes = Vec::new();
    while let Some(byte) = queue.pop() {
        bytes.push(byte);
    }
    assert_eq!(bytes, chunk.to_vec());
    assert!(queue.is_empty());
    assert_eq!(queue.pop(), None);
}

#[test]
fn byte_queue_pop_or_fill_only_refills_when_empty() {
    let mut queue = ByteQueue::new();
    let mut fills = 0_usize;
    let source = b"ab\t\r";
    let mut pos = 0;
    fn next(queue: &mut ByteQueue, fills: &mut usize, source: &[u8], pos: &mut usize) -> Option<u8> {
        queue.pop_or_fill(|chunk| {
            *fills += 1;
            let count = source[*pos..].len().min(chunk.len());
            chunk[..count].copy_from_slice(&source[*pos..*pos + count]);
            *pos += count;
            (count > 0).then_some(count)
        })
    }
    assert_eq!(next(&mut queue, &mut fills, source, &mut pos), Some(b'a'));
    assert_eq!(fills, 1);
    assert_eq!(next(&mut queue, &mut fills, source, &mut pos), Some(b'b'));
    assert_eq!(next(&mut queue, &mut fills, source, &mut pos), Some(b'\t'));
    assert_eq!(next(&mut queue, &mut fills, source, &mut pos), Some(b'\r'));
    assert_eq!(fills, 1, "已缓冲字节不应触发再次填充");
    assert_eq!(next(&mut queue, &mut fills, source, &mut pos), None);
    assert_eq!(fills, 2);
}

#[test]
fn candidate_layout_respects_column_widths_20_40_80_120() {
    let candidates: Vec<String> = [
        "gamemode", "gamerule", "give", "help", "list", "op", "deop", "say", "stop", "time",
        "tps", "weather",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let mut line_counts = Vec::new();
    for width in [20, 40, 80, 120] {
        let lines = format_candidates_for_width(&candidates, width);
        assert!(!lines.is_empty(), "width={width}");
        assert_eq!(lines, qexed_line_editor::format_candidates(&candidates, width));
        for line in &lines {
            assert!(display_width(line) <= width, "width={width}, line={line:?}");
        }
        let joined = lines.join(" ");
        for candidate in &candidates {
            assert!(joined.contains(candidate.as_str()), "width={width} 缺少 {candidate}");
        }
        line_counts.push(lines.len());
    }
    assert!(
        line_counts[0] > line_counts[1]
            && line_counts[1] > line_counts[2]
            && line_counts[2] > line_counts[3],
        "列宽越宽应越少行: {line_counts:?}"
    );
}

#[test]
fn display_width_counts_cjk_and_ignores_ansi_and_combining_marks() {
    assert_eq!(display_width("你好"), 4);
    assert_eq!(display_width("\x1b[31m你好\x1b[0m"), 4);
    assert_eq!(display_width("e\u{0301}"), 1);
    assert_eq!(strip_ansi("\x1b]0;title\x07ok"), "ok");
    assert_eq!(strip_ansi("\x1b[2K\x1b[1;2Hyes"), "yes");

    let truncated = truncate_to_width("你好世界abcdef", 6);
    assert!(display_width(&truncated) <= 6);
    assert!(truncated.ends_with('…'), "{truncated:?}");
    assert_eq!(truncate_to_width("short", 10), "short");
    assert!(display_width(&truncate_to_width("你好世界", 1)) <= 1);
    assert_eq!(truncate_to_width("你好世界", 0), "");
}

#[test]
fn cjk_and_overlong_candidates_never_exceed_line_width() {
    let candidates: Vec<String> = vec![
        "你好世界".into(),
        "玩家名称".into(),
        "gamemode".into(),
        "x".repeat(120),
        "中文命令很长很长".into(),
        "a".into(),
    ];
    for width in [10, 19, 20, 40] {
        let lines = format_candidates_for_width(&candidates, width);
        assert!(!lines.is_empty(), "width={width}");
        for line in &lines {
            assert!(display_width(line) <= width, "width={width}, line={line:?}");
        }
    }
    assert!(format_candidates_for_width(&[], 20).is_empty());
    assert_eq!(format_candidates_for_width(&["abc".into()], 0), vec!["…".to_string()]);
}

#[test]
fn injected_width_controls_tab_listing_to_cols_minus_one() {
    for cols in [20_u16, 40, 80, 120] {
        let mut ed = editor_with_width("ga\t\t\r", MemoryWriter::ansi(), cols);
        assert_eq!(ed.read_line(), ReadOutcome::Line("gamemode ".to_string()));
        let output = ed.writer().text();
        let listing_lines: Vec<&str> = output
            .split("\r\n")
            .filter(|line| {
                ["adventure", "creative", "spectator", "survival"]
                    .iter()
                    .any(|name| line.contains(name))
            })
            .collect();
        assert!(!listing_lines.is_empty(), "cols={cols}, output={output:?}");
        for line in listing_lines {
            assert!(display_width(line) <= usize::from(cols - 1), "cols={cols}, line={line:?}");
        }
        if cols == 80 {
            assert!(output.contains("adventure  creative  spectator  survival"), "{output:?}");
        }
    }
}

#[test]
fn width_change_during_read_line_reflows_candidates_and_clears_old_rows() {
    let width = Arc::new(AtomicU16::new(80));
    let mut ed = resize_editor(
        [
            (Key::Char('g'), None),
            (Key::Char('a'), None),
            (Key::Tab, None),
            (Key::Tab, None),
            (Key::Unknown, Some(20)), // 等待按键期间窗口缩窄
            (Key::Enter, None),
        ],
        Arc::clone(&width),
        false,
        &["adventure", "creative", "spectator", "survival"],
    );
    assert_eq!(ed.read_line(), ReadOutcome::Line("ga".to_string()));
    let output = ed.writer().text();
    let old = "adventure  creative  spectator  survival";
    assert!(output.contains(old), "{output:?}");
    let after = output.rsplit_once(old).unwrap().1;
    assert!(after.contains("\x1b[1A"), "resize 应向上清理旧候选行: {after:?}");
    let narrow_lines: Vec<&str> = after
        .split("\r\n")
        .filter(|line| {
            ["adventure", "creative", "spectator", "survival"]
                .iter()
                .any(|name| line.contains(name))
        })
        .collect();
    assert!(narrow_lines.len() >= 2, "{after:?}");
    for line in narrow_lines {
        assert!(display_width(line) <= 19, "line={line:?}");
    }
}

#[test]
fn refresh_size_after_widening_relayouts_displayed_candidates() {
    let width = Arc::new(AtomicU16::new(20));
    let completer = fixed_completer(&["adventure", "creative", "spectator", "survival"]);
    let provider_width = Arc::clone(&width);
    let mut ed = LineEditor::new(MemoryReader::from_text(""), MemoryWriter::ansi(), "> ")
        .with_completer(completer)
        .with_width_provider(move || Some((provider_width.load(Ordering::Relaxed), 24)));
    for key in [Key::Char('a'), Key::Tab, Key::Tab] {
        assert_eq!(ed.feed_key(key), None);
    }
    let narrow = ed.writer().text();
    assert!(narrow.contains("adventure\r\ncreative\r\nspectator\r\nsurvival\r\n"), "{narrow:?}");
    for line in narrow.split("\r\n") {
        assert!(display_width(line) <= 19, "line={line:?}");
    }

    width.store(80, Ordering::Relaxed);
    ed.refresh_size();
    let output = ed.writer().text();
    let after = output.split_once("survival\r\n").unwrap().1;
    assert!(after.contains("\x1b[4A"), "变宽时应清理旧的 4 行候选: {after:?}");
    assert!(after.contains("adventure  creative  spectator  survival"), "{after:?}");
}

#[test]
fn overwide_input_redraw_clears_multiple_rows_and_positions_cursor_without_panic() {
    let mut ed = editor_with_width("", MemoryWriter::ansi(), 20);
    for _ in 0..60 {
        ed.feed_key(Key::Char('x'));
    }
    for _ in 0..30 {
        ed.feed_key(Key::Left);
    }
    ed.feed_key(Key::Char('中'));
    assert_eq!(ed.line(), format!("{}中{}", "x".repeat(30), "x".repeat(30)));
    let output = ed.writer().text();
    assert!(output.contains("\x1b[1B\r\x1b[2K"), "超宽输入需逐行清理: {output:?}");
    assert!(output.contains("\x1b[3A"), "超宽输入需从末行回到首行: {output:?}");
    assert!(output.contains("\x1b[13C"), "中文宽字符后的光标需按显示列定位: {output:?}");
    assert_eq!(
        ed.feed_key(Key::Enter),
        Some(ReadOutcome::Line(format!("{}中{}", "x".repeat(30), "x".repeat(30))))
    );
}

#[test]
fn unknown_width_falls_back_to_conservative_80_and_terminal_size_is_safe() {
    let mut ed = LineEditor::new(MemoryReader::from_text("\t\t\r"), MemoryWriter::ansi(), "> ")
        .with_completer(Arc::new(CompletionSpec::commands([
            "adventure", "creative", "spectator", "survival",
        ])))
        .with_width_provider(|| None);
    assert_eq!(ed.read_line(), ReadOutcome::Line(String::new()));
    assert!(ed.writer().text().contains("adventure  creative  spectator  survival"));
    assert_eq!(FALLBACK_COLUMNS, 80);
    assert!(terminal_size().is_none_or(|(cols, rows)| cols > 0 && rows > 0));
}

#[test]
fn minecraft_to_ansi_maps_all_16_colors_and_reset_case_insensitively() {
    let expected = [
        "30", "34", "32", "36", "31", "35", "33", "37", // §0..§7
        "90", "94", "92", "96", "91", "95", "93", "97", // §8..§f
    ];
    for (index, sgr) in expected.iter().enumerate() {
        let code = format!("{index:x}");
        for marker in ['§', '&'] {
            for text in [format!("{marker}{code}"), format!("{marker}{}", code.to_uppercase())] {
                assert_eq!(minecraft_to_ansi(&text), format!("\x1b[{sgr}m"), "text={text:?}");
            }
        }
    }
    for reset in ["§r", "&r", "§R", "&R"] {
        assert_eq!(minecraft_to_ansi(reset), "\x1b[0m", "reset={reset:?}");
    }
}

#[test]
fn minecraft_format_codes_combine_and_reset_with_colors() {
    assert_eq!(
        minecraft_to_ansi("§l§n§oHello§rWorld"),
        "\x1b[1m\x1b[4m\x1b[3mHello\x1b[0mWorld"
    );
    assert_eq!(
        minecraft_to_ansi("&a&k&m&nBoldish&r plain"),
        "\x1b[92m\x1b[8m\x1b[9m\x1b[4mBoldish\x1b[0m plain"
    );
    // 颜色码本身不清除格式，只有 r 复位（与 Minecraft 语义一致）。
    assert_eq!(minecraft_to_ansi("§l§cRed§r"), "\x1b[1m\x1b[91mRed\x1b[0m");
    assert_eq!(minecraft_to_ansi("&L&Ohi&R"), "\x1b[1m\x1b[3mhi\x1b[0m");
}

#[test]
fn non_format_codes_and_trailing_markers_are_preserved() {
    for text in ["§z", "§Z", "& ", "&g", "hello§", "a&", "§z§aok", "A&B", "&&a"] {
        let converted = minecraft_to_ansi(text);
        assert_eq!(strip_ansi(&converted), strip_formatting_codes(text), "text={text:?}");
    }
    assert_eq!(minecraft_to_ansi("§z"), "§z");
    assert_eq!(minecraft_to_ansi("& "), "& ");
    assert_eq!(minecraft_to_ansi("hello§"), "hello§");
    assert_eq!(minecraft_to_ansi("&&a"), "&\x1b[92m");
    assert_eq!(strip_formatting_codes("§a你好&r§z"), "你好§z");
}

#[test]
fn visible_width_ignores_ansi_and_minecraft_codes_and_counts_cjk_wide() {
    assert_eq!(visible_width("§a你好§r"), 4);
    assert_eq!(visible_width("\x1b[1;36m中文\x1b[0m"), 4);
    assert_eq!(visible_width("&eA&r"), 1);
    assert_eq!(visible_width("§l§n§oOK§r"), 2);
    assert_eq!(visible_width("e\u{0301}"), 1);
    assert_eq!(visible_width("§z"), 2, "非格式码 §z 属于可见文本");
    assert_eq!(
        visible_width(&minecraft_to_ansi("&c错误&r &a成功")),
        display_width("错误 成功")
    );
}

#[test]
fn disabled_color_emits_zero_color_sgr() {
    let completer = fixed_completer(&["adventure", "creative", "spectator", "survival"]);
    let mut ed = LineEditor::new(MemoryReader::from_text("\t\t\r"), MemoryWriter::ansi(), "> ")
        .with_completer(completer)
        .with_width_provider(|| Some((80, 24)))
        .with_color_enabled(false);
    assert_eq!(ed.read_line(), ReadOutcome::Line(String::new()));
    let output = ed.writer().text();
    assert!(!output.contains("\x1b[36m"), "{output:?}");
    assert!(!output.contains("\x1b[96m"), "{output:?}");
    assert!(!output.contains("\x1b[0m"), "{output:?}");
    assert!(output.contains("adventure  creative  spectator  survival"), "{output:?}");

    // 非 ANSI 输出汇即使开启着色也不得输出任何转义序列。
    let completer = fixed_completer(&["adventure", "creative", "spectator", "survival"]);
    let mut ed = LineEditor::new(MemoryReader::from_text("\t\t\r"), MemoryWriter::line_only(), "> ")
        .with_completer(completer)
        .with_width_provider(|| Some((80, 24)))
        .with_color_enabled(true);
    assert_eq!(ed.read_line(), ReadOutcome::Line(String::new()));
    assert!(!ed.writer().text().contains('\x1b'), "{:?}", ed.writer().text());
}

fn color_env_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    &LOCK
}

/// 在串行锁内临时清除 `NO_COLOR`，以便测试真实彩色输出路径（Rust 2024 需 unsafe 修改进程环境）。
fn with_color_env<T>(f: impl FnOnce() -> T) -> T {
    let _guard = color_env_lock().lock().unwrap_or_else(|err| err.into_inner());
    let saved = std::env::var_os("NO_COLOR");
    unsafe { std::env::remove_var("NO_COLOR") };
    let result = f();
    if let Some(value) = saved {
        unsafe { std::env::set_var("NO_COLOR", value) };
    }
    result
}

#[test]
fn colored_tui_prompt_and_candidates_fit_width_across_resize() {
    with_color_env(|| {
        let width = Arc::new(AtomicU16::new(40));
        let names = ["gamemode", "gamerule", "gamma", "gamble"];
        let mut ed = resize_editor(
            [
                (Key::Char('g'), None),
                (Key::Tab, None),
                (Key::Tab, None),
                (Key::Unknown, Some(20)),
                (Key::Enter, None),
            ],
            Arc::clone(&width),
            true,
            &names,
        );
        assert_eq!(ed.read_line(), ReadOutcome::Line("gam".to_string()));
        let output = ed.writer().text();
        assert!(output.contains("\x1b[36m> \x1b[0m"), "提示符应着色: {output:?}");
        assert!(output.contains("\x1b[96mgam\x1b[36m"), "公共前缀应高亮: {output:?}");

        let wide = output.rsplit_once("\x1b[1A").unwrap().1;
        let mut colored_lines = 0;
        for line in wide.split("\r\n") {
            let plain = strip_ansi(line);
            if names.iter().any(|name| plain.contains(name)) {
                colored_lines += 1;
                assert!(line.contains("\x1b[96mgam\x1b[36m"), "{line:?}");
                assert!(visible_width(line) <= 19, "缩窄后彩色行超宽: {line:?}");
            }
        }
        assert!(colored_lines >= 2, "缩窄后应按新列宽重排彩色候选: {wide:?}");
        let all_names: String = wide
            .split("\r\n")
            .map(strip_ansi)
            .collect::<Vec<_>>()
            .join(" ");
        for name in names {
            assert!(all_names.contains(name), "重排后缺少 {name}: {all_names:?}");
        }
    });
}

#[test]
fn no_color_env_disables_tui_colors_even_when_enabled() {
    let _guard = color_env_lock().lock().unwrap_or_else(|err| err.into_inner());
    let saved = std::env::var_os("NO_COLOR");
    unsafe { std::env::set_var("NO_COLOR", "1") };
    let completer = fixed_completer(&["gamemode", "gamerule"]);
    let mut ed = LineEditor::new(MemoryReader::from_text("\t\t\r"), MemoryWriter::ansi(), "> ")
        .with_completer(completer)
        .with_width_provider(|| Some((80, 24)))
        .with_color_enabled(true);
    assert_eq!(ed.read_line(), ReadOutcome::Line("game".to_string()));
    let output = ed.writer().text();
    assert!(!output.contains("\x1b[36m"), "{output:?}");
    assert!(!output.contains("\x1b[96m"), "{output:?}");
    if let Some(value) = saved {
        unsafe { std::env::set_var("NO_COLOR", value) };
    } else {
        unsafe { std::env::remove_var("NO_COLOR") };
    }
}
