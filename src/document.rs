//! Markdown → block tree.
//!
//! The document is parsed once per content change into a small tree of
//! blocks with inline spans. Rendering then walks the tree recursively,
//! which lets containers (lists, block quotes, callouts) own their own
//! `Ui` scope for indentation and decoration — something a flat event
//! stream cannot do because the container's extent isn't known up front.

use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};
use std::ops::Range;

pub fn parser_options() -> Options {
    let mut o = Options::empty();
    o.insert(Options::ENABLE_TABLES);
    o.insert(Options::ENABLE_STRIKETHROUGH);
    o.insert(Options::ENABLE_TASKLISTS);
    o.insert(Options::ENABLE_FOOTNOTES);
    o.insert(Options::ENABLE_GFM);
    o
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub superscript: bool,
}

#[derive(Debug, Clone)]
pub enum Span {
    Text {
        text: String,
        style: InlineStyle,
        link: Option<String>,
        /// Byte range of `text` in the source, when it could be located
        /// verbatim (used for search highlighting).
        src: Option<Range<usize>>,
    },
    SoftBreak,
    HardBreak,
    Image {
        url: String,
        alt: String,
        link: Option<String>,
        /// Explicit width from an HTML `width` attribute.
        width: Option<f32>,
    },
}

pub type Inline = Vec<Span>;

#[derive(Debug, Clone)]
pub struct Item {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Callout {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone)]
pub enum Block {
    Heading {
        level: u8,
        inline: Inline,
        index: usize,
    },
    Paragraph {
        inline: Inline,
        /// Implicit paragraph of a tight list item: rendered with less
        /// space after it.
        tight: bool,
        /// Centered (from HTML `align="center"`).
        center: bool,
    },
    Code {
        lang: String,
        text: String,
        src_start: Option<usize>,
    },
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Quote {
        callout: Option<Callout>,
        blocks: Vec<Block>,
    },
    Table {
        aligns: Vec<Alignment>,
        header: Vec<Inline>,
        rows: Vec<Vec<Inline>>,
    },
    Rule,
    Footnote {
        label: String,
        blocks: Vec<Block>,
    },
}

#[derive(Debug, Clone)]
pub struct HeadingInfo {
    pub level: u8,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub headings: Vec<HeadingInfo>,
    pub word_count: usize,
}

impl Document {
    pub fn parse(content: &str) -> Self {
        let mut b = Builder::new(content);
        for (event, range) in Parser::new_ext(content, parser_options()).into_offset_iter() {
            b.event(event, range);
        }
        b.finish()
    }
}

enum ContainerKind {
    Root,
    Quote(Option<Callout>),
    List(Option<u64>),
    Item(Option<bool>),
    Footnote(String),
}

struct Container {
    kind: ContainerKind,
    blocks: Vec<Block>,
    items: Vec<Item>,
}

enum InlineTarget {
    Paragraph { implicit: bool },
    Heading(u8),
}

#[derive(Default)]
struct TableBuilder {
    aligns: Vec<Alignment>,
    in_header: bool,
    header: Vec<Inline>,
    rows: Vec<Vec<Inline>>,
    row: Vec<Inline>,
    cell: Option<Inline>,
}

struct Builder<'a> {
    content: &'a str,
    stack: Vec<Container>,
    inline: Option<(InlineTarget, Inline)>,
    style: InlineStyle,
    links: Vec<String>,
    image: Option<(String, String)>,
    table: Option<TableBuilder>,
    code: Option<(String, String, Option<usize>)>,
    html: Option<String>,
    headings: Vec<HeadingInfo>,
    words: usize,
}

impl<'a> Builder<'a> {
    fn new(content: &'a str) -> Self {
        Self {
            content,
            stack: vec![Container {
                kind: ContainerKind::Root,
                blocks: Vec::new(),
                items: Vec::new(),
            }],
            inline: None,
            style: InlineStyle::default(),
            links: Vec::new(),
            image: None,
            table: None,
            code: None,
            html: None,
            headings: Vec::new(),
            words: 0,
        }
    }

    fn finish(mut self) -> Document {
        self.close_inline();
        while self.stack.len() > 1 {
            self.pop_container();
        }
        let root = self.stack.pop().unwrap();
        Document {
            blocks: root.blocks,
            headings: self.headings,
            word_count: self.words,
        }
    }

    fn push_block(&mut self, block: Block) {
        self.stack.last_mut().unwrap().blocks.push(block);
    }

    /// Close the current paragraph/heading, if any, and emit its block.
    fn close_inline(&mut self) {
        let Some((target, inline)) = self.inline.take() else {
            return;
        };
        match target {
            InlineTarget::Paragraph { implicit } => {
                if !inline.is_empty() {
                    self.push_block(Block::Paragraph {
                        inline,
                        tight: implicit,
                        center: false,
                    });
                }
            }
            InlineTarget::Heading(level) => {
                let text = plain_text(&inline);
                let index = self.headings.len();
                self.headings.push(HeadingInfo { level, text });
                self.push_block(Block::Heading {
                    level,
                    inline,
                    index,
                });
            }
        }
    }

    fn pop_container(&mut self) {
        self.close_inline();
        let c = self.stack.pop().unwrap();
        match c.kind {
            ContainerKind::Root => unreachable!(),
            ContainerKind::Quote(callout) => self.push_block(Block::Quote {
                callout,
                blocks: c.blocks,
            }),
            ContainerKind::List(start) => self.push_block(Block::List {
                start,
                items: c.items,
            }),
            ContainerKind::Item(task) => {
                let parent = self.stack.last_mut().unwrap();
                parent.items.push(Item {
                    task,
                    blocks: c.blocks,
                });
            }
            ContainerKind::Footnote(label) => self.push_block(Block::Footnote {
                label,
                blocks: c.blocks,
            }),
        }
    }

    fn push_container(&mut self, kind: ContainerKind) {
        self.close_inline();
        self.stack.push(Container {
            kind,
            blocks: Vec::new(),
            items: Vec::new(),
        });
    }

    /// Where inline spans currently go: a table cell, the open
    /// paragraph/heading, or a fresh implicit paragraph (tight list items
    /// emit text without a surrounding Paragraph tag).
    fn inline_target(&mut self) -> &mut Inline {
        if let Some(t) = self.table.as_mut() {
            return t.cell.get_or_insert_with(Vec::new);
        }
        if self.inline.is_none() {
            self.inline = Some((InlineTarget::Paragraph { implicit: true }, Vec::new()));
        }
        &mut self.inline.as_mut().unwrap().1
    }

    fn push_text(&mut self, text: &str, range: Range<usize>, extra: InlineStyle) {
        if let Some((_, alt)) = self.image.as_mut() {
            alt.push_str(text);
            return;
        }
        self.words += text.split_whitespace().count();
        let mut style = self.style;
        style.code |= extra.code;
        let src = locate(self.content, text, range);
        let link = self.links.last().cloned();
        self.inline_target().push(Span::Text {
            text: text.to_string(),
            style,
            link,
            src,
        });
    }

    fn event(&mut self, event: Event, range: Range<usize>) {
        // Raw HTML blocks are buffered and turned into text/images at the end.
        if let Some(buf) = self.html.as_mut() {
            match event {
                Event::Html(h) => {
                    buf.push_str(&h);
                    return;
                }
                Event::End(TagEnd::HtmlBlock) => {
                    let html = self.html.take().unwrap();
                    self.emit_html_block(&html);
                    return;
                }
                _ => {}
            }
        }

        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => {
                if let Some((_, text, _)) = self.code.as_mut() {
                    text.push_str(&t);
                } else {
                    self.push_text(&t, range, InlineStyle::default());
                }
            }
            Event::Code(t) => self.push_text(
                &t,
                range,
                InlineStyle {
                    code: true,
                    ..Default::default()
                },
            ),
            Event::SoftBreak => {
                if let Some((_, alt)) = self.image.as_mut() {
                    alt.push(' ');
                } else {
                    self.inline_target().push(Span::SoftBreak);
                }
            }
            Event::HardBreak => self.inline_target().push(Span::HardBreak),
            Event::Rule => {
                self.close_inline();
                self.push_block(Block::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(c) = self.stack.last_mut() {
                    if let ContainerKind::Item(task) = &mut c.kind {
                        *task = Some(checked);
                    }
                }
            }
            Event::FootnoteReference(label) => {
                let link = self.links.last().cloned();
                self.inline_target().push(Span::Text {
                    text: format!("[{}]", label),
                    style: InlineStyle {
                        superscript: true,
                        ..Default::default()
                    },
                    link,
                    src: None,
                });
            }
            Event::InlineHtml(h) => {
                let tag = h.trim().to_ascii_lowercase();
                if tag.starts_with("<br") {
                    self.inline_target().push(Span::HardBreak);
                } else if tag.starts_with("<img") {
                    if let Some(url) = attr(&h, "src") {
                        let alt = attr(&h, "alt").unwrap_or_default();
                        let link = self.links.last().cloned();
                        let width = attr(&h, "width").and_then(|w| w.trim_end_matches("px").parse().ok());
                        self.inline_target().push(Span::Image { url, alt, link, width });
                    }
                }
            }
            Event::Html(h) => {
                // Html outside an HtmlBlock (shouldn't happen) — treat as block.
                self.emit_html_block(&h);
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, range: Range<usize>) {
        match tag {
            Tag::Paragraph => {
                self.close_inline();
                self.inline = Some((InlineTarget::Paragraph { implicit: false }, Vec::new()));
            }
            Tag::Heading { level, .. } => {
                self.close_inline();
                self.inline = Some((InlineTarget::Heading(heading_num(level)), Vec::new()));
            }
            Tag::BlockQuote(kind) => {
                let callout = kind.map(|k| match k {
                    BlockQuoteKind::Note => Callout::Note,
                    BlockQuoteKind::Tip => Callout::Tip,
                    BlockQuoteKind::Important => Callout::Important,
                    BlockQuoteKind::Warning => Callout::Warning,
                    BlockQuoteKind::Caution => Callout::Caution,
                });
                self.push_container(ContainerKind::Quote(callout));
            }
            Tag::CodeBlock(kind) => {
                self.close_inline();
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => {
                        l.split(|c: char| c.is_whitespace() || c == ',' || c == '{')
                            .next()
                            .unwrap_or("")
                            .to_string()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new(), Some(range.start)));
            }
            Tag::HtmlBlock => {
                self.close_inline();
                self.html = Some(String::new());
            }
            Tag::List(start) => self.push_container(ContainerKind::List(start)),
            Tag::Item => self.push_container(ContainerKind::Item(None)),
            Tag::FootnoteDefinition(label) => {
                self.push_container(ContainerKind::Footnote(label.to_string()))
            }
            Tag::Table(aligns) => {
                self.close_inline();
                self.table = Some(TableBuilder {
                    aligns,
                    ..Default::default()
                });
            }
            Tag::TableHead => {
                if let Some(t) = self.table.as_mut() {
                    t.in_header = true;
                }
            }
            Tag::TableCell => {
                if let Some(t) = self.table.as_mut() {
                    t.cell = Some(Vec::new());
                }
            }
            Tag::Emphasis => self.style.italic = true,
            Tag::Strong => self.style.bold = true,
            Tag::Strikethrough => self.style.strike = true,
            Tag::Superscript => self.style.superscript = true,
            Tag::Link { dest_url, .. } => self.links.push(dest_url.to_string()),
            Tag::Image { dest_url, .. } => self.image = Some((dest_url.to_string(), String::new())),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.close_inline(),
            TagEnd::BlockQuote(_)
            | TagEnd::List(_)
            | TagEnd::Item
            | TagEnd::FootnoteDefinition => self.pop_container(),
            TagEnd::CodeBlock => {
                if let Some((lang, mut text, start)) = self.code.take() {
                    // Locate the code body in the source for search highlights.
                    let src_start = start.and_then(|s| {
                        self.content
                            .get(s..)
                            .and_then(|rest| rest.find(&text))
                            .map(|off| s + off)
                    });
                    if text.ends_with('\n') {
                        text.pop();
                    }
                    self.words += text.split_whitespace().count();
                    self.push_block(Block::Code {
                        lang,
                        text,
                        src_start,
                    });
                }
            }
            TagEnd::TableHead => {
                if let Some(t) = self.table.as_mut() {
                    t.in_header = false;
                }
            }
            TagEnd::TableCell => {
                if let Some(t) = self.table.as_mut() {
                    let cell = t.cell.take().unwrap_or_default();
                    if t.in_header {
                        t.header.push(cell);
                    } else {
                        t.row.push(cell);
                    }
                }
            }
            TagEnd::TableRow => {
                if let Some(t) = self.table.as_mut() {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(t) = self.table.take() {
                    self.push_block(Block::Table {
                        aligns: t.aligns,
                        header: t.header,
                        rows: t.rows,
                    });
                }
            }
            TagEnd::Emphasis => self.style.italic = false,
            TagEnd::Strong => self.style.bold = false,
            TagEnd::Strikethrough => self.style.strike = false,
            TagEnd::Superscript => self.style.superscript = false,
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Image => {
                if let Some((url, alt)) = self.image.take() {
                    let link = self.links.last().cloned();
                    self.inline_target().push(Span::Image {
                        url,
                        alt,
                        link,
                        width: None,
                    });
                }
            }
            _ => {}
        }
    }

    /// Best-effort rendering of raw HTML blocks: comments are dropped,
    /// `<h1>`–`<h6>` become headings, `<img>` tags become images and the
    /// remaining tag-stripped text becomes a paragraph (e.g. `<summary>`
    /// titles, centered intro text). `align="center"` is honored.
    fn emit_html_block(&mut self, html: &str) {
        let html = strip_comments(html);
        let lower = html.to_ascii_lowercase();
        let center = lower.contains("align=\"center\"") || lower.contains("align=center");

        let first_tag = lower.trim_start();
        if let Some(level) = first_tag
            .strip_prefix("<h")
            .and_then(|r| r.chars().next())
            .and_then(|c| c.to_digit(10))
            .filter(|l| (1..=6).contains(l))
        {
            let text = collapse_ws(&decode_entities(&strip_tags(&html)));
            if !text.is_empty() {
                self.words += text.split_whitespace().count();
                self.inline = Some((InlineTarget::Heading(level as u8), vec![plain_span(text)]));
                self.close_inline();
            }
            return;
        }

        let mut images = Vec::new();
        let mut pos = 0;
        while let Some(i) = lower[pos..].find("<img") {
            let start = pos + i;
            let end = lower[start..].find('>').map(|e| start + e + 1).unwrap_or(lower.len());
            let tag = &html[start..end];
            if let Some(url) = attr(tag, "src") {
                images.push(Span::Image {
                    url,
                    alt: attr(tag, "alt").unwrap_or_default(),
                    link: None,
                    width: attr(tag, "width").and_then(|w| w.trim_end_matches("px").parse().ok()),
                });
            }
            pos = end;
        }
        if !images.is_empty() {
            self.push_block(Block::Paragraph {
                inline: images,
                tight: false,
                center,
            });
        }
        let text = collapse_ws(&decode_entities(&strip_tags(&html)));
        if !text.is_empty() {
            self.words += text.split_whitespace().count();
            self.push_block(Block::Paragraph {
                inline: vec![plain_span(text)],
                tight: false,
                center,
            });
        }
    }
}

fn plain_span(text: String) -> Span {
    Span::Text {
        text,
        style: InlineStyle::default(),
        link: None,
        src: None,
    }
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Decode the HTML entities commonly found in README-style HTML.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "middot" => Some('·'),
            "bull" => Some('•'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "copy" => Some('©'),
            "reg" => Some('®'),
            "trade" => Some('™'),
            "rarr" => Some('→'),
            "larr" => Some('←'),
            _ => name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn heading_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// Find the parsed text inside its source range so search matches (which
/// are byte offsets into the raw source) can be mapped onto it. Returns
/// None when the text was transformed (entities, escapes) and can't be
/// found verbatim — better no highlight than a misplaced one.
fn locate(content: &str, text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let slice = content.get(range.start..range.end.min(content.len()))?;
    let off = slice.find(text)?;
    let start = range.start + off;
    Some(start..start + text.len())
}

pub fn plain_text(inline: &Inline) -> String {
    let mut s = String::new();
    for span in inline {
        match span {
            Span::Text { text, .. } => s.push_str(text),
            Span::SoftBreak | Span::HardBreak => s.push(' '),
            Span::Image { alt, .. } => s.push_str(alt),
        }
    }
    s
}

fn strip_comments(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        match rest[i..].find("-->") {
            Some(j) => rest = &rest[i + j + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Extract an attribute value from a single HTML tag (quoted or bare).
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search = 0;
    while let Some(i) = lower[search..].find(name) {
        let at = search + i;
        search = at + name.len();
        // must be a whole attribute name
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let after = lower[at + name.len()..].trim_start();
        if !before_ok || !after.starts_with('=') {
            continue;
        }
        let value_start = tag.len() - after.len() + 1;
        let v = tag[value_start..].trim_start();
        let (val, _) = if let Some(rest) = v.strip_prefix('"') {
            rest.split_once('"')?
        } else if let Some(rest) = v.strip_prefix('\'') {
            rest.split_once('\'')?
        } else {
            let end = v
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(v.len());
            (&v[..end], "")
        };
        return Some(val.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_para(doc: &Document) -> &Inline {
        match &doc.blocks[0] {
            Block::Paragraph { inline, .. } => inline,
            b => panic!("expected paragraph, got {:?}", b),
        }
    }

    #[test]
    fn link_stays_inside_paragraph() {
        let doc = Document::parse("See [the docs](x.md) for more.");
        assert_eq!(doc.blocks.len(), 1);
        let p = first_para(&doc);
        assert_eq!(plain_text(p), "See the docs for more.");
        assert!(p.iter().any(|s| matches!(s, Span::Text { link: Some(l), .. } if l == "x.md")));
    }

    #[test]
    fn tight_list_items_get_implicit_paragraphs() {
        let doc = Document::parse("- `code` first\n- second\n  - nested\n");
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!()
        };
        assert_eq!(items.len(), 2);
        assert!(matches!(items[0].blocks[0], Block::Paragraph { tight: true, .. }));
        assert!(matches!(items[1].blocks[1], Block::List { .. }));
    }

    #[test]
    fn task_list_and_callout() {
        let doc = Document::parse("- [x] done\n- [ ] todo\n\n> [!WARNING]\n> careful\n");
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!()
        };
        assert_eq!(items[0].task, Some(true));
        assert_eq!(items[1].task, Some(false));
        assert!(matches!(
            doc.blocks[1],
            Block::Quote {
                callout: Some(Callout::Warning),
                ..
            }
        ));
    }

    #[test]
    fn headings_are_indexed() {
        let doc = Document::parse("# A\n\ntext\n\n## B\n\n> ### C\n");
        let names: Vec<_> = doc.headings.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(names, ["A", "B", "C"]);
    }

    #[test]
    fn html_block_image_and_text() {
        let doc = Document::parse("<p align=\"center\"><img src=\"logo.png\" alt=\"Logo\"></p>\n\n<!-- hidden -->\n");
        assert!(matches!(&first_para(&doc)[0], Span::Image { url, .. } if url == "logo.png"));
        assert_eq!(doc.blocks.len(), 1);
    }

    #[test]
    fn html_heading_entities_and_center() {
        let doc = Document::parse("<h1 align=\"center\">Title</h1>\n\n<p align=\"center\">A &middot; B &#169;</p>\n");
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 1, .. }));
        assert_eq!(doc.headings[0].text, "Title");
        let Block::Paragraph { inline, center, .. } = &doc.blocks[1] else { panic!() };
        assert!(*center);
        assert_eq!(plain_text(inline), "A · B ©");
    }

    #[test]
    fn search_source_ranges_match() {
        let src = "Hello **world**";
        let doc = Document::parse(src);
        for span in first_para(&doc) {
            if let Span::Text { text, src: Some(r), .. } = span {
                assert_eq!(&src[r.clone()], text);
            }
        }
    }
}
