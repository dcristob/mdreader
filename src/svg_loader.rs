//! SVG image loader with sensible font defaults.
//!
//! `egui_extras`' built-in SVG loader uses usvg's default options, whose
//! fallback font is "Times New Roman" and whose generic families
//! (`sans-serif`, `serif`, `monospace`) map to Windows font names. On Linux
//! those are usually missing, and text in an SVG with no `font-family` gets
//! drawn with whatever font happens to match, sometimes a symbol font.
//!
//! This loader maps the generic families to fonts that are installed and is
//! registered after `install_image_loaders`, so egui (which tries the most
//! recently added loader first) uses it for every `.svg`, both diagrams and
//! SVG images referenced from markdown.

use eframe::egui;
use egui::load::{BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
use egui::mutex::Mutex;
use egui::ColorImage;
use resvg::usvg::{fontdb, Options};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

struct Entry {
    last_used: AtomicU64,
    result: Result<Arc<ColorImage>, String>,
}

pub struct SvgLoader {
    pass_index: AtomicU64,
    cache: Mutex<HashMap<String, HashMap<SizeHint, Entry>>>,
    /// Built on first use: loading the system font database takes ~20 ms.
    options: OnceLock<Options<'static>>,
}

impl SvgLoader {
    pub const ID: &'static str = egui::generate_loader_id!(SvgLoader);
}

/// The first of `candidates` that is installed.
fn first_installed(db: &fontdb::Database, candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .find(|name| db.faces().any(|f| f.families.iter().any(|(n, _)| n == *name)))
        .map(|s| s.to_string())
}

pub fn options() -> Options<'static> {
    let mut opts = Options::default();
    let db = opts.fontdb_mut();
    db.load_system_fonts();

    let sans = first_installed(
        db,
        &["Noto Sans", "DejaVu Sans", "Liberation Sans", "Arial", "Helvetica", "Cantarell"],
    );
    let serif = first_installed(
        db,
        &["Noto Serif", "DejaVu Serif", "Liberation Serif", "Times New Roman"],
    );
    let mono = first_installed(
        db,
        &["Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono", "Courier New"],
    );
    if let Some(f) = &sans {
        db.set_sans_serif_family(f.clone());
    }
    if let Some(f) = serif {
        db.set_serif_family(f);
    }
    if let Some(f) = mono {
        db.set_monospace_family(f);
    }
    // Text with no font-family: browsers default to serif, but a sans font
    // matches the reader UI and every diagram tool's output better. usvg
    // treats this as a literal family name, so give it the resolved one.
    if let Some(f) = sans {
        opts.font_family = f;
    }
    opts
}

impl Default for SvgLoader {
    fn default() -> Self {
        Self {
            pass_index: AtomicU64::new(0),
            cache: Mutex::new(HashMap::new()),
            options: OnceLock::new(),
        }
    }
}

impl ImageLoader for SvgLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str, size_hint: SizeHint) -> ImageLoadResult {
        if !uri.ends_with(".svg") {
            return Err(LoadError::NotSupported);
        }

        let mut cache = self.cache.lock();
        let bucket = cache.entry(uri.to_owned()).or_default();

        if let Some(entry) = bucket.get(&size_hint) {
            entry.last_used.store(self.pass_index.load(Relaxed), Relaxed);
            return match entry.result.clone() {
                Ok(image) => Ok(ImagePoll::Ready { image }),
                Err(err) => Err(LoadError::Loading(err)),
            };
        }

        match ctx.try_load_bytes(uri) {
            Ok(BytesPoll::Ready { bytes, .. }) => {
                let result =
                    egui_extras::image::load_svg_bytes_with_size(&bytes, size_hint, self.options.get_or_init(options))
                        .map(Arc::new);
                bucket.insert(
                    size_hint,
                    Entry {
                        last_used: AtomicU64::new(self.pass_index.load(Relaxed)),
                        result: result.clone(),
                    },
                );
                match result {
                    Ok(image) => Ok(ImagePoll::Ready { image }),
                    Err(err) => Err(LoadError::Loading(err)),
                }
            }
            Ok(BytesPoll::Pending { size }) => Ok(ImagePoll::Pending { size }),
            Err(err) => Err(err),
        }
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().retain(|key, _| key != uri);
    }

    fn forget_all(&self) {
        self.cache.lock().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .values()
            .flat_map(|bucket| bucket.values())
            .map(|entry| match &entry.result {
                Ok(image) => image.pixels.len() * std::mem::size_of::<egui::Color32>(),
                Err(err) => err.len(),
            })
            .sum()
    }

    fn end_pass(&self, pass_index: u64) {
        self.pass_index.store(pass_index, Relaxed);
        // Keep only the sizes used last pass when an SVG has been drawn at
        // several sizes (e.g. while resizing the window).
        self.cache.lock().retain(|_, bucket| {
            if bucket.len() >= 2 {
                bucket.retain(|_, e| pass_index <= e.last_used.load(Relaxed) + 1);
            }
            !bucket.is_empty()
        });
    }
}

