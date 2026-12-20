//! Renders a parsed [`Document`] into egui.
//!
//! Every paragraph becomes a single wrapped `LayoutJob` (so links never
//! break the text flow); link hits are resolved per character from the
//! laid-out galley. Containers (lists, quotes, callouts, tables) render
//! their children recursively inside their own `Ui` scope.

use crate::diagram::{self, Status};
use crate::document::{plain_text, Block, Callout, Document, Inline, InlineStyle, Item, Span};
use crate::search::SearchState;
use crate::theme::{body_font, bold_family, Palette, BODY_SIZE};
use eframe::egui;
use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{
    Align, Align2, Color32, FontFamily, FontId, Layout, Margin, Rect, Sense, Stroke, Ui, Vec2,
};
use pulldown_cmark::Alignment;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Style as SyntectStyle, ThemeSet};
use syntect::parsing::SyntaxSet;

fn syntax_set() -> &'static SyntaxSet {
    static SS: OnceLock<SyntaxSet> = OnceLock::new();
    SS.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
    static TS: OnceLock<ThemeSet> = OnceLock::new();
    TS.get_or_init(ThemeSet::load_defaults)
}

/// Link click action returned from rendering, to be handled by the caller.
pub enum LinkAction {
    /// Open an external URL in the system browser
    OpenUrl(String),
    /// Navigate to a relative markdown file
    NavigateFile(PathBuf),
}

pub struct RenderParams<'a> {
    pub search: &'a SearchState,
    pub palette: Palette,
    pub is_dark: bool,
    pub base_dir: Option<&'a Path>,
    /// Scroll so the current search match is visible.
    pub scroll_to_match: bool,
    /// Scroll so this heading (by document index) is at the top.
    pub scroll_to_heading: Option<usize>,
    /// Render soft breaks (single newlines in a paragraph) as line breaks.
    pub preserve_line_breaks: bool,
}

#[derive(Default)]
pub struct RenderOutput {
    pub link: Option<LinkAction>,
    /// URL under the pointer, for the status bar.
    pub hovered_link: Option<String>,
    /// Heading the reader is currently in (for the outline).
    pub active_heading: Option<usize>,
}

struct Ctx<'a> {
    p: RenderParams<'a>,
    out: RenderOutput,
    heading_tops: Vec<f32>,
    code_id: usize,
    table_id: usize,
    list_depth: usize,
}

#[derive(Clone, Copy)]
struct Env {
    size: f32,
    color: Color32,
}

pub fn render_document(ui: &mut Ui, doc: &Document, params: RenderParams) -> RenderOutput {
    let color = params.palette.text;
    let mut cx = Ctx {
        p: params,
        out: RenderOutput::default(),
        heading_tops: vec![f32::NAN; doc.headings.len()],
        code_id: 0,
        table_id: 0,
        list_depth: 0,
    };
    let env = Env {
        size: BODY_SIZE,
        color,
    };
    render_blocks(ui, &doc.blocks, &mut cx, env);

    // The active heading is the last one whose top has scrolled past a
    // line just below the top of the viewport.
    let threshold = ui.clip_rect().top() + 80.0;
    cx.out.active_heading = cx
        .heading_tops
        .iter()
        .enumerate()
        .filter(|(_, t)| t.is_finite() && **t <= threshold)
        .map(|(i, _)| i)
        .last()
        .or(if doc.headings.is_empty() { None } else { Some(0) });
    cx.out
}

// ── Block layout ────────────────────────────────────────────────────────

/// Vertical gap between two consecutive blocks.
fn gap(prev: &Block, cur: &Block, env: Env) -> f32 {
    match (prev, cur) {
        (_, Block::Heading { level, .. }) => {
            if *level <= 2 {
                BODY_SIZE * 1.8
            } else {
                BODY_SIZE * 1.3
            }
        }
        (Block::Heading { .. }, _) => BODY_SIZE * 0.6,
        (Block::Paragraph { tight: true, .. }, _) => env.size * 0.3,
        _ => env.size * 0.9,
    }
}

fn render_blocks(ui: &mut Ui, blocks: &[Block], cx: &mut Ctx, env: Env) {
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            ui.add_space(gap(&blocks[i - 1], block, env));
        }
        render_block(ui, block, cx, env);
    }
}

fn render_block(ui: &mut Ui, block: &Block, cx: &mut Ctx, env: Env) {
    let p = cx.p.palette;
    match block {
        Block::Paragraph { inline, center, .. } => {
            if *center {
                ui.vertical_centered(|ui| render_inline(ui, inline, cx, TextBase::body(env)));
            } else {
                render_inline(ui, inline, cx, TextBase::body(env));
            }
        }
        Block::Heading {
            level,
            inline,
            index,
        } => render_heading(ui, *level, inline, *index, cx),
        Block::Code {
            lang,
            text,
            src_start,
        } => render_code(ui, lang, text, *src_start, cx, env),
        Block::List { start, items } => render_list(ui, *start, items, cx, env),
        Block::Quote { callout, blocks } => render_quote(ui, *callout, blocks, cx, env),
        Block::Table {
            aligns,
            header,
            rows,
        } => render_table(ui, aligns, header, rows, cx, env),
        Block::Rule => {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), env.size), Sense::hover());
            ui.painter()
                .hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, p.border));
        }
        Block::Footnote { label, blocks } => {
            let small = Env {
                size: env.size * 0.88,
                color: p.muted,
            };
            ui.horizontal_top(|ui| {
                let w = small.size * 2.2;
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(w, small.size * 1.55), Sense::hover());
                ui.painter().text(
                    rect.right_center() - egui::vec2(4.0, 0.0),
                    Align2::RIGHT_CENTER,
                    format!("{}.", label),
                    body_font(small.size, false),
                    p.muted,
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 0.0),
                    Layout::top_down(Align::Min),
                    |ui| render_blocks(ui, blocks, cx, small),
                );
            });
        }
    }
}

fn render_heading(ui: &mut Ui, level: u8, inline: &Inline, index: usize, cx: &mut Ctx) {
    let p = cx.p.palette;
    let scale = match level {
        1 => 2.0,
        2 => 1.55,
        3 => 1.3,
        4 => 1.12,
        5 => 1.0,
        _ => 0.9,
    };
    let base = TextBase {
        size: BODY_SIZE * scale,
        color: if level >= 6 { p.muted } else { p.heading },
        bold: true,
        line_height: 1.3,
    };
    let top = ui.cursor().top();
    let resp = render_inline(ui, inline, cx, base);
    if let Some(t) = cx.heading_tops.get_mut(index) {
        *t = top;
    }
    if cx.p.scroll_to_heading == Some(index) {
        let rect = resp
            .map(|r| r.rect)
            .unwrap_or_else(|| Rect::from_min_size(ui.cursor().min, egui::vec2(1.0, 1.0)));
        ui.scroll_to_rect(rect.expand(12.0), Some(Align::TOP));
    }
    if level <= 2 {
        ui.add_space(BODY_SIZE * 0.35);
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter()
            .hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, p.border));
    }
}

// ── Inline text ─────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct TextBase {
    size: f32,
    color: Color32,
    bold: bool,
    /// Line height as a multiple of `size`.
    line_height: f32,
}

impl TextBase {
    fn body(env: Env) -> Self {
        Self {
            size: env.size,
            color: env.color,
            bold: false,
            line_height: 1.6,
        }
    }
}

#[derive(Default)]
struct InlineJob {
    job: LayoutJob,
    /// Link targets by character range within `job.text`.
    links: Vec<(Range<usize>, String)>,
    chars: usize,
    has_current: bool,
}

impl InlineJob {
    fn push(&mut self, text: &str, format: TextFormat, link: Option<&String>) {
        let n = text.chars().count();
        if let Some(url) = link {
            self.links.push((self.chars..self.chars + n, url.clone()));
        }
        self.chars += n;
        self.job.append(text, 0.0, format);
    }
}

fn text_format(style: InlineStyle, link: bool, base: TextBase, p: &Palette) -> TextFormat {
    let size = base.size
        * if style.superscript {
            0.72
        } else if style.code {
            0.88
        } else {
            1.0
        };
    let family = if style.code {
        FontFamily::Monospace
    } else if style.bold || base.bold {
        bold_family()
    } else {
        FontFamily::Proportional
    };
    let color = if link {
        p.link
    } else if style.code {
        p.code_text
    } else {
        base.color
    };
    let mut f = TextFormat {
        font_id: FontId::new(size, family),
        color,
        line_height: Some(base.size * base.line_height),
        italics: style.italic,
        ..Default::default()
    };
    if style.superscript {
        f.valign = Align::TOP;
    }
    if style.strike {
        f.strikethrough = Stroke::new(1.0_f32, color);
    }
    if link {
        f.underline = Stroke::new(1.0_f32, color.gamma_multiply(0.45));
    }
    if style.code {
        f.background = p.code_bg;
        f.expand_bg = 2.0;
    }
    f
}

/// Search matches overlapping `src`, as byte ranges local to the text,
/// plus whether each is the current match.
fn local_matches(
    search: &SearchState,
    src: &Range<usize>,
    text: &str,
) -> Vec<(usize, usize, bool)> {
    search
        .matches
        .iter()
        .enumerate()
        .filter(|(_, m)| m.end > src.start && m.start < src.end)
        .filter_map(|(i, m)| {
            let s = m.start.saturating_sub(src.start).min(text.len());
            let e = (m.end - src.start).min(text.len());
            (s < e && text.is_char_boundary(s) && text.is_char_boundary(e))
                .then_some((s, e, search.current_match == Some(i)))
        })
        .collect()
}

fn append_text(
    ij: &mut InlineJob,
    text: &str,
    style: InlineStyle,
    link: Option<&String>,
    src: Option<&Range<usize>>,
    base: TextBase,
    cx: &Ctx,
) {
    let p = &cx.p.palette;
    let fmt = text_format(style, link.is_some(), base, p);
    let matches = match src {
        Some(r) if cx.p.search.has_matches() => local_matches(cx.p.search, r, text),
        _ => Vec::new(),
    };
    if matches.is_empty() {
        ij.push(text, fmt, link);
        return;
    }
    let mut pos = 0;
    for (s, e, current) in matches {
        if s < pos {
            continue;
        }
        if s > pos {
            ij.push(&text[pos..s], fmt.clone(), link);
        }
        let mut hl = fmt.clone();
        hl.background = if current { p.search_current } else { p.search };
        hl.color = Color32::BLACK;
        ij.has_current |= current;
        ij.push(&text[s..e], hl, link);
        pos = e;
    }
    if pos < text.len() {
        ij.push(&text[pos..], fmt, link);
    }
}

/// Lay out inline spans as wrapped text. Runs of images are rendered as
/// their own (wrapping) row between text segments. Returns the response
/// of the last text label, if any.
fn render_inline(
    ui: &mut Ui,
    inline: &Inline,
    cx: &mut Ctx,
    base: TextBase,
) -> Option<egui::Response> {
    let mut last = None;
    let mut ij = InlineJob::default();
    let mut i = 0;
    while i < inline.len() {
        match &inline[i] {
            Span::Text {
                text,
                style,
                link,
                src,
            } => append_text(&mut ij, text, *style, link.as_ref(), src.as_ref(), base, cx),
            Span::SoftBreak => {
                let f = text_format(InlineStyle::default(), false, base, &cx.p.palette);
                ij.push(if cx.p.preserve_line_breaks { "\n" } else { " " }, f, None);
            }
            Span::HardBreak => {
                let f = text_format(InlineStyle::default(), false, base, &cx.p.palette);
                ij.push("\n", f, None);
            }
            Span::Image { .. } => {
                // Collect the run of images (ignoring whitespace between them).
                let mut j = i;
                let mut images = Vec::new();
                while j < inline.len() {
                    match &inline[j] {
                        Span::Image {
                            url,
                            alt,
                            link,
                            width,
                        } => images.push((url, alt, link, *width)),
                        Span::SoftBreak => {}
                        Span::Text { text, .. } if text.trim().is_empty() => {}
                        _ => break,
                    }
                    j += 1;
                }
                if let Some(r) = emit_text(ui, std::mem::take(&mut ij), cx, base) {
                    last = Some(r);
                }
                // egui ignores main-axis centering in wrapping rows, so for
                // centered blocks pad the row by the measured image widths.
                let centered = ui.layout().horizontal_align() == Align::Center;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    let avail = ui.available_width();
                    let built: Vec<_> = images
                        .into_iter()
                        .map(|(url, alt, link, width)| {
                            (make_image(url, width, avail, link.is_some(), cx), alt, link)
                        })
                        .collect();
                    if centered {
                        let sizes: Option<Vec<f32>> = built
                            .iter()
                            .map(|(img, _, _)| {
                                img.load_and_calc_size(ui, egui::vec2(avail, f32::INFINITY))
                                    .map(|s| s.x)
                            })
                            .collect();
                        if let Some(sizes) = sizes {
                            let total = sizes.iter().sum::<f32>()
                                + 6.0 * sizes.len().saturating_sub(1) as f32;
                            if total < avail {
                                ui.add_space((avail - total) / 2.0);
                            }
                        }
                    }
                    for (img, alt, link) in built {
                        show_image(ui, img, alt, link.as_ref(), cx);
                    }
                });
                i = j;
                continue;
            }
        }
        i += 1;
    }
    if let Some(r) = emit_text(ui, ij, cx, base) {
        last = Some(r);
    }
    last
}

fn emit_text(ui: &mut Ui, ij: InlineJob, cx: &mut Ctx, base: TextBase) -> Option<egui::Response> {
    // Drop pure-whitespace leftovers (e.g. the space after an image run).
    if ij.job.text.trim().is_empty() {
        return None;
    }
    let InlineJob {
        mut job,
        links,
        has_current,
        ..
    } = ij;
    job.wrap.max_width = ui.available_width();
    job.halign = ui.layout().horizontal_placement();

    let sense = if links.is_empty() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (pos, galley, response) = egui::Label::new(job)
        .selectable(true)
        .sense(sense)
        .layout_in_ui(ui);

    if !links.is_empty() {
        if let Some(hover) = response.hover_pos() {
            let local = hover - pos;
            let c = galley.cursor_from_pos(local);
            // cursor_from_pos snaps to the nearest boundary, so the glyph
            // under the pointer is either before or after the cursor.
            let hit = [c.index.saturating_sub(1), c.index].into_iter().find(|&idx| {
                let a = galley.pos_from_cursor(CCursor::new(idx));
                let b = galley.pos_from_cursor(CCursor::new(idx + 1));
                (a.top() - b.top()).abs() < 0.5
                    && local.x >= a.left().min(b.left())
                    && local.x <= a.left().max(b.left())
                    && local.y >= a.top()
                    && local.y <= a.bottom()
            });
            if let Some(url) = hit.and_then(|idx| {
                links
                    .iter()
                    .find(|(r, _)| r.contains(&idx))
                    .map(|(_, u)| u.clone())
            }) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    cx.out.link = Some(resolve_link(&url, cx.p.base_dir));
                }
                cx.out.hovered_link = Some(url);
            }
        }
    }

    if has_current && cx.p.scroll_to_match {
        response.scroll_to_me(Some(Align::Center));
    }

    if ui.is_rect_visible(response.rect) {
        egui::text_selection::LabelSelectionState::label_text_selection(
            ui,
            &response,
            pos,
            galley,
            base.color,
            Stroke::NONE,
        );
    }
    Some(response)
}

fn resolve_link(url: &str, base_dir: Option<&Path>) -> LinkAction {
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
        return LinkAction::OpenUrl(url.to_string());
    }
    if let Some(base) = base_dir {
        let clean = url.split('#').next().unwrap_or(url);
        let lower = clean.to_ascii_lowercase();
        if lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".mdx") {
            return LinkAction::NavigateFile(base.join(percent_decode(clean)));
        }
        if !clean.is_empty() && !url.starts_with('#') {
            return LinkAction::OpenUrl(base.join(percent_decode(clean)).display().to_string());
        }
    }
    LinkAction::OpenUrl(url.to_string())
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ── Images ──────────────────────────────────────────────────────────────

fn image_uri(url: &str, base_dir: Option<&Path>) -> String {
    if url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("file://")
        || url.starts_with("data:")
    {
        return url.to_string();
    }
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    let path = PathBuf::from(percent_decode(clean));
    let abs = match base_dir {
        Some(base) if path.is_relative() => base.join(path),
        _ => path,
    };
    format!("file://{}", abs.display())
}

fn make_image<'a>(
    url: &str,
    width: Option<f32>,
    avail: f32,
    clickable: bool,
    cx: &Ctx,
) -> egui::Image<'a> {
    let max_w = width.map_or(avail, |w| w.min(avail));
    let mut img = egui::Image::from_uri(image_uri(url, cx.p.base_dir))
        .fit_to_original_size(1.0)
        .max_width(max_w)
        .corner_radius(4.0);
    if clickable {
        img = img.sense(Sense::click());
    }
    img
}

fn show_image(ui: &mut Ui, img: egui::Image, alt: &str, link: Option<&String>, cx: &mut Ctx) {
    let mut resp = ui.add(img);
    if !alt.is_empty() {
        resp = resp.on_hover_text(alt);
    }
    if let Some(url) = link {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            cx.out.hovered_link = Some(url.clone());
        }
        if resp.clicked() {
            cx.out.link = Some(resolve_link(url, cx.p.base_dir));
        }
    }
}

// ── Lists ───────────────────────────────────────────────────────────────

fn render_list(ui: &mut Ui, start: Option<u64>, items: &[Item], cx: &mut Ctx, env: Env) {
    let p = cx.p.palette;
    let depth = cx.list_depth;
    cx.list_depth += 1;

    let loose = items.iter().any(|it| {
        it.blocks
            .iter()
            .any(|b| matches!(b, Block::Paragraph { tight: false, .. }))
    });
    let has_tasks = items.iter().any(|it| it.task.is_some());
    let marker_w = match start {
        Some(n) => {
            let digits = (n + items.len() as u64).to_string().len() as f32;
            env.size * (0.62 * digits + 0.9)
        }
        None if has_tasks => env.size * 1.7,
        None => env.size * 1.4,
    };
    let line_h = env.size * 1.6;

    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            ui.add_space(if loose { env.size * 0.6 } else { env.size * 0.2 });
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(marker_w, line_h), Sense::hover());
            let painter = ui.painter();
            let cy = rect.center().y;
            match (item.task, start) {
                (Some(done), _) => {
                    let s = env.size * 0.85;
                    let r = Rect::from_center_size(
                        egui::pos2(rect.right() - s * 0.5 - env.size * 0.55, cy),
                        egui::vec2(s, s),
                    );
                    if done {
                        painter.rect_filled(r, 3.0, p.accent);
                        let pts = [
                            egui::pos2(r.left() + s * 0.22, r.center().y),
                            egui::pos2(r.left() + s * 0.42, r.bottom() - s * 0.25),
                            egui::pos2(r.right() - s * 0.2, r.top() + s * 0.27),
                        ];
                        painter.line(pts.to_vec(), Stroke::new(1.8_f32, p.bg));
                    } else {
                        painter.rect_stroke(
                            r,
                            3.0,
                            Stroke::new(1.5_f32, p.muted),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                (None, Some(n)) => {
                    painter.text(
                        egui::pos2(rect.right() - env.size * 0.45, cy),
                        Align2::RIGHT_CENTER,
                        format!("{}.", n + i as u64),
                        body_font(env.size, false),
                        p.muted,
                    );
                }
                (None, None) => {
                    let c = egui::pos2(rect.right() - env.size * 0.7, cy);
                    let r = env.size * 0.17;
                    match depth % 3 {
                        0 => {
                            painter.circle_filled(c, r, p.muted);
                        }
                        1 => {
                            painter.circle_stroke(c, r, Stroke::new(1.2_f32, p.muted));
                        }
                        _ => {
                            painter.rect_filled(
                                Rect::from_center_size(c, egui::vec2(r * 1.8, r * 1.8)),
                                0.0,
                                p.muted,
                            );
                        }
                    }
                }
            }
            let item_env = if item.task == Some(true) {
                Env {
                    color: p.muted,
                    ..env
                }
            } else {
                env
            };
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    render_blocks(ui, &item.blocks, cx, item_env);
                },
            );
        });
    }
    cx.list_depth -= 1;
}

// ── Quotes & callouts ───────────────────────────────────────────────────

fn render_quote(ui: &mut Ui, callout: Option<Callout>, blocks: &[Block], cx: &mut Ctx, env: Env) {
    let p = cx.p.palette;
    let (bar, title) = match callout {
        None => (p.quote_bar, None),
        Some(Callout::Note) => (p.note, Some("ℹ  Note")),
        Some(Callout::Tip) => (p.tip, Some("💡  Tip")),
        Some(Callout::Important) => (p.important, Some("❗  Important")),
        Some(Callout::Warning) => (p.warning, Some("⚠  Warning")),
        Some(Callout::Caution) => (p.caution, Some("🛑  Caution")),
    };
    let fill = if callout.is_some() {
        bar.gamma_multiply(0.08)
    } else {
        Color32::TRANSPARENT
    };
    let inner_env = Env {
        color: if callout.is_some() { env.color } else { p.muted },
        ..env
    };
    let resp = egui::Frame::NONE
        .fill(fill)
        .corner_radius(4.0)
        .inner_margin(Margin {
            left: 18,
            right: 12,
            top: if callout.is_some() { 10 } else { 2 },
            bottom: if callout.is_some() { 10 } else { 2 },
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(t) = title {
                ui.label(
                    egui::RichText::new(t)
                        .font(body_font(env.size * 0.95, true))
                        .color(bar),
                );
                ui.add_space(env.size * 0.35);
            }
            render_blocks(ui, blocks, cx, inner_env);
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(r.left_top(), egui::pos2(r.left() + 3.0, r.bottom())),
        1.5,
        bar,
    );
}

// ── Code blocks ─────────────────────────────────────────────────────────

fn render_code(
    ui: &mut Ui,
    lang: &str,
    text: &str,
    src_start: Option<usize>,
    cx: &mut Ctx,
    env: Env,
) {
    let p = cx.p.palette;
    let id = cx.code_id;
    cx.code_id += 1;
    let font = FontId::new(env.size * 0.85, FontFamily::Monospace);

    egui::Frame::NONE
        .fill(p.code_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Diagram blocks show the rendered diagram unless the reader
            // asked for the source, or the current search match is inside.
            let diagram_kind = diagram::kind(lang);
            let src_id = egui::Id::new(("diagram_src", text));
            let want_source: bool = ui.data(|d| d.get_temp(src_id).unwrap_or(false));
            let show_diagram =
                diagram_kind.is_some() && !want_source && !current_match_in(src_start, text, cx);

            // Header: language tag + copy button
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(if lang.is_empty() { "text" } else { lang })
                        .font(body_font(12.0, false))
                        .color(p.muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mem_id = egui::Id::new(("code_copied", id));
                    let now = ui.input(|i| i.time);
                    let copied_at: Option<f64> = ui.data(|d| d.get_temp(mem_id));
                    let recently = copied_at.is_some_and(|t| now - t < 1.5);
                    let label = if recently { "✔ Copied" } else { "Copy" };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .font(body_font(12.0, false))
                            .color(p.muted),
                    )
                    .frame(false);
                    if ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().copy_text(text.to_string());
                        ui.data_mut(|d| d.insert_temp(mem_id, now));
                    }
                    if diagram_kind.is_some() {
                        let label = if show_diagram { "Source" } else { "Diagram" };
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .font(body_font(12.0, false))
                                .color(p.muted),
                        )
                        .frame(false);
                        if ui
                            .add(btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            ui.data_mut(|d| d.insert_temp(src_id, show_diagram));
                        }
                    }
                    if recently {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(250));
                    }
                });
            });
            ui.add_space(4.0);

            if let (true, Some(kind)) = (show_diagram, diagram_kind) {
                match diagram::get(ui.ctx(), kind, text, cx.p.is_dark) {
                    Status::Ready { uri, svg } => {
                        let img = egui::Image::from_bytes(uri, svg)
                            .fit_to_original_size(1.0)
                            .max_width(ui.available_width());
                        ui.vertical_centered(|ui| ui.add(img));
                        return;
                    }
                    Status::Pending => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.spinner();
                            ui.add_space(24.0);
                        });
                        return;
                    }
                    Status::Failed(err) => {
                        // Fall back to the source, with the reason on top.
                        ui.label(
                            egui::RichText::new(format!("⚠ {} diagram: {}", kind.name(), err))
                                .font(body_font(12.0, false))
                                .color(p.muted),
                        );
                        ui.add_space(4.0);
                    }
                }
            }

            let (job, has_current) = highlight_code(text, lang, src_start, &font, cx);
            egui::ScrollArea::horizontal()
                .id_salt(("code_scroll", id))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let resp = ui.add(egui::Label::new(job).selectable(true).extend());
                    if has_current && cx.p.scroll_to_match {
                        resp.scroll_to_me(Some(Align::Center));
                    }
                });
        });
}

/// Whether the current search match falls inside this code block.
fn current_match_in(src_start: Option<usize>, text: &str, cx: &Ctx) -> bool {
    let (Some(start), Some(i)) = (src_start, cx.p.search.current_match) else {
        return false;
    };
    cx.p.search
        .matches
        .get(i)
        .is_some_and(|m| m.end > start && m.start < start + text.len())
}

fn highlight_code(
    text: &str,
    lang: &str,
    src_start: Option<usize>,
    font: &FontId,
    cx: &Ctx,
) -> (LayoutJob, bool) {
    let p = cx.p.palette;
    let ss = syntax_set();
    let theme = &theme_set().themes[if cx.p.is_dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    }];
    let syntax = (!lang.is_empty())
        .then(|| ss.find_syntax_by_token(lang))
        .flatten();
    let plain = syntax.is_none();
    let syntax = syntax.unwrap_or_else(|| ss.find_syntax_plain_text());

    let matches = match src_start {
        Some(s) if cx.p.search.has_matches() => {
            local_matches(cx.p.search, &(s..s + text.len()), text)
        }
        _ => Vec::new(),
    };

    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut has_current = false;
    let mut hl = HighlightLines::new(syntax, theme);
    let mut offset = 0usize;

    let fmt_for = |style: &SyntectStyle| -> TextFormat {
        let c = style.foreground;
        TextFormat {
            font_id: font.clone(),
            color: if plain {
                p.text
            } else {
                Color32::from_rgb(c.r, c.g, c.b)
            },
            line_height: Some(font.size * 1.55),
            ..Default::default()
        }
    };

    for line in syntect::util::LinesWithEndings::from(text) {
        let regions = hl.highlight_line(line, ss).unwrap_or_default();
        for (style, seg) in regions {
            let seg_start = offset;
            let seg_end = offset + seg.len();
            let mut pos = 0;
            for &(ms, me, current) in &matches {
                if me <= seg_start || ms >= seg_end {
                    continue;
                }
                let a = ms.saturating_sub(seg_start).max(pos).min(seg.len());
                let b = (me - seg_start).min(seg.len());
                if a >= b || !seg.is_char_boundary(a) || !seg.is_char_boundary(b) {
                    continue;
                }
                if a > pos {
                    job.append(&seg[pos..a], 0.0, fmt_for(&style));
                }
                let mut f = fmt_for(&style);
                f.background = if current { p.search_current } else { p.search };
                f.color = Color32::BLACK;
                has_current |= current;
                job.append(&seg[a..b], 0.0, f);
                pos = b;
            }
            if pos < seg.len() {
                job.append(&seg[pos..], 0.0, fmt_for(&style));
            }
            offset = seg_end;
        }
    }
    (job, has_current)
}

// ── Tables ──────────────────────────────────────────────────────────────

fn render_table(
    ui: &mut Ui,
    aligns: &[Alignment],
    header: &[Inline],
    rows: &[Vec<Inline>],
    cx: &mut Ctx,
    env: Env,
) {
    let p = cx.p.palette;
    let n_cols = header
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    if n_cols == 0 {
        return;
    }
    let id = cx.table_id;
    cx.table_id += 1;

    // Each column gets at least the width of its longest word (so words
    // aren't broken mid-word), then the remaining space is shared in
    // proportion to how much text the column holds.
    let pad_x = 10.0;
    let char_w = env.size * 0.94 * 0.58;
    let mut weights = vec![1.0f32; n_cols];
    let mut mins = vec![0.0f32; n_cols];
    for row in std::iter::once(header).chain(rows.iter().map(|r| r.as_slice())) {
        for (c, cell) in row.iter().enumerate() {
            let text = plain_text(cell);
            let len = text.chars().count() as f32;
            let word = text
                .split_whitespace()
                .map(|w| w.chars().count())
                .max()
                .unwrap_or(0) as f32;
            weights[c] = weights[c].max(len.min(60.0));
            mins[c] = mins[c].max((word * char_w).min(160.0) + 2.0 * pad_x);
        }
    }
    let avail = ui.available_width() - 2.0;
    let widths = column_widths(&mins, &weights, avail);
    let total_w: f32 = widths.iter().sum();

    let cell_align = |c: usize| match aligns.get(c) {
        Some(Alignment::Center) => Align::Center,
        Some(Alignment::Right) => Align::Max,
        _ => Align::Min,
    };

    egui::ScrollArea::horizontal()
        .id_salt(("table_scroll", id))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Frame::NONE
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.set_width(total_w);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    let mut draw_row = |ui: &mut Ui, cells: &[Inline], is_header: bool, fill| {
                        let resp = egui::Frame::NONE.fill(fill).show(ui, |ui| {
                            ui.set_width(total_w);
                            ui.horizontal_top(|ui| {
                                for c in 0..n_cols {
                                    let w = widths[c];
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(w, 0.0),
                                        Layout::top_down(cell_align(c)),
                                        |ui| {
                                            ui.set_width(w);
                                            egui::Frame::NONE
                                                .inner_margin(Margin::symmetric(pad_x as i8, 7))
                                                .show(ui, |ui| {
                                                    ui.set_width(w - 2.0 * pad_x);
                                                    if let Some(cell) = cells.get(c) {
                                                        let base = TextBase {
                                                            size: env.size * 0.94,
                                                            color: if is_header {
                                                                p.heading
                                                            } else {
                                                                env.color
                                                            },
                                                            bold: is_header,
                                                            line_height: 1.5,
                                                        };
                                                        render_inline(ui, cell, cx, base);
                                                    }
                                                });
                                        },
                                    );
                                }
                            });
                        });
                        let r = resp.response.rect;
                        ui.painter()
                            .hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, p.border));
                    };

                    if !header.is_empty() {
                        draw_row(ui, header, true, p.surface);
                    }
                    for (i, row) in rows.iter().enumerate() {
                        let fill = if i % 2 == 1 {
                            p.stripe
                        } else {
                            Color32::TRANSPARENT
                        };
                        draw_row(ui, row, false, fill);
                    }
                });
        });
}

/// Distribute `avail` across columns: every column gets its minimum, the
/// rest is shared by weight. If the minimums don't fit, the table is as
/// wide as the minimums (and scrolls horizontally).
fn column_widths(mins: &[f32], weights: &[f32], avail: f32) -> Vec<f32> {
    let sum_min: f32 = mins.iter().sum();
    if sum_min >= avail {
        return mins.to_vec();
    }
    let extra = avail - sum_min;
    let sum_w: f32 = weights.iter().sum::<f32>().max(1.0);
    mins.iter()
        .zip(weights)
        .map(|(m, w)| m + extra * w / sum_w)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::column_widths;

    #[test]
    fn table_fits_available_width() {
        // A narrow "#" column next to two prose columns must not push the
        // table past the available width.
        let w = column_widths(&[30.0, 120.0, 120.0], &[1.0, 46.0, 60.0], 760.0);
        let total: f32 = w.iter().sum();
        assert!((total - 760.0).abs() < 0.01, "total {total}");
        assert!(w[0] < 40.0);
    }

    #[test]
    fn table_wider_than_space_uses_minimums() {
        let w = column_widths(&[300.0, 300.0, 300.0], &[1.0, 1.0, 1.0], 600.0);
        assert_eq!(w, vec![300.0, 300.0, 300.0]);
    }
}
