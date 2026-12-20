# Diagram showcase

Every fenced block below renders as a diagram. Use the **Source** button in a
block's header to see its code, and toggle light/dark (🌙/☀) to see the colours
follow the theme.

## Mermaid

### Flowchart

```mermaid
flowchart LR
  A[Open file] --> B{Is markdown?}
  B -- yes --> C[Parse blocks]
  B -- no --> D[Show error]
  C --> E[Render]
  E --> F((Screen))
```

### Sequence diagram

```mermaid
sequenceDiagram
  participant U as User
  participant A as mdreader
  participant W as File watcher
  U->>A: open notes.md
  A->>W: watch notes.md
  W-->>A: file changed
  A->>A: reparse and render
  A-->>U: updated view
```

### Class diagram

```mermaid
classDiagram
  class Document {
    +Vec~Block~ blocks
    +Vec~Heading~ headings
    +parse(text) Document
  }
  class Block {
    Heading
    Paragraph
    Code
  }
  Document "1" --> "*" Block
```

### State diagram

```mermaid
stateDiagram-v2
  [*] --> Pending
  Pending --> Ready: render ok
  Pending --> Failed: parse error
  Ready --> Pending: source edited
  Failed --> Pending: source edited
```

### Entity relationship

```mermaid
erDiagram
  AUTHOR ||--o{ DOCUMENT : writes
  DOCUMENT ||--|{ SECTION : contains
  SECTION ||--o{ DIAGRAM : embeds
```

### Gantt chart

```mermaid
gantt
  title Release plan
  dateFormat YYYY-MM-DD
  section Diagrams
  Mermaid      :done, m, 2026-12-01, 10d
  Graphviz     :done, g, after m, 5d
  section Release
  Testing      :active, t, after g, 4d
  Ship 0.4.0   :milestone, after t, 0d
```

### Pie chart

```mermaid
pie title Time spent
  "Writing" : 45
  "Reviewing" : 30
  "Diagrams" : 25
```

## Graphviz

### `dot`: clusters, edge styles and colours from the source

```dot
digraph pipeline {
  rankdir=LR;
  node [shape=box, style=rounded];
  subgraph cluster_io { label="I/O"; read; watch; }
  read -> parse -> render;
  watch -> read [label="change", style=dashed];
  render -> screen [color=red, penwidth=2];
}
```

### `dot`: record shapes

```dot
digraph structs {
  node [shape=record];
  doc  [label="<h> Document | <b> blocks | <t> headings"];
  blk  [label="{Block | Heading\l Paragraph\l Code\l}"];
  head [label="{Heading | level\l text\l}"];
  doc:b -> blk;
  doc:t -> head;
}
```

### `dot`: filled nodes keep their own colours

```dot
digraph {
  node [style=filled, fontcolor=white];
  ok   [fillcolor="#2da44e", label="tests pass"];
  warn [fillcolor="#bf8700", label="clippy warns"];
  fail [fillcolor="#cf222e", label="build fails"];
  ok -> warn -> fail;
}
```

### `neato` (spring layout)

```neato
graph {
  layout=neato; overlap=false;
  a -- b -- c -- d -- a;
  a -- c; b -- e; e -- d;
}
```

### `circo` (circular layout)

```circo
graph { 1 -- 2 -- 3 -- 4 -- 5 -- 6 -- 1; 1 -- 4; 2 -- 5; 3 -- 6 }
```

## Raw SVG

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="320" height="90">
  <rect x="5" y="5" width="310" height="80" rx="12" fill="#4a90d9"/>
  <circle cx="50" cy="45" r="22" fill="white" opacity="0.85"/>
  <text x="185" y="53" font-size="22" text-anchor="middle" fill="white">raw svg block</text>
</svg>
```

## Error handling

A broken diagram shows the error above its source instead of a picture:

```dot
digraph { a -> }
```

## Search

Press `Ctrl+F` and search for `watcher`: when the current match is inside the
sequence diagram above, that block switches to its source so the match is
highlighted.
