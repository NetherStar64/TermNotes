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
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

// Pure-black terminal palette (orchid-purple headings, sky-blue inline code, crisp white bold)
const C_HEADING: Color = Color::Rgb(198, 120, 221);
const C_H4: Color = Color::Rgb(166, 152, 232);
const C_CODE: Color = Color::Rgb(115, 175, 255);
const C_CODE_TEXT: Color = Color::Rgb(168, 204, 245);
const C_BOLD: Color = Color::Rgb(245, 245, 248);
const C_TEXT: Color = Color::Rgb(210, 212, 218);
const C_ITALIC: Color = Color::Rgb(220, 222, 228);
const C_DIM: Color = Color::Rgb(110, 112, 122);
const C_BORDER: Color = Color::Rgb(56, 58, 66);
const C_AMBER: Color = Color::Rgb(235, 170, 75);
const C_MATH: Color = Color::Rgb(229, 192, 123);
const C_GREEN: Color = Color::Rgb(126, 204, 148);
const C_ROSE: Color = Color::Rgb(232, 116, 132);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Sidebar,
    Reader,
}

#[derive(Clone)]
struct NoteEntry {
    path: PathBuf,
    title: String,
    content: String,
}

#[derive(Clone)]
enum TreeRow {
    Folder {
        rel_path: PathBuf,
        name: String,
        depth: usize,
        expanded: bool,
    },
    Note {
        note_idx: usize,
        depth: usize,
    },
}

struct App {
    notes_dir: PathBuf,
    notes: Vec<NoteEntry>,
    collapsed_folders: HashSet<PathBuf>,
    tree_rows: Vec<TreeRow>,
    cursor_row: usize,
    active_note_idx: Option<usize>,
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
            collapsed_folders: HashSet::new(),
            tree_rows: Vec::new(),
            cursor_row: 0,
            active_note_idx: None,
            scroll: 0,
            show_sidebar: true,
            focus: Focus::Reader,
            status_msg: None,
        };
        app.reload_notes();
        app
    }

    fn reload_notes(&mut self) {
        let prev_path = self.current_note().map(|n| n.path.clone());
        self.notes.clear();
        self.tree_rows.clear();

        let root = self.notes_dir.clone();
        self.walk_dir(&root, Path::new(""), 0);

        // Restore previously open note if still present, else open first note
        if let Some(prev) = prev_path {
            if let Some(idx) = self.notes.iter().position(|n| n.path == prev) {
                self.active_note_idx = Some(idx);
            } else {
                self.active_note_idx = if self.notes.is_empty() { None } else { Some(0) };
            }
        } else {
            self.active_note_idx = if self.notes.is_empty() { None } else { Some(0) };
        }

        self.sync_cursor_to_active_note();
    }

    fn rebuild_tree(&mut self) {
        let active_path = self.current_note().map(|n| n.path.clone());
        let prev_cursor = self.cursor_row;
        self.notes.clear();
        self.tree_rows.clear();
        let root = self.notes_dir.clone();
        self.walk_dir(&root, Path::new(""), 0);
        if let Some(ap) = active_path {
            self.active_note_idx = self.notes.iter().position(|n| n.path == ap);
        }
        if !self.tree_rows.is_empty() {
            self.cursor_row = prev_cursor.min(self.tree_rows.len() - 1);
        } else {
            self.cursor_row = 0;
        }
    }

    fn walk_dir(&mut self, abs_dir: &Path, rel_dir: &Path, depth: usize) {
        let Ok(entries) = fs::read_dir(abs_dir) else {
            return;
        };
        let mut subdirs: Vec<PathBuf> = Vec::new();
        let mut md_files: Vec<PathBuf> = Vec::new();

        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if !name.starts_with('.') {
                    subdirs.push(p);
                }
            } else if p.extension().and_then(|s| s.to_str()) == Some("md") {
                md_files.push(p);
            }
        }

        subdirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        md_files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        // Render files in this directory first, then subfolders
        for path in md_files {
            if let Ok(content) = fs::read_to_string(&path) {
                let title = extract_title(&path, &content);
                let note_idx = self.notes.len();
                self.notes.push(NoteEntry {
                    path,
                    title,
                    content,
                });
                self.tree_rows.push(TreeRow::Note { note_idx, depth });
            }
        }

        for sub in subdirs {
            if !dir_contains_md(&sub) {
                continue;
            }
            let name = sub
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Folder")
                .to_string();
            let child_rel = rel_dir.join(&name);
            let expanded = !self.collapsed_folders.contains(&child_rel);
            self.tree_rows.push(TreeRow::Folder {
                rel_path: child_rel.clone(),
                name,
                depth,
                expanded,
            });
            if expanded {
                self.walk_dir(&sub, &child_rel, depth + 1);
            }
        }
    }

    fn sync_cursor_to_active_note(&mut self) {
        if let Some(active) = self.active_note_idx {
            if let Some(pos) = self
                .tree_rows
                .iter()
                .position(|r| matches!(r, TreeRow::Note { note_idx, .. } if *note_idx == active))
            {
                self.cursor_row = pos;
                return;
            }
        }
        if !self.tree_rows.is_empty() {
            self.cursor_row = self.cursor_row.min(self.tree_rows.len() - 1);
        } else {
            self.cursor_row = 0;
        }
    }

    fn current_note(&self) -> Option<&NoteEntry> {
        self.active_note_idx.and_then(|i| self.notes.get(i))
    }

    fn next_note(&mut self) {
        if self.notes.is_empty() {
            return;
        }
        let next = self
            .active_note_idx
            .map(|i| (i + 1) % self.notes.len())
            .unwrap_or(0);
        self.active_note_idx = Some(next);
        self.scroll = 0;
        self.sync_cursor_to_active_note();
    }

    fn prev_note(&mut self) {
        if self.notes.is_empty() {
            return;
        }
        let prev = match self.active_note_idx {
            Some(0) | None => self.notes.len() - 1,
            Some(i) => i - 1,
        };
        self.active_note_idx = Some(prev);
        self.scroll = 0;
        self.sync_cursor_to_active_note();
    }

    fn sidebar_down(&mut self) {
        if self.tree_rows.is_empty() {
            return;
        }
        self.cursor_row = (self.cursor_row + 1) % self.tree_rows.len();
        if let TreeRow::Note { note_idx, .. } = self.tree_rows[self.cursor_row] {
            self.active_note_idx = Some(note_idx);
            self.scroll = 0;
        }
    }

    fn sidebar_up(&mut self) {
        if self.tree_rows.is_empty() {
            return;
        }
        self.cursor_row = if self.cursor_row == 0 {
            self.tree_rows.len() - 1
        } else {
            self.cursor_row - 1
        };
        if let TreeRow::Note { note_idx, .. } = self.tree_rows[self.cursor_row] {
            self.active_note_idx = Some(note_idx);
            self.scroll = 0;
        }
    }

    fn toggle_selected_folder_or_open(&mut self) {
        let Some(row) = self.tree_rows.get(self.cursor_row).cloned() else {
            return;
        };
        match row {
            TreeRow::Folder {
                rel_path, expanded, ..
            } => {
                if expanded {
                    self.collapsed_folders.insert(rel_path);
                } else {
                    self.collapsed_folders.remove(&rel_path);
                }
                self.rebuild_tree();
            }
            TreeRow::Note { note_idx, .. } => {
                self.active_note_idx = Some(note_idx);
                self.scroll = 0;
                self.focus = Focus::Reader;
            }
        }
    }
}

fn dir_contains_md(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("md") {
            return true;
        }
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with('.') && dir_contains_md(&p) {
                return true;
            }
        }
    }
    false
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
                            Focus::Sidebar => app.sidebar_down(),
                            Focus::Reader => app.scroll = app.scroll.saturating_add(1),
                        },
                        KeyCode::Up | KeyCode::Char('k') => match app.focus {
                            Focus::Sidebar => app.sidebar_up(),
                            Focus::Reader => app.scroll = app.scroll.saturating_sub(1),
                        },
                        KeyCode::Right | KeyCode::Left if app.focus == Focus::Sidebar => {
                            app.toggle_selected_folder_or_open();
                        }
                        KeyCode::PageDown => {
                            app.scroll = app.scroll.saturating_add(12);
                        }
                        KeyCode::Char(' ') => match app.focus {
                            Focus::Sidebar => app.toggle_selected_folder_or_open(),
                            Focus::Reader => app.scroll = app.scroll.saturating_add(12),
                        },
                        KeyCode::PageUp => {
                            app.scroll = app.scroll.saturating_sub(12);
                        }
                        KeyCode::Home | KeyCode::Char('g') => {
                            app.scroll = 0;
                        }
                        KeyCode::Enter => {
                            if app.focus == Focus::Sidebar {
                                app.toggle_selected_folder_or_open();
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
            .constraints([Constraint::Length(34), Constraint::Min(40)])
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
    let inner_w = area.width.saturating_sub(2) as usize;
    let items: Vec<ListItem> = app
        .tree_rows
        .iter()
        .enumerate()
        .map(|(row_idx, row)| match row {
            TreeRow::Folder {
                name,
                depth,
                expanded,
                ..
            } => {
                let indent = "  ".repeat(*depth);
                let icon = if *expanded { "▾ " } else { "▸ " };
                let is_cur = app.focus == Focus::Sidebar && row_idx == app.cursor_row;
                let style = if is_cur {
                    Style::default().fg(C_AMBER).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(C_CODE).add_modifier(Modifier::BOLD)
                };
                let max_name = inner_w.saturating_sub(indent.len() + 3);
                let label = format!(" {indent}{icon}{}", truncate_ellipsis(name, max_name));
                ListItem::new(Line::from(Span::styled(label, style)))
            }
            TreeRow::Note { note_idx, depth } => {
                let indent = "  ".repeat(*depth);
                let is_active = app.active_note_idx == Some(*note_idx);
                let is_cur = app.focus == Focus::Sidebar && row_idx == app.cursor_row;
                let marker = if is_active { "▸ " } else { "  " };
                let style = if is_active || is_cur {
                    Style::default().fg(C_HEADING).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(C_TEXT)
                };
                let title = &app.notes[*note_idx].title;
                let max_title = inner_w.saturating_sub(indent.len() + 3);
                let label = format!(" {indent}{marker}{}", truncate_ellipsis(title, max_title));
                ListItem::new(Line::from(Span::styled(label, style)))
            }
        })
        .collect();

    let mut state = ListState::default();
    if !app.tree_rows.is_empty() {
        state.select(Some(app.cursor_row));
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
        "  ↑/↓ scroll · [ / ] note · Tab focus · Enter fold · b sidebar · e edit · r reload · q quit";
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

fn callout_style(kind: &str) -> Option<(&'static str, Color)> {
    match kind {
        "[!NOTE]" => Some(("NOTE", C_CODE)),
        "[!TIP]" => Some(("TIP", C_GREEN)),
        "[!IMPORTANT]" => Some(("IMPORTANT", C_HEADING)),
        "[!WARNING]" => Some(("WARNING", C_AMBER)),
        "[!CAUTION]" => Some(("CAUTION", C_ROSE)),
        _ => None,
    }
}

fn parse_ordered_list_prefix(trimmed: &str) -> Option<(&str, &str)> {
    let dot_pos = trimmed.find(". ")?;
    if dot_pos == 0 || dot_pos > 4 {
        return None;
    }
    let num_part = &trimmed[..dot_pos];
    if num_part.chars().all(|c| c.is_ascii_digit()) {
        Some((&trimmed[..dot_pos + 2], &trimmed[dot_pos + 2..]))
    } else {
        None
    }
}

/// Renders Markdown into styled `ratatui::text::Line`s with exact hanging-indent wrapping
/// for nested bullets, ordered lists, fenced code blocks, callouts, H1–H5, links, and tables.
fn render_markdown(md: &str, max_width: usize) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let raw_lines: Vec<&str> = md.lines().collect();
    let mut i = 0usize;
    let mut active_callout_color: Option<Color> = None;

    while i < raw_lines.len() {
        let line = raw_lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            active_callout_color = None;
            out.push(Line::from(""));
            i += 1;
            continue;
        }

        // Display math block: $$...$$ (single-line or multi-line)
        if let Some(after_open) = trimmed.strip_prefix("$$") {
            active_callout_color = None;
            let mut math_body = String::new();
            if let Some(inline_body) = after_open.strip_suffix("$$") {
                if !after_open.is_empty() && after_open.len() >= 2 {
                    math_body.push_str(inline_body.trim());
                    i += 1;
                } else {
                    i += 1;
                    while i < raw_lines.len() {
                        let ml = raw_lines[i].trim();
                        if ml.ends_with("$$") {
                            let part = ml.trim_end_matches("$$").trim();
                            if !part.is_empty() {
                                if !math_body.is_empty() {
                                    math_body.push(' ');
                                }
                                math_body.push_str(part);
                            }
                            i += 1;
                            break;
                        }
                        if !ml.is_empty() {
                            if !math_body.is_empty() {
                                math_body.push(' ');
                            }
                            math_body.push_str(ml);
                        }
                        i += 1;
                    }
                }
            } else {
                if !after_open.trim().is_empty() {
                    math_body.push_str(after_open.trim());
                }
                i += 1;
                while i < raw_lines.len() {
                    let ml = raw_lines[i].trim();
                    if ml.ends_with("$$") {
                        let part = ml.trim_end_matches("$$").trim();
                        if !part.is_empty() {
                            if !math_body.is_empty() {
                                math_body.push(' ');
                            }
                            math_body.push_str(part);
                        }
                        i += 1;
                        break;
                    }
                    if !ml.is_empty() {
                        if !math_body.is_empty() {
                            math_body.push(' ');
                        }
                        math_body.push_str(ml);
                    }
                    i += 1;
                }
            }
            render_display_math(&math_body, max_width, &mut out);
            continue;
        }

        // Fenced code block (```lang ... ```)
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            active_callout_color = None;
            let lang = fence_rest.trim();
            if !lang.is_empty() {
                out.push(Line::from(vec![
                    Span::styled("╭─ ", Style::default().fg(C_BORDER)),
                    Span::styled(lang.to_string(), Style::default().fg(C_DIM)),
                ]));
            }
            i += 1;
            while i < raw_lines.len() {
                let code_line = raw_lines[i];
                if code_line.trim().starts_with("```") {
                    i += 1;
                    break;
                }
                let bar = vec![Span::styled("│ ", Style::default().fg(C_BORDER))];
                let code_span = vec![Span::styled(
                    code_line.to_string(),
                    Style::default().fg(C_CODE_TEXT),
                )];
                out.extend(wrap_code_line(&code_span, max_width, bar.clone(), bar));
                i += 1;
            }
            continue;
        }

        // Horizontal rule
        if trimmed == "---" || trimmed == "***" {
            active_callout_color = None;
            let rule = "─".repeat(max_width.clamp(12, 80));
            out.push(Line::from(Span::styled(
                rule,
                Style::default().fg(C_BORDER),
            )));
            i += 1;
            continue;
        }

        // Headings: H4/H5 (soft lavender-blue) and H1/H2/H3 (orchid-purple bold)
        if let Some(h) = trimmed
            .strip_prefix("##### ")
            .or_else(|| trimmed.strip_prefix("#### "))
        {
            active_callout_color = None;
            let spans = parse_inline(h, Style::default().fg(C_H4).add_modifier(Modifier::BOLD));
            out.extend(wrap_spans(&spans, max_width, Vec::new(), Vec::new()));
            i += 1;
            continue;
        }
        if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            active_callout_color = None;
            let spans = parse_inline(
                h,
                Style::default().fg(C_HEADING).add_modifier(Modifier::BOLD),
            );
            out.extend(wrap_spans(&spans, max_width, Vec::new(), Vec::new()));
            i += 1;
            continue;
        }

        // Markdown table block -> multi-line wrapped aligned columns
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            active_callout_color = None;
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

        // Blockquotes & GitHub Callout Boxes (> [!NOTE], > [!IMPORTANT], > [!WARNING], > [!TIP])
        if let Some(q_raw) = trimmed.strip_prefix('>').map(|s| s.trim_start()) {
            let first_tok = q_raw.split_whitespace().next().unwrap_or("");
            if let Some((label, color)) = callout_style(first_tok) {
                active_callout_color = Some(color);
                let rest = q_raw[first_tok.len()..].trim();
                let mut header_spans = vec![
                    Span::styled("│ ", Style::default().fg(color)),
                    Span::styled(
                        label.to_string(),
                        Style::default().fg(color).add_modifier(Modifier::BOLD),
                    ),
                ];
                if !rest.is_empty() {
                    header_spans.push(Span::styled("  ", Style::default().fg(C_TEXT)));
                    header_spans.extend(parse_inline(rest, Style::default().fg(C_TEXT)));
                }
                out.push(Line::from(header_spans));
                i += 1;
                continue;
            }

            let bar_color = active_callout_color.unwrap_or(C_HEADING);
            let bar = vec![Span::styled("│ ", Style::default().fg(bar_color))];
            if q_raw.is_empty() {
                out.push(Line::from(bar));
            } else {
                let spans = parse_inline(q_raw, Style::default().fg(C_TEXT));
                out.extend(wrap_spans(&spans, max_width, bar.clone(), bar));
            }
            i += 1;
            continue;
        } else {
            active_callout_color = None;
        }

        // Ordered list items (1. , 2. , nested 1. ) with exact hanging indent
        let indent_spaces = line.chars().take_while(|&c| c == ' ').count();
        if let Some((num_prefix, rest)) = parse_ordered_list_prefix(trimmed) {
            let level_pad = " ".repeat((indent_spaces / 2) * 2);
            let first = format!("{level_pad}{num_prefix}");
            let cont = " ".repeat(first.chars().count());
            let spans = parse_inline(rest, Style::default().fg(C_TEXT));
            out.extend(wrap_spans(
                &spans,
                max_width,
                vec![Span::styled(first, Style::default().fg(C_BOLD))],
                vec![Span::raw(cont)],
            ));
            i += 1;
            continue;
        }

        // Bullet items (- or *) with exact hanging indentation
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let level_pad = " ".repeat((indent_spaces / 2) * 2);
            let first = format!("{level_pad}• ");
            let cont = " ".repeat(first.chars().count());
            let spans = parse_inline(rest, Style::default().fg(C_TEXT));
            out.extend(wrap_spans(
                &spans,
                max_width,
                vec![Span::styled(first, Style::default().fg(C_TEXT))],
                vec![Span::raw(cont)],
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

/// Wraps a raw code line cleanly without collapsing leading indentation.
fn wrap_code_line(
    spans: &[Span<'static>],
    max_width: usize,
    first_prefix: Vec<Span<'static>>,
    cont_prefix: Vec<Span<'static>>,
) -> Vec<Line<'static>> {
    let pref_w: usize = first_prefix.iter().map(|s| s.content.chars().count()).sum();
    let avail = max_width.saturating_sub(pref_w).max(16);
    let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
    let style = spans
        .first()
        .map(|s| s.style)
        .unwrap_or_else(|| Style::default().fg(C_CODE_TEXT));

    if text.is_empty() {
        return vec![Line::from(first_prefix)];
    }

    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut idx = 0usize;
    while idx < chars.len() {
        let end = (idx + avail).min(chars.len());
        let chunk: String = chars[idx..end].iter().collect();
        let mut row = if lines.is_empty() {
            first_prefix.clone()
        } else {
            cont_prefix.clone()
        };
        row.push(Span::styled(chunk, style));
        lines.push(Line::from(row));
        idx = end;
    }
    lines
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
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // Inline LaTeX $...$ -> measure rendered Unicode length for exact table alignment!
        if chars[i] == '$' && (i + 1 < chars.len() && chars[i + 1] != '$') {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '$') {
                if end > 0 {
                    let raw_math: String = chars[i + 1..i + 1 + end].iter().collect();
                    out.push_str(&latex_to_unicode(&raw_math));
                    i += end + 2;
                    continue;
                }
            }
        }
        if chars[i] == '[' {
            if let Some(close_b) = chars[i + 1..].iter().position(|&c| c == ']') {
                let after = i + 1 + close_b + 1;
                if after < chars.len() && chars[after] == '(' {
                    if let Some(close_p) = chars[after + 1..].iter().position(|&c| c == ')') {
                        let label: String = chars[i + 1..i + 1 + close_b].iter().collect();
                        out.push_str(&label);
                        i = after + 1 + close_p + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.replace("**", "").replace(['`', '*'], "")
}

/// Parses inline `` `code` ``, `$math$`, `[links](url)`, `**bold**`, and `*italic*` into styled Spans.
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

        // Inline LaTeX math: $...$
        if chars[i] == '$' && (i + 1 < chars.len() && chars[i + 1] != '$') {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '$') {
                if end > 0 {
                    if !buf.is_empty() {
                        spans.push(Span::styled(std::mem::take(&mut buf), base));
                    }
                    let raw_math: String = chars[i + 1..i + 1 + end].iter().collect();
                    let rendered = latex_to_unicode(&raw_math);
                    let math_style = if base.add_modifier.contains(Modifier::BOLD) {
                        Style::default().fg(C_MATH).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(C_MATH)
                    };
                    spans.push(Span::styled(rendered, math_style));
                    i += end + 2;
                    continue;
                }
            }
        }

        // Inline Markdown link: [label](url) -> underlined sky-blue label
        if chars[i] == '[' {
            if let Some(close_b) = chars[i + 1..].iter().position(|&c| c == ']') {
                let after = i + 1 + close_b + 1;
                if after < chars.len() && chars[after] == '(' {
                    if let Some(close_p) = chars[after + 1..].iter().position(|&c| c == ')') {
                        if !buf.is_empty() {
                            spans.push(Span::styled(std::mem::take(&mut buf), base));
                        }
                        let label: String = chars[i + 1..i + 1 + close_b].iter().collect();
                        spans.push(Span::styled(
                            label,
                            Style::default()
                                .fg(C_CODE)
                                .add_modifier(Modifier::UNDERLINED),
                        ));
                        i = after + 1 + close_p + 1;
                        continue;
                    }
                }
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

/// Renders a `$$...$$` display math block, drawing a real 3-line stacked Unicode fraction
/// when a top-level `\frac{num}{den}` is present and fits within `max_width`.
fn render_display_math(raw: &str, max_width: usize, out: &mut Vec<Line<'static>>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }

    if let Some((lhs_raw, num_raw, den_raw, rhs_raw)) = split_top_level_frac(trimmed) {
        let lhs = latex_to_unicode(lhs_raw.trim());
        let num = latex_to_unicode(num_raw.trim());
        let den = latex_to_unicode(den_raw.trim());
        let rhs = latex_to_unicode(rhs_raw.trim());

        let lhs_str = if lhs.is_empty() {
            String::new()
        } else {
            format!("{lhs} ")
        };
        let rhs_str = if rhs.is_empty() {
            String::new()
        } else {
            format!(" {rhs}")
        };
        let frac_w = num.chars().count().max(den.chars().count()) + 2;
        let total_w = 4 + lhs_str.chars().count() + frac_w + rhs_str.chars().count();

        if total_w <= max_width {
            let lhs_pad = " ".repeat(lhs_str.chars().count());
            let num_left = (frac_w.saturating_sub(num.chars().count())) / 2;
            let den_left = (frac_w.saturating_sub(den.chars().count())) / 2;
            let bar = "─".repeat(frac_w);

            let bar_span = Span::styled("│ ", Style::default().fg(C_MATH));
            let math_st = Style::default().fg(C_MATH);

            out.push(Line::from(vec![
                bar_span.clone(),
                Span::raw(format!("  {lhs_pad}{}", " ".repeat(num_left))),
                Span::styled(num, math_st),
            ]));
            out.push(Line::from(vec![
                bar_span.clone(),
                Span::styled(format!("  {lhs_str}{bar}{rhs_str}"), math_st),
            ]));
            out.push(Line::from(vec![
                bar_span,
                Span::raw(format!("  {lhs_pad}{}", " ".repeat(den_left))),
                Span::styled(den, math_st),
            ]));
            return;
        }
    }

    let rendered = latex_to_unicode(trimmed);
    let bar = vec![Span::styled("│ ", Style::default().fg(C_MATH))];
    let spans = vec![Span::styled(rendered, Style::default().fg(C_MATH))];
    out.extend(wrap_spans(&spans, max_width, bar.clone(), bar));
}

fn read_brace_group(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut i = start;
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    if i >= chars.len() {
        return None;
    }
    if chars[i] != '{' {
        return Some((chars[i].to_string(), i + 1));
    }
    let mut depth = 0usize;
    let mut content = String::new();
    let mut j = i;
    while j < chars.len() {
        let ch = chars[j];
        if ch == '{' {
            if depth > 0 {
                content.push(ch);
            }
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some((content, j + 1));
            }
            content.push(ch);
        } else {
            content.push(ch);
        }
        j += 1;
    }
    Some((content, j))
}

fn split_top_level_frac(s: &str) -> Option<(String, String, String, String)> {
    let chars: Vec<char> = s.chars().collect();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '{' {
            depth += 1;
        } else if chars[i] == '}' {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && chars[i] == '\\' {
            let rest: String = chars[i..].iter().collect();
            if rest.starts_with(r"\frac") {
                let after_cmd = i + 5;
                if let Some((num, after_num)) = read_brace_group(&chars, after_cmd) {
                    if let Some((den, after_den)) = read_brace_group(&chars, after_num) {
                        let lhs: String = chars[..i].iter().collect();
                        let rhs: String = chars[after_den..].iter().collect();
                        return Some((lhs, num, den, rhs));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn to_superscript(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            ' ' => ' ',
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

fn to_subscript(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'h' => 'ₕ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'l' => 'ₗ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            ' ' => ' ',
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

/// Converts common LaTeX math expressions into clean, readable Unicode for terminal display.
fn latex_to_unicode(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' {
            i += 1;
            if i >= chars.len() {
                break;
            }
            // Single-char escapes (\%, \_, \, \; \: \! \{ \})
            if !chars[i].is_ascii_alphabetic() {
                match chars[i] {
                    '%' => out.push('%'),
                    '_' => out.push('_'),
                    '{' => out.push('{'),
                    '}' => out.push('}'),
                    ',' | ';' | ':' => out.push(' '),
                    '!' => {}
                    other => out.push(other),
                }
                i += 1;
                continue;
            }
            let cmd_start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let cmd: String = chars[cmd_start..i].iter().collect();
            match cmd.as_str() {
                "text" | "mathrm" | "mathbf" | "mathit" | "operatorname" | "mathcal" => {
                    if let Some((inner, next_i)) = read_brace_group(&chars, i) {
                        out.push_str(&latex_to_unicode(&inner));
                        i = next_i;
                    }
                }
                "frac" => {
                    if let Some((num, after_num)) = read_brace_group(&chars, i) {
                        if let Some((den, after_den)) = read_brace_group(&chars, after_num) {
                            out.push_str(&format!(
                                "({}) / ({})",
                                latex_to_unicode(&num),
                                latex_to_unicode(&den)
                            ));
                            i = after_den;
                        }
                    }
                }
                "sqrt" => {
                    if let Some((inner, next_i)) = read_brace_group(&chars, i) {
                        let u = latex_to_unicode(&inner);
                        if u.chars().count() == 1 {
                            out.push('√');
                            out.push_str(&u);
                        } else {
                            out.push_str(&format!("√({u})"));
                        }
                        i = next_i;
                    } else {
                        out.push('√');
                    }
                }
                "left" | "right" | "big" | "Big" | "bigl" | "bigr" => {}
                "times" => out.push('×'),
                "cdot" => out.push('·'),
                "pm" => out.push('±'),
                "mp" => out.push('∓'),
                "approx" => out.push('≈'),
                "neq" | "ne" => out.push('≠'),
                "le" | "leq" => out.push('≤'),
                "ge" | "geq" => out.push('≥'),
                "infty" => out.push('∞'),
                "sum" => out.push('∑'),
                "prod" => out.push('∏'),
                "int" => out.push('∫'),
                "partial" => out.push('∂'),
                "nabla" => out.push('∇'),
                "in" => out.push('∈'),
                "notin" => out.push('∉'),
                "subset" => out.push('⊂'),
                "subseteq" => out.push('⊆'),
                "cup" => out.push('∪'),
                "cap" => out.push('∩'),
                "to" | "rightarrow" => out.push('→'),
                "leftarrow" => out.push('←'),
                "leftrightarrow" => out.push('↔'),
                "Rightarrow" => out.push('⇒'),
                "Leftrightarrow" => out.push('⇔'),
                "forall" => out.push('∀'),
                "exists" => out.push('∃'),
                "equiv" => out.push('≡'),
                "propto" => out.push('∝'),
                "sim" => out.push('~'),
                "circ" => out.push('∘'),
                "dots" | "ldots" | "cdots" => out.push('…'),
                "alpha" => out.push('α'),
                "beta" => out.push('β'),
                "gamma" => out.push('γ'),
                "Gamma" => out.push('Γ'),
                "delta" => out.push('δ'),
                "Delta" => out.push('Δ'),
                "epsilon" | "varepsilon" => out.push('ε'),
                "zeta" => out.push('ζ'),
                "eta" => out.push('η'),
                "theta" | "vartheta" => out.push('θ'),
                "Theta" => out.push('Θ'),
                "lambda" => out.push('λ'),
                "Lambda" => out.push('Λ'),
                "mu" => out.push('μ'),
                "nu" => out.push('ν'),
                "xi" => out.push('ξ'),
                "pi" => out.push('π'),
                "Pi" => out.push('Π'),
                "rho" => out.push('ρ'),
                "sigma" => out.push('σ'),
                "Sigma" => out.push('Σ'),
                "tau" => out.push('τ'),
                "phi" | "varphi" => out.push('φ'),
                "Phi" => out.push('Φ'),
                "chi" => out.push('χ'),
                "psi" => out.push('ψ'),
                "Psi" => out.push('Ψ'),
                "omega" => out.push('ω'),
                "Omega" => out.push('Ω'),
                "log" | "ln" | "sin" | "cos" | "tan" | "exp" | "lim" | "min" | "max" | "arg" => {
                    out.push_str(&cmd);
                }
                _ => {
                    out.push_str(&cmd);
                }
            }
            continue;
        }

        if ch == '^' {
            if let Some((group, next_i)) = read_brace_group(&chars, i + 1) {
                let inner = latex_to_unicode(&group);
                if let Some(sup) = to_superscript(&inner) {
                    out.push_str(&sup);
                } else {
                    out.push('^');
                    out.push_str(&inner);
                }
                i = next_i;
                continue;
            }
        }

        if ch == '_' {
            if let Some((group, next_i)) = read_brace_group(&chars, i + 1) {
                let inner = latex_to_unicode(&group);
                if let Some(sub) = to_subscript(&inner) {
                    out.push_str(&sub);
                } else {
                    out.push('_');
                    out.push_str(&inner);
                }
                i = next_i;
                continue;
            }
        }

        if ch == '{' || ch == '}' {
            i += 1;
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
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

    #[test]
    fn renders_code_blocks_callouts_h4_ordered_lists_and_links() {
        let md = "#### Subheading\n\n> [!IMPORTANT]\n> Read [this guide](https://example.com) first.\n\n1. First item that wraps cleanly\n\n```rust\nlet x = 2 * 3 * 4;\n```\n";
        let lines = render_markdown(md, 60);
        let rendered: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(rendered.iter().any(|l| l == "Subheading"));
        assert!(rendered.iter().any(|l| l.contains("IMPORTANT")));
        assert!(rendered
            .iter()
            .any(|l| l.contains("this guide") && !l.contains("https://")));
        assert!(rendered.iter().any(|l| l.starts_with("1. First item")));
        assert!(rendered.iter().any(|l| l.contains("let x = 2 * 3 * 4;")));
    }

    #[test]
    fn renders_inline_and_display_latex_math() {
        assert_eq!(latex_to_unicode(r"R^2"), "R²");
        assert_eq!(latex_to_unicode(r"6.2\times 10^{-98}"), "6.2× 10⁻⁹⁸");
        assert_eq!(
            latex_to_unicode(r"H = -\sum p_i \log_2 p_i"),
            "H = -∑ pᵢ log₂ pᵢ"
        );
        assert_eq!(latex_to_unicode(r"T_0 \to \text{Wake}"), "T₀ → Wake");

        let display = r"$$\text{Snappiness}_{250\text{ms}} = \frac{\text{Actual}}{\text{Ideal}} \times 100\%$$";
        let lines = render_markdown(display, 80);
        let joined: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(joined.iter().any(|l| l.contains("Actual")));
        assert!(joined.iter().any(|l| l.contains("Ideal")));
        assert!(joined.iter().any(|l| l.contains("─")));
    }
}
