# Field notes: shipping mdreader 0.4

A short tour of what mdreader renders. Open it with `mdreader docs/sample.md`,
press `Ctrl+F` to search, and use the sidebar to jump between sections.

> [!TIP]
> Edit this file in another editor while it is open: mdreader reloads it on
> every save.

## Release checklist

- [x] Mermaid diagrams
- [x] Graphviz diagrams
- [x] Font-aware SVG loader
- [ ] Publish the release notes

| Feature        | Backend              | Offline |
|----------------|----------------------|:-------:|
| Markdown       | pulldown-cmark       | ✓       |
| Highlighting   | syntect              | ✓       |
| Mermaid        | mermaid-rs-renderer  | ✓       |
| Graphviz       | graphviz-pure        | ✓       |

## How a document is drawn

```mermaid
flowchart LR
  F[.md file] --> P[Parse blocks]
  P --> R[Render]
  R --> S((Screen))
  W[File watcher] -. change .-> P
```

## Code

```rust
/// The diagram kind for a fenced code block's language tag, if any.
pub fn kind(lang: &str) -> Option<Kind> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "mermaid" | "mmd" => Some(Kind::Mermaid),
        "dot" | "graphviz" | "gv" => Some(Kind::Graphviz("dot")),
        "svg" => Some(Kind::Svg),
        _ => None,
    }
}
```

## Callouts

> [!NOTE]
> Diagrams follow the light/dark theme. Colours written in the diagram's own
> source are kept.

> [!WARNING]
> A diagram that fails to parse shows its error above the source code.

## Text

Paragraphs wrap to a comfortable reading width, with **bold**, *italic*,
~~strikethrough~~, `inline code` and [links](https://github.com) that open in
your browser. Links to other markdown files, like the
[diagram showcase](diagrams.md), open in mdreader with back/forward history.[^1]

1. Ordered lists
2. with nested items
   - like this one
   - and this one
3. and more

---

[^1]: Footnotes are collected at the end of the document.
