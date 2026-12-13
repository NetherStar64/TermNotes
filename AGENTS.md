# AGENTS.md — TermNotes

> Read this at the start of a new session and update it when architecture or conventions change.

## Overview
**TermNotes** is a lightweight, standalone Obsidian-style terminal Markdown vault reader written in Rust (`ratatui` + `crossterm`).

- **Binary:** `TermNotes.exe` (`src/main.rs`)
- **Vault resolution:** CLI arg → `config.toml` (`notes_dir = "..."`, gitignored local config next to TermNotes/exe) → fallback `notes/*.md`

## Design & Rendering Invariants
- **Pure-black terminal aesthetic:** Preserve `Color::Reset` background, orchid-purple bold headings (`Rgb(198, 120, 221)`), sky-blue inline code (`Rgb(115, 175, 255)`), crisp white bold, and amber footer accents.
- **Custom pre-wrapping (no column-0 `Paragraph::wrap`):** All paragraphs, nested bullets, numbered lists, blockquotes/callouts, fenced code blocks, and table cells are pre-wrapped via `wrap_spans()` / `wrap_code_line()` with exact hanging indents.
- **Recursive vault tree:** Sidebar walks `notes_dir` recursively with collapsible folders (`TreeRow::Folder` / `TreeRow::Note`).
- **Exact table alignment:** `wrap_spans()` must never leave trailing spaces that overflow column widths—keep `table_column_dividers_align_exactly` passing.
- **Zero warnings:** Always run `cargo fmt`, `cargo test`, and `cargo build --release` with **0 warnings** before committing. *(Note: On Windows, close any running `TermNotes.exe` before `cargo build --release`.)*

## Git Conventions
- **Cohesive feature commits:** Group tightly related code, tests, and `AGENTS.md` updates into one clean commit; only split genuinely unrelated features.
- **Conventional Commits:** `type(scope): imperative summary` (`feat`, `fix`, `ui`, `refactor`, `test`, `docs`, `chore`).
