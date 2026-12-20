//! Diagram support: turns fenced code blocks such as ` ```mermaid ` into SVG.
//!
//! Every backend produces an SVG string; the renderer then shows it through
//! egui's SVG image loader (our font-aware `svg_loader`).
//! Conversion runs on a background thread and results are cached by a hash
//! of (kind, source, theme), so a diagram is only re-rendered when its
//! source or the light/dark theme changes.

use eframe::egui;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Mermaid,
    /// Raw SVG markup, shown as-is.
    Svg,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mermaid => "mermaid",
            Kind::Svg => "svg",
        }
    }
}

/// The diagram kind for a fenced code block's language tag, if any.
pub fn kind(lang: &str) -> Option<Kind> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "mermaid" | "mmd" => Some(Kind::Mermaid),
        "svg" => Some(Kind::Svg),
        _ => None,
    }
}

/// Convert diagram source to an SVG document. Pure and synchronous.
pub fn to_svg(kind: Kind, src: &str, dark: bool) -> Result<String, String> {
    match kind {
        Kind::Mermaid => {
            use mermaid_rs_renderer::{render_with_options, RenderOptions, Theme};
            let mut theme = if dark { Theme::dark() } else { Theme::modern() };
            // Let the page's code-block background show through.
            theme.background = "transparent".into();
            let opts = RenderOptions {
                theme,
                ..RenderOptions::default()
            };
            render_with_options(src, opts).map_err(|e| first_line(&e.to_string()))
        }
        Kind::Svg => {
            if src.contains("<svg") {
                Ok(src.to_string())
            } else {
                Err("no <svg> element found".into())
            }
        }
    }
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("render failed").to_string()
}

#[derive(Clone)]
pub enum Status {
    Pending,
    /// SVG bytes, plus the `bytes://` URI egui caches the texture under.
    Ready { uri: String, svg: Arc<[u8]> },
    Failed(String),
}

/// Bound on cached diagrams; live-editing a file creates a new entry per save.
const MAX_ENTRIES: usize = 256;

fn cache() -> &'static Mutex<HashMap<u64, Status>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Status>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn key(kind: Kind, src: &str, dark: bool) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (kind, src, dark).hash(&mut h);
    h.finish()
}

/// The current state of a diagram, starting a background render on first
/// request. `ctx` is repainted once the render finishes.
pub fn get(ctx: &egui::Context, kind: Kind, src: &str, dark: bool) -> Status {
    let k = key(kind, src, dark);
    let mut map = cache().lock().unwrap();
    if let Some(s) = map.get(&k) {
        return s.clone();
    }
    if map.len() >= MAX_ENTRIES {
        map.retain(|_, s| matches!(s, Status::Pending));
    }
    map.insert(k, Status::Pending);
    drop(map);

    let src = src.to_string();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // A malformed diagram must never take the viewer down with it.
        let result = std::panic::catch_unwind(|| to_svg(kind, &src, dark))
            .unwrap_or_else(|_| Err("renderer crashed on this diagram".into()));
        let status = match result {
            Ok(svg) => Status::Ready {
                uri: format!("bytes://diagram/{k:016x}.svg"),
                svg: Arc::from(svg.into_bytes()),
            },
            Err(e) => Status::Failed(e),
        };
        cache().lock().unwrap().insert(k, status);
        ctx.request_repaint();
    });
    Status::Pending
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_diagram_languages() {
        assert_eq!(kind("mermaid"), Some(Kind::Mermaid));
        assert_eq!(kind(" Mermaid "), Some(Kind::Mermaid));
        assert_eq!(kind("svg"), Some(Kind::Svg));
        assert_eq!(kind("rust"), None);
        assert_eq!(kind(""), None);
    }

    #[test]
    fn mermaid_flowchart_renders_svg_with_text() {
        let svg = to_svg(Kind::Mermaid, "flowchart LR\n  A[Start] --> B[End]", false).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("Start") && svg.contains("End"));
        assert!(!svg.contains("foreignObject"), "resvg cannot draw HTML labels");
    }

    #[test]
    fn mermaid_dark_theme_differs() {
        let src = "flowchart TD; A-->B";
        assert_ne!(
            to_svg(Kind::Mermaid, src, false).unwrap(),
            to_svg(Kind::Mermaid, src, true).unwrap()
        );
    }

    #[test]
    fn rendered_mermaid_parses_as_svg() {
        let svg = to_svg(Kind::Mermaid, "sequenceDiagram\n  Alice->>Bob: Hi", true).unwrap();
        resvg::usvg::Tree::from_str(&svg, &crate::svg_loader::options()).expect("valid SVG");
    }

    #[test]
    fn raw_svg_requires_svg_element() {
        assert!(to_svg(Kind::Svg, "<svg xmlns='http://www.w3.org/2000/svg'/>", false).is_ok());
        assert!(to_svg(Kind::Svg, "not svg", false).is_err());
    }
}
