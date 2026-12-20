<p align="center">
  <img src="markdown.png" alt="mdreader" width="128">
</p>

<h1 align="center">mdreader</h1>

<p align="center">
  A fast, lightweight desktop markdown and MDX viewer built with Rust and egui.
</p>

<p align="center">
  <a href="#features">Features</a> &middot;
  <a href="#installation">Installation</a> &middot;
  <a href="#usage">Usage</a> &middot;
  <a href="#license">License</a>
</p>

---

<p align="center">
  <img src="docs/screenshots/sample-light.png" alt="mdreader showing a sample document in light mode, with the outline sidebar" width="49%">
  <img src="docs/screenshots/diagrams-dark.png" alt="mdreader rendering Mermaid diagrams in dark mode" width="49%">
</p>

Try it on the bundled samples: `mdreader docs/sample.md` (general markdown) and
`mdreader docs/diagrams.md` (every supported diagram type).

## Features

- **Fast Rendering** — Immediate mode GUI with egui for smooth performance
- **CLI Support** — Open files from command line: `mdreader file.md`
- **File Picker** — GUI file dialog when no CLI argument provided
- **Full Markdown Support** — Headers, lists, code blocks, links, tables, blockquotes
- **MDX Support** — Opens `.mdx` files, stripping import/export statements for clean rendering
- **Syntax Highlighting** — Code blocks with language detection
- **Diagrams** — ` ```mermaid `, ` ```dot ` (Graphviz; also ` ```neato `, ` ```circo `, …) and ` ```svg ` blocks render as diagrams (pure Rust, offline), following the light/dark theme; a **Source** button shows the code
- **Clickable Links** — External URLs open in browser, internal links navigate
- **Search** — `Ctrl+F` to search within document with match highlighting
- **Themes** — Dark/light mode toggle
- **Auto-Reload** — Watches files and reloads on external changes
- **Navigation History** — Back/forward buttons for internal links
- **Status Bar** — Shows file path (or hovered link target), word count and reading time
- **Outline** — Sidebar with the document's headings; click to jump, current section highlighted
- **Rich Rendering** — Centered reading column, GitHub-style callouts (`> [!NOTE]`), task lists, footnotes, images (local and remote) and common inline HTML

## Installation

### Linux (one-liner)

Install the latest release into `~/.local` with desktop entry, icon, and MIME associations — no clone required:

```bash
curl -fsSL https://raw.githubusercontent.com/dcristob/mdreader/main/install_linux.sh | bash
```

Overrides: `MDREADER_VERSION=v0.2.4` to pin a release, `MDREADER_PREFIX=/usr/local` to change the install prefix.

### From releases

Download the latest binary for your platform from the [Releases](https://github.com/dcristob/mdreader/releases) page.

### Arch Linux

```bash
makepkg -si
```

A `PKGBUILD` is included in the repository for building and installing natively on Arch.

### From source

```bash
cargo build --release
```

The binary will be at `./target/release/mdreader`.

### Linux desktop integration

To install system-wide with desktop entry (open `.md` and `.mdx` files by double-click):

```bash
cp target/release/mdreader ~/.local/bin/mdreader
cp mdreader.desktop ~/.local/share/applications/mdreader.desktop
cp markdown.png ~/.local/share/icons/mdreader.png
xdg-mime default mdreader.desktop text/markdown text/x-markdown text/x-mdx
```

## Usage

```bash
# Open a markdown file
mdreader document.md

# Open an MDX file
mdreader page.mdx

# Open without file (shows file picker)
mdreader
```

## Configuration

Settings are stored in `~/.config/mdreader/config.json` (theme, outline visibility and recent files are saved automatically).

| Key | Default | Meaning |
|-----|---------|---------|
| `preserve_line_breaks` | `true` | Show single line breaks inside a paragraph as line breaks, as written. Set to `false` for strict CommonMark, where they become spaces. |

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Ctrl+O` | Open file |
| `Ctrl+F` | Find in document |
| `Enter` / `Shift+Enter` (or `F3` / `Shift+F3`) | Next / previous match |
| `Esc` | Close search |
| `Ctrl+B` | Toggle outline sidebar |
| `Alt+←` / `Alt+→` | Back / forward |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |

## Tech Stack

- **Rust**
- **egui + eframe** — Immediate mode GUI
- **pulldown-cmark** — Markdown parsing
- **syntect** — Syntax highlighting
- **mermaid-rs-renderer** — Mermaid diagrams to SVG
- **graphviz-pure** — Graphviz (DOT) diagrams to SVG
- **resvg** — SVG rasterizing
- **egui_extras** — Image loading
- **notify** — File watching
- **rfd** — File dialogs

## License

[MIT](LICENSE.md)
