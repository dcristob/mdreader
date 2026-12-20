use egui::{Color32, FontFamily, FontId};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Theme {
    Light,
    Dark,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::Dark
    }
}

/// Colors used by the markdown renderer and app chrome.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub heading: Color32,
    pub muted: Color32,
    pub link: Color32,
    pub border: Color32,
    pub code_bg: Color32,
    pub code_text: Color32,
    pub quote_bar: Color32,
    pub stripe: Color32,
    pub accent: Color32,
    pub note: Color32,
    pub tip: Color32,
    pub important: Color32,
    pub warning: Color32,
    pub caution: Color32,
    pub search: Color32,
    pub search_current: Color32,
}

/// Body text size in points; everything else is derived from it.
pub const BODY_SIZE: f32 = 16.0;
/// Maximum width of the reading column (~75 characters of body text).
pub const READING_WIDTH: f32 = 760.0;

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn body_font(size: f32, bold: bool) -> FontId {
    FontId::new(
        size,
        if bold {
            bold_family()
        } else {
            FontFamily::Proportional
        },
    )
}

impl Theme {
    pub fn palette(&self) -> Palette {
        match self {
            Theme::Light => Palette {
                bg: Color32::from_rgb(0xFB, 0xFA, 0xF7),
                surface: Color32::from_rgb(0xF2, 0xF0, 0xEB),
                text: Color32::from_rgb(0x2A, 0x2A, 0x2E),
                heading: Color32::from_rgb(0x14, 0x14, 0x18),
                muted: Color32::from_rgb(0x6B, 0x6B, 0x73),
                link: Color32::from_rgb(0x0B, 0x63, 0xC4),
                border: Color32::from_rgb(0xE2, 0xDF, 0xD8),
                code_bg: Color32::from_rgb(0xF3, 0xF1, 0xEC),
                code_text: Color32::from_rgb(0xB4, 0x2B, 0x4A),
                quote_bar: Color32::from_rgb(0xD5, 0xD1, 0xC8),
                stripe: Color32::from_rgb(0xF5, 0xF3, 0xEF),
                accent: Color32::from_rgb(0x0B, 0x63, 0xC4),
                note: Color32::from_rgb(0x09, 0x69, 0xDA),
                tip: Color32::from_rgb(0x1A, 0x7F, 0x37),
                important: Color32::from_rgb(0x82, 0x50, 0xDF),
                warning: Color32::from_rgb(0x9A, 0x67, 0x00),
                caution: Color32::from_rgb(0xCF, 0x22, 0x2E),
                search: Color32::from_rgb(0xFF, 0xE5, 0x8F),
                search_current: Color32::from_rgb(0xFF, 0xA9, 0x4D),
            },
            Theme::Dark => Palette {
                bg: Color32::from_rgb(0x1C, 0x1D, 0x21),
                surface: Color32::from_rgb(0x25, 0x27, 0x2C),
                text: Color32::from_rgb(0xD4, 0xD6, 0xDB),
                heading: Color32::from_rgb(0xF2, 0xF3, 0xF5),
                muted: Color32::from_rgb(0x8B, 0x8F, 0x98),
                link: Color32::from_rgb(0x6C, 0xB6, 0xFF),
                border: Color32::from_rgb(0x34, 0x37, 0x3E),
                code_bg: Color32::from_rgb(0x26, 0x28, 0x2E),
                code_text: Color32::from_rgb(0xF0, 0x8F, 0xA8),
                quote_bar: Color32::from_rgb(0x45, 0x49, 0x52),
                stripe: Color32::from_rgb(0x22, 0x24, 0x29),
                accent: Color32::from_rgb(0x6C, 0xB6, 0xFF),
                note: Color32::from_rgb(0x47, 0x8B, 0xE6),
                tip: Color32::from_rgb(0x46, 0x95, 0x4A),
                important: Color32::from_rgb(0x98, 0x6E, 0xE2),
                warning: Color32::from_rgb(0xC6, 0x9A, 0x26),
                caution: Color32::from_rgb(0xE5, 0x53, 0x4B),
                search: Color32::from_rgb(0xFF, 0xE0, 0x7A),
                search_current: Color32::from_rgb(0xFF, 0x9F, 0x43),
            },
        }
    }

    pub fn is_dark(&self) -> bool {
        *self == Theme::Dark
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let p = self.palette();
        let mut visuals = if self.is_dark() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = p.bg;
        visuals.window_fill = p.surface;
        visuals.extreme_bg_color = p.code_bg;
        visuals.code_bg_color = p.code_bg;
        visuals.faint_bg_color = p.stripe;
        visuals.hyperlink_color = p.link;
        visuals.override_text_color = None;
        visuals.widgets.noninteractive.fg_stroke.color = p.text;
        visuals.widgets.noninteractive.bg_stroke.color = p.border;
        visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
        visuals.window_corner_radius = 10.into();
        visuals.window_stroke.color = p.border;
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        use egui::TextStyle;
        style.text_styles.insert(TextStyle::Heading, body_font(BODY_SIZE * 1.6, true));
        style.text_styles.insert(TextStyle::Body, body_font(BODY_SIZE, false));
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(BODY_SIZE * 0.875, FontFamily::Monospace),
        );
        style.text_styles.insert(TextStyle::Button, body_font(14.0, false));
        style.text_styles.insert(TextStyle::Small, body_font(12.0, false));
        style.spacing.item_spacing = egui::vec2(8.0, 0.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        ctx.set_style(style);
    }

    pub fn toggle(&mut self) {
        *self = match self {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Light,
        };
    }
}

/// Register Inter (regular + bold) and JetBrains Mono, keeping egui's
/// bundled fonts as fallbacks for emoji/icons and missing glyphs.
/// Must run at startup: font changes only take effect on the next frame.
pub fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions};
    use std::sync::Arc;

    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!("../fonts/Inter-Regular.ttf"))),
    );
    fonts.font_data.insert(
        "inter_bold".into(),
        Arc::new(FontData::from_static(include_bytes!("../fonts/Inter-Bold.ttf"))),
    );
    fonts.font_data.insert(
        "jetbrains_mono".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../fonts/JetBrainsMono-Regular.ttf"
        ))),
    );

    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "inter".into());

    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.insert(0, "jetbrains_mono".into());

    let mut bold = vec!["inter_bold".to_string()];
    bold.extend(fallbacks);
    fonts.families.insert(bold_family(), bold);

    ctx.set_fonts(fonts);
}
