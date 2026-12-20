use crate::document::Document;
use crate::file;
use crate::file::FileWatcher;
use crate::render::{self, LinkAction, RenderParams};
use crate::search::SearchState;
use crate::theme::{body_font, Palette, Theme, BODY_SIZE, READING_WIDTH};
use eframe::egui;
use egui::{Align, Key, KeyboardShortcut, Layout, Margin, Modifiers, RichText};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;

const SC_OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SC_FIND: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
const SC_OUTLINE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);
const SC_BACK: KeyboardShortcut = KeyboardShortcut::new(Modifiers::ALT, Key::ArrowLeft);
const SC_FWD: KeyboardShortcut = KeyboardShortcut::new(Modifiers::ALT, Key::ArrowRight);

pub struct MdReaderApp {
    pub current_file: Option<PathBuf>,
    pub content: Option<String>,
    pub doc: Option<Document>,
    pub error: Option<String>,
    pub theme: Theme,
    pub search: SearchState,
    pub show_search: bool,
    pub search_focus_requested: bool,
    pub show_outline: bool,
    pub history: Vec<PathBuf>,
    pub history_pos: usize,
    pub file_watcher: Option<FileWatcher>,
    pub scroll_to_match: bool,
    pub scroll_to_heading: Option<usize>,
    pub active_heading: Option<usize>,
    pub hovered_link: Option<String>,
    pub title_dirty: bool,
    /// Auto-copy: a drag started over the document text this gesture.
    pub drag_in_content: bool,
    /// Auto-copy: that drag actually moved (not just a click).
    pub drag_moved: bool,
    /// Auto-copy: inject a Copy event at the start of the next frame.
    pub pending_copy: bool,
    pub copied_at: Option<f64>,
    pub content_rect: egui::Rect,
    pub preserve_line_breaks: bool,
}

impl Default for MdReaderApp {
    fn default() -> Self {
        Self {
            current_file: None,
            content: None,
            doc: None,
            error: None,
            theme: Theme::default(),
            search: SearchState::default(),
            show_search: false,
            search_focus_requested: false,
            show_outline: false,
            history: Vec::new(),
            history_pos: 0,
            file_watcher: None,
            scroll_to_match: false,
            scroll_to_heading: None,
            active_heading: None,
            hovered_link: None,
            title_dirty: true,
            drag_in_content: false,
            drag_moved: false,
            pending_copy: false,
            copied_at: None,
            content_rect: egui::Rect::NOTHING,
            preserve_line_breaks: true,
        }
    }
}

impl MdReaderApp {
    pub fn new(file: Option<PathBuf>) -> Self {
        let mut app = Self {
            theme: crate::config::load_theme(),
            show_outline: crate::config::load_show_outline(),
            preserve_line_breaks: crate::config::load_preserve_line_breaks(),
            ..Default::default()
        };
        if let Some(path) = file {
            app.load_file(path);
        }
        app
    }

    fn set_content(&mut self, content: String) {
        self.doc = Some(Document::parse(&content));
        if !self.search.query.is_empty() {
            self.search.search(&content);
        }
        self.content = Some(content);
        self.error = None;
    }

    fn open_path(&mut self, path: PathBuf) {
        self.current_file = Some(path.clone());
        self.active_heading = None;
        self.title_dirty = true;
        match file::load_file_for_display(&path) {
            Ok(content) => self.set_content(content),
            Err(e) => {
                self.error = Some(e.to_string());
                self.content = None;
                self.doc = None;
            }
        }
        self.file_watcher = FileWatcher::new(&path).ok();
    }

    fn load_file(&mut self, path: PathBuf) {
        if self.history_pos < self.history.len().saturating_sub(1) {
            self.history.truncate(self.history_pos + 1);
        }
        self.history.push(path.clone());
        self.history_pos = self.history.len() - 1;
        crate::config::add_recent_file(&path);
        self.open_path(path);
    }

    fn go_back(&mut self) {
        if self.history_pos > 0 {
            self.history_pos -= 1;
            if let Some(p) = self.history.get(self.history_pos).cloned() {
                self.open_path(p);
            }
        }
    }

    fn go_forward(&mut self) {
        if self.history_pos + 1 < self.history.len() {
            self.history_pos += 1;
            if let Some(p) = self.history.get(self.history_pos).cloned() {
                self.open_path(p);
            }
        }
    }

    fn pick_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown", "mdx"])
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.load_file(path);
        }
    }

    fn open_search(&mut self) {
        self.show_search = true;
        self.search_focus_requested = true;
    }

    fn toggle_outline(&mut self) {
        self.show_outline = !self.show_outline;
        crate::config::save_show_outline(self.show_outline);
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            self.load_file(path);
        }

        if ctx.input_mut(|i| i.consume_shortcut(&SC_OPEN)) {
            self.pick_file();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_FIND)) {
            if self.show_search {
                self.search_focus_requested = true;
            } else {
                self.open_search();
            }
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_OUTLINE)) {
            self.toggle_outline();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_BACK)) {
            self.go_back();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_FWD)) {
            self.go_forward();
        }

        if self.show_search {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.show_search = false;
            } else if ctx.input(|i| {
                (i.key_pressed(Key::Enter) || i.key_pressed(Key::F3)) && i.modifiers.shift
            }) {
                self.search.prev_match();
                self.scroll_to_match = true;
            } else if ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::F3)) {
                self.search.next_match();
                self.scroll_to_match = true;
            }
        }
    }

    fn poll_watcher(&mut self) {
        let Some(watcher) = &self.file_watcher else {
            return;
        };
        let mut changed = false;
        loop {
            match watcher.receiver.try_recv() {
                Ok(Ok(_)) => changed = true,
                Ok(Err(_)) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.file_watcher = None;
                    break;
                }
            }
        }
        if changed {
            if let Some(path) = self.current_file.clone() {
                if let Ok(content) = file::load_file_for_display(&path) {
                    self.set_content(content);
                }
            }
        }
    }

    /// Copy-on-select: when a mouse drag that started over the document
    /// ends with text selected, ask egui to copy it. egui's label selection
    /// already gathers the selected text across all labels when it sees a
    /// Copy event (Ctrl+C), so we inject one in `raw_input_hook`.
    fn track_selection(&mut self, ctx: &egui::Context) {
        let (pressed, press_pos, dragging, released) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.press_origin(),
                i.pointer.is_decidedly_dragging(),
                i.pointer.primary_released(),
            )
        });
        if pressed {
            // Exclude the scrollbar strip on the right edge.
            let text_area = egui::Rect::from_min_max(
                self.content_rect.min,
                egui::pos2(self.content_rect.right() - 14.0, self.content_rect.bottom()),
            );
            self.drag_in_content = press_pos.is_some_and(|p| text_area.contains(p));
            self.drag_moved = false;
        }
        // is_decidedly_dragging() is already false on the release frame,
        // so remember it from the frames before.
        self.drag_moved |= self.drag_in_content && dragging;
        if released {
            let was_drag = self.drag_in_content && self.drag_moved;
            self.drag_in_content = false;
            self.drag_moved = false;
            let has_selection = ctx
                .plugin::<egui::text_selection::LabelSelectionState>()
                .lock()
                .has_selection();
            if was_drag && has_selection {
                self.pending_copy = true;
                self.copied_at = Some(ctx.input(|i| i.time));
                ctx.request_repaint();
            }
        }
    }

    fn copy_toast(&self, ctx: &egui::Context, p: &Palette) {
        let Some(at) = self.copied_at else { return };
        const SHOW: f64 = 1.6;
        let age = ctx.input(|i| i.time) - at;
        if age > SHOW {
            return;
        }
        // Fade out over the last 0.4 s.
        let alpha = ((SHOW - age) / 0.4).min(1.0) as f32;
        egui::Area::new("copy_toast".into())
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -40.0))
            .interactable(false)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(p.heading.gamma_multiply(0.92 * alpha))
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("✔  Text copied to clipboard")
                                .font(body_font(13.0, false))
                                .color(p.bg.gamma_multiply(alpha)),
                        );
                    });
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }

    // ── Header ──────────────────────────────────────────────────────────

    fn header(&mut self, ctx: &egui::Context, p: &Palette) {
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::NONE
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(egui::Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let back = self.history_pos > 0;
                    let fwd = self.history_pos + 1 < self.history.len();
                    if icon_button(ui, "⬅", "Back (Alt+←)", back) {
                        self.go_back();
                    }
                    if icon_button(ui, "➡", "Forward (Alt+→)", fwd) {
                        self.go_forward();
                    }
                    ui.add_space(4.0);
                    if icon_button(ui, "☰", "Outline (Ctrl+B)", self.doc.is_some()) {
                        self.toggle_outline();
                    }
                    ui.add_space(10.0);

                    let title = self
                        .current_file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "mdreader".into());
                    let resp = ui.label(
                        RichText::new(title)
                            .font(body_font(14.0, true))
                            .color(p.heading),
                    );
                    if let Some(path) = &self.current_file {
                        resp.on_hover_text(path.display().to_string());
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let theme_icon = if self.theme.is_dark() { "☀" } else { "🌙" };
                        if icon_button(ui, theme_icon, "Toggle light/dark", true) {
                            self.theme.toggle();
                            crate::config::save_theme(self.theme);
                        }
                        if icon_button(ui, "🔍", "Find (Ctrl+F)", self.content.is_some()) {
                            if self.show_search {
                                self.show_search = false;
                            } else {
                                self.open_search();
                            }
                        }
                        if icon_button(ui, "🗁", "Open file (Ctrl+O)", true) {
                            self.pick_file();
                        }
                    });
                });
            });

        if self.show_search {
            self.search_bar(ctx, p);
        }
    }

    fn search_bar(&mut self, ctx: &egui::Context, p: &Palette) {
        egui::TopBottomPanel::top("search_bar")
            .frame(
                egui::Frame::NONE
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(12, 6))
                    .stroke(egui::Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.search.query)
                            .hint_text("Find in document")
                            .desired_width(260.0)
                            .margin(egui::vec2(8.0, 4.0)),
                    );
                    if self.search_focus_requested {
                        resp.request_focus();
                        self.search_focus_requested = false;
                    }
                    if resp.changed() {
                        if let Some(content) = &self.content {
                            self.search.search(content);
                        }
                        self.scroll_to_match = true;
                    }
                    // Keep focus in the box after Enter (egui drops it on submit).
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        resp.request_focus();
                    }

                    let count_color = if !self.search.query.is_empty() && !self.search.has_matches()
                    {
                        p.caution
                    } else {
                        p.muted
                    };
                    ui.label(
                        RichText::new(if self.search.query.is_empty() {
                            String::new()
                        } else {
                            self.search.match_count()
                        })
                        .font(body_font(13.0, false))
                        .color(count_color),
                    );

                    let has = self.search.has_matches();
                    if icon_button(ui, "⏶", "Previous (Shift+Enter)", has) {
                        self.search.prev_match();
                        self.scroll_to_match = true;
                    }
                    if icon_button(ui, "⏷", "Next (Enter)", has) {
                        self.search.next_match();
                        self.scroll_to_match = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, "✕", "Close (Esc)", true) {
                            self.show_search = false;
                        }
                    });
                });
            });
    }

    // ── Outline ─────────────────────────────────────────────────────────

    fn outline(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(doc) = &self.doc else { return };
        if !self.show_outline {
            return;
        }
        egui::SidePanel::left("outline")
            .resizable(true)
            .default_width(240.0)
            .width_range(160.0..=420.0)
            .frame(
                egui::Frame::NONE
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(8, 12))
                    .stroke(egui::Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("CONTENTS")
                        .font(body_font(11.0, true))
                        .color(p.muted),
                );
                ui.add_space(8.0);
                if doc.headings.is_empty() {
                    ui.label(
                        RichText::new("No headings")
                            .font(body_font(13.0, false))
                            .color(p.muted),
                    );
                    return;
                }
                let min_level = doc.headings.iter().map(|h| h.level).min().unwrap_or(1);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, h) in doc.headings.iter().enumerate() {
                            let indent = (h.level - min_level) as f32 * 12.0;
                            let active = self.active_heading == Some(i);
                            let size = if h.level == min_level { 13.5 } else { 13.0 };
                            let text = RichText::new(&h.text)
                                .font(body_font(size, active || h.level == min_level))
                                .color(if active { p.accent } else if h.level == min_level { p.text } else { p.muted });
                            ui.horizontal(|ui| {
                                ui.add_space(indent);
                                let resp = ui.add(
                                    egui::Label::new(text)
                                        .truncate()
                                        .selectable(false)
                                        .sense(egui::Sense::click()),
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    self.scroll_to_heading = Some(i);
                                }
                                if active && self.scroll_to_heading.is_none() {
                                    // keep the active entry in view while reading
                                    resp.scroll_to_me(None);
                                }
                            });
                            ui.add_space(5.0);
                        }
                    });
            });
    }

    // ── Status bar ──────────────────────────────────────────────────────

    fn status_bar(&self, ctx: &egui::Context, p: &Palette) {
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::NONE
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                let font = body_font(12.0, false);
                ui.horizontal(|ui| {
                    if let Some(url) = &self.hovered_link {
                        ui.label(RichText::new(url).font(font.clone()).color(p.link));
                    } else if let Some(path) = &self.current_file {
                        ui.label(
                            RichText::new(path.display().to_string())
                                .font(font.clone())
                                .color(p.muted),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(doc) = &self.doc {
                            let words = doc.word_count;
                            let minutes = (words as f32 / 230.0).ceil().max(1.0) as usize;
                            ui.label(
                                RichText::new(format!("{} words · {} min read", words, minutes))
                                    .font(font)
                                    .color(p.muted),
                            );
                        }
                    });
                });
            });
    }

    // ── Welcome ─────────────────────────────────────────────────────────

    fn welcome(&self, ui: &mut egui::Ui, p: &Palette) -> Option<PathBuf> {
        let mut open = None;
        let width = 420.0f32.min(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.18).max(24.0));
            ui.label(
                RichText::new("mdreader")
                    .font(body_font(BODY_SIZE * 2.2, true))
                    .color(p.heading),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Open a Markdown file, or drop one on this window")
                    .color(p.muted),
            );
            ui.add_space(20.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Open file…   Ctrl+O").font(body_font(14.0, false)))
                        .corner_radius(6.0)
                        .min_size(egui::vec2(180.0, 34.0)),
                )
                .clicked()
            {
                open = Some(PathBuf::new());
            }

            let recent = crate::config::load_recent_files();
            if !recent.is_empty() {
                ui.add_space(36.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.label(
                            RichText::new("RECENT")
                                .font(body_font(11.0, true))
                                .color(p.muted),
                        );
                        ui.add_space(6.0);
                        for path in &recent {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.display().to_string());
                            let dir = path
                                .parent()
                                .map(|d| d.display().to_string())
                                .unwrap_or_default();
                            let resp = egui::Frame::NONE
                                .inner_margin(Margin::symmetric(10, 6))
                                .corner_radius(6.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new(&name).color(p.text));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&dir)
                                                .font(body_font(12.0, false))
                                                .color(p.muted),
                                        )
                                        .truncate(),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    resp.rect,
                                    6.0,
                                    p.accent.gamma_multiply(0.08),
                                );
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                open = Some(path.clone());
                            }
                        }
                    },
                );
            }
        });
        open
    }
}

fn icon_button(ui: &mut egui::Ui, icon: &str, tip: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(icon).size(16.0))
            .frame(false)
            .min_size(egui::vec2(30.0, 28.0)),
    )
    .on_hover_text(tip)
    .clicked()
}

impl eframe::App for MdReaderApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if std::mem::take(&mut self.pending_copy) {
            raw_input.events.push(egui::Event::Copy);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.theme.apply(ctx);
        let p = self.theme.palette();

        self.handle_input(ctx);
        self.track_selection(ctx);
        self.poll_watcher();

        if std::mem::take(&mut self.title_dirty) {
            let title = match self.current_file.as_ref().and_then(|p| p.file_name()) {
                Some(name) => format!("{} — mdreader", name.to_string_lossy()),
                None => "mdreader".to_string(),
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        self.header(ctx, &p);
        self.status_bar(ctx, &p);
        self.outline(ctx, &p);

        let mut pending_nav: Option<PathBuf> = None;
        let mut open_dialog = false;
        let mut hovered_link = None;

        let central = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(p.bg))
            .show(ctx, |ui| {
                if let Some(error) = &self.error {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.colored_label(p.caution, format!("Could not open file: {}", error));
                    });
                    return;
                }
                let Some(doc) = &self.doc else {
                    if let Some(path) = self.welcome(ui, &p) {
                        if path.as_os_str().is_empty() {
                            open_dialog = true;
                        } else {
                            pending_nav = Some(path);
                        }
                    }
                    return;
                };

                let scroll_to_match = std::mem::take(&mut self.scroll_to_match);
                let scroll_to_heading = self.scroll_to_heading.take();
                let base_dir = self
                    .current_file
                    .as_ref()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()));
                let highlight = self.show_search;
                let empty_search = SearchState::default();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(self.current_file.clone())
                    .show(ui, |ui| {
                        // Centered reading column.
                        let full = ui.available_rect_before_wrap();
                        let col_w = (full.width() - 48.0).min(READING_WIDTH).max(200.0);
                        let left = full.left() + ((full.width() - col_w) / 2.0).max(24.0);
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(left, full.top() + 28.0),
                            egui::vec2(col_w, f32::INFINITY),
                        );
                        let out = ui
                            .scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(Layout::top_down(Align::Min)),
                                |ui| {
                                    render::render_document(
                                        ui,
                                        doc,
                                        RenderParams {
                                            search: if highlight { &self.search } else { &empty_search },
                                            palette: p,
                                            is_dark: self.theme.is_dark(),
                                            base_dir: base_dir.as_deref(),
                                            scroll_to_match,
                                            scroll_to_heading,
                                            preserve_line_breaks: self.preserve_line_breaks,
                                        },
                                    )
                                },
                            )
                            .inner;
                        ui.add_space(64.0);

                        hovered_link = out.hovered_link;
                        self.active_heading = out.active_heading;
                        match out.link {
                            Some(LinkAction::OpenUrl(url)) => {
                                let _ = open::that(&url);
                            }
                            Some(LinkAction::NavigateFile(path)) => pending_nav = Some(path),
                            None => {}
                        }
                    });
            });

        self.content_rect = central.response.rect;
        self.copy_toast(ctx, &p);

        self.hovered_link = hovered_link;
        if open_dialog {
            self.pick_file();
        }
        if let Some(path) = pending_nav {
            self.load_file(path);
        }

        // Smooth-scroll animation needs continuous repaints.
        if ctx.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO) {
            ctx.request_repaint();
        }
    }
}
