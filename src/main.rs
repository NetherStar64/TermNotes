use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame, Terminal,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

// Pure-black terminal palette (orchid-purple headings, sky-blue inline code, crisp white bold)
const C_HEADING: Color = Color::Rgb(198, 120, 221);
const C_CODE: Color = Color::Rgb(115, 175, 255);
const C_BOLD: Color = Color::Rgb(245, 245, 248);
const C_TEXT: Color = Color::Rgb(210, 212, 218);
const C_ITALIC: Color = Color::Rgb(220, 222, 228);
const C_DIM: Color = Color::Rgb(110, 112, 122);
const C_BORDER: Color = Color::Rgb(56, 58, 66);
const C_AMBER: Color = Color::Rgb(235, 170, 75);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Sidebar,
    Reader,
}

struct NoteEntry {
    path: PathBuf,
    title: String,
    content: String,
}

struct App {
    notes_dir: PathBuf,
    notes: Vec<NoteEntry>,
    selected: usize,
    scroll: u16,
    show_sidebar: bool,
    focus: Focus,
    status_msg: Option<String>,
}

impl App {
    fn new(notes_dir: PathBuf) -> Self {
        let mut app = Self {
            notes_dir,
            notes: Vec::new(),
            selected: 0,
            scroll: 0,
            show_sidebar: true,
            focus: Focus::Reader,
            status_msg: None,
        };
        app.reload_notes();
        app
    }

    fn reload_notes(&mut self) {
        let prev_path = self.notes.get(self.selected).map(|n| n.path.clone());
        let mut loaded = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.notes_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("md") {
                    if let Ok(content) = fs::read_to_string(&path) {
                        let title = extract_title(&path, &content);
                        loaded.push(NoteEntry {
                            path,
                            title,
                            content,
                        });
                    }
                }
            }
        }
        loaded.sort_by(|a, b| a.path.file_name().cmp(&b.path.file_name()));
        self.notes = loaded;
        if let Some(prev) = prev_path {
            if let Some(idx) = self.notes.iter().position(|n| n.path == prev) {
                self.selected = idx;
            }
        }
        if self.selected >= self.notes.len() {
            self.selected = 0;
        }
    }

    fn current_note(&self) -> Option<&NoteEntry> {
        self.notes.get(self.selected)
    }

    fn next_note(&mut self) {
        if !self.notes.is_empty() {
            self.selected = (self.selected + 1) % self.notes.len();
            self.scroll = 0;
        }
    }

    fn prev_note(&mut self) {
        if !self.notes.is_empty() {
            self.selected = if self.selected == 0 {
                self.notes.len() - 1
            } else {
                self.selected - 1
            };
            self.scroll = 0;
        }
    }
}

fn extract_title(path: &Path, content: &str) -> String {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(h) = trimmed.strip_prefix("# ") {
            return h.trim().to_string();
        }
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string()
}

fn parse_notes_dir_from_config(text: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == "notes_dir" {
                let raw = v.trim();
                let unquoted = if raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2 {
                    raw[1..raw.len() - 1].replace("\\\\", "\\")
                } else if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
                    raw[1..raw.len() - 1].to_string()
                } else {
                    raw.to_string()
                };
                if !unquoted.is_empty() {
                    return Some(PathBuf::from(unquoted));
                }
            }
        }
    }
    None
}

fn find_config_notes_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(4) {
            candidates.push(anc.join("config.toml"));
        }
    }
    candidates.push(PathBuf::from("config.toml"));

    for cfg_path in candidates {
        if let Ok(text) = fs::read_to_string(&cfg_path) {
            if let Some(dir) = parse_notes_dir_from_config(&text) {
                return Some(dir);
            }
        }
    }
    None
}

fn resolve_notes_dir() -> PathBuf {
    if let Some(arg) = std::env::args().nth(1) {
        return PathBuf::from(arg);
    }
    if let Some(configured) = find_config_notes_dir() {
        return configured;
    }
    let direct = PathBuf::from("notes");
    if direct.exists() {
        return direct;
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(4) {
            let cand = anc.join("notes");
            if cand.exists() {
                return cand;
            }
        }
    }
    direct
}

fn main() -> io::Result<()> {
    let notes_dir = resolve_notes_dir();
    let mut app = App::new(notes_dir);

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    res
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> io::Result<()> {
    loop {
        terminal.draw(|f| draw_ui(f, app))?;

        if event::poll(Duration::from_millis(120))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    app.status_msg = None;
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                        KeyCode::Tab => {
                            if app.show_sidebar {
                                app.focus = match app.focus {
                                    Focus::Sidebar => Focus::Reader,
                                    Focus::Reader => Focus::Sidebar,
                                };
                            }
                        }
                        KeyCode::Char('b') => {
                            app.show_sidebar = !app.show_sidebar;
                            if !app.show_sidebar {
                                app.focus = Focus::Reader;
                            }
                        }
                        KeyCode::Char(']') => app.next_note(),
                        KeyCode::Char('[') => app.prev_note(),
                        KeyCode::Char('r') => {
                            app.reload_notes();
                            app.status_msg = Some("Reloaded vault".into());
                        }
                        KeyCode::Char('e') => {
                            if let Some(note) = app.current_note() {
                                let _ = Command::new("cmd")
                                    .args(["/C", "start", "", &note.path.to_string_lossy()])
                                    .spawn();
                                app.status_msg = Some("Opened in external editor".into());
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => match app.focus {
                            Focus::Sidebar => app.next_note(),
                            Focus::Reader => app.scroll = app.scroll.saturating_add(1),
                        },
                        KeyCode::Up | KeyCode::Char('k') => match app.focus {
                            Focus::Sidebar => app.prev_note(),
                            Focus::Reader => app.scroll = app.scroll.saturating_sub(1),
                        },
                        KeyCode::PageDown | KeyCode::Char(' ') => {
                            app.scroll = app.scroll.saturating_add(12);
                        }
                        KeyCode::PageUp => {
                            app.scroll = app.scroll.saturating_sub(12);
                        }
                        KeyCode::Home | KeyCode::Char('g') => {
                            app.scroll = 0;
                        }
                        KeyCode::Enter => {
                            if app.focus == Focus::Sidebar {
                                app.focus = Focus::Reader;
                            }
                        }
                        _ => {}
                    }
                }
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::ScrollDown => app.scroll = app.scroll.saturating_add(3),
                    MouseEventKind::ScrollUp => app.scroll = app.scroll.saturating_sub(3),
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

fn draw_ui(f: &mut Frame, app: &App) {
    let area = f.area();
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(2)])
        .split(area);

    if app.show_sidebar {
        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(32), Constraint::Min(40)])
            .split(root[0]);
        draw_sidebar(f, panes[0], app);
        draw_reader(f, panes[1], app);
    } else {
        draw_reader(f, root[0], app);
    }

    draw_footer(f, root[1], app);
}

fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars <= 1 {
        "…".to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

fn draw_sidebar(f: &mut Frame, area: Rect, app: &App) {
    let border_color = if app.focus == Focus::Sidebar {
        C_HEADING
    } else {
        C_BORDER
    };
    let max_title_w = area.width.saturating_sub(5) as usize;
    let items: Vec<ListItem> = app
        .notes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let prefix = if i == app.selected { " ▸ " } else { "   " };
            let style = if i == app.selected {
                Style::default().fg(C_HEADING).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(C_TEXT)
            };
            let title = truncate_ellipsis(&n.title, max_title_w);
            ListItem::new(Line::from(Span::styled(format!("{prefix}{title}"), style)))
        })
        .collect();

    let mut state = ListState::default();
    if !app.notes.is_empty() {
        state.select(Some(app.selected));
    }

    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(
                " Vault ",
                Style::default().fg(C_HEADING).add_modifier(Modifier::BOLD),
            ))
            .borders(Borders::RIGHT)
            .border_style(Style::default().fg(border_color)),
    );
    f.render_stateful_widget(list, area, &mut state);
}

fn draw_reader(f: &mut Frame, area: Rect, app: &App) {
    let inner = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(1),
    };

    let lines = if let Some(note) = app.current_note() {
        render_markdown(&note.content, inner.width.max(20) as usize)
    } else {
        vec![Line::from(Span::styled(
            format!("No .md files found in {}", app.notes_dir.display()),
            Style::default().fg(C_DIM),
        ))]
    };

    let para = Paragraph::new(lines).scroll((app.scroll, 0));
    f.render_widget(para, inner);
}

fn draw_footer(f: &mut Frame, area: Rect, app: &App) {
    let top_rule = "─".repeat(area.width as usize);
    let left_help =
        "  ↑/↓ scroll · [ / ] note · Tab focus · b sidebar · e edit · r reload · q quit";
    let right_badge = app.status_msg.as_deref().unwrap_or("TermNotes · vault");

    let pad = (area.width as usize)
        .saturating_sub(left_help.chars().count() + right_badge.chars().count() + 2);

    let lines = vec![
        Line::from(Span::styled(top_rule, Style::default().fg(C_BORDER))),
        Line::from(vec![
            Span::styled(left_help, Style::default().fg(C_DIM)),
            Span::raw(" ".repeat(pad)),
            Span::styled(right_badge, Style::default().fg(C_AMBER)),
            Span::raw("  "),
        ]),
    ];
    f.render_widget(Paragraph::new(lines), area);
}

/// Renders Markdown into styled `ratatui::text::Line`s with exact hanging-indent wrapping
/// for nested bullets, blockquotes, and razor-sharp aligned multi-line tables.
fn render_markdown(md: &str, max_width: usize) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let raw_lines: Vec<&str> = md.lines().collect();
    let mut i = 0usize;

    while i < raw_lines.len() {
        let line = raw_lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            out.push(Line::from(""));
            i += 1;
            continue;
        }

        // Horizontal rule
        if trimmed == "---" || trimmed == "***" {
            let rule = "─".repeat(max_width.clamp(12, 80));
            out.push(Line::from(Span::styled(
                rule,
                Style::default().fg(C_BORDER),
            )));
            i += 1;
            continue;
        }

        // Headings (#, ##, ###)
        if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            let spans = vec![Span::styled(
                h.to_string(),
                Style::default().fg(C_HEADING).add_modifier(Modifier::BOLD),
            )];
            out.extend(wrap_spans(&spans, max_width, Vec::new(), Vec::new()));
            i += 1;
            continue;
        }

        // Markdown table block -> multi-line wrapped aligned columns
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            let mut table_rows: Vec<Vec<String>> = Vec::new();
            while i < raw_lines.len() {
                let t = raw_lines[i].trim();
                if !(t.starts_with('|') && t.ends_with('|')) {
                    break;
                }
                let cells: Vec<String> = t
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_string())
                    .collect();
                let is_sep = cells.iter().all(|c| {
                    !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
                });
                if !is_sep {
                    table_rows.push(cells);
                }
                i += 1;
            }
            if !table_rows.is_empty() {
                render_table(&table_rows, max_width, &mut out);
            }
            continue;
        }

        // Blockquote (> ...) with hanging "│ " bar on every wrapped line
        if let Some(q) = trimmed.strip_prefix("> ") {
            let spans = parse_inline(q, Style::default().fg(C_TEXT));
            let bar = vec![Span::styled("│ ", Style::default().fg(C_HEADING))];
            out.extend(wrap_spans(&spans, max_width, bar.clone(), bar));
            i += 1;
            continue;
        }

        // Bullet items (- or *) with exact hanging indentation
        let indent_spaces = line.chars().take_while(|&c| c == ' ').count();
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let (first_prefix, cont_prefix) = if indent_spaces >= 2 {
                ("  • ", "    ")
            } else {
                ("• ", "  ")
            };
            let spans = parse_inline(rest, Style::default().fg(C_TEXT));
            out.extend(wrap_spans(
                &spans,
                max_width,
                vec![Span::styled(first_prefix, Style::default().fg(C_TEXT))],
                vec![Span::raw(cont_prefix)],
            ));
            i += 1;
            continue;
        }

        // Regular paragraph line
        let spans = parse_inline(trimmed, Style::default().fg(C_TEXT));
        out.extend(wrap_spans(&spans, max_width, Vec::new(), Vec::new()));
        i += 1;
    }

    out
}

fn trim_trailing_space_spans(spans: &mut Vec<Span<'static>>) {
    while let Some(last) = spans.last() {
        if last.content.chars().all(|c| c == ' ') {
            spans.pop();
        } else {
            break;
        }
    }
}

/// Word-wraps styled spans to `max_width`, applying `first_prefix` on line 0 and `cont_prefix`
/// on every wrapped continuation line, never leaving trailing spaces that break table alignment.
fn wrap_spans(
    spans: &[Span<'static>],
    max_width: usize,
    first_prefix: Vec<Span<'static>>,
    cont_prefix: Vec<Span<'static>>,
) -> Vec<Line<'static>> {
    let first_w: usize = first_prefix.iter().map(|s| s.content.chars().count()).sum();
    let cont_w: usize = cont_prefix.iter().map(|s| s.content.chars().count()).sum();

    let mut tokens: Vec<(String, Style, bool)> = Vec::new();
    for sp in spans {
        let mut cur = String::new();
        let mut in_space = false;
        for ch in sp.content.chars() {
            let is_sp = ch == ' ';
            if !cur.is_empty() && is_sp != in_space {
                tokens.push((std::mem::take(&mut cur), sp.style, in_space));
            }
            in_space = is_sp;
            cur.push(ch);
        }
        if !cur.is_empty() {
            tokens.push((cur, sp.style, in_space));
        }
    }

    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut cur_spans: Vec<Span<'static>> = first_prefix;
    let mut cur_len = first_w;
    let mut limit = max_width.max(first_w + 4);

    for (tok, style, is_sp) in tokens {
        let tok_len = tok.chars().count();
        let line_start_w = if lines.is_empty() { first_w } else { cont_w };
        if is_sp && cur_len == line_start_w {
            continue;
        }
        if !is_sp && cur_len + tok_len > limit && cur_len > line_start_w {
            trim_trailing_space_spans(&mut cur_spans);
            lines.push(Line::from(cur_spans));
            cur_spans = cont_prefix.clone();
            cur_len = cont_w;
            limit = max_width.max(cont_w + 4);
        } else if is_sp && cur_len + tok_len > limit {
            // Never push a space that would overflow the column width!
            continue;
        }
        cur_spans.push(Span::styled(tok, style));
        cur_len += tok_len;
    }

    trim_trailing_space_spans(&mut cur_spans);
    if !cur_spans.is_empty() || lines.is_empty() {
        lines.push(Line::from(cur_spans));
    }
    lines
}

/// Renders a multi-line wrapped Markdown table with exact column divider alignment.
fn render_table(rows: &[Vec<String>], max_width: usize, out: &mut Vec<Line<'static>>) {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return;
    }

    let mut widths = vec![6usize; cols];
    for row in rows {
        for (c, cell) in row.iter().enumerate() {
            let plain_len = strip_md_markers(cell).chars().count();
            widths[c] = widths[c].max(plain_len);
        }
    }
    let sep_overhead = (cols.saturating_sub(1)) * 3; // " │ "
    let avail = max_width.saturating_sub(sep_overhead).max(cols * 8);
    let total: usize = widths.iter().sum();
    if total > avail {
        widths[0] = widths[0].min(18);
        let rem_avail = avail.saturating_sub(widths[0]);
        let rem_total: usize = widths[1..].iter().sum::<usize>().max(1);
        for w in &mut widths[1..] {
            *w = ((*w * rem_avail) / rem_total).max(12);
        }
    }

    for (r_idx, row) in rows.iter().enumerate() {
        let base = if r_idx == 0 {
            Style::default().fg(C_HEADING).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(C_TEXT)
        };

        let wrapped_cols: Vec<Vec<Line<'static>>> = (0..cols)
            .map(|c| {
                let cell = row.get(c).map(|s| s.as_str()).unwrap_or("");
                let spans = parse_inline(cell, base);
                wrap_spans(&spans, widths[c], Vec::new(), Vec::new())
            })
            .collect();
        let row_height = wrapped_cols.iter().map(|v| v.len()).max().unwrap_or(1);

        for line_idx in 0..row_height {
            let mut row_spans: Vec<Span<'static>> = Vec::new();
            for c in 0..cols {
                let cell_line = wrapped_cols[c].get(line_idx);
                let mut used_w = 0usize;
                if let Some(cl) = cell_line {
                    for sp in &cl.spans {
                        used_w += sp.content.chars().count();
                        row_spans.push(sp.clone());
                    }
                }
                let pad = widths[c].saturating_sub(used_w);
                if pad > 0 {
                    row_spans.push(Span::raw(" ".repeat(pad)));
                }
                if c + 1 < cols {
                    row_spans.push(Span::styled(" │ ", Style::default().fg(C_BORDER)));
                }
            }
            out.push(Line::from(row_spans));
        }

        if r_idx == 0 {
            let sep: String = widths
                .iter()
                .map(|&w| "─".repeat(w))
                .collect::<Vec<_>>()
                .join("─┼─");
            out.push(Line::from(Span::styled(sep, Style::default().fg(C_BORDER))));
        } else if r_idx + 1 < rows.len() {
            let sep: String = widths
                .iter()
                .map(|&w| " ".repeat(w))
                .collect::<Vec<_>>()
                .join(" │ ");
            out.push(Line::from(Span::styled(sep, Style::default().fg(C_BORDER))));
        }
    }
}

fn strip_md_markers(s: &str) -> String {
    s.replace("**", "").replace(['`', '*'], "")
}

/// Parses inline `` `code` ``, `**bold**`, and `*italic*` into styled Spans.
fn parse_inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut buf = String::new();

    while i < chars.len() {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                if !buf.is_empty() {
                    spans.push(Span::styled(std::mem::take(&mut buf), base));
                }
                let code: String = chars[i + 1..i + 1 + end].iter().collect();
                spans.push(Span::styled(code, Style::default().fg(C_CODE)));
                i += end + 2;
                continue;
            }
        }

        // Bold: **...**
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(rel_end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&k| chars[k] == '*' && chars[k + 1] == '*')
            {
                if !buf.is_empty() {
                    spans.push(Span::styled(std::mem::take(&mut buf), base));
                }
                let inner: String = chars[i + 2..rel_end].iter().collect();
                let bold_style = Style::default().fg(C_BOLD).add_modifier(Modifier::BOLD);
                spans.extend(parse_inline(&inner, bold_style));
                i = rel_end + 2;
                continue;
            }
        }

        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '*') {
                if end > 0 {
                    if !buf.is_empty() {
                        spans.push(Span::styled(std::mem::take(&mut buf), base));
                    }
                    let inner: String = chars[i + 1..i + 1 + end].iter().collect();
                    spans.push(Span::styled(
                        inner,
                        Style::default().fg(C_ITALIC).add_modifier(Modifier::ITALIC),
                    ));
                    i += end + 2;
                    continue;
                }
            }
        }

        buf.push(chars[i]);
        i += 1;
    }

    if !buf.is_empty() {
        spans.push(Span::styled(buf, base));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_column_dividers_align_exactly() {
        let md = "| Level | Typical Skill | Roadmap |\n| --- | --- | --- |\n| **Grades 1–2** | Early beginner · simple melodies, 1–2 sharp/flat keys, fixed hand positions. | — |\n";
        let lines = render_markdown(md, 78);
        let pipe_positions: Vec<Vec<usize>> = lines
            .iter()
            .filter_map(|l| {
                let s: String = l.spans.iter().map(|sp| sp.content.as_ref()).collect();
                if s.contains('│') {
                    Some(
                        s.chars()
                            .enumerate()
                            .filter_map(|(idx, c)| if c == '│' { Some(idx) } else { None })
                            .collect(),
                    )
                } else {
                    None
                }
            })
            .collect();
        assert!(pipe_positions.len() >= 2);
        for pos in &pipe_positions {
            assert_eq!(
                pos, &pipe_positions[0],
                "All │ dividers must align identically"
            );
        }
    }

    #[test]
    fn parses_notes_dir_from_config_toml() {
        let cfg = "# TermNotes configuration\nnotes_dir = \"C:\\\\Users\\\\joach\\\\Documents\\\\Programming\\\\!Notes\"\n";
        assert_eq!(
            parse_notes_dir_from_config(cfg),
            Some(PathBuf::from(
                r"C:\Users\joach\Documents\Programming\!Notes"
            ))
        );
    }
}
