//! Drawing. A frame is a list of shapes and glyphs in six layers (cell
//! backgrounds, text, UI shapes and text, overlay shapes and text), built
//! by `view.rs` through a [`Painter`] and then painted by GPUI in that
//! order (see [`Renderer::paint`]).
//!
//! Positions are in physical pixels, as the views work in them; painting
//! divides them by the window's scale for GPUI's logical pixels. The
//! layers are reusable `Vec`s that keep their capacity between frames.

mod boxdraw;
pub mod glyphs;

use std::sync::Arc;

use gpui_kit::{Bounds, PathBuilder, Pixels, Rgba, TextSystem, fill, point, px, size};

use crate::theme::Rgb;
use glyphs::{CellMetrics, Face, GlyphCache, GlyphStyle};

/// One shape or glyph of a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Instance {
    pub pos: [f32; 2],
    pub size: [f32; 2],
    pub color: [f32; 4],
    pub kind: u32,
    /// Corner radius (rounded rectangles) or stroke width (crosses, arcs).
    pub radius: f32,
    /// The character, for glyphs and icons.
    pub glyph: Option<GlyphRef>,
}

/// A character to draw, in a style and face; `baseline` is its distance
/// below the instance's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphRef {
    pub c: char,
    pub style: GlyphStyle,
    pub face: Face,
    pub baseline: f32,
}

const KIND_RECT: u32 = 0;
const KIND_GLYPH: u32 = 1;
const KIND_ROUNDED: u32 = 3;
const KIND_CROSS: u32 = 4;
/// A glyph with its ink centred in the instance.
const KIND_ICON: u32 = 6;
/// Quarter-circle stroke; + 1 if the circle's centre is at the quad's
/// right edge, + 2 if at its bottom edge.
const KIND_ARC: u32 = 8;

#[derive(Clone, Copy)]
pub enum Layer {
    Background = 0,
    Text = 1,
    /// Tab bar, scrollbar, search bar.
    UiShapes = 2,
    UiText = 3,
    /// Menus and panels, above everything else.
    OverlayShapes = 4,
    OverlayText = 5,
}

pub(crate) const LAYERS: usize = 6;

pub struct Renderer {
    layers: [Vec<Instance>; LAYERS],
    pub glyphs: GlyphCache,
    /// The colour behind everything.
    clear: Rgb,
    /// Window size in physical pixels.
    size: (u32, u32),
    /// Draw text with ClearType-style coverage per colour channel.
    pub subpixel: bool,
    /// Graphics API, for the About panel.
    pub gpu: String,
    /// Time spent waiting for fonts, for the About panel.
    pub startup: String,
}

/// Whether the operating system draws text with sub-pixel smoothing
/// (ClearType). Only Windows is asked.
pub fn system_subpixel() -> bool {
    #[cfg(windows)]
    return system_cleartype();
    #[cfg(not(windows))]
    false
}

/// Whether Windows draws text with ClearType (the "Adjust ClearType text"
/// setting).
#[cfg(windows)]
#[allow(unsafe_code)]
fn system_cleartype() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETFONTSMOOTHING, SPI_GETFONTSMOOTHINGTYPE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let get = |action| {
        let mut v = 0u32;
        // SAFETY: each of these queries writes one UINT into `v`.
        unsafe { SystemParametersInfoW(action, 0, Some(&mut v as *mut u32 as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }
            .ok()
            .map(|()| v)
    };
    const FE_FONTSMOOTHINGCLEARTYPE: u32 = 2;
    get(SPI_GETFONTSMOOTHING).is_some_and(|v| v != 0) && get(SPI_GETFONTSMOOTHINGTYPE) == Some(FE_FONTSMOOTHINGCLEARTYPE)
}

/// The graphics API GPUI draws with on this platform, for the About panel.
fn graphics_api() -> &'static str {
    if cfg!(windows) {
        "Direct3D 11"
    } else if cfg!(target_os = "macos") {
        "Metal"
    } else {
        "Vulkan or OpenGL (wgpu)"
    }
}

/// Draws into the frame's layers. Borrowed from the renderer for the
/// duration of one frame.
pub struct Painter<'a> {
    layers: &'a mut [Vec<Instance>; LAYERS],
    glyphs: &'a GlyphCache,
    /// The font text is drawn in (see `set_face`), and its cell.
    face: Face,
    pub cell: CellMetrics,
    /// The size of the area being drawn (see `set_area`).
    pub width: f32,
    pub height: f32,
    /// Where that area starts in the window, added to every quad.
    origin: [f32; 2],
    /// The window's size, for `full_area`.
    full: (f32, f32),
}

impl<'a> Painter<'a> {
    pub(crate) fn new(layers: &'a mut [Vec<Instance>; LAYERS], glyphs: &'a GlyphCache, width: f32, height: f32) -> Self {
        let cell = glyphs.metrics(Face::Terminal);
        Self { layers, glyphs, face: Face::Terminal, cell, width, height, origin: [0.0; 2], full: (width, height) }
    }

    /// Draws into the area at (x, y), `w` by `h`, from here on: quads are
    /// moved by (x, y), rounded to whole pixels, and `width`/`height` are
    /// the area's.
    pub fn set_area(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.origin = [x.round(), y.round()];
        (self.width, self.height) = (w, h);
    }

    /// Draws into the whole window again.
    pub fn full_area(&mut self) {
        self.origin = [0.0; 2];
        (self.width, self.height) = self.full;
    }

    fn push(&mut self, layer: Layer, mut q: Instance) {
        q.pos[0] += self.origin[0];
        q.pos[1] += self.origin[1];
        self.layers[layer as usize].push(q);
    }

    fn shape(&mut self, layer: Layer, pos: [f32; 2], size: [f32; 2], kind: u32, radius: f32, color: [f32; 4]) {
        self.push(layer, Instance { pos, size, color, kind, radius, glyph: None });
    }

    /// Draws text in `face` from here on; `cell` becomes its cell.
    pub fn set_face(&mut self, face: Face) {
        self.face = face;
        self.cell = self.glyphs.metrics(face);
    }

    pub fn rect(&mut self, layer: Layer, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.shape(layer, [x, y], [w, h], KIND_RECT, 0.0, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rounded(&mut self, layer: Layer, x: f32, y: f32, w: f32, h: f32, r: f32, color: [f32; 4]) {
        self.shape(layer, [x, y], [w, h], KIND_ROUNDED, r, color);
    }

    /// An anti-aliased × filling the `size` square at (x, y), drawn with
    /// lines `stroke` pixels wide.
    pub fn cross(&mut self, layer: Layer, x: f32, y: f32, size: f32, stroke: f32, color: [f32; 4]) {
        self.shape(layer, [x, y], [size, size], KIND_CROSS, stroke, color);
    }

    /// One quarter of the circle of radius `r` around (cx, cy), stroked
    /// `stroke` wide: the upper-left quarter if `left` and `up`, and so on.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, layer: Layer, cx: f32, cy: f32, r: f32, stroke: f32, left: bool, up: bool, color: [f32; 4]) {
        let s = r + stroke / 2.0 + 1.0;
        let pos = [if left { cx - s } else { cx }, if up { cy - s } else { cy }];
        self.shape(layer, pos, [s, s], KIND_ARC + left as u32 + 2 * up as u32, stroke, color);
    }

    /// Draws `c` with its pen at (x, top-of-cell y).
    pub fn glyph(&mut self, layer: Layer, c: char, style: GlyphStyle, x: f32, y: f32, color: [f32; 4]) {
        let cell = self.cell;
        if boxdraw::draw(self, layer, c, x, y, cell.width, cell.height, cell.underline_thickness, color) {
            return;
        }
        if c.is_whitespace() || c.is_control() {
            return;
        }
        let glyph = GlyphRef { c, style, face: self.face, baseline: cell.baseline };
        let w = cell.width * crate::grid_width(c) as f32;
        self.push(layer, Instance { pos: [x, y], size: [w, cell.height], color, kind: KIND_GLYPH, radius: 0.0, glyph: Some(glyph) });
    }

    /// Draws `c` with its ink centred on (cx, cy), for icons. Text glyphs
    /// sit on a baseline, which puts symbols like × visibly low in a button.
    pub fn icon(&mut self, layer: Layer, c: char, cx: f32, cy: f32, color: [f32; 4]) {
        // × and + are drawn, centred exactly: GPUI gives no glyph ink
        // bounds on Linux, and fonts place these glyphs differently.
        let s = (self.cell.height * 0.42).round().max(5.0);
        let t = self.cell.underline_thickness;
        let (x, y) = ((cx - s / 2.0).round(), (cy - s / 2.0).round());
        match c {
            '×' => return self.cross(layer, x, y, s, t, color),
            '+' => {
                let mid = ((s - t) / 2.0).round();
                self.rect(layer, x, y + mid, s, t, color);
                self.rect(layer, x + mid, y, t, s, color);
                return;
            }
            _ => {}
        }
        let (w, h) = (self.cell.width, self.cell.height);
        let glyph = GlyphRef { c, style: GlyphStyle::REGULAR, face: self.face, baseline: 0.0 };
        self.push(layer, Instance { pos: [cx - w / 2.0, cy - h / 2.0], size: [w, h], color, kind: KIND_ICON, radius: 0.0, glyph: Some(glyph) });
    }

    /// Draws a string on the cell grid starting at x; returns the end x.
    pub fn text(&mut self, layer: Layer, s: &str, x: f32, y: f32, color: [f32; 4]) -> f32 {
        let mut x = x;
        for c in s.chars() {
            self.glyph(layer, c, GlyphStyle::REGULAR, x, y, color);
            x += self.cell.width * crate::grid_width(c) as f32;
        }
        x
    }
}

fn rgba(c: [f32; 4]) -> Rgba {
    Rgba { r: c[0], g: c[1], b: c[2], a: c[3] }
}

impl Renderer {
    /// A renderer drawing the terminal in `family` at `font_px` (physical
    /// pixels), measuring fonts with `text`.
    pub fn new(text: Option<Arc<TextSystem>>, family: &str, font_px: f32, line_height: f32, subpixel: bool) -> Self {
        let start = std::time::Instant::now();
        let glyphs = GlyphCache::new(text, family, font_px, line_height);
        let startup = format!("fonts {} ms", start.elapsed().as_millis());
        Self {
            layers: Default::default(),
            glyphs,
            clear: Rgb { r: 0, g: 0, b: 0 },
            size: (1, 1),
            subpixel,
            gpu: graphics_api().to_owned(),
            startup,
        }
    }

    pub fn set_subpixel(&mut self, subpixel: bool) {
        self.subpixel = subpixel;
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width.max(1), height.max(1));
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The terminal font's cell.
    pub fn cell(&self) -> CellMetrics {
        self.glyphs.metrics(Face::Terminal)
    }

    /// The panels' font's cell.
    pub fn ui_cell(&self) -> CellMetrics {
        self.glyphs.metrics(Face::Ui)
    }

    /// Always false: glyphs are never dropped mid-frame.
    pub fn needs_rebuild(&self) -> bool {
        false
    }

    /// Builds the next frame.
    pub fn build(&mut self, build: impl FnOnce(&mut Painter<'_>)) {
        for l in &mut self.layers {
            l.clear();
        }
        let (w, h) = self.size;
        let mut p = Painter::new(&mut self.layers, &self.glyphs, w as f32, h as f32);
        build(&mut p);
    }

    /// Sets the colour behind the frame; it is painted with the next
    /// `paint`. Always true (there is no surface to lose).
    pub fn present(&mut self, clear: Rgb) -> bool {
        self.clear = clear;
        true
    }

    /// Paints the frame built last into `window`, whose top-left is at
    /// `origin` (logical pixels).
    pub fn paint(&mut self, window: &mut gpui_kit::Window, origin: gpui_kit::Point<Pixels>) {
        let scale = window.scale_factor();
        let bounds = |pos: [f32; 2], sz: [f32; 2]| Bounds {
            origin: point(origin.x + px(pos[0] / scale), origin.y + px(pos[1] / scale)),
            size: size(px(sz[0] / scale), px(sz[1] / scale)),
        };
        let (w, h) = self.size;
        window.paint_quad(fill(bounds([0.0, 0.0], [w as f32, h as f32]), rgba(self.clear.rgba(1.0))));
        let layers = std::mem::take(&mut self.layers);
        for layer in &layers {
            for i in layer {
                match i.kind {
                    KIND_RECT => window.paint_quad(fill(bounds(i.pos, i.size), rgba(i.color))),
                    KIND_ROUNDED => window.paint_quad(fill(bounds(i.pos, i.size), rgba(i.color)).corner_radii(px(i.radius / scale))),
                    KIND_CROSS => {
                        let b = bounds(i.pos, i.size);
                        let inset = px(i.radius / scale / 2.0);
                        let (l, t) = (b.origin.x + inset, b.origin.y + inset);
                        let (r, bt) = (b.origin.x + b.size.width - inset, b.origin.y + b.size.height - inset);
                        let mut path = PathBuilder::stroke(px(i.radius / scale));
                        path.move_to(point(l, t));
                        path.line_to(point(r, bt));
                        path.move_to(point(r, t));
                        path.line_to(point(l, bt));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, rgba(i.color));
                        }
                    }
                    k if k >= KIND_ARC => {
                        let (left, up) = ((k - KIND_ARC) & 1 != 0, (k - KIND_ARC) & 2 != 0);
                        let s = i.size[0];
                        let r = s - i.radius / 2.0 - 1.0;
                        let cx = if left { i.pos[0] + s } else { i.pos[0] };
                        let cy = if up { i.pos[1] + s } else { i.pos[1] };
                        // The quarter from angle a0 to a0 + 90° (y down),
                        // as a cubic Bézier.
                        let a0 = match (left, up) {
                            (false, false) => 0.0f32,
                            (true, false) => 90.0,
                            (true, true) => 180.0,
                            (false, true) => 270.0,
                        }
                        .to_radians();
                        let a1 = a0 + std::f32::consts::FRAC_PI_2;
                        let k = 0.552_284_8 * r;
                        let at = |x: f32, y: f32| point(origin.x + px(x / scale), origin.y + px(y / scale));
                        let (p0, p3) = ((cx + r * a0.cos(), cy + r * a0.sin()), (cx + r * a1.cos(), cy + r * a1.sin()));
                        let c1 = (p0.0 - k * a0.sin(), p0.1 + k * a0.cos());
                        let c2 = (p3.0 + k * a1.sin(), p3.1 - k * a1.cos());
                        let mut path = PathBuilder::stroke(px(i.radius / scale));
                        path.move_to(at(p0.0, p0.1));
                        path.cubic_bezier_to(at(p3.0, p3.1), at(c1.0, c1.1), at(c2.0, c2.1));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, rgba(i.color));
                        }
                    }
                    KIND_GLYPH | KIND_ICON => {
                        let Some(g) = i.glyph else { continue };
                        let Some(found) = self.glyphs.get_in(g.face, g.c, g.style) else { continue };
                        let font_size = px(self.glyphs.font_of(g.face).1 / scale);
                        let (x, y) = if i.kind == KIND_ICON {
                            // Centre the ink on the instance's centre.
                            let (cx, cy) = (i.pos[0] + i.size[0] / 2.0, i.pos[1] + i.size[1] / 2.0);
                            match self.glyphs.ink(g.face, g.c) {
                                Some((ix, iy, iw, ih)) => (cx - ix - iw / 2.0, cy - iy - ih / 2.0),
                                None => (i.pos[0], i.pos[1] + self.glyphs.metrics(g.face).baseline),
                            }
                        } else {
                            (i.pos[0], i.pos[1] + g.baseline)
                        };
                        let at = point(origin.x + px(x / scale), origin.y + px(y / scale));
                        let _ = if found.emoji {
                            window.paint_emoji(at, found.font, found.id, font_size)
                        } else {
                            window.paint_glyph(at, found.font, found.id, font_size, rgba(i.color).into())
                        };
                    }
                    _ => {}
                }
            }
        }
        self.layers = layers;
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Everything a test needs to paint a frame and inspect the shapes.
    pub struct Canvas {
        pub glyphs: GlyphCache,
        pub layers: [Vec<Instance>; LAYERS],
    }

    impl Canvas {
        /// Always Some; an Option so tests written for GPU canvases that
        /// might be missing still read the same.
        pub fn new() -> Option<Self> {
            Some(Self { glyphs: GlyphCache::new(None, "DejaVu Sans Mono", 16.0, 1.2), layers: Default::default() })
        }

        pub fn paint(&mut self, width: f32, height: f32, f: impl FnOnce(&mut Painter<'_>)) {
            for l in &mut self.layers {
                l.clear();
            }
            let mut p = Painter::new(&mut self.layers, &self.glyphs, width, height);
            f(&mut p);
        }

        pub fn layer(&self, l: Layer) -> &[Instance] {
            &self.layers[l as usize]
        }

        pub fn glyph_count(&self, l: Layer) -> usize {
            self.layer(l).iter().filter(|i| matches!(i.kind, KIND_GLYPH | KIND_ICON)).count()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Canvas;
    use super::*;

    #[test]
    fn painter_writes_each_shape_to_its_layer() {
        let Some(mut c) = Canvas::new() else { return };
        c.paint(800.0, 600.0, |p| {
            p.rect(Layer::Background, 1.0, 2.0, 3.0, 4.0, [1.0; 4]);
            p.rounded(Layer::UiShapes, 0.0, 0.0, 10.0, 10.0, 3.0, [1.0; 4]);
            let end = p.text(Layer::OverlayText, "ab c", 10.0, 0.0, [1.0; 4]);
            assert_eq!(end, 10.0 + 4.0 * p.cell.width);
        });
        let bg = c.layer(Layer::Background);
        assert_eq!(bg.len(), 1);
        assert_eq!((bg[0].pos, bg[0].size, bg[0].kind), ([1.0, 2.0], [3.0, 4.0], KIND_RECT));
        assert_eq!(c.layer(Layer::UiShapes)[0].kind, KIND_ROUNDED);
        assert_eq!(c.layer(Layer::UiShapes)[0].radius, 3.0);
        // Three visible glyphs; the space draws nothing.
        assert_eq!(c.glyph_count(Layer::OverlayText), 3);
        assert!(c.layer(Layer::Text).is_empty());
    }

    #[test]
    fn an_area_offsets_quads_and_sets_the_size() {
        let Some(mut c) = Canvas::new() else { return };
        c.paint(800.0, 600.0, |p| {
            p.set_area(100.4, 30.0, 300.0, 200.0);
            assert_eq!((p.width, p.height), (300.0, 200.0));
            p.rect(Layer::UiShapes, 5.0, 6.0, 10.0, 10.0, [1.0; 4]);
            p.full_area();
            assert_eq!((p.width, p.height), (800.0, 600.0));
            p.rect(Layer::UiShapes, 5.0, 6.0, 10.0, 10.0, [1.0; 4]);
        });
        let q = c.layer(Layer::UiShapes);
        assert_eq!(q[0].pos, [105.0, 36.0]);
        assert_eq!(q[1].pos, [5.0, 6.0]);
    }

    #[test]
    fn icons_are_centred_on_their_point() {
        let Some(mut c) = Canvas::new() else { return };
        let centre = |i: &Instance| (i.pos[0] + i.size[0] / 2.0, i.pos[1] + i.size[1] / 2.0);
        let near = |(x, y): (f32, f32)| (x - 50.0).abs() <= 1.0 && (y - 40.0).abs() <= 1.0;
        c.paint(100.0, 100.0, |p| p.icon(Layer::UiText, '↑', 50.0, 40.0, [1.0; 4]));
        let i = c.layer(Layer::UiText)[0];
        assert!(near(centre(&i)), "centre at {:?}", centre(&i));
        assert_eq!(i.glyph.map(|g| g.c), Some('↑'));
        // × is a drawn cross and + two bars, centred whatever the font.
        c.paint(100.0, 100.0, |p| p.icon(Layer::UiText, '×', 50.0, 40.0, [1.0; 4]));
        let l = c.layer(Layer::UiText);
        assert!(l.len() == 1 && l[0].kind == KIND_CROSS && near(centre(&l[0])));
        c.paint(100.0, 100.0, |p| p.icon(Layer::UiText, '+', 50.0, 40.0, [1.0; 4]));
        let l = c.layer(Layer::UiText);
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|i| i.glyph.is_none() && near(centre(i))), "{l:?}");
    }

    #[test]
    fn glyphs_keep_their_baseline_and_wide_ones_take_two_cells() {
        let Some(mut c) = Canvas::new() else { return };
        c.paint(100.0, 100.0, |p| {
            p.glyph(Layer::Text, 'a', GlyphStyle::REGULAR, 0.0, 0.0, [1.0; 4]);
            p.glyph(Layer::Text, '漢', GlyphStyle::REGULAR, 10.0, 0.0, [1.0; 4]);
        });
        let cell = c.glyphs.metrics(Face::Terminal);
        let t = c.layer(Layer::Text);
        assert_eq!(t[0].glyph.unwrap().baseline, cell.baseline);
        assert_eq!((t[0].size[0], t[1].size[0]), (cell.width, 2.0 * cell.width));
    }
}
