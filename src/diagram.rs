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
    /// Graphviz DOT, laid out with the named engine (`dot`, `neato`, …).
    Graphviz(&'static str),
    /// Raw SVG markup, shown as-is.
    Svg,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mermaid => "mermaid",
            Kind::Graphviz(engine) => engine,
            Kind::Svg => "svg",
        }
    }
}

/// The diagram kind for a fenced code block's language tag, if any.
pub fn kind(lang: &str) -> Option<Kind> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "mermaid" | "mmd" => Some(Kind::Mermaid),
        "dot" | "graphviz" | "gv" => Some(Kind::Graphviz("dot")),
        // Fences named after another layout engine use that engine.
        "neato" => Some(Kind::Graphviz("neato")),
        "fdp" => Some(Kind::Graphviz("fdp")),
        "sfdp" => Some(Kind::Graphviz("sfdp")),
        "circo" => Some(Kind::Graphviz("circo")),
        "twopi" => Some(Kind::Graphviz("twopi")),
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
        Kind::Graphviz(engine) => graphviz(src, engine, dark),
        Kind::Svg => {
            if src.contains("<svg") {
                Ok(src.to_string())
            } else {
                Err("no <svg> element found".into())
            }
        }
    }
}

/// Render DOT with theme defaults, as `dot -G… -N… -E…` would apply them:
/// attributes written in the source still win.
fn graphviz(src: &str, engine: &str, dark: bool) -> Result<String, String> {
    use graphviz_pure::GlobalAttrs;
    use graphviz_pure_core::AttrMap;
    let attrs = |pairs: &[(&str, &str)]| {
        AttrMap::from_plain(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())))
    };
    // Graphviz has built-in metrics for Helvetica; the SVG loader maps the
    // fallback `sans-serif` to an installed font.
    let font = "Helvetica,Arial,sans-serif";
    let ink = if dark { "#c9d1d9" } else { "#24292f" };
    let globals = GlobalAttrs {
        // `pencolor` draws cluster outlines.
        graph: attrs(&[
            ("bgcolor", "transparent"),
            ("pencolor", ink),
            ("fontname", font),
            ("fontcolor", ink),
        ]),
        node: attrs(&[("fontname", font), ("color", ink), ("fontcolor", ink)]),
        edge: attrs(&[("fontname", font), ("color", ink), ("fontcolor", ink)]),
    };
    let rendered = graphviz_pure::render_dot_all(src, engine, "svg", &globals)
        .map_err(|e| first_line(&e.to_string()))?;
    // A block with several graphs shows the first, like an image would.
    rendered
        .into_output()
        .into_iter()
        .next()
        .ok_or_else(|| "no graph found".into())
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
    fn recognises_graphviz_languages() {
        assert_eq!(kind("dot"), Some(Kind::Graphviz("dot")));
        assert_eq!(kind("graphviz"), Some(Kind::Graphviz("dot")));
        assert_eq!(kind("neato"), Some(Kind::Graphviz("neato")));
    }

    #[test]
    fn graphviz_renders_svg_with_labels() {
        let svg = to_svg(Kind::Graphviz("dot"), "digraph { parse -> render }", false).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("parse") && svg.contains("render"));
        resvg::usvg::Tree::from_str(&svg, &crate::svg_loader::options()).expect("valid SVG");
    }

    #[test]
    fn graphviz_dark_theme_recolours_but_source_wins() {
        let src = "digraph { subgraph cluster_x { a } a -> b }";
        let svg = to_svg(Kind::Graphviz("dot"), src, true).unwrap();
        assert!(svg.contains("#c9d1d9"));
        assert!(!svg.contains("stroke=\"black\""), "cluster outline stays black");
        let svg = to_svg(Kind::Graphviz("dot"), "digraph { a [color=red]; a -> b }", true).unwrap();
        assert!(svg.contains("red"));
    }

    #[test]
    fn graphviz_other_engines_work() {
        for engine in ["neato", "circo", "fdp", "twopi"] {
            let svg = to_svg(Kind::Graphviz(engine), "graph { a -- b -- c -- a }", false);
            assert!(svg.is_ok_and(|s| s.contains("<svg")), "{engine}");
        }
    }

    #[test]
    fn graphviz_syntax_error_is_reported() {
        assert!(to_svg(Kind::Graphviz("dot"), "digraph { a -> }", false).is_err());
    }

    #[test]
    fn raw_svg_requires_svg_element() {
        assert!(to_svg(Kind::Svg, "<svg xmlns='http://www.w3.org/2000/svg'/>", false).is_ok());
        assert!(to_svg(Kind::Svg, "not svg", false).is_err());
    }
}
