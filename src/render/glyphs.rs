//! Fonts: the cell each one gives, and which glyph draws a character.
//!
//! GPUI's text system shapes, rasterises and caches the glyphs; this keeps
//! the three fonts the app draws with (see `Face`), measures their cells,
//! and remembers, per (character, style, face), the font and glyph that
//! shaping found (fallback fonts for emoji, CJK and symbols included), so a
//! frame shapes nothing it has drawn before. ASCII skips the hash map.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{FontId, FontStyle, FontWeight, GlyphId, SharedString, TextRun, TextSystem, WindowTextSystem, font, px};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphStyle {
    pub bold: bool,
    pub italic: bool,
}

impl GlyphStyle {
    pub const REGULAR: Self = Self { bold: false, italic: false };

    fn index(self) -> usize {
        self.bold as usize | (self.italic as usize) << 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    pub width: f32,
    pub height: f32,
    /// Distance from the top of the cell to the baseline.
    pub baseline: f32,
    pub underline_thickness: f32,
}

/// Which font a glyph is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// The terminal's font, as the settings choose it.
    Terminal,
    /// The font of the panels: the platform's default monospace font at a
    /// size set by the window scale only, so the panels keep their size
    /// while the terminal font changes.
    Ui,
    /// The tab bar's, menus' and notices' font: the terminal's family at
    /// the size the settings give, so they keep their size while a tab's
    /// font is zoomed.
    Bar,
}

/// The font and glyph that draw a character, found by shaping it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub font: FontId,
    pub id: GlyphId,
    pub emoji: bool,
}

#[derive(Clone, Copy)]
enum Slot {
    Unloaded,
    /// No font has it.
    Empty,
    Ready(Glyph),
}

/// One font of the cache: its family, size in physical pixels, cell, and
/// the glyphs found for it.
struct FaceState {
    family: String,
    font_px: f32,
    line_height: f32,
    metrics: CellMetrics,
    ascii: Vec<Slot>,
    other: HashMap<(char, GlyphStyle), Slot>,
}

impl FaceState {
    fn new(text: Option<&TextSystem>, family: &str, font_px: f32, line_height: f32) -> Self {
        let mut face = Self {
            family: String::new(),
            font_px,
            line_height,
            metrics: CellMetrics { width: 1.0, height: 1.0, baseline: 1.0, underline_thickness: 1.0 },
            ascii: vec![Slot::Unloaded; 128 * 4],
            other: HashMap::new(),
        };
        face.set(text, family, font_px, line_height);
        face
    }

    fn set(&mut self, text: Option<&TextSystem>, family: &str, font_px: f32, line_height: f32) {
        self.family = resolve_family(text, family);
        self.font_px = font_px;
        self.line_height = line_height;
        self.metrics = measure(text, &self.family, font_px, line_height);
        self.clear();
    }

    fn clear(&mut self) {
        self.ascii.fill(Slot::Unloaded);
        self.other.clear();
    }

    fn slot(&mut self, c: char, style: GlyphStyle) -> &mut Slot {
        if (c as u32) < 128 {
            &mut self.ascii[(c as usize) * 4 + style.index()]
        } else {
            self.other.entry((c, style)).or_insert(Slot::Unloaded)
        }
    }
}

/// The cell of `family` at `font_px`: the advance of "M" and the line
/// height, in whole pixels, with the baseline where the font's ascent and
/// descent are centred in the line.
fn measure(text: Option<&TextSystem>, family: &str, font_px: f32, line_height: f32) -> CellMetrics {
    let height = (font_px * line_height).round().max(1.0);
    let underline_thickness = (font_px / 14.0).round().max(1.0);
    let Some(ts) = text else {
        // No text system (unit tests): a typical monospace font's proportions.
        return CellMetrics { width: (font_px * 0.6).round().max(1.0), height, baseline: (height * 0.8).round(), underline_thickness };
    };
    let id = ts.resolve_font(&font(SharedString::from(family.to_owned())));
    let size = px(font_px);
    let width = ts.advance(id, size, 'M').map(|s| s.width.as_f32()).unwrap_or(font_px * 0.6);
    let ascent = ts.ascent(id, size).as_f32().abs();
    let descent = ts.descent(id, size).as_f32().abs();
    let baseline = ((height - (ascent + descent)) / 2.0 + ascent).round().clamp(1.0, height);
    CellMetrics { width: width.round().max(1.0), height, baseline, underline_thickness }
}

/// Line height of the panels' font.
const UI_LINE_HEIGHT: f32 = 1.2;

pub struct GlyphCache {
    /// None in unit tests, which measure fonts by rule of thumb.
    text: Option<Arc<TextSystem>>,
    /// Shapes single characters to find their glyphs.
    shaper: Option<WindowTextSystem>,
    /// The terminal's font, the panels' and the bar's (see `Face`).
    faces: [FaceState; 3],
    /// Changes whenever a face's font or size does.
    pub generation: u64,
}

impl GlyphCache {
    /// A cache drawing the terminal in `family` at `font_px`. The panels'
    /// font starts at the same size; `set_ui_font` sets it.
    pub fn new(text: Option<Arc<TextSystem>>, family: &str, font_px: f32, line_height: f32) -> Self {
        let t = text.as_deref();
        let terminal = FaceState::new(t, family, font_px, line_height);
        let ui = FaceState::new(t, crate::config::default_font(), font_px, UI_LINE_HEIGHT);
        let bar = FaceState::new(t, family, font_px, line_height);
        let shaper = text.clone().map(WindowTextSystem::new);
        Self { text, shaper, faces: [terminal, ui, bar], generation: 0 }
    }

    fn face(&self, face: Face) -> &FaceState {
        &self.faces[face as usize]
    }

    /// The cell of a face's font.
    pub fn metrics(&self, face: Face) -> CellMetrics {
        self.face(face).metrics
    }

    /// The family and size (in physical pixels) a face draws in.
    pub fn font_of(&self, face: Face) -> (&str, f32) {
        let f = self.face(face);
        (&f.family, f.font_px)
    }

    fn set_face(&mut self, face: Face, family: &str, font_px: f32, line_height: f32) {
        self.faces[face as usize].set(self.text.as_deref(), family, font_px, line_height);
        self.generation += 1;
    }

    /// Changes the terminal's font family, size or line height.
    pub fn set_font(&mut self, family: &str, font_px: f32, line_height: f32) {
        self.set_face(Face::Terminal, family, font_px, line_height);
    }

    /// Sets the terminal font's size, keeping its family and line height.
    pub fn set_font_px(&mut self, font_px: f32) {
        let f = self.face(Face::Terminal);
        if f.font_px != font_px {
            let (family, line_height) = (f.family.clone(), f.line_height);
            self.set_face(Face::Terminal, &family, font_px, line_height);
        }
    }

    /// Sets the bar's font (see `Face::Bar`).
    pub fn set_bar_font(&mut self, family: &str, font_px: f32, line_height: f32) {
        let resolved = resolve_family(self.text.as_deref(), family);
        let bar = self.face(Face::Bar);
        if bar.font_px != font_px || bar.line_height != line_height || bar.family != resolved {
            self.set_face(Face::Bar, family, font_px, line_height);
        }
    }

    /// The terminal font's cell at `font_px`, leaving the size in use alone
    /// (for the grids of tabs zoomed to another size).
    pub fn terminal_metrics_at(&mut self, font_px: f32) -> CellMetrics {
        let f = self.face(Face::Terminal);
        if f.font_px == font_px {
            return f.metrics;
        }
        measure(self.text.as_deref(), &f.family, font_px, f.line_height)
    }

    /// Sets the size of the panels' font (it changes with the window
    /// scale only).
    pub fn set_ui_font(&mut self, font_px: f32) {
        let ui = self.face(Face::Ui);
        if ui.font_px != font_px {
            let family = ui.family.clone();
            self.set_face(Face::Ui, &family, font_px, UI_LINE_HEIGHT);
        }
    }

    /// The glyph that draws `c` in `face`, shaping it on first use.
    pub fn get_in(&mut self, face: Face, c: char, style: GlyphStyle) -> Option<Glyph> {
        let f = &mut self.faces[face as usize];
        let known = if (c as u32) < 128 { f.ascii[(c as usize) * 4 + style.index()] } else { f.other.get(&(c, style)).copied().unwrap_or(Slot::Unloaded) };
        match known {
            Slot::Ready(g) => return Some(g),
            Slot::Empty => return None,
            Slot::Unloaded => {}
        }
        let slot = self.shape(face, c, style);
        *self.faces[face as usize].slot(c, style) = slot;
        match slot {
            Slot::Ready(g) => Some(g),
            _ => None,
        }
    }

    fn shape(&self, face: Face, c: char, style: GlyphStyle) -> Slot {
        let Some(shaper) = &self.shaper else { return Slot::Empty };
        if c.is_whitespace() || c.is_control() {
            return Slot::Empty;
        }
        let f = self.face(face);
        let mut ft = font(SharedString::from(f.family.clone()));
        if style.bold {
            ft.weight = FontWeight::BOLD;
        }
        if style.italic {
            ft.style = FontStyle::Italic;
        }
        let text = SharedString::from(c.to_string());
        let run = TextRun { len: text.len(), font: ft, color: gpui_kit::black(), background_color: None, underline: None, strikethrough: None };
        let layout = shaper.layout_line(text, px(f.font_px), &[run], None);
        layout
            .runs
            .iter()
            .find_map(|r| r.glyphs.first().map(|g| Glyph { font: r.font_id, id: g.id, emoji: g.is_emoji }))
            .map_or(Slot::Empty, Slot::Ready)
    }

    /// The bounds of `c`'s ink in `face`, relative to its pen position on
    /// the baseline, y growing downwards; for centring icons.
    pub fn ink(&mut self, face: Face, c: char) -> Option<(f32, f32, f32, f32)> {
        let g = self.get_in(face, c, GlyphStyle::REGULAR)?;
        let ts = self.text.as_ref()?;
        let size = px(self.face(face).font_px);
        let b = ts.typographic_bounds(g.font, size, c).ok()?;
        // Font units have y growing upwards from the baseline.
        Some((b.origin.x.as_f32(), -(b.origin.y.as_f32() + b.size.height.as_f32()), b.size.width.as_f32(), b.size.height.as_f32()))
    }

    /// Names of the installed monospace font families, in alphabetical
    /// order, with the family in use among them (for Options → Font).
    /// A family is monospace when "i" and "M" are equally wide.
    pub fn monospace_families(&self) -> Vec<String> {
        let mut v = vec![self.face(Face::Terminal).family.clone()];
        if let Some(ts) = &self.text {
            for name in ts.all_font_names() {
                if name.starts_with('.') || name.starts_with('@') {
                    continue;
                }
                let id = ts.resolve_font(&font(SharedString::from(name.clone())));
                let w = |c| ts.advance(id, px(16.0), c).map(|s| s.width.as_f32()).unwrap_or(0.0);
                let (i, m) = (w('i'), w('M'));
                if m > 0.0 && (i - m).abs() < 0.01 {
                    v.push(name);
                }
            }
        }
        v.sort_by_key(|n| n.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        v
    }

    /// The family drawn: the one asked for, or the fallback for it.
    pub fn family(&self) -> &str {
        &self.face(Face::Terminal).family
    }
}

/// Uses the requested family if installed, else the system monospace font.
fn resolve_family(text: Option<&TextSystem>, wanted: &str) -> String {
    let Some(ts) = text else { return wanted.to_owned() };
    let names = ts.all_font_names();
    let find = |name: &str| names.iter().find(|n| n.eq_ignore_ascii_case(name)).cloned();
    if let Some(n) = find(wanted) {
        return n;
    }
    for fallback in ["JetBrains Mono", "DejaVu Sans Mono", "Cascadia Mono", "Consolas", "Menlo", "Monaco", "Liberation Mono", "Noto Sans Mono", "Ubuntu Mono"] {
        if let Some(n) = find(fallback) {
            log::warn!("font '{wanted}' not found, using '{n}'");
            return n;
        }
    }
    log::warn!("font '{wanted}' not found, using the system's default");
    wanted.to_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The platform's text system, without a window.
    pub fn text_system() -> Arc<TextSystem> {
        thread_local! {
            static TS: Arc<TextSystem> = Arc::new(TextSystem::new(gpui_kit::platform::current_platform(true).text_system()));
        }
        TS.with(Arc::clone)
    }

    fn cache() -> GlyphCache {
        GlyphCache::new(Some(text_system()), "DejaVu Sans Mono", 16.0, 1.2)
    }

    fn has_dejavu() -> bool {
        text_system().all_font_names().iter().any(|n| n == "DejaVu Sans Mono")
    }

    #[test]
    fn cell_metrics_are_sane() {
        let g = cache();
        let m = g.metrics(Face::Terminal);
        assert!(m.width >= 6.0 && m.width <= 14.0, "width {}", m.width);
        assert_eq!(m.height, (16.0f32 * 1.2).round());
        assert!(m.baseline > 0.0 && m.baseline < m.height);
        assert_eq!(m.width.fract(), 0.0, "cell width is whole pixels");
    }

    #[test]
    fn glyphs_are_cached_and_whitespace_is_empty() {
        if !has_dejavu() {
            return;
        }
        let mut g = cache();
        let a = g.get_in(Face::Terminal, 'A', GlyphStyle::REGULAR).expect("A has a glyph");
        assert!(!a.emoji);
        assert_eq!(g.get_in(Face::Terminal, 'A', GlyphStyle::REGULAR), Some(a), "second lookup hits the cache");
        assert!(g.get_in(Face::Terminal, ' ', GlyphStyle::REGULAR).is_none());
        assert!(g.get_in(Face::Terminal, '\t', GlyphStyle::REGULAR).is_none());
        let bold = g.get_in(Face::Terminal, 'A', GlyphStyle { bold: true, italic: false }).unwrap();
        assert_ne!(bold.font, a.font, "bold is another font");
        assert!(g.get_in(Face::Terminal, 'Ж', GlyphStyle::REGULAR).is_some(), "Cyrillic");
    }

    #[test]
    fn changing_font_size_changes_metrics_and_forgets_glyphs() {
        let mut g = cache();
        let small = g.metrics(Face::Terminal);
        g.get_in(Face::Terminal, 'x', GlyphStyle::REGULAR);
        let generation = g.generation;
        g.set_font("DejaVu Sans Mono", 32.0, 1.2);
        assert!(g.metrics(Face::Terminal).width > small.width);
        assert!(g.metrics(Face::Terminal).height > small.height);
        assert!(g.generation > generation);
        assert!(g.faces[0].ascii.iter().all(|s| matches!(s, Slot::Unloaded)));
    }

    #[test]
    fn the_bar_font_keeps_its_size_when_the_terminal_font_is_zoomed() {
        let mut g = cache();
        g.set_bar_font("DejaVu Sans Mono", 16.0, 1.2);
        let bar = g.metrics(Face::Bar);
        g.set_font("DejaVu Sans Mono", 32.0, 1.2);
        assert_eq!(g.metrics(Face::Bar), bar);
        assert!(g.metrics(Face::Terminal).height > bar.height);
    }

    #[test]
    fn a_size_is_measured_without_switching_to_it() {
        let mut g = cache();
        let now = g.metrics(Face::Terminal);
        let big = g.terminal_metrics_at(32.0);
        assert!(big.width > now.width && big.height > now.height);
        assert_eq!(g.metrics(Face::Terminal), now, "the font in use is untouched");
        assert_eq!(g.terminal_metrics_at(16.0), now, "16 px is the size in use");
    }

    #[test]
    fn the_panel_font_keeps_its_size_when_the_terminal_font_changes() {
        let mut g = cache();
        g.set_ui_font(16.0);
        let ui = g.metrics(Face::Ui);
        g.set_font("DejaVu Sans Mono", 32.0, 2.0);
        assert_eq!(g.metrics(Face::Ui), ui, "terminal font and line height leave it alone");
        assert_ne!(g.metrics(Face::Terminal), ui);
        g.set_ui_font(32.0);
        assert!(g.metrics(Face::Ui).height > ui.height);
    }

    #[test]
    fn unknown_family_falls_back_to_an_installed_monospace_font() {
        let g = GlyphCache::new(Some(text_system()), "No Such Font 12345", 16.0, 1.2);
        if has_dejavu() {
            assert_ne!(g.family(), "No Such Font 12345");
        }
        assert!(g.metrics(Face::Terminal).width > 0.0);
    }

    #[test]
    fn without_a_text_system_cells_follow_the_size() {
        let g = GlyphCache::new(None, "Any", 20.0, 1.5);
        assert_eq!(g.metrics(Face::Terminal), CellMetrics { width: 12.0, height: 30.0, baseline: 24.0, underline_thickness: 1.0 });
    }
}
