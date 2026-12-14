#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, RichText, Sense,
    Stroke, TextFormat, Vec2,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

// Exact pure-black Windows Terminal / Agy color palette (ZERO tinted boxes, ZERO pills)
const BG_PURE: Color32 = Color32::BLACK;
const BG_HIGHLIGHT: Color32 = Color32::from_rgb(76, 62, 24);
const C_HEADING: Color32 = Color32::from_rgb(198, 120, 221);
const C_H4: Color32 = Color32::from_rgb(166, 152, 232);
const C_CODE: Color32 = Color32::from_rgb(115, 175, 255);
const C_CODE_TEXT: Color32 = Color32::from_rgb(172, 206, 246);
const C_BOLD: Color32 = Color32::from_rgb(246, 246, 250);
const C_TEXT: Color32 = Color32::from_rgb(212, 214, 220);
const C_ITALIC: Color32 = Color32::from_rgb(222, 224, 230);
const C_DIM: Color32 = Color32::from_rgb(112, 114, 126);
const C_BORDER: Color32 = Color32::from_rgb(56, 58, 66);
const C_AMBER: Color32 = Color32::from_rgb(235, 170, 75);
const C_MATH: Color32 = Color32::from_rgb(229, 192, 123);
const C_GREEN: Color32 = Color32::from_rgb(126, 204, 148);
const C_ROSE: Color32 = Color32::from_rgb(232, 116, 132);

/// Exact Windows Terminal 12 pt (`12 * 96 / 72 = 16.0` logical px) uniform monospace size.
const TERM_SIZE: f32 = 16.0;

fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono_bold".into()))
}
fn font_italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono_italic".into()))
}
fn font_bold_italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono_bold_italic".into()))
}

fn setup_terminal_fonts_and_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Embed official Microsoft Cascadia Mono (exact Windows Terminal font!)
    fonts.font_data.insert(
        "term_reg".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/CascadiaMono-Regular.ttf")).into(),
    );
    fonts.font_data.insert(
        "term_bold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/CascadiaMono-Bold.ttf")).into(),
    );
    fonts.font_data.insert(
        "term_ital".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/CascadiaMono-Italic.ttf")).into(),
    );
    fonts.font_data.insert(
        "term_bi".to_owned(),
        FontData::from_static(include_bytes!(
            "../assets/fonts/CascadiaMono-BoldItalic.ttf"
        ))
        .into(),
    );

    let has_sym = if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("term_sym".to_owned(), FontData::from_owned(bytes).into());
        true
    } else {
        false
    };

    let install_chain = |fonts: &mut FontDefinitions, fam: FontFamily, primary: &str| {
        let entry = fonts.families.entry(fam).or_default();
        entry.insert(0, primary.to_owned());
        if has_sym {
            entry.push("term_sym".to_owned());
        }
    };

    install_chain(&mut fonts, FontFamily::Monospace, "term_reg");
    install_chain(&mut fonts, FontFamily::Proportional, "term_reg");
    install_chain(
        &mut fonts,
        FontFamily::Name("mono_bold".into()),
        "term_bold",
    );
    install_chain(
        &mut fonts,
        FontFamily::Name("mono_italic".into()),
        "term_ital",
    );
    install_chain(
        &mut fonts,
        FontFamily::Name("mono_bold_italic".into()),
        "term_bi",
    );

    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_PURE;
    visuals.window_fill = BG_PURE;
    visuals.extreme_bg_color = BG_PURE;
    visuals.faint_bg_color = BG_PURE;
    visuals.override_text_color = Some(C_TEXT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, C_BORDER);
    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(198, 120, 221, 70);
    visuals.clip_rect_margin = 0.0;
    ctx.set_visuals(visuals);
}

#[derive(Clone)]
struct NoteEntry {
    path: PathBuf,
    stem: String,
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

struct TermNotesGuiApp {
    notes_dir: PathBuf,
    notes: Vec<NoteEntry>,
    collapsed_folders: HashSet<PathBuf>,
    tree_rows: Vec<TreeRow>,
    active_note_idx: Option<usize>,
    /// Exact integer terminal line scroll offset (zero smooth pixel inertia!).
    scroll_lines: i32,
    max_scroll_lines: i32,
    /// Accumulates raw wheel/trackpad delta until a full discrete detent fires (±3 lines).
    wheel_accum: f32,
    show_sidebar: bool,
    status_msg: Option<String>,
    /// Tracks toggled state for Obsidian foldable callouts (`> [!success]-` / `> [!info]+`).
    callout_open: std::collections::HashMap<usize, bool>,
    pending_wikilink: Option<String>,
    capture_path: Option<PathBuf>,
    capture_frames: u8,
    capture_waiting: bool,
}

impl TermNotesGuiApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        notes_dir: PathBuf,
        capture_path: Option<PathBuf>,
    ) -> Self {
        setup_terminal_fonts_and_theme(&cc.egui_ctx);
        let mut app = Self {
            notes_dir,
            notes: Vec::new(),
            collapsed_folders: HashSet::new(),
            tree_rows: Vec::new(),
            active_note_idx: None,
            scroll_lines: 0,
            max_scroll_lines: 0,
            wheel_accum: 0.0,
            show_sidebar: true,
            status_msg: None,
            callout_open: std::collections::HashMap::new(),
            pending_wikilink: None,
            capture_path,
            capture_frames: 0,
            capture_waiting: false,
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

        if let Some(prev) = prev_path {
            self.active_note_idx = self.notes.iter().position(|n| n.path == prev).or_else(|| {
                if self.notes.is_empty() {
                    None
                } else {
                    Some(0)
                }
            });
        } else {
            self.active_note_idx = if self.notes.is_empty() { None } else { Some(0) };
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

        for path in md_files {
            if let Ok(content) = fs::read_to_string(&path) {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                let title = extract_title(&path, &content);
                let note_idx = self.notes.len();
                self.notes.push(NoteEntry {
                    path,
                    stem,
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

    fn current_note(&self) -> Option<&NoteEntry> {
        self.active_note_idx.and_then(|i| self.notes.get(i))
    }

    fn next_note(&mut self) {
        if !self.notes.is_empty() {
            self.active_note_idx = Some(
                self.active_note_idx
                    .map(|i| (i + 1) % self.notes.len())
                    .unwrap_or(0),
            );
            self.scroll_lines = 0;
            self.callout_open.clear();
        }
    }

    fn prev_note(&mut self) {
        if !self.notes.is_empty() {
            self.active_note_idx = Some(match self.active_note_idx {
                Some(0) | None => self.notes.len() - 1,
                Some(i) => i - 1,
            });
            self.scroll_lines = 0;
            self.callout_open.clear();
        }
    }

    fn open_wikilink(&mut self, target: &str) {
        let needle = target.trim().to_lowercase();
        if let Some(idx) = self.notes.iter().position(|n| {
            n.stem.to_lowercase() == needle
                || n.title.to_lowercase() == needle
                || n.stem.to_lowercase().contains(&needle)
        }) {
            self.active_note_idx = Some(idx);
            self.scroll_lines = 0;
            self.callout_open.clear();
            self.status_msg = Some(format!("Opened [[{target}]]"));
        } else {
            self.status_msg = Some(format!("Note not found: [[{target}]]"));
        }
    }
}

impl eframe::App for TermNotesGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Optional screenshot capture mode for layout verification
        if let Some(out_path) = self.capture_path.clone() {
            let mut captured = None;
            ctx.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Screenshot { image, .. } = ev {
                        captured = Some(image.clone());
                    }
                }
            });
            if let Some(img) = captured {
                if let Some(parent) = out_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = image::save_buffer(
                    &out_path,
                    &rgba,
                    img.width() as u32,
                    img.height() as u32,
                    image::ColorType::Rgba8,
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !self.capture_waiting {
                self.capture_frames += 1;
                if self.capture_frames >= 5 {
                    self.capture_waiting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::UserData::default(),
                    ));
                }
                ctx.request_repaint();
            }
        }

        // Keyboard & discrete line-snapped scroll shortcuts (exact Windows Terminal feel!)
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Q) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if i.key_pressed(egui::Key::B) {
                self.show_sidebar = !self.show_sidebar;
            }
            if i.key_pressed(egui::Key::OpenBracket) {
                self.prev_note();
            }
            if i.key_pressed(egui::Key::CloseBracket) {
                self.next_note();
            }
            if i.key_pressed(egui::Key::R) {
                self.reload_notes();
                self.status_msg = Some("Reloaded vault".into());
            }
            if i.key_pressed(egui::Key::E) {
                if let Some(note) = self.current_note() {
                    let _ = Command::new("cmd")
                        .args(["/C", "start", "", &note.path.to_string_lossy()])
                        .spawn();
                    self.status_msg = Some("Opened in external editor".into());
                }
            }
            if i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::J) {
                self.scroll_lines = (self.scroll_lines + 1).min(self.max_scroll_lines);
            }
            if i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::K) {
                self.scroll_lines = (self.scroll_lines - 1).max(0);
            }
            if i.key_pressed(egui::Key::PageDown) || i.key_pressed(egui::Key::Space) {
                self.scroll_lines = (self.scroll_lines + 12).min(self.max_scroll_lines);
            }
            if i.key_pressed(egui::Key::PageUp) {
                self.scroll_lines = (self.scroll_lines - 12).max(0);
            }
            if i.key_pressed(egui::Key::Home) || i.key_pressed(egui::Key::G) {
                self.scroll_lines = 0;
            }
            // Discrete terminal-detent scrolling: accumulate raw scroll delta and snap ONLY
            // in crisp 3-line jumps per full detent (zero smooth GUI gliding!)
            let wheel_y = i.raw_scroll_delta.y;
            if wheel_y.abs() > 0.0 {
                self.wheel_accum += wheel_y;
                const DETENT: f32 = 42.0;
                while self.wheel_accum >= DETENT {
                    self.scroll_lines = (self.scroll_lines - 3).clamp(0, self.max_scroll_lines);
                    self.wheel_accum -= DETENT;
                }
                while self.wheel_accum <= -DETENT {
                    self.scroll_lines = (self.scroll_lines + 3).clamp(0, self.max_scroll_lines);
                    self.wheel_accum += DETENT;
                }
            }
        });

        // Exact Windows Terminal cell dimensions (12pt Cascadia Mono: cell_w × row_h),
        // quantized to physical pixels so k * row_h never accumulates sub-pixel DPI rounding!
        let ppp = ctx.pixels_per_point();
        let raw_row_h = ctx.fonts(|f| f.row_height(&font_mono(TERM_SIZE)));
        let row_h = (raw_row_h * ppp).round() / ppp;
        let cell_w = ctx.fonts(|f| f.glyph_width(&font_mono(TERM_SIZE), 'M'));

        // Snap outer viewport to exact integer multiples of (cell_w, row_h), padding any remainder with pure #000000 black!
        let screen_rect = ctx.screen_rect();
        let total_cols = (screen_rect.width() / cell_w).floor().max(40.0);
        let total_rows = (screen_rect.height() / row_h).floor().max(12.0);
        let pad_x = ((screen_rect.width() - total_cols * cell_w) * 0.5)
            .floor()
            .max(0.0);
        let pad_y = ((screen_rect.height() - total_rows * row_h) * 0.5)
            .floor()
            .max(0.0);

        if pad_y > 0.0 {
            egui::TopBottomPanel::top("pad_top")
                .exact_height(pad_y)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(BG_PURE))
                .show(ctx, |_| {});
            egui::TopBottomPanel::bottom("pad_bottom")
                .exact_height(pad_y)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(BG_PURE))
                .show(ctx, |_| {});
        }
        if pad_x > 0.0 {
            egui::SidePanel::left("pad_left")
                .exact_width(pad_x)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(BG_PURE))
                .show(ctx, |_| {});
            egui::SidePanel::right("pad_right")
                .exact_width(pad_x)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(BG_PURE))
                .show(ctx, |_| {});
        }

        // Bottom 2-row TUI Footer (exact 2 * row_h: 1 rule row + 1 status row!)
        egui::TopBottomPanel::bottom("tui_footer")
            .exact_height(row_h * 2.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG_PURE).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.spacing_mut().interact_size.y = 0.0;
                let (rule_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
                ui.painter().line_segment(
                    [
                        Pos2::new(rule_rect.left(), rule_rect.center().y),
                        Pos2::new(rule_rect.right(), rule_rect.center().y),
                    ],
                    Stroke::new(1.0_f32, C_BORDER),
                );
                ui.horizontal(|ui| {
                    ui.add_space(cell_w * 2.0);
                    ui.label(
                        RichText::new(
                            "↑/↓ scroll · [ / ] note · b sidebar · e edit · r reload · q quit",
                        )
                        .font(font_mono(TERM_SIZE))
                        .color(C_DIM),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(cell_w * 2.0);
                        let badge = self.status_msg.as_deref().unwrap_or("TermNotes · vault");
                        ui.label(
                            RichText::new(badge)
                                .font(font_mono(TERM_SIZE))
                                .color(C_AMBER),
                        );
                    });
                });
            });

        // Left Vault Sidebar: exact 32 character columns wide!
        if self.show_sidebar {
            let mut toggle_folder: Option<PathBuf> = None;
            let mut select_note: Option<usize> = None;

            egui::SidePanel::left("vault_sidebar")
                .exact_width(cell_w * 32.0)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(BG_PURE)
                        .inner_margin(Margin {
                            left: cell_w as i8,
                            right: cell_w as i8,
                            top: 0,
                            bottom: 0,
                        })
                        .stroke(Stroke::new(1.0_f32, C_BORDER)),
                )
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().interact_size.y = 0.0;
                    ui.label(
                        RichText::new("Vault")
                            .font(font_bold(TERM_SIZE))
                            .line_height(Some(row_h))
                            .color(C_HEADING),
                    );

                    egui::ScrollArea::vertical()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.spacing_mut().interact_size.y = 0.0;
                            for row in &self.tree_rows {
                                match row {
                                    TreeRow::Folder {
                                        rel_path,
                                        name,
                                        depth,
                                        expanded,
                                    } => {
                                        let indent = *depth as f32 * (cell_w * 2.0);
                                        let icon = if *expanded { "▾ " } else { "▸ " };
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            ui.add_space(indent);
                                            let resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!("{icon}{name}"))
                                                        .font(font_bold(TERM_SIZE))
                                                        .line_height(Some(row_h))
                                                        .color(C_CODE),
                                                )
                                                .sense(Sense::click()),
                                            );
                                            if resp.clicked() {
                                                toggle_folder = Some(rel_path.clone());
                                            }
                                        });
                                    }
                                    TreeRow::Note { note_idx, depth } => {
                                        let indent = *depth as f32 * (cell_w * 2.0);
                                        let is_active = self.active_note_idx == Some(*note_idx);
                                        let marker = if is_active { "▸ " } else { "  " };
                                        let title = &self.notes[*note_idx].title;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            ui.add_space(indent);
                                            let label = truncate_ellipsis(
                                                title,
                                                27usize.saturating_sub(*depth * 2),
                                            );
                                            let resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!("{marker}{label}"))
                                                        .font(if is_active {
                                                            font_bold(TERM_SIZE)
                                                        } else {
                                                            font_mono(TERM_SIZE)
                                                        })
                                                        .line_height(Some(row_h))
                                                        .color(if is_active {
                                                            C_HEADING
                                                        } else {
                                                            C_TEXT
                                                        }),
                                                )
                                                .sense(Sense::click()),
                                            );
                                            if resp.clicked() {
                                                select_note = Some(*note_idx);
                                            }
                                        });
                                    }
                                }
                            }
                        });
                });

            if let Some(folder) = toggle_folder {
                if self.collapsed_folders.contains(&folder) {
                    self.collapsed_folders.remove(&folder);
                } else {
                    self.collapsed_folders.insert(folder);
                }
                self.reload_notes();
            }
            if let Some(idx) = select_note {
                self.active_note_idx = Some(idx);
                self.scroll_lines = 0;
                self.callout_open.clear();
            }
        }

        // Main Reader Pane: exact integer (cols * cell_w, rows * row_h), zero GUI scrollbar!
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_PURE).inner_margin(Margin {
                left: (cell_w * 2.0) as i8,
                right: (cell_w * 2.0) as i8,
                top: 0,
                bottom: 0,
            }))
            .show(ctx, |ui| {
                if let Some(note) = self.current_note().cloned() {
                    let mut clicked_wiki: Option<String> = None;
                    let avail = ui.available_size();
                    let full_cols_w = (avail.x / cell_w).floor().max(20.0) * cell_w;
                    let full_rows_h = (avail.y / row_h).floor().max(1.0) * row_h;
                    ui.allocate_ui(Vec2::new(full_cols_w, full_rows_h), |ui| {
                        let out = egui::ScrollArea::vertical()
                            .id_salt(&note.path)
                            .max_height(full_rows_h)
                            .enable_scrolling(false)
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .vertical_scroll_offset(self.scroll_lines as f32 * row_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.spacing_mut().interact_size.y = 0.0;
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                ui.set_max_width(full_cols_w);
                                let grid_origin_y = ui.cursor().top();
                                render_markdown_gui(
                                    ui,
                                    &note.content,
                                    row_h,
                                    grid_origin_y,
                                    &mut self.callout_open,
                                    &mut clicked_wiki,
                                );
                                ui.add_space(row_h * 2.0);
                            });
                        let overflow_px = (out.content_size.y - full_rows_h).max(0.0);
                        self.max_scroll_lines = (overflow_px / row_h).ceil() as i32;
                        self.scroll_lines = self.scroll_lines.clamp(0, self.max_scroll_lines);
                    });
                    if let Some(w) = clicked_wiki {
                        self.pending_wikilink = Some(w);
                    }
                } else {
                    ui.label(
                        RichText::new(format!(
                            "No .md files found in {}",
                            self.notes_dir.display()
                        ))
                        .font(font_mono(TERM_SIZE))
                        .color(C_DIM),
                    );
                }
            });

        if let Some(target) = self.pending_wikilink.take() {
            self.open_wikilink(&target);
        }
    }
}

// ============================================================================
// Rich TUI-Aesthetic Markdown & Math Renderer
// ============================================================================

/// Snaps the UI cursor to an exact integer multiple of `row_h` relative to `grid_origin_y`.
/// Tiny sub-row overshoots (<= 25% of a row from DPI pixel rounding) nudge back instead of
/// inserting a fake blank row; larger remainders pad forward to the next grid line.
fn snap_to_row_grid(ui: &mut egui::Ui, grid_origin_y: f32, row_h: f32) {
    let dy = ui.cursor().top() - grid_origin_y;
    if dy <= 0.0 || row_h <= 0.0 {
        return;
    }
    let rem = dy.rem_euclid(row_h);
    if rem <= 0.01 || (row_h - rem) <= 0.01 {
        return;
    }
    if rem <= row_h * 0.25 {
        ui.add_space(-rem);
    } else {
        ui.add_space(row_h - rem);
    }
}

fn render_markdown_gui(
    ui: &mut egui::Ui,
    md: &str,
    row_h: f32,
    grid_origin_y: f32,
    callout_open: &mut std::collections::HashMap<usize, bool>,
    clicked_wiki: &mut Option<String>,
) {
    let raw_lines: Vec<&str> = md.lines().collect();
    let mut i = 0usize;

    while i < raw_lines.len() {
        let line = raw_lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            ui.add_space(row_h);
            snap_to_row_grid(ui, grid_origin_y, row_h);
            i += 1;
            continue;
        }

        // Display math block: $$...$$
        if let Some(after_open) = trimmed.strip_prefix("$$") {
            let mut math_body = String::new();
            if let Some(inline_body) = after_open.strip_suffix("$$") {
                if !after_open.is_empty() && after_open.len() >= 2 {
                    math_body.push_str(inline_body.trim());
                    i += 1;
                } else {
                    i += 1;
                    collect_until_dollars(&raw_lines, &mut i, &mut math_body);
                }
            } else {
                if !after_open.trim().is_empty() {
                    math_body.push_str(after_open.trim());
                }
                i += 1;
                collect_until_dollars(&raw_lines, &mut i, &mut math_body);
            }
            render_display_math_gui(ui, &math_body, row_h);
            snap_to_row_grid(ui, grid_origin_y, row_h);
            continue;
        }

        // Fenced code block: flat terminal style (╭─ lang + │ code, exact row_h alignment!)
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            let lang = fence_rest.trim();
            i += 1;
            let mut code_lines = Vec::new();
            while i < raw_lines.len() {
                if raw_lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                code_lines.push(raw_lines[i]);
                i += 1;
            }
            if !lang.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(
                        RichText::new("╭─ ")
                            .font(font_mono(TERM_SIZE))
                            .line_height(Some(row_h))
                            .color(C_BORDER),
                    );
                    ui.label(
                        RichText::new(lang)
                            .font(font_mono(TERM_SIZE))
                            .line_height(Some(row_h))
                            .color(C_DIM),
                    );
                });
                snap_to_row_grid(ui, grid_origin_y, row_h);
            }
            let resp = egui::Frame::new()
                .fill(BG_PURE)
                .inner_margin(Margin {
                    left: 16,
                    right: 4,
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(code_lines.join("\n"))
                            .font(font_mono(TERM_SIZE))
                            .line_height(Some(row_h))
                            .color(C_CODE_TEXT),
                    );
                });
            let r = resp.response.rect;
            ui.painter().line_segment(
                [
                    Pos2::new(r.left() + 4.0, r.top()),
                    Pos2::new(r.left() + 4.0, r.bottom()),
                ],
                Stroke::new(1.5_f32, C_BORDER),
            );
            snap_to_row_grid(ui, grid_origin_y, row_h);
            continue;
        }

        // Horizontal rule (exact 1 terminal row high!)
        if trimmed == "---" || trimmed == "***" {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().min(760.0), row_h),
                Sense::hover(),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left(), rect.center().y),
                    Pos2::new(rect.right(), rect.center().y),
                ],
                Stroke::new(1.0_f32, C_BORDER),
            );
            snap_to_row_grid(ui, grid_origin_y, row_h);
            i += 1;
            continue;
        }

        // Headings H1–H5 (exact 12pt = 16px, zero extra sub-row padding!)
        if let Some((size, color, text)) = parse_heading(trimmed) {
            render_inline_flow(ui, text, size, row_h, color, true, clicked_wiki);
            snap_to_row_grid(ui, grid_origin_y, row_h);
            i += 1;
            continue;
        }

        // Markdown table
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
                render_table_gui(ui, &table_rows, row_h, grid_origin_y, clicked_wiki);
                snap_to_row_grid(ui, grid_origin_y, row_h);
            }
            continue;
        }

        // Blockquotes & GitHub/Obsidian Callout Boxes (> [!NOTE], > [!success]-, > ...)
        if trimmed.starts_with('>') {
            let block_id = i;
            let mut quote_lines: Vec<String> = Vec::new();
            while i < raw_lines.len() && raw_lines[i].trim().starts_with('>') {
                let stripped = raw_lines[i]
                    .trim()
                    .strip_prefix('>')
                    .unwrap_or("")
                    .trim_start()
                    .to_string();
                quote_lines.push(stripped);
                i += 1;
            }
            render_blockquote_or_callout(
                ui,
                block_id,
                &quote_lines,
                row_h,
                grid_origin_y,
                callout_open,
                clicked_wiki,
            );
            snap_to_row_grid(ui, grid_origin_y, row_h);
            continue;
        }

        // Task list items (- [ ] / - [x])
        let indent_spaces = line.chars().take_while(|&c| c == ' ').count();
        if let Some((checked, rest)) = trimmed
            .strip_prefix("- [ ] ")
            .map(|r| (false, r))
            .or_else(|| trimmed.strip_prefix("- [x] ").map(|r| (true, r)))
            .or_else(|| trimmed.strip_prefix("- [X] ").map(|r| (true, r)))
        {
            let indent = (indent_spaces / 2) as f32 * 20.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.spacing_mut().interact_size.y = 0.0;
                ui.add_space(indent);
                let (box_glyph, box_col) = if checked {
                    ("☑ ", C_GREEN)
                } else {
                    ("☐ ", C_DIM)
                };
                ui.label(
                    RichText::new(box_glyph)
                        .font(font_mono(TERM_SIZE))
                        .line_height(Some(row_h))
                        .color(box_col),
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().interact_size.y = 0.0;
                    let col = if checked { C_DIM } else { C_TEXT };
                    render_inline_flow(ui, rest, TERM_SIZE, row_h, col, false, clicked_wiki);
                });
            });
            snap_to_row_grid(ui, grid_origin_y, row_h);
            i += 1;
            continue;
        }

        // Ordered list (1. , 2. )
        if let Some((num_prefix, rest)) = parse_ordered_list_prefix(trimmed) {
            let indent = (indent_spaces / 2) as f32 * 20.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.spacing_mut().interact_size.y = 0.0;
                ui.add_space(indent);
                ui.label(
                    RichText::new(num_prefix)
                        .font(font_bold(TERM_SIZE))
                        .line_height(Some(row_h))
                        .color(C_BOLD),
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().interact_size.y = 0.0;
                    render_inline_flow(ui, rest, TERM_SIZE, row_h, C_TEXT, false, clicked_wiki);
                });
            });
            snap_to_row_grid(ui, grid_origin_y, row_h);
            i += 1;
            continue;
        }

        // Unordered bullet (- or *)
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let indent = (indent_spaces / 2) as f32 * 20.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.spacing_mut().interact_size.y = 0.0;
                ui.add_space(indent);
                ui.label(
                    RichText::new("• ")
                        .font(font_mono(TERM_SIZE))
                        .line_height(Some(row_h))
                        .color(C_TEXT),
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().interact_size.y = 0.0;
                    render_inline_flow(ui, rest, TERM_SIZE, row_h, C_TEXT, false, clicked_wiki);
                });
            });
            snap_to_row_grid(ui, grid_origin_y, row_h);
            i += 1;
            continue;
        }

        // Regular paragraph
        render_inline_flow(ui, trimmed, TERM_SIZE, row_h, C_TEXT, false, clicked_wiki);
        snap_to_row_grid(ui, grid_origin_y, row_h);
        i += 1;
    }
}

fn collect_until_dollars(raw_lines: &[&str], i: &mut usize, math_body: &mut String) {
    while *i < raw_lines.len() {
        let ml = raw_lines[*i].trim();
        if ml.ends_with("$$") {
            let part = ml.trim_end_matches("$$").trim();
            if !part.is_empty() {
                if !math_body.is_empty() {
                    math_body.push(' ');
                }
                math_body.push_str(part);
            }
            *i += 1;
            break;
        }
        if !ml.is_empty() {
            if !math_body.is_empty() {
                math_body.push(' ');
            }
            math_body.push_str(ml);
        }
        *i += 1;
    }
}

fn parse_heading(trimmed: &str) -> Option<(f32, Color32, &str)> {
    // Pure terminal feel: single uniform monospace size everywhere, differentiated by color & bold!
    if let Some(h) = trimmed
        .strip_prefix("### ")
        .or_else(|| trimmed.strip_prefix("## "))
        .or_else(|| trimmed.strip_prefix("# "))
    {
        Some((TERM_SIZE, C_HEADING, h))
    } else if let Some(h) = trimmed
        .strip_prefix("##### ")
        .or_else(|| trimmed.strip_prefix("#### "))
    {
        Some((TERM_SIZE, C_H4, h))
    } else {
        None
    }
}

fn parse_callout_header(tok: &str) -> Option<(&'static str, Color32, Option<bool>)> {
    let (base, fold) = if let Some(b) = tok.strip_suffix('-') {
        (b, Some(false)) // collapsed by default
    } else if let Some(b) = tok.strip_suffix('+') {
        (b, Some(true)) // expanded by default
    } else {
        (tok, None)
    };
    let lower = base.to_ascii_lowercase();
    let (label, color) = match lower.as_str() {
        "[!note]" | "[!info]" => ("NOTE", C_CODE),
        "[!tip]" | "[!hint]" => ("TIP", C_GREEN),
        "[!success]" | "[!check]" | "[!done]" => ("SUCCESS", C_GREEN),
        "[!question]" | "[!faq]" => ("QUESTION", C_AMBER),
        "[!important]" | "[!abstract]" | "[!summary]" => ("IMPORTANT", C_HEADING),
        "[!warning]" | "[!caution]" => ("WARNING", C_AMBER),
        "[!danger]" | "[!error]" | "[!bug]" => ("CAUTION", C_ROSE),
        "[!example]" => ("EXAMPLE", C_H4),
        _ => return None,
    };
    Some((label, color, fold))
}

fn render_blockquote_or_callout(
    ui: &mut egui::Ui,
    block_id: usize,
    lines: &[String],
    row_h: f32,
    grid_origin_y: f32,
    callout_open: &mut std::collections::HashMap<usize, bool>,
    clicked_wiki: &mut Option<String>,
) {
    if lines.is_empty() {
        return;
    }
    let first_tok = lines[0].split_whitespace().next().unwrap_or("");
    let (callout_meta, bar_color, start_idx) =
        if let Some((lbl, col, fold)) = parse_callout_header(first_tok) {
            (Some((lbl, fold)), col, 1usize)
        } else {
            (None, C_HEADING, 0usize)
        };

    let avail_w = ui.available_width();
    let content_w = (avail_w - 20.0).max(160.0);

    let resp = egui::Frame::new()
        .fill(BG_PURE)
        .inner_margin(Margin {
            left: 16,
            right: 4,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 0.0;
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.set_max_width(content_w);

            let mut show_body = true;
            if let Some((lbl, fold_default)) = callout_meta {
                let title_rest = lines[0][first_tok.len()..].trim();
                if let Some(default_open) = fold_default {
                    let is_open = *callout_open.entry(block_id).or_insert(default_open);
                    let arrow = if is_open { "▾ " } else { "▸ " };
                    let header_txt = if title_rest.is_empty() {
                        format!("{arrow}{lbl}")
                    } else {
                        format!("{arrow}{lbl} · {title_rest}")
                    };
                    let clicked = ui
                        .add(
                            egui::Label::new(
                                RichText::new(header_txt)
                                    .font(font_bold(TERM_SIZE))
                                    .line_height(Some(row_h))
                                    .color(bar_color),
                            )
                            .sense(Sense::click()),
                        )
                        .clicked();
                    if clicked {
                        callout_open.insert(block_id, !is_open);
                    }
                    show_body = is_open;
                } else {
                    let header_txt = if title_rest.is_empty() {
                        lbl.to_string()
                    } else {
                        format!("{lbl} · {title_rest}")
                    };
                    ui.label(
                        RichText::new(header_txt)
                            .font(font_bold(TERM_SIZE))
                            .line_height(Some(row_h))
                            .color(bar_color),
                    );
                }
            }

            if show_body {
                for ql in &lines[start_idx..] {
                    if ql.is_empty() {
                        ui.add_space(row_h);
                    } else {
                        render_inline_flow(ui, ql, TERM_SIZE, row_h, C_TEXT, false, clicked_wiki);
                    }
                    snap_to_row_grid(ui, grid_origin_y, row_h);
                }
            }
        });

    let r = resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(r.left() + 4.0, r.top()),
            Pos2::new(r.left() + 4.0, r.bottom()),
        ],
        Stroke::new(2.0_f32, bar_color),
    );
}

fn render_table_gui(
    ui: &mut egui::Ui,
    rows: &[Vec<String>],
    row_h: f32,
    grid_origin_y: f32,
    clicked_wiki: &mut Option<String>,
) {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return;
    }
    let total_w = (ui.available_width() - 4.0).max(240.0);
    let col_gap = 14.0_f32;
    let usable_w = (total_w - col_gap * (cols.saturating_sub(1)) as f32).max(160.0);
    let col_widths: Vec<f32> = if cols == 3 {
        vec![usable_w * 0.22, usable_w * 0.38, usable_w * 0.40]
    } else if cols == 2 {
        vec![usable_w * 0.30, usable_w * 0.70]
    } else {
        vec![usable_w / cols as f32; cols]
    };

    for (r_idx, row) in rows.iter().enumerate() {
        let is_header = r_idx == 0;
        let row_resp = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().interact_size.y = 0.0;
            for c in 0..cols {
                let cell = row.get(c).map(|s| s.as_str()).unwrap_or("");
                let w = col_widths[c].max(48.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.spacing_mut().interact_size.y = 0.0;
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.set_min_width(w);
                        ui.set_max_width(w);
                        render_inline_flow(
                            ui,
                            cell,
                            TERM_SIZE,
                            row_h,
                            if is_header { C_HEADING } else { C_TEXT },
                            is_header,
                            clicked_wiki,
                        );
                    },
                );
                if c + 1 < cols {
                    ui.add_space(col_gap);
                }
            }
        });

        snap_to_row_grid(ui, grid_origin_y, row_h);
        let rr = row_resp.response.rect;
        let row_bottom = ui.cursor().top().max(rr.bottom());
        let mut x = rr.left();
        for c in 0..cols.saturating_sub(1) {
            x += col_widths[c].max(48.0) + col_gap * 0.5;
            ui.painter().line_segment(
                [Pos2::new(x, rr.top()), Pos2::new(x, row_bottom)],
                Stroke::new(1.0_f32, C_BORDER),
            );
            x += col_gap * 0.5;
        }

        if r_idx + 1 < rows.len() {
            let (sep, _) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::hover());
            let stroke_col = if is_header {
                C_BORDER
            } else {
                Color32::from_rgb(28, 30, 36)
            };
            ui.painter().line_segment(
                [
                    Pos2::new(sep.left(), sep.center().y),
                    Pos2::new(sep.right(), sep.center().y),
                ],
                Stroke::new(1.0_f32, stroke_col),
            );
            snap_to_row_grid(ui, grid_origin_y, row_h);
        }
    }
}

/// Renders a `$$...$$` display math block snapped cleanly to exact integer `row_h` rows!
fn render_display_math_gui(ui: &mut egui::Ui, raw: &str, row_h: f32) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    let resp = egui::Frame::new()
        .fill(BG_PURE)
        .inner_margin(Margin {
            left: 16,
            right: 4,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 0.0;
            if let Some((lhs, num, den, rhs)) = split_top_level_frac(trimmed) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 0.0;
                    if !lhs.trim().is_empty() {
                        ui.label(build_math_job(lhs.trim(), TERM_SIZE, row_h, C_MATH, false));
                        ui.add_space(6.0);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.spacing_mut().interact_size.y = 0.0;
                        let num_job = build_math_job(num.trim(), TERM_SIZE, row_h, C_MATH, false);
                        let den_job = build_math_job(den.trim(), TERM_SIZE, row_h, C_MATH, false);
                        let num_w = ui.fonts(|f| f.layout_job(num_job.clone()).size().x);
                        let den_w = ui.fonts(|f| f.layout_job(den_job.clone()).size().x);
                        let bar_w = num_w.max(den_w) + 12.0;

                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = 0.0;
                            ui.add_space(((bar_w - num_w) * 0.5).max(0.0));
                            ui.label(num_job);
                        });
                        // Exact 1.0 * row_h bar height so total fraction = exact 3 * row_h (zero grid drift!)
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, row_h), Sense::hover());
                        ui.painter().line_segment(
                            [
                                Pos2::new(bar_rect.left(), bar_rect.center().y),
                                Pos2::new(bar_rect.right(), bar_rect.center().y),
                            ],
                            Stroke::new(1.2_f32, C_MATH),
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = 0.0;
                            ui.add_space(((bar_w - den_w) * 0.5).max(0.0));
                            ui.label(den_job);
                        });
                    });
                    if !rhs.trim().is_empty() {
                        ui.add_space(6.0);
                        ui.label(build_math_job(rhs.trim(), TERM_SIZE, row_h, C_MATH, false));
                    }
                });
            } else {
                ui.label(build_math_job(trimmed, TERM_SIZE, row_h, C_MATH, false));
            }
        });

    let r = resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(r.left() + 4.0, r.top()),
            Pos2::new(r.left() + 4.0, r.bottom()),
        ],
        Stroke::new(2.0_f32, C_MATH),
    );
}

#[derive(Clone)]
enum InlinePiece {
    Job(egui::text::LayoutJob),
    Link { label: String, url: String },
    WikiLink { label: String, target: String },
}

/// Renders rich inline Markdown (bold, italic, inline code, strikethrough, highlights,
/// real baseline-shifted `$math$`, `#tags`, clickable `[links](url)` and `[[wikilinks]]`).
fn render_inline_flow(
    ui: &mut egui::Ui,
    text: &str,
    size: f32,
    row_h: f32,
    base_color: Color32,
    base_bold: bool,
    clicked_wiki: &mut Option<String>,
) {
    let has_interactive = (text.contains('[') && text.contains("](")) || text.contains("[[");
    if !has_interactive {
        let mut job = egui::text::LayoutJob::default();
        append_inline_to_job(&mut job, text, size, row_h, base_color, base_bold, false);
        ui.label(job);
        return;
    }

    // Split into LayoutJob chunks and clickable Link / WikiLink buttons cleanly wrapped
    let pieces = split_interactive_pieces(text, size, row_h, base_color, base_bold);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().interact_size.y = 0.0;
        for piece in pieces {
            match piece {
                InlinePiece::Job(job) => {
                    ui.label(job);
                }
                InlinePiece::Link { label, url } => {
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .font(font_mono(size))
                                .line_height(Some(row_h))
                                .color(C_CODE)
                                .underline(),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.clicked() {
                        let _ = Command::new("cmd").args(["/C", "start", "", &url]).spawn();
                    }
                    resp.on_hover_text(url);
                }
                InlinePiece::WikiLink { label, target } => {
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .font(font_mono(size))
                                .line_height(Some(row_h))
                                .color(C_HEADING)
                                .underline(),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.clicked() {
                        *clicked_wiki = Some(target.clone());
                    }
                    resp.on_hover_text(format!("Jump to [[{target}]]"));
                }
            }
        }
    });
}

fn split_interactive_pieces(
    text: &str,
    size: f32,
    row_h: f32,
    base_color: Color32,
    base_bold: bool,
) -> Vec<InlinePiece> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut buf = String::new();

    let flush_buf = |buf: &mut String, out: &mut Vec<InlinePiece>| {
        if !buf.is_empty() {
            let mut job = egui::text::LayoutJob::default();
            append_inline_to_job(&mut job, buf, size, row_h, base_color, base_bold, false);
            out.push(InlinePiece::Job(job));
            buf.clear();
        }
    };

    while i < chars.len() {
        // Don't match links inside `code`
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                buf.extend(&chars[i..=i + 1 + end]);
                i += end + 2;
                continue;
            }
        }
        // Wikilink: [[target]] or [[target|alias]]
        if i + 1 < chars.len() && chars[i] == '[' && chars[i + 1] == '[' {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&k| chars[k] == ']' && chars[k + 1] == ']')
            {
                flush_buf(&mut buf, &mut out);
                let inner: String = chars[i + 2..end].iter().collect();
                let (target, label) = if let Some((t, a)) = inner.split_once('|') {
                    (t.trim().to_string(), a.trim().to_string())
                } else {
                    (inner.trim().to_string(), inner.trim().to_string())
                };
                out.push(InlinePiece::WikiLink { label, target });
                i = end + 2;
                continue;
            }
        }
        // Standard Markdown link: [label](url)
        if chars[i] == '[' {
            if let Some(close_b) = chars[i + 1..].iter().position(|&c| c == ']') {
                let after = i + 1 + close_b + 1;
                if after < chars.len() && chars[after] == '(' {
                    if let Some(close_p) = chars[after + 1..].iter().position(|&c| c == ')') {
                        flush_buf(&mut buf, &mut out);
                        let label: String = chars[i + 1..i + 1 + close_b].iter().collect();
                        let url: String = chars[after + 1..after + 1 + close_p].iter().collect();
                        out.push(InlinePiece::Link { label, url });
                        i = after + 1 + close_p + 1;
                        continue;
                    }
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush_buf(&mut buf, &mut out);
    out
}

fn make_text_format(size: f32, row_h: f32, color: Color32, bold: bool, italic: bool) -> TextFormat {
    let font_id = match (bold, italic) {
        (true, true) => font_bold_italic(size),
        (true, false) => font_bold(size),
        (false, true) => font_italic(size),
        (false, false) => font_mono(size),
    };
    TextFormat {
        font_id,
        color,
        line_height: Some(row_h),
        ..Default::default()
    }
}

fn append_inline_to_job(
    job: &mut egui::text::LayoutJob,
    text: &str,
    size: f32,
    row_h: f32,
    base_color: Color32,
    bold: bool,
    italic: bool,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut buf = String::new();
    let base_fmt = make_text_format(size, row_h, base_color, bold, italic);

    while i < chars.len() {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                if !buf.is_empty() {
                    job.append(&buf, 0.0, base_fmt.clone());
                    buf.clear();
                }
                let code: String = chars[i + 1..i + 1 + end].iter().collect();
                // Pure flat terminal inline code: sky-blue text on pure black (no pill background!)
                let fmt = make_text_format(size, row_h, C_CODE, bold, false);
                job.append(&code, 0.0, fmt);
                i += end + 2;
                continue;
            }
        }

        // Inline LaTeX math: $...$ (REAL scaled/baseline-shifted superscripts & subscripts!)
        if chars[i] == '$' && (i + 1 < chars.len() && chars[i + 1] != '$') {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '$') {
                if end > 0 {
                    if !buf.is_empty() {
                        job.append(&buf, 0.0, base_fmt.clone());
                        buf.clear();
                    }
                    let raw_math: String = chars[i + 1..i + 1 + end].iter().collect();
                    append_math_to_job(job, &raw_math, size, row_h, C_MATH, bold);
                    i += end + 2;
                    continue;
                }
            }
        }

        // Strikethrough: ~~...~~
        if i + 1 < chars.len() && chars[i] == '~' && chars[i + 1] == '~' {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&k| chars[k] == '~' && chars[k + 1] == '~')
            {
                if !buf.is_empty() {
                    job.append(&buf, 0.0, base_fmt.clone());
                    buf.clear();
                }
                let inner: String = chars[i + 2..end].iter().collect();
                let mut fmt = make_text_format(size, row_h, C_DIM, bold, italic);
                fmt.strikethrough = Stroke::new(1.0_f32, C_DIM);
                job.append(&inner, 0.0, fmt);
                i = end + 2;
                continue;
            }
        }

        // Highlight: ==...==
        if i + 1 < chars.len() && chars[i] == '=' && chars[i + 1] == '=' {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&k| chars[k] == '=' && chars[k + 1] == '=')
            {
                if !buf.is_empty() {
                    job.append(&buf, 0.0, base_fmt.clone());
                    buf.clear();
                }
                let inner: String = chars[i + 2..end].iter().collect();
                let mut fmt = make_text_format(size, row_h, C_BOLD, bold, italic);
                fmt.background = BG_HIGHLIGHT;
                job.append(&inner, 0.0, fmt);
                i = end + 2;
                continue;
            }
        }

        // Bold: **...**
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&k| chars[k] == '*' && chars[k + 1] == '*')
            {
                if !buf.is_empty() {
                    job.append(&buf, 0.0, base_fmt.clone());
                    buf.clear();
                }
                let inner: String = chars[i + 2..end].iter().collect();
                append_inline_to_job(job, &inner, size, row_h, C_BOLD, true, italic);
                i = end + 2;
                continue;
            }
        }

        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '*') {
                if end > 0 {
                    if !buf.is_empty() {
                        job.append(&buf, 0.0, base_fmt.clone());
                        buf.clear();
                    }
                    let inner: String = chars[i + 1..i + 1 + end].iter().collect();
                    append_inline_to_job(job, &inner, size, row_h, C_ITALIC, bold, true);
                    i += end + 2;
                    continue;
                }
            }
        }

        // Inline #tag (preceded by start or space, followed by alpha)
        if chars[i] == '#'
            && (i == 0 || chars[i - 1].is_whitespace())
            && i + 1 < chars.len()
            && chars[i + 1].is_ascii_alphabetic()
        {
            if !buf.is_empty() {
                job.append(&buf, 0.0, base_fmt.clone());
                buf.clear();
            }
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '-' || chars[i] == '_')
            {
                i += 1;
            }
            let tag: String = chars[start..i].iter().collect();
            let fmt = make_text_format(size, row_h, C_GREEN, false, false);
            job.append(&tag, 0.0, fmt);
            continue;
        }

        buf.push(chars[i]);
        i += 1;
    }

    if !buf.is_empty() {
        job.append(&buf, 0.0, base_fmt);
    }
}

// ============================================================================
// Crisp GUI LaTeX Math Layout (Real Baseline-Shifted Super/Subscripts!)
// ============================================================================

fn build_math_job(
    raw: &str,
    size: f32,
    row_h: f32,
    color: Color32,
    bold: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    append_math_to_job(&mut job, raw, size, row_h, color, bold);
    job
}

fn append_math_to_job(
    job: &mut egui::text::LayoutJob,
    raw: &str,
    size: f32,
    row_h: f32,
    color: Color32,
    bold: bool,
) {
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0usize;
    let mut buf = String::new();
    let normal_fmt = make_text_format(size, row_h, color, bold, false);

    let flush = |job: &mut egui::text::LayoutJob, buf: &mut String| {
        if !buf.is_empty() {
            job.append(buf, 0.0, normal_fmt.clone());
            buf.clear();
        }
    };

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' {
            i += 1;
            if i >= chars.len() {
                break;
            }
            if !chars[i].is_ascii_alphabetic() {
                match chars[i] {
                    '%' => buf.push('%'),
                    '_' => buf.push('_'),
                    '{' => buf.push('{'),
                    '}' => buf.push('}'),
                    ',' | ';' | ':' => buf.push(' '),
                    '!' => {}
                    other => buf.push(other),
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
                        flush(job, &mut buf);
                        append_math_to_job(job, &inner, size, row_h, color, bold);
                        i = next_i;
                    }
                }
                "frac" => {
                    if let Some((num, after_num)) = read_brace_group(&chars, i) {
                        if let Some((den, after_den)) = read_brace_group(&chars, after_num) {
                            flush(job, &mut buf);
                            job.append("(", 0.0, normal_fmt.clone());
                            append_math_to_job(job, &num, size, row_h, color, bold);
                            job.append(")/(", 0.0, normal_fmt.clone());
                            append_math_to_job(job, &den, size, row_h, color, bold);
                            job.append(")", 0.0, normal_fmt.clone());
                            i = after_den;
                        }
                    }
                }
                "sqrt" => {
                    if let Some((inner, next_i)) = read_brace_group(&chars, i) {
                        flush(job, &mut buf);
                        job.append("√(", 0.0, normal_fmt.clone());
                        append_math_to_job(job, &inner, size, row_h, color, bold);
                        job.append(")", 0.0, normal_fmt.clone());
                        i = next_i;
                    } else {
                        buf.push('√');
                    }
                }
                "quad" => buf.push_str("   "),
                "qquad" => buf.push_str("     "),
                "left" | "right" | "big" | "Big" | "bigl" | "bigr" => {}
                "hbar" => buf.push('ħ'),
                "times" => buf.push('×'),
                "cdot" => buf.push('·'),
                "pm" => buf.push('±'),
                "mp" => buf.push('∓'),
                "approx" => buf.push('≈'),
                "neq" | "ne" => buf.push('≠'),
                "le" | "leq" => buf.push('≤'),
                "ge" | "geq" => buf.push('≥'),
                "infty" => buf.push('∞'),
                "sum" => buf.push('∑'),
                "prod" => buf.push('∏'),
                "int" => buf.push('∫'),
                "partial" => buf.push('∂'),
                "nabla" => buf.push('∇'),
                "in" => buf.push('∈'),
                "notin" => buf.push('∉'),
                "subset" => buf.push('⊂'),
                "subseteq" => buf.push('⊆'),
                "cup" => buf.push('∪'),
                "cap" => buf.push('∩'),
                "to" | "rightarrow" => buf.push('→'),
                "leftarrow" => buf.push('←'),
                "leftrightarrow" => buf.push('↔'),
                "Rightarrow" => buf.push('⇒'),
                "Leftrightarrow" => buf.push('⇔'),
                "forall" => buf.push('∀'),
                "exists" => buf.push('∃'),
                "equiv" => buf.push('≡'),
                "propto" => buf.push('∝'),
                "sim" => buf.push('~'),
                "circ" => buf.push('∘'),
                "dots" | "ldots" | "cdots" => buf.push('…'),
                "alpha" => buf.push('α'),
                "beta" => buf.push('β'),
                "gamma" => buf.push('γ'),
                "Gamma" => buf.push('Γ'),
                "delta" => buf.push('δ'),
                "Delta" => buf.push('Δ'),
                "epsilon" | "varepsilon" => buf.push('ε'),
                "zeta" => buf.push('ζ'),
                "eta" => buf.push('η'),
                "theta" | "vartheta" => buf.push('θ'),
                "Theta" => buf.push('Θ'),
                "lambda" => buf.push('λ'),
                "Lambda" => buf.push('Λ'),
                "mu" => buf.push('μ'),
                "nu" => buf.push('ν'),
                "xi" => buf.push('ξ'),
                "pi" => buf.push('π'),
                "Pi" => buf.push('Π'),
                "rho" => buf.push('ρ'),
                "sigma" => buf.push('σ'),
                "Sigma" => buf.push('Σ'),
                "tau" => buf.push('τ'),
                "phi" | "varphi" => buf.push('φ'),
                "Phi" => buf.push('Φ'),
                "chi" => buf.push('χ'),
                "psi" => buf.push('ψ'),
                "Psi" => buf.push('Ψ'),
                "omega" => buf.push('ω'),
                "Omega" => buf.push('Ω'),
                _ => buf.push_str(&cmd),
            }
            continue;
        }

        // REAL scaled superscript (72% size, Align::TOP) — zero ugly Unicode gaps!
        if ch == '^' {
            if let Some((group, next_i)) = read_brace_group(&chars, i + 1) {
                flush(job, &mut buf);
                let mut sup_fmt = make_text_format(size * 0.72, row_h, color, bold, false);
                sup_fmt.valign = egui::Align::TOP;
                let inner_plain = flatten_math_plain(&group, row_h);
                job.append(&inner_plain, 0.0, sup_fmt);
                i = next_i;
                continue;
            }
        }

        // REAL scaled subscript (72% size, Align::BOTTOM)
        if ch == '_' {
            if let Some((group, next_i)) = read_brace_group(&chars, i + 1) {
                flush(job, &mut buf);
                let mut sub_fmt = make_text_format(size * 0.72, row_h, color, bold, false);
                sub_fmt.valign = egui::Align::BOTTOM;
                let inner_plain = flatten_math_plain(&group, row_h);
                job.append(&inner_plain, 0.0, sub_fmt);
                i = next_i;
                continue;
            }
        }

        if ch == '{' || ch == '}' {
            i += 1;
            continue;
        }

        buf.push(ch);
        i += 1;
    }

    flush(job, &mut buf);
}

fn flatten_math_plain(raw: &str, row_h: f32) -> String {
    let mut job = egui::text::LayoutJob::default();
    append_math_to_job(&mut job, raw, 10.0, row_h, C_MATH, false);
    job.text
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
                if let Some((num, after_num)) = read_brace_group(&chars, i + 5) {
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

fn resolve_notes_dir(cli_dir: Option<String>) -> PathBuf {
    if let Some(arg) = cli_dir {
        return PathBuf::from(arg);
    }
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
                return dir;
            }
        }
    }
    PathBuf::from("notes")
}

fn main() -> eframe::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut cli_dir: Option<String> = None;
    let mut capture_path: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        if arg == "--capture" {
            capture_path = args.next().map(PathBuf::from);
        } else if cli_dir.is_none() {
            cli_dir = Some(arg);
        }
    }

    let notes_dir = resolve_notes_dir(cli_dir);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TermNotes")
            .with_inner_size([1240.0, 740.0])
            .with_min_inner_size([840.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "TermNotes",
        options,
        Box::new(move |cc| Ok(Box::new(TermNotesGuiApp::new(cc, notes_dir, capture_path)))),
    )
}
