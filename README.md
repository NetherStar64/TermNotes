# TermNotes

A fast, minimalist Obsidian-style terminal Markdown vault reader written in Rust (`ratatui` + `crossterm`).

Designed for clean reading on pure-black terminals with orchid-purple headings, sky-blue inline code, hanging-indent nested bullets, and multi-line aligned Markdown tables.

## Features

- **Local Markdown Vault:** Drop any `.md` files into `notes/` (or pass a custom folder path as a CLI argument).
- **Rich Terminal Typography:** Headings, nested bullets with exact hanging indents, inline `` `code` ``, `**bold**`, `*italic*`, blockquotes, horizontal rules, and aligned multi-line tables.
- **Two-Pane Vault Layout:** Toggleable sidebar (`b`) for distraction-free full-screen reading.
- **Instant Live Reload:** Edit notes in your favorite editor (`e`) and press `r` to reload.

## Build & Run

```powershell
cargo build --release
.\target\release\TermNotes.exe
```

Or configure a default vault folder in `config.toml` next to TermNotes:

```toml
notes_dir = "C:\\path\\to\\your\\notes"
```

Or open any custom folder of Markdown notes via CLI:

```powershell
.\target\release\TermNotes.exe "C:\path\to\your\notes"
```

## Keybindings

| Key | Action |
| --- | --- |
| `↑` / `↓` or `j` / `k` | Scroll note (or navigate sidebar when focused) |
| Mouse Wheel | Smooth scroll |
| `[` / `]` | Previous / Next note |
| `Tab` | Switch focus between Vault sidebar and Reader |
| `b` | Toggle sidebar visibility |
| `e` | Open current note in default external editor |
| `r` | Reload notes from disk |
| `g` / `Home` | Jump to top of note |
| `q` / `Esc` | Quit |
