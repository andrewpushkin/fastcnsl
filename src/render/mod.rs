//! wgpu renderer. A frame is a list of instanced quads in six layers
//! (cell backgrounds, text, UI shapes and text, overlay shapes and text),
//! drawn in that order with one draw call.
//!
//! The layers are reusable `Vec`s that keep their capacity between frames,
//! and each one is written into the GPU buffer straight from its slice, so
//! building a frame allocates nothing in steady state.

mod boxdraw;
mod freetype;
pub mod glyphs;

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use winit::window::Window;

use crate::theme::Rgb;
use glyphs::{CellMetrics, Face, GlyphCache, GlyphStyle};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pub pos: [f32; 2],
    pub size: [f32; 2],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub kind: u32,
    pub radius: f32,
}

const KIND_RECT: u32 = 0;
const KIND_MASK_GLYPH: u32 = 1;
const KIND_COLOR_GLYPH: u32 = 2;
const KIND_ROUNDED: u32 = 3;
const KIND_CROSS: u32 = 4;
/// Text with ClearType coverage per colour channel.
const KIND_SUBPIXEL_GLYPH: u32 = 5;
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

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    screen: [f32; 2],
    atlas: [f32; 2],
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    /// What the bind group needs again when the glyph atlas grows.
    bind_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The atlas generation the bind group was made for.
    bind_generation: u64,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    layers: [Vec<Instance>; LAYERS],
    pub glyphs: GlyphCache,
    /// Adapter name and backend, for the About panel.
    pub gpu: String,
    /// Time spent on GPU setup and waiting for fonts, for the About panel.
    pub startup: String,
    /// The GPU blends with two sources, so ClearType text is possible.
    dual: bool,
}

/// out = colour * weights + destination * (1 - weights), per channel.
const DUAL_BLENDING: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Src1,
        dst_factor: wgpu::BlendFactor::OneMinusSrc1,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Src1Alpha,
        dst_factor: wgpu::BlendFactor::OneMinusSrc1Alpha,
        operation: wgpu::BlendOperation::Add,
    },
};

/// shader.wgsl plus the fragment entry point for the blending in use.
fn shader_source(dual: bool) -> String {
    let base = include_str!("shader.wgsl");
    if dual {
        format!(
            "enable dual_source_blending;\n{base}
struct FsOut {{
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) weights: vec4<f32>,
}};

@fragment
fn fs(v: VOut) -> FsOut {{
    let s = shade(v);
    return FsOut(vec4<f32>(s.color, 1.0), s.weights);
}}
"
        )
    } else {
        format!(
            "{base}
@fragment
fn fs(v: VOut) -> @location(0) vec4<f32> {{
    let s = shade(v);
    return vec4<f32>(s.color, s.weights.a);
}}
"
        )
    }
}

/// Whether the operating system draws text with sub-pixel smoothing
/// (ClearType). Only Windows is asked.
pub fn system_subpixel() -> bool {
    #[cfg(windows)]
    return system_cleartype().is_some();
    #[cfg(not(windows))]
    false
}

/// Whether the screen's sub-pixels run blue-green-red, as Windows'
/// ClearType settings say; elsewhere they are taken to be red-green-blue.
fn system_bgr() -> bool {
    #[cfg(windows)]
    return system_cleartype() == Some(true);
    #[cfg(not(windows))]
    false
}

/// Whether Windows draws text with ClearType (the "Adjust ClearType text"
/// setting), and whether the screen's sub-pixels run blue-green-red.
#[cfg(windows)]
#[allow(unsafe_code)]
fn system_cleartype() -> Option<bool> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETFONTSMOOTHING, SPI_GETFONTSMOOTHINGORIENTATION, SPI_GETFONTSMOOTHINGTYPE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        SystemParametersInfoW,
    };
    let get = |action| {
        let mut v = 0u32;
        // SAFETY: each of these queries writes one UINT into `v`.
        unsafe { SystemParametersInfoW(action, 0, Some(&mut v as *mut u32 as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }
            .ok()
            .map(|()| v)
    };
    const FE_FONTSMOOTHINGCLEARTYPE: u32 = 2;
    const FE_FONTSMOOTHINGORIENTATIONBGR: u32 = 0;
    let on = get(SPI_GETFONTSMOOTHING)? != 0 && get(SPI_GETFONTSMOOTHINGTYPE)? == FE_FONTSMOOTHINGCLEARTYPE;
    on.then(|| get(SPI_GETFONTSMOOTHINGORIENTATION) == Some(FE_FONTSMOOTHINGORIENTATIONBGR))
}

/// The wgpu backends for a chosen API, tried one at a time, and whether
/// to ask for a CPU adapter; None for the automatic choice.
fn gpu_backends(gpu: crate::config::GpuBackend) -> Option<(&'static [wgpu::Backends], bool)> {
    use crate::config::GpuBackend;
    Some(match gpu {
        GpuBackend::Auto => return None,
        GpuBackend::DirectX => (&[wgpu::Backends::DX12], false),
        GpuBackend::Vulkan => (&[wgpu::Backends::VULKAN], false),
        GpuBackend::OpenGl => (&[wgpu::Backends::GL], false),
        GpuBackend::Metal => (&[wgpu::Backends::METAL], false),
        // One at a time: all at once loaded the GPU drivers too (on
        // Linux 225 MB against 134 MB for lavapipe alone).
        GpuBackend::Software => (auto_backends(), true),
    })
}

/// GPU backends for the automatic choice, tried one at a time in order.
fn auto_backends() -> &'static [wgpu::Backends] {
    if cfg!(windows) {
        &[wgpu::Backends::DX12]
    } else if cfg!(target_os = "macos") {
        &[wgpu::Backends::METAL]
    } else {
        &[wgpu::Backends::VULKAN, wgpu::Backends::GL]
    }
}

/// A CPU rasteriser. OpenGL's llvmpipe reports itself as `Other`, so the
/// name is checked too.
fn is_software(info: &wgpu::AdapterInfo) -> bool {
    let name = info.name.to_lowercase();
    info.device_type == wgpu::DeviceType::Cpu
        || ["llvmpipe", "softpipe", "lavapipe", "swiftshader"].iter().any(|s| name.contains(s))
}

/// Draws into the frame's layers. Borrowed from the renderer for the
/// duration of one frame.
pub struct Painter<'a> {
    layers: &'a mut [Vec<Instance>; LAYERS],
    glyphs: &'a mut GlyphCache,
    queue: &'a wgpu::Queue,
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
    pub(crate) fn new(
        layers: &'a mut [Vec<Instance>; LAYERS],
        glyphs: &'a mut GlyphCache,
        queue: &'a wgpu::Queue,
        width: f32,
        height: f32,
    ) -> Self {
        let cell = glyphs.metrics(Face::Terminal);
        Self { layers, glyphs, queue, face: Face::Terminal, cell, width, height, origin: [0.0; 2], full: (width, height) }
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

    /// Draws text in `face` from here on; `cell` becomes its cell.
    pub fn set_face(&mut self, face: Face) {
        self.face = face;
        self.cell = self.glyphs.metrics(face);
    }

    pub fn rect(&mut self, layer: Layer, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.push(layer, Instance {
            pos: [x, y],
            size: [w, h],
            uv: [0.0; 4],
            color,
            kind: KIND_RECT,
            radius: 0.0,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rounded(&mut self, layer: Layer, x: f32, y: f32, w: f32, h: f32, r: f32, color: [f32; 4]) {
        self.push(layer, Instance {
            pos: [x, y],
            size: [w, h],
            uv: [0.0; 4],
            color,
            kind: KIND_ROUNDED,
            radius: r,
        });
    }

    /// An anti-aliased × filling the `size` square at (x, y), drawn with
    /// lines `stroke` pixels wide.
    pub fn cross(&mut self, layer: Layer, x: f32, y: f32, size: f32, stroke: f32, color: [f32; 4]) {
        self.push(layer, Instance {
            pos: [x, y],
            size: [size, size],
            uv: [0.0; 4],
            color,
            kind: KIND_CROSS,
            radius: stroke,
        });
    }

    /// One quarter of the circle of radius `r` around (cx, cy), stroked
    /// `stroke` wide: the upper-left quarter if `left` and `up`, and so on.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, layer: Layer, cx: f32, cy: f32, r: f32, stroke: f32, left: bool, up: bool, color: [f32; 4]) {
        let s = r + stroke / 2.0 + 1.0;
        self.push(layer, Instance {
            pos: [if left { cx - s } else { cx }, if up { cy - s } else { cy }],
            size: [s, s],
            uv: [0.0; 4],
            color,
            kind: KIND_ARC + left as u32 + 2 * up as u32,
            radius: stroke,
        });
    }

    /// Draws `c` with its pen at (x, top-of-cell y).
    pub fn glyph(&mut self, layer: Layer, c: char, style: GlyphStyle, x: f32, y: f32, color: [f32; 4]) {
        let cell = self.cell;
        if boxdraw::draw(self, layer, c, x, y, cell.width, cell.height, cell.underline_thickness, color) {
            return;
        }
        let Some(g) = self.glyphs.get_in(self.queue, self.face, c, style) else { return };
        // Whole pixels: the atlas is sampled texel for pixel, and a glyph
        // half a pixel off would land each pixel between two texels.
        self.push(layer, Instance {
            pos: [(x + g.left).round(), (y + self.cell.baseline - g.top).round()],
            size: [g.uv[2], g.uv[3]],
            uv: g.uv,
            color,
            kind: g.kind(),
            radius: 0.0,
        });
    }

    /// Draws `c` with its ink centred on (cx, cy), for icons. Text glyphs
    /// sit on a baseline, which puts symbols like × visibly low in a button.
    pub fn icon(&mut self, layer: Layer, c: char, cx: f32, cy: f32, color: [f32; 4]) {
        let Some(g) = self.glyphs.get_in(self.queue, self.face, c, GlyphStyle::REGULAR) else { return };
        let (w, h) = (g.uv[2], g.uv[3]);
        self.push(layer, Instance {
            pos: [(cx - w / 2.0).round(), (cy - h / 2.0).round()],
            size: [w, h],
            uv: g.uv,
            color,
            kind: g.kind(),
            radius: 0.0,
        });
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

impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        display: winit::event_loop::OwnedDisplayHandle,
        font_family: &str, font_px: f32, line_height: f32, subpixel: bool,
        gpu: crate::config::GpuBackend) -> Result<Self, String> {
        let start = std::time::Instant::now();
        let size = window.inner_size();
        // A chosen API that isn't available falls back to the automatic
        // choice, so a setting can't keep the app from starting.
        let mut chosen = None;
        if let Some((order, software)) = gpu_backends(gpu) {
            for &backends in order {
                match Self::adapter(&window, &display, backends, software).await {
                    Ok(found) => {
                        chosen = Some(found);
                        break;
                    }
                    Err(e) => log::warn!("gpu = {:?}: {backends:?}: {e}", gpu.label()),
                }
            }
            if chosen.is_none() {
                log::warn!("gpu = {:?} is not available; using the automatic choice", gpu.label());
            }
        }
        let (surface, adapter) = match chosen {
            Some(found) => found,
            None => Self::auto_adapter(&window, &display).await?,
        };
        let info = adapter.get_info();
        log::info!("GPU: {info:?}");
        let software = if info.device_type == wgpu::DeviceType::Cpu { ", software" } else { "" };
        let gpu = format!("{} ({:?}{software})", info.name, info.backend);
        // Dual-source blending blends each colour channel with its own
        // weight, which ClearType text needs.
        let dual = adapter.features().contains(wgpu::Features::DUAL_SOURCE_BLENDING);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("fastcnsl"),
                required_features: if dual { wgpu::Features::DUAL_SOURCE_BLENDING } else { wgpu::Features::empty() },
                // DirectX 12 makes its shader-visible descriptor heap this
                // big. The default, 1 000 000 descriptors of 32 bytes,
                // took about 90 MB of private memory once the runtime and
                // driver had made their copies; the renderer needs a few.
                required_limits: wgpu::Limits {
                    max_non_sampler_bindings: 4096,
                    ..wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
                },
                // Small allocation blocks: a terminal's few buffers and one
                // atlas don't need the big ones. With DirectX 12 this cut
                // the private memory from 344 MB to 181 MB, with the same
                // output speed (docs/BENCHMARK.md).
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;

        let caps = surface.get_capabilities(&adapter);
        // A non-sRGB surface keeps terminal colours exactly as specified.
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 1,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let gpu_time = start.elapsed();
        let hinted = glyphs::hinted(window.scale_factor());
        let glyphs = GlyphCache::new(&device, font_family, font_px, line_height, hinted, subpixel && dual);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source(dual).into()),
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atlas sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind_group = Self::make_bind_group(&device, &bgl, &globals, &glyphs, &sampler);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("layout"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });
        let attrs = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Uint32, 5 => Float32
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(if dual { DUAL_BLENDING } else { wgpu::BlendState::ALPHA_BLENDING }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let instance_capacity = 16 * 1024;
        let instances = Self::make_instance_buffer(&device, instance_capacity);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            bind_group,
            bind_layout: bgl,
            sampler,
            bind_generation: glyphs.generation,
            globals,
            instances,
            instance_capacity,
            layers: Default::default(),
            startup: format!("GPU {} ms, fonts {} ms", gpu_time.as_millis(), glyphs.font_wait.as_millis()),
            glyphs,
            gpu,
            dual,
        })
    }

    /// Switches between ClearType (where the GPU can blend it) and
    /// grayscale text. Clears the glyph atlas when it changes.
    pub fn set_subpixel(&mut self, subpixel: bool) {
        self.glyphs.set_subpixel(subpixel && self.dual);
    }

    /// One backend at a time, the first real GPU wins; failing that, the
    /// first software one. An instance with several backends loads all
    /// their drivers and keeps them: on Linux, OpenGL's beside Vulkan's
    /// cost 16-23 MB, and on Windows Vulkan and OpenGL slowed startup.
    /// Every backend at once is the last resort. WGPU_BACKEND still
    /// overrides this.
    async fn auto_adapter(
        window: &Arc<Window>,
        display: &winit::event_loop::OwnedDisplayHandle,
    ) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), String> {
        let mut software = None;
        for &backends in auto_backends() {
            match Self::adapter(window, display, backends, false).await {
                Ok(found) if !is_software(&found.1.get_info()) => return Ok(found),
                Ok(found) => {
                    log::info!("{backends:?}: only a software adapter, {}", found.1.get_info().name);
                    software.get_or_insert(found);
                }
                Err(e) => log::info!("{backends:?}: {e}"),
            }
        }
        if let Some(found) = software {
            return Ok(found);
        }
        log::warn!("no adapter from {:?}; trying every GPU backend", auto_backends());
        Self::adapter(window, display, wgpu::Backends::all(), false).await
    }

    /// Creates an instance with `backends`, a surface for the window and
    /// an adapter that can draw to it; with `software`, a CPU one.
    async fn adapter(
        window: &Arc<Window>,
        display: &winit::event_loop::OwnedDisplayHandle,
        backends: wgpu::Backends,
        software: bool,
    ) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), String> {
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display.clone()));
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc.with_env());
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: software,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| format!("no {} adapter: {e}", if software { "software" } else { "GPU" }))?;
        Ok((surface, adapter))
    }

    fn make_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        glyphs: &GlyphCache,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        let atlas_view = glyphs.texture().create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    fn make_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (capacity * std::mem::size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        // The same size again (a window shown or focused): the swapchain stays.
        if width == 0 || height == 0 || (width, height) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn cell(&self) -> CellMetrics {
        self.glyphs.metrics(Face::Terminal)
    }

    /// The cell of the panels' font.
    pub fn ui_cell(&self) -> CellMetrics {
        self.glyphs.metrics(Face::Ui)
    }

    /// True if the glyph atlas overflowed while building the last frame,
    /// in which case some glyphs were dropped and the frame should be rebuilt.
    pub fn needs_rebuild(&self) -> bool {
        self.glyphs.overflowed
    }

    /// Fills the frame's layers. Kept separate from [`present`](Self::present)
    /// so callers can hold the terminal lock only while building: presenting
    /// may block on vsync, and the PTY thread must not wait for that.
    pub fn build(&mut self, build: impl FnOnce(&mut Painter<'_>)) {
        for l in &mut self.layers {
            l.clear();
        }
        self.glyphs.overflowed = false;
        let (w, h) = (self.config.width as f32, self.config.height as f32);
        let mut painter = Painter::new(&mut self.layers, &mut self.glyphs, &self.queue, w, h);
        build(&mut painter);
    }

    /// Uploads the built layers and presents the frame. False when no
    /// frame could be shown: the surface was lost or outdated and has been
    /// set up again, so the caller should draw again.
    pub fn present(&mut self, clear: Rgb) -> bool {
        let total: usize = self.layers.iter().map(Vec::len).sum();
        if total > self.instance_capacity {
            self.instance_capacity = total.next_power_of_two();
            self.instances = Self::make_instance_buffer(&self.device, self.instance_capacity);
        }
        let mut offset = 0u64;
        for l in &self.layers {
            if !l.is_empty() {
                self.queue.write_buffer(&self.instances, offset, bytemuck::cast_slice(l));
                offset += std::mem::size_of_val(l.as_slice()) as u64;
            }
        }
        let globals = Globals {
            screen: [self.config.width as f32, self.config.height as f32],
            atlas: [self.glyphs.size() as f32; 2],
        };
        if self.bind_generation != self.glyphs.generation {
            self.bind_group =
                Self::make_bind_group(&self.device, &self.bind_layout, &self.globals, &self.glyphs, &self.sampler);
            self.bind_generation = self.glyphs.generation;
        }
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            other => {
                log::debug!("skipping frame: {other:?}");
                return false;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let c = clear.rgba(1.0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: c[0] as f64,
                            g: c[1] as f64,
                            b: c[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if total > 0 {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.draw(0..4, 0..total as u32);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        true
    }
}

/// Test support: a GPU device without a window, and a painter over it.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A headless device, or None where no adapter exists (tests then skip).
    pub fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .ok()
    }

    /// Everything a test needs to paint a frame and inspect the quads.
    pub struct Canvas {
        /// Kept alive for the queue and atlas texture.
        _device: wgpu::Device,
        pub queue: wgpu::Queue,
        pub glyphs: GlyphCache,
        pub layers: [Vec<Instance>; LAYERS],
    }

    impl Canvas {
        pub fn new() -> Option<Self> {
            let Some((device, queue)) = device() else {
                eprintln!("no GPU adapter: skipping GPU test");
                return None;
            };
            let glyphs = GlyphCache::new(&device, "DejaVu Sans Mono", 16.0, 1.2, true, false);
            Some(Self { _device: device, queue, glyphs, layers: Default::default() })
        }

        pub fn paint(&mut self, width: f32, height: f32, f: impl FnOnce(&mut Painter<'_>)) {
            for l in &mut self.layers {
                l.clear();
            }
            let mut p = Painter::new(&mut self.layers, &mut self.glyphs, &self.queue, width, height);
            f(&mut p);
        }

        pub fn layer(&self, l: Layer) -> &[Instance] {
            &self.layers[l as usize]
        }

        pub fn glyph_count(&self, l: Layer) -> usize {
            self.layer(l).iter().filter(|i| matches!(i.kind, KIND_MASK_GLYPH | KIND_COLOR_GLYPH | KIND_SUBPIXEL_GLYPH)).count()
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
    fn icons_are_centred_on_their_ink() {
        let Some(mut c) = Canvas::new() else { return };
        c.paint(100.0, 100.0, |p| p.icon(Layer::UiText, '×', 50.0, 40.0, [1.0; 4]));
        let i = c.layer(Layer::UiText)[0];
        let (mx, my) = (i.pos[0] + i.size[0] / 2.0, i.pos[1] + i.size[1] / 2.0);
        assert!((mx - 50.0).abs() <= 1.0 && (my - 40.0).abs() <= 1.0, "centre at ({mx}, {my})");
    }

    #[test]
    fn instance_layout_matches_the_shader() {
        // pos, size (2+2), uv (4), color (4), kind, radius = 14 × 4 bytes.
        assert_eq!(std::mem::size_of::<Instance>(), 56);
    }
}
