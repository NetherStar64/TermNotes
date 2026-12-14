<div align="center">

# TermNotes

**A fast, minimalist Obsidian-style Markdown vault reader in Rust — available as both a pure-black terminal TUI and a terminal-styled native desktop app.**

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![UI](https://img.shields.io/badge/UI-eframe%20%2B%20ratatui-C678DD)](https://github.com/emilk/egui)
[![License: MIT](https://img.shields.io/badge/License-MIT-7ECC94.svg)](LICENSE)

<br />

<img src="assets/screenshots/overview.png" alt="TermNotes GUI showing collapsible vault sidebar, callout, Rust syntax highlighting, stacked LaTeX math, and aligned table" width="100%" />

</div>

---

## Overview

**TermNotes** brings the calm, keyboard-first ergonomics of a pure-black terminal to your Markdown and Obsidian vaults — without Electron overhead, webview lag, or visual clutter.

It ships with **two standalone Rust binaries** sharing the same pure-black aesthetic (orchid headings, sky-blue inline code, emerald/amber/rose callouts, and exact monospace alignment):

| Binary | Frontend | Best For |
| --- | --- | --- |
| **`TermNotesGUI`** | Native `eframe` / `egui` | Daily desktop reading with embedded **Cascadia Mono**, strict row-grid snapping, syntax highlighting, clickable `[[wikilinks]]`, foldable callouts, `Ctrl+`/`-` zoom, and `w` centered reading mode |
| **`TermNotes`** | Terminal `ratatui` / `crossterm` | Pure terminal workflows, zero window chrome, and remote/SSH sessions |

---

## Features

### Vault & Navigation
- **Recursive Folder Tree:** Automatically indexes nested folders of `.md` files with collapsible directory nodes (`Enter`, `←`/`→`, or click).
- **Obsidian-Friendly Navigation:** Clickable `[[wikilinks]]` and `[[target|alias]]`, `#tags`, external `[links](url)`, and instant previous/next note switching (`[` / `]`).
- **Two-Pane & Focused Reading Modes:** Toggle the sidebar (`b`) for full-screen focus, or switch to a centered 84-column portrait reading column (`w`) in `TermNotesGUI`.
- **Instant Live Reload:** Launch your default editor (`e`) and refresh changes from disk in one keystroke (`r`).

### Rich Markdown & LaTeX Typography
- **Custom Pre-Wrapped Layout:** Paragraphs, nested bullets, numbered lists, blockquotes, code blocks, and table cells are pre-wrapped with exact hanging indents — no awkward column-0 wrapping or overflowing table dividers.
- **Syntax-Highlighted Code Blocks:** Clean fenced code rendering with language tags and token highlighting.
- **Obsidian & GitHub Callouts:** Styled callout boxes for `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]` (and aliases), including interactive foldable callouts (`[!NOTE]+` / `[!TIP]-`) in `TermNotesGUI`.
- **Native Monospace LaTeX Math:** Inline `$math$` and display `$$math$$` rendered with Unicode symbols, super/subscripts, and 2D stacked fractions.
- **Exact Multi-Line Tables:** Box-aligned columns that wrap cell contents cleanly without breaking vertical dividers.

### Terminal-Grade Desktop Polish (`TermNotesGUI`)
- **Embedded Microsoft Cascadia Mono:** Consistent rendering out of the box with regular, bold, italic, and bold-italic weights.
- **Strict Row-Grid & Detent Scrolling:** Discrete line-snapped mouse wheel scrolling (`±3` lines per detent) with zero blurry subpixel drift.
- **Live Font Zoom:** Scale from `8 pt` to `28 pt` with `Ctrl +` / `Ctrl -` / `Ctrl 0` or `Ctrl + Scroll`.

---

## Screenshots

### Callouts, Nested Lists, Stacked Math & Aligned Tables

<img src="assets/screenshots/callouts-and-tables.png" alt="TermNotes rendering foldable callouts, nested ordered lists, inline and display LaTeX math, and aligned Markdown tables" width="100%" />

---

## Quick Start

### Prerequisites
- [Rust toolchain](https://rustup.rs/) (`cargo` / `rustc`, Edition 2021)

### Build from Source

```powershell
git clone https://github.com/NetherStar64/TermNotes.git
cd TermNotes
cargo build --release
```

This builds both binaries in `target/release/`:
- `.\target\release\TermNotesGUI.exe` — Native desktop reader
- `.\target\release\TermNotes.exe` — Terminal TUI reader

### Running & Vault Configuration

TermNotes resolves your Markdown vault in the following priority order:

1. **CLI argument** (highest priority):
   ```powershell
   .\target\release\TermNotesGUI.exe "C:\path\to\your\vault"
   .\target\release\TermNotes.exe "C:\path\to\your\vault"
   ```
2. **Local `config.toml`** placed next to the repository or executable (gitignored):
   ```toml
   notes_dir = "C:\\path\\to\\your\\vault"
   ```
3. **Built-in sample vault** (`./notes/`) as a fallback if neither is specified.

---

## Keybindings

| Key | Action |
| --- | --- |
| `↑` / `↓` or `j` / `k` | Scroll note (or move sidebar cursor when focused) |
| `PageUp` / `PageDown` / `Space` | Page scroll in reader |
| Mouse Wheel | Discrete line-snapped scroll |
| `Tab` | Switch focus between Vault sidebar and Reader |
| `Enter` / `←` / `→` (`h` / `l`) | Open note or expand/collapse folder (sidebar focused) |
| `[` / `]` | Previous / Next note |
| `b` | Toggle sidebar visibility |
| `w` | Toggle centered 84-column reading layout (`TermNotesGUI`) |
| `Ctrl +` / `Ctrl -` / `Ctrl 0` | Zoom font in / out / reset to 12 pt (`TermNotesGUI`, or `Ctrl + Wheel`) |
| `e` | Open current note in default external editor |
| `r` | Reload vault from disk |
| `g` / `Home` | Jump to top of note |
| `q` / `Esc` | Quit (or unfocus sidebar if focused) |

---

## Project Structure

```text
TermNotes/
├── src/
│   ├── gui.rs          # TermNotesGUI native eframe/egui reader
│   └── main.rs         # TermNotes terminal ratatui/crossterm reader
├── assets/
│   ├── fonts/          # Embedded Cascadia Mono (OFL)
│   └── screenshots/    # README showcase captures
├── notes/              # Bundled sample Markdown notes
└── Cargo.toml
```

---

## License

TermNotes is licensed under the [MIT License](LICENSE).  
Bundled **Cascadia Mono** font files are licensed under the SIL Open Font License (see [CascadiaMono-OFL-NOTICE.txt](assets/fonts/CascadiaMono-OFL-NOTICE.txt)).
