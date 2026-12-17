//! The window: a GPUI view that hosts the app.
//!
//! GPUI owns the event loop. This view turns its input into the app's
//! events (`platform::event`), delivers what other threads send through the
//! proxy, paints the frame the app built (see `render.rs`), and carries out
//! what the app asked of the window (move, resize, title...). Sizes and
//! positions are converted to the physical pixels the app works in.

use std::ops::Range;
use std::time::Instant;

use gpui_kit::{
    App as Cx, AppContext, StatefulInteractiveElement, Bounds, Context, CursorStyle, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, Modifiers, ModifiersChangedEvent, MouseButton as GpuiButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Render, ResizeEdge, ScrollDelta, ScrollEvent, Styled, Subscription, Task, TextRenderingMode, UTF16Selection, Window as GpuiWindow,
    WindowAppearance, WindowControlArea, canvas, div, prelude::FluentBuilder as _, px,
};

use gpui_kit::component::setting::{SelectIndex, SettingsState};
use gpui_kit::component::{Theme, ThemeMode};

use crate::app::App;
use crate::options::{Bridge, Op};
use crate::platform::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, PhysicalPosition, WindowEvent};
use crate::platform::keyboard::{Key, ModifiersState, NamedKey};
use crate::platform::window::{ActiveEventLoop, CursorIcon, Request, ResizeDirection, Window};
use crate::session::UserEvent;

/// The key context of the terminal (while the Options window is closed).
const TERMINAL: &str = "Terminal";

/// Keys gpui-kit binds for itself that the terminal needs as plain keys:
/// Tab and Shift+Tab move the focus (the Root context), and Ctrl+Shift+I
/// opens GPUI's inspector. Key bindings run before `on_key_down`, so
/// without these the terminal never sees the keys. `NoAction` in the
/// terminal's context outranks those bindings there and only there: Tab
/// still moves between the Options window's controls.
fn terminal_keys() -> Vec<gpui_kit::KeyBinding> {
    use gpui_kit::{KeyBinding, NoAction};
    vec![
        KeyBinding::new("tab", NoAction, Some(TERMINAL)),
        KeyBinding::new("shift-tab", NoAction, Some(TERMINAL)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-shift-i", NoAction, Some(TERMINAL)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-i", NoAction, Some(TERMINAL)),
    ]
}

pub struct Host {
    app: App,
    el: ActiveEventLoop,
    focus: FocusHandle,
    /// The wake-up the app asked for last, and the task waiting for it.
    timer: Option<(Instant, Task<()>)>,
    /// The window's size (physical pixels) and scale as the app last saw them.
    seen: ((u32, u32), f32),
    /// The mouse is over the window.
    hovered: bool,
    /// Whether the window had the focus, as the app was last told.
    active: bool,
    /// The Options window: its page and scroll state, its focus, and the
    /// page it showed (None while closed).
    settings: Entity<SettingsState>,
    options_focus: FocusHandle,
    options_page: Option<crate::chrome::OptionsPage>,
    /// The theme gpui-kit's controls were last given: dark or not.
    kit_dark: Option<bool>,
    _pump: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// Whether the system appearance is dark.
fn is_dark(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

fn modifiers(m: &Modifiers) -> ModifiersState {
    let mut s = ModifiersState::empty();
    if m.shift {
        s |= ModifiersState::SHIFT;
    }
    if m.control {
        s |= ModifiersState::CONTROL;
    }
    if m.alt {
        s |= ModifiersState::ALT;
    }
    if m.platform {
        s |= ModifiersState::SUPER;
    }
    s
}

/// The modifiers held for a key press. GPUI on Linux drops Shift when it
/// changed the key ("<" for Shift+,): put it back, as the shortcut table
/// names keys unshifted ("Ctrl+Shift+,").
fn key_modifiers(k: &gpui_kit::Keystroke) -> ModifiersState {
    let mut s = modifiers(&k.modifiers);
    let one = k.key.chars().count() == 1;
    if one && (unshift(&k.key) != k.key || k.key.chars().all(char::is_uppercase)) {
        s |= ModifiersState::SHIFT;
    }
    s
}

/// GPUI's name of a key that doesn't type a character.
fn named_key(key: &str) -> Option<NamedKey> {
    use NamedKey as N;
    Some(match key {
        "enter" => N::Enter,
        "backspace" => N::Backspace,
        "tab" => N::Tab,
        "escape" => N::Escape,
        "space" => N::Space,
        "up" => N::ArrowUp,
        "down" => N::ArrowDown,
        "left" => N::ArrowLeft,
        "right" => N::ArrowRight,
        "home" => N::Home,
        "end" => N::End,
        "insert" => N::Insert,
        "delete" => N::Delete,
        "pageup" => N::PageUp,
        "pagedown" => N::PageDown,
        "f1" => N::F1,
        "f2" => N::F2,
        "f3" => N::F3,
        "f4" => N::F4,
        "f5" => N::F5,
        "f6" => N::F6,
        "f7" => N::F7,
        "f8" => N::F8,
        "f9" => N::F9,
        "f10" => N::F10,
        "f11" => N::F11,
        "f12" => N::F12,
        "shift" => N::Shift,
        "control" => N::Control,
        "alt" => N::Alt,
        "platform" => N::Super,
        _ => return None,
    })
}

/// The key a shifted punctuation key is on, on a US layout (Shift+, is
/// "<"), for shortcuts, which name the unshifted key.
fn unshift(c: &str) -> &str {
    const PAIRS: [(&str, &str); 21] = [
        ("<", ","),
        (">", "."),
        ("?", "/"),
        (":", ";"),
        ("\"", "'"),
        ("{", "["),
        ("}", "]"),
        ("|", "\\"),
        ("_", "-"),
        ("+", "="),
        ("~", "`"),
        ("!", "1"),
        ("@", "2"),
        ("#", "3"),
        ("$", "4"),
        ("%", "5"),
        ("^", "6"),
        ("&", "7"),
        ("*", "8"),
        ("(", "9"),
        (")", "0"),
    ];
    PAIRS.iter().find(|(s, _)| *s == c).map_or(c, |(_, u)| u)
}

/// Whether a key press types text, which then comes through the input
/// handler (with dead keys and input methods applied) rather than as a key.
fn types_text(e: &KeyDownEvent) -> bool {
    let k = &e.keystroke;
    let text = k.key_char.as_deref().is_some_and(|t| !t.is_empty() && !t.chars().any(char::is_control));
    let m = &k.modifiers;
    text && (e.prefer_character_input || (!m.control && !m.alt && !m.platform && !m.function))
}

/// The app's key event for a key press.
pub fn key_event(e: &KeyDownEvent) -> KeyEvent {
    let k = &e.keystroke;
    let m = &k.modifiers;
    let (logical_key, unshifted) = match named_key(&k.key) {
        Some(n) => (Key::Named(n), Key::Named(n)),
        None => {
            let shifted = match &k.key_char {
                Some(c) if !m.control && !m.alt && !m.platform && !c.is_empty() => c.clone(),
                _ if m.shift && k.key.chars().count() == 1 => k.key.to_uppercase(),
                _ => k.key.clone(),
            };
            let base = unshift(&k.key).to_lowercase();
            (Key::Character(shifted), Key::Character(base))
        }
    };
    let text = k.key_char.clone().or_else(|| match &logical_key {
        Key::Character(c) if c.chars().count() == 1 => Some(c.clone()),
        Key::Named(NamedKey::Space) => Some(" ".to_owned()),
        _ => None,
    });
    KeyEvent { logical_key, text, state: ElementState::Pressed, repeat: e.is_held, unshifted }
}

fn button(b: GpuiButton) -> Option<MouseButton> {
    Some(match b {
        GpuiButton::Left => MouseButton::Left,
        GpuiButton::Right => MouseButton::Right,
        GpuiButton::Middle => MouseButton::Middle,
        GpuiButton::Navigate(gpui_kit::NavigationDirection::Back) => MouseButton::Back,
        GpuiButton::Navigate(gpui_kit::NavigationDirection::Forward) => MouseButton::Forward,
    })
}

fn cursor_style(c: CursorIcon) -> CursorStyle {
    match c {
        CursorIcon::Default => CursorStyle::Arrow,
        CursorIcon::Text => CursorStyle::IBeam,
        CursorIcon::Pointer => CursorStyle::PointingHand,
        CursorIcon::ColResize => CursorStyle::ResizeColumn,
        CursorIcon::Grab => CursorStyle::OpenHand,
        CursorIcon::Grabbing => CursorStyle::ClosedHand,
        CursorIcon::EResize | CursorIcon::WResize => CursorStyle::ResizeLeftRight,
        CursorIcon::NResize | CursorIcon::SResize => CursorStyle::ResizeUpDown,
        CursorIcon::NwResize | CursorIcon::SeResize => CursorStyle::ResizeUpLeftDownRight,
        CursorIcon::NeResize | CursorIcon::SwResize => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn resize_edge(d: ResizeDirection) -> ResizeEdge {
    match d {
        ResizeDirection::North => ResizeEdge::Top,
        ResizeDirection::NorthEast => ResizeEdge::TopRight,
        ResizeDirection::East => ResizeEdge::Right,
        ResizeDirection::SouthEast => ResizeEdge::BottomRight,
        ResizeDirection::South => ResizeEdge::Bottom,
        ResizeDirection::SouthWest => ResizeEdge::BottomLeft,
        ResizeDirection::West => ResizeEdge::Left,
        ResizeDirection::NorthWest => ResizeEdge::TopLeft,
    }
}

/// Where the app's content is inside the window, in logical pixels from
/// each edge. On Linux, a window that draws its own frame (Wayland, or
/// X11 with a compositor) is wrapped by gpui-component in a frame: a
/// shadow (`window_paddings`) and a 1px border on each side not tiled
/// against a screen edge. Zero elsewhere.
fn content_insets(window: &GpuiWindow) -> gpui_kit::Edges<Pixels> {
    let mut e = gpui_kit::component::window_paddings(window);
    if let gpui_kit::Decorations::Client { tiling } = window.window_decorations() {
        const BORDER: f32 = 1.0;
        if !tiling.top {
            e.top += px(BORDER);
        }
        if !tiling.bottom {
            e.bottom += px(BORDER);
        }
        if !tiling.left {
            e.left += px(BORDER);
        }
        if !tiling.right {
            e.right += px(BORDER);
        }
    }
    e
}

/// The size of the app's content (the window inside its frame) in
/// physical pixels, and the scale.
fn physical(window: &GpuiWindow) -> ((u32, u32), f32) {
    let scale = window.scale_factor();
    let size = window.viewport_size();
    let e = content_insets(window);
    let (w, h) = ((size.width - e.left - e.right).as_f32().max(1.0), (size.height - e.top - e.bottom).as_f32().max(1.0));
    (((w * scale).round() as u32, (h * scale).round() as u32), scale)
}

impl Host {
    pub fn new(
        mut app: App,
        events: async_channel::Receiver<UserEvent>,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let el = ActiveEventLoop::default();
        let (size, scale) = physical(window);
        let shim = Window::new(size, scale as f64, window.is_maximized(), Some(is_dark(window.appearance())));
        app.resumed(&el, Some(cx.text_system().clone()), shim);

        let pump = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let alive = this.update_in(cx, |host, window, cx| {
                    host.app.user_event(&host.el, event);
                    // Handle what else has arrived before drawing.
                    while let Ok(event) = events.try_recv() {
                        host.app.user_event(&host.el, event);
                    }
                    host.after(window, cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        let subscriptions = vec![
            cx.observe_window_activation(window, |host, window, cx| {
                let active = window.is_window_active();
                if active != host.active {
                    host.active = active;
                    host.dispatch(WindowEvent::Focused(active), window, cx);
                }
            }),
            cx.observe_window_appearance(window, |host, window, cx| {
                host.dispatch(WindowEvent::ThemeChanged(is_dark(window.appearance())), window, cx);
            }),
        ];
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |host, cx| host.dispatch(WindowEvent::CloseRequested, window, cx)).ok();
            // The app quits itself (see `after`).
            false
        });
        let me = cx.entity().downgrade().into();
        cx.set_global(Bridge { host: Some(me), ..Bridge::default() });
        let settings = cx.new(|cx| SettingsState::new(window, cx));
        let mut host = Self {
            app,
            el,
            focus,
            timer: None,
            seen: (size, scale),
            hovered: true,
            active: true,
            settings,
            options_focus: cx.focus_handle(),
            options_page: None,
            kit_dark: None,
            _pump: pump,
            _subscriptions: subscriptions,
        };
        host.after(window, cx);
        host
    }

    /// Keeps the app's view of the window current, telling it when the
    /// size or scale changed.
    fn sync(&mut self, window: &mut GpuiWindow) {
        let (size, scale) = physical(window);
        if let Some(st) = self.app.state_mut() {
            st.window_shim().update(size, scale as f64, window.is_maximized(), Some(is_dark(window.appearance())));
            // Asked for the system's title bar and got none (Wayland).
            let client = matches!(window.window_decorations(), gpui_kit::Decorations::Client { .. });
            st.set_window_decorations(client);
        }
        let (old_size, old_scale) = self.seen;
        self.seen = (size, scale);
        if scale != old_scale {
            self.app.window_event(&self.el, WindowEvent::ScaleFactorChanged);
        }
        if size != old_size || scale != old_scale {
            self.app.window_event(&self.el, WindowEvent::Resized(size));
        }
    }

    /// Delivers a window event and does what follows from it.
    fn dispatch(&mut self, event: WindowEvent, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        self.sync(window);
        self.app.window_event(&self.el, event);
        self.after(window, cx);
    }

    /// After events: quits if the app is done, carries out its requests
    /// to the window, redraws if asked, and sets the next wake-up.
    fn after(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        let wake = self.app.about_to_wait(&self.el);
        if self.el.exiting() {
            self.app.exiting();
            cx.quit();
            return;
        }
        let Some(st) = self.app.state() else { return };
        let shim = st.window_shim();
        for r in shim.take_requests() {
            match r {
                Request::Move => window.start_window_move(),
                Request::Resize(d) => window.start_window_resize(resize_edge(d)),
                Request::Minimize => window.minimize_window(),
                Request::Maximize(_) => window.zoom_window(),
                Request::Title(t) => window.set_window_title(&t),
                Request::Attention => {}
                Request::Fullscreen => window.toggle_fullscreen(),
            }
        }
        if shim.take_redraw() {
            cx.notify();
        }
        if self.timer.as_ref().is_none_or(|(at, _)| wake < *at) {
            let wait = wake.saturating_duration_since(Instant::now());
            let task = cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update_in(cx, |host, window, cx| {
                    host.timer = None;
                    host.after(window, cx);
                });
            });
            self.timer = Some((wake, task));
        }
    }

    fn on_key_down(&mut self, e: &KeyDownEvent, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) || types_text(e) {
            // Typed text arrives through the input handler.
            return;
        }
        cx.stop_propagation();
        // The keystroke's own modifiers: a modifiers-changed event may not
        // have come first (keys sent by xdotool, a modifier pressed while
        // another window had the focus).
        self.dispatch(WindowEvent::ModifiersChanged(key_modifiers(&e.keystroke)), window, cx);
        self.dispatch(WindowEvent::KeyboardInput { event: key_event(e) }, window, cx);
    }

    /// The Options window is open: the mouse is its, not the terminal's.
    fn options_open(&self) -> bool {
        self.app.state().is_some_and(|st| st.options_page().is_some())
    }

    /// A mouse position in the window as the app's: physical pixels from
    /// the content's top left corner.
    fn mouse_at(&self, position: gpui_kit::Point<Pixels>, window: &GpuiWindow) -> PhysicalPosition {
        let scale = window.scale_factor() as f64;
        let e = content_insets(window);
        let (x, y) = ((position.x - e.left).as_f32() as f64, (position.y - e.top).as_f32() as f64);
        PhysicalPosition { x: x * scale, y: y * scale }
    }

    /// The position is on the window's frame (its shadow or border), which
    /// resizes the window, not on the app.
    fn on_frame(position: gpui_kit::Point<Pixels>, window: &GpuiWindow) -> bool {
        let (e, size) = (content_insets(window), window.viewport_size());
        position.x < e.left || position.y < e.top || position.x >= size.width - e.right || position.y >= size.height - e.bottom
    }

    /// Registers the window-wide mouse listeners for the next frame: they
    /// see every event, also outside the window while a button is held.
    fn listen(entity: &Entity<Self>, window: &mut GpuiWindow) {
        let e = entity.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                e.update(cx, |host, cx| {
                    if host.options_open() {
                        return;
                    }
                    let position = host.mouse_at(ev.position, window);
                    host.dispatch(WindowEvent::ModifiersChanged(modifiers(&ev.modifiers)), window, cx);
                    host.hovered = true;
                    host.dispatch(WindowEvent::CursorMoved { position }, window, cx);
                });
            }
        });
        let e = entity.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase.bubble()
                && let Some(b) = button(ev.button)
            {
                e.update(cx, |host, cx| {
                    if host.options_open() || Self::on_frame(ev.position, window) {
                        return;
                    }
                    host.focus.focus(window, cx);
                    let position = host.mouse_at(ev.position, window);
                    host.dispatch(WindowEvent::ModifiersChanged(modifiers(&ev.modifiers)), window, cx);
                    host.dispatch(WindowEvent::CursorMoved { position }, window, cx);
                    host.dispatch(WindowEvent::MouseInput { state: ElementState::Pressed, button: b }, window, cx);
                });
            }
        });
        let e = entity.clone();
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if phase.bubble()
                && let Some(b) = button(ev.button)
            {
                e.update(cx, |host, cx| {
                    if host.options_open() {
                        return;
                    }
                    let position = host.mouse_at(ev.position, window);
                    host.dispatch(WindowEvent::CursorMoved { position }, window, cx);
                    host.dispatch(WindowEvent::MouseInput { state: ElementState::Released, button: b }, window, cx);
                });
            }
        });
        let e = entity.clone();
        window.on_mouse_event(move |ev: &ScrollEvent, phase, window, cx| {
            if phase.bubble() {
                e.update(cx, |host, cx| {
                    if host.options_open() {
                        return;
                    }
                    let delta = match ev.delta {
                        ScrollDelta::Lines(p) => MouseScrollDelta::LineDelta(p.x, p.y),
                        ScrollDelta::Pixels(p) => {
                            let s = window.scale_factor() as f64;
                            MouseScrollDelta::PixelDelta(PhysicalPosition { x: p.x.as_f32() as f64 * s, y: p.y.as_f32() as f64 * s })
                        }
                    };
                    host.dispatch(WindowEvent::ModifiersChanged(modifiers(&ev.modifiers)), window, cx);
                    host.dispatch(WindowEvent::MouseWheel { delta }, window, cx);
                });
            }
        });
    }

    /// Carries out what the Options window asked for, keeps what it shows
    /// current, and keeps gpui-kit's theme and the text rendering in step
    /// with the app's.
    fn options(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        let ops = std::mem::take(&mut cx.global_mut::<Bridge>().ops);
        for op in ops {
            match op {
                Op::Do(action) => self.app.perform(&self.el, action),
                Op::Set(change) => self.app.change_config_boxed(change),
            }
        }
        if self.el.exiting() {
            return;
        }
        let Some(st) = self.app.state() else { return };
        let dark = st.dark();
        if self.kit_dark != Some(dark) {
            self.kit_dark = Some(dark);
            Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        }
        cx.set_text_rendering_mode(if st.subpixel_text() { TextRenderingMode::Subpixel } else { TextRenderingMode::Grayscale });
        let page = st.options_page();
        if page.is_some() {
            let now = st.options_state(self.app.config());
            cx.global_mut::<Bridge>().state = now;
        }
        match (self.options_page, page) {
            (None, Some(p)) => {
                // Opened: at the page the app asks for, with the focus.
                let ix = SelectIndex { page_ix: crate::options::page_index(p), group_ix: None };
                self.settings.update(cx, |s, cx| s.set_selected_index(ix, cx));
                self.options_focus.focus(window, cx);
            }
            (Some(_), None) => self.focus.focus(window, cx),
            _ => {}
        }
        // Keys for a shortcut go to the app, which binds them.
        if self.app.state().is_some_and(|st| st.capturing_keys()) && !self.focus.is_focused(window) {
            self.focus.focus(window, cx);
        }
        self.options_page = page;
        self.after_ops(window, cx);
    }

    /// `after` while drawing: the same, but asks for no new frame (this is
    /// one).
    fn after_ops(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        if self.el.exiting() {
            self.app.exiting();
            cx.quit();
            return;
        }
        let redraw = self.app.state().is_some_and(|st| st.window_shim().take_redraw());
        self.after(window, cx);
        if redraw && let Some(st) = self.app.state() {
            st.window_shim().request_redraw();
        }
    }

    /// Invisible areas over the drawn title bar that Windows treats as
    /// its own: the caption (drag, double-click, snap) and the buttons.
    fn control_areas(&self, scale: f32) -> Vec<gpui_kit::AnyElement> {
        let Some(st) = self.app.state() else { return Vec::new() };
        if !cfg!(windows) || !self.app.custom_title_bar() {
            return Vec::new();
        }
        let bar = st.tab_bar();
        let area = |r: crate::ui::Rect, kind: WindowControlArea, id: &'static str| {
            div()
                .id(id)
                .absolute()
                .left(px(r.x / scale))
                .top(px(r.y / scale))
                .w(px(r.w / scale))
                .h(px(r.h / scale))
                .window_control_area(kind)
                .into_any_element()
        };
        let mut out = Vec::new();
        for (r, kind, id) in [
            (bar.minimize, WindowControlArea::Min, "min"),
            (bar.maximize, WindowControlArea::Max, "max"),
            (bar.close, WindowControlArea::Close, "close"),
        ] {
            if let Some(r) = r {
                out.push(area(r, kind, id));
            }
        }
        for (k, r) in st.caption_gaps().into_iter().enumerate() {
            out.push(
                div()
                    .id(("drag", k))
                    .absolute()
                    .left(px(r.x / scale))
                    .top(px(r.y / scale))
                    .w(px(r.w / scale))
                    .h(px(r.h / scale))
                    .window_control_area(WindowControlArea::Drag)
                    .into_any_element(),
            );
        }
        out
    }
}

impl Render for Host {
    fn render(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window);
        self.options(window, cx);
        self.app.window_event(&self.el, WindowEvent::RedrawRequested);
        // Animations (fades, scrolling) ask for the next frame.
        if self.app.state().is_some_and(|st| st.window_shim().take_redraw()) {
            window.request_animation_frame();
        }
        let entity = cx.entity();
        let scale = window.scale_factor();
        div()
            .id("fastcnsl")
            .size_full()
            .track_focus(&self.focus)
            .when(self.options_page.is_none(), |root| root.key_context(TERMINAL))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_modifiers_changed(cx.listener(|host, e: &ModifiersChangedEvent, window, cx| {
                host.dispatch(WindowEvent::ModifiersChanged(modifiers(&e.modifiers)), window, cx);
            }))
            .on_hover(cx.listener(|host, hovered: &bool, window, cx| {
                if !*hovered && host.hovered {
                    host.hovered = false;
                    host.dispatch(WindowEvent::CursorLeft, window, cx);
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds: Bounds<Pixels>, (), window, cx| {
                        Host::listen(&entity, window);
                        // Sizes and mouse positions assume the content is here.
                        let e = content_insets(window);
                        if (bounds.origin.x - e.left).as_f32().abs() > 0.5 || (bounds.origin.y - e.top).as_f32().abs() > 0.5 {
                            log::warn!("content at {:?}, expected at ({:?}, {:?})", bounds.origin, e.left, e.top);
                        }
                        window.handle_input(&entity.read(cx).focus.clone(), ElementInputHandler::new(bounds, entity.clone()), cx);
                        entity.update(cx, |host, _| {
                            if let Some(st) = host.app.state_mut() {
                                let cursor = st.window_shim().cursor();
                                st.renderer_mut().paint(window, bounds.origin);
                                window.set_window_cursor_style(cursor_style(cursor));
                            }
                            host.app.first_frame();
                        });
                    },
                )
                .size_full(),
            )
            .children(self.control_areas(scale))
            .when(self.options_page.is_some(), |root| root.child(crate::options::overlay(&self.settings, &self.options_focus, cx)))
    }
}

/// Text from the keyboard and input methods.
impl EntityInputHandler for Host {
    fn text_for_range(&mut self, _: Range<usize>, _: &mut Option<Range<usize>>, _: &mut GpuiWindow, _: &mut Context<Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut GpuiWindow, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut GpuiWindow, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut GpuiWindow, _: &mut Context<Self>) {}

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        if !text.is_empty() {
            self.dispatch(WindowEvent::Ime(Ime::Commit(text.to_owned())), window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        _: Option<Range<usize>>,
        _: &mut GpuiWindow,
        _: &mut Context<Self>,
    ) {
    }

    fn bounds_for_range(&mut self, _: Range<usize>, bounds: Bounds<Pixels>, window: &mut GpuiWindow, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        // The input method's window goes by the text cursor.
        let st = self.app.state()?;
        let scale = window.scale_factor();
        let (x, y, w, h) = st.ime_cursor(self.app.config());
        Some(Bounds {
            origin: gpui_kit::point(bounds.origin.x + px(x / scale), bounds.origin.y + px(y / scale)),
            size: gpui_kit::size(px(w / scale), px(h / scale)),
        })
    }

    fn character_index_for_point(&mut self, _: gpui_kit::Point<Pixels>, _: &mut GpuiWindow, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

/// Opens the window and runs the app until it quits.
pub fn run(app: App, events: async_channel::Receiver<UserEvent>, linux_backend: Option<crate::config::DisplayBackend>) {
    let application = application(linux_backend);
    application.with_assets(gpui_kit::assets::Assets).run(move |cx: &mut Cx| {
        gpui_kit::init(cx);
        cx.bind_keys(terminal_keys());
        let (w, h) = app.initial_size(Some(cx.text_system().clone()));
        let custom = app.custom_title_bar();
        let bounds = Bounds::centered(None, gpui_kit::size(px(w), px(h)), cx);
        let options = gpui_kit::WindowOptions {
            window_bounds: Some(gpui_kit::WindowBounds::Windowed(bounds)),
            titlebar: if custom {
                Some(gpui_kit::TitlebarOptions {
                    title: Some("fastcnsl".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(gpui_kit::point(px(9.0), px(9.0))),
                })
            } else {
                Some(gpui_kit::TitlebarOptions { title: Some("fastcnsl".into()), ..Default::default() })
            },
            window_decorations: Some(if custom { gpui_kit::WindowDecorations::Client } else { gpui_kit::WindowDecorations::Server }),
            app_id: Some("fastcnsl".into()),
            window_min_size: Some(gpui_kit::size(px(200.0), px(120.0))),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| Host::new(app, events, window, cx)));
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                eprintln!("fastcnsl: cannot open a window: {e}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

/// The GPUI application, on Linux with the display protocol the settings
/// ask for.
fn application(linux_backend: Option<crate::config::DisplayBackend>) -> gpui_kit::Application {
    #[cfg(target_os = "linux")]
    {
        use crate::config::DisplayBackend;
        use gpui_kit::WindowingModes as M;
        match linux_backend {
            Some(DisplayBackend::X11) => return gpui_kit::platform::linux(M::X11),
            Some(DisplayBackend::Wayland) => return gpui_kit::platform::linux(M::WAYLAND),
            _ => {}
        }
    }
    let _ = linux_backend;
    gpui_kit::application()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Keystroke;

    fn press(key: &str, key_char: Option<&str>, m: Modifiers) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: Keystroke { modifiers: m, key: key.into(), key_char: key_char.map(Into::into) },
            is_held: false,
            prefer_character_input: false,
        }
    }

    #[test]
    fn letters_type_text_and_shortcuts_do_not() {
        assert!(types_text(&press("a", Some("a"), Modifiers::none())));
        assert!(types_text(&press("a", Some("A"), Modifiers::shift())));
        assert!(!types_text(&press("t", None, Modifiers::control_shift())));
        assert!(!types_text(&press("enter", None, Modifiers::none())));
        assert!(!types_text(&press("x", Some("x"), Modifiers::alt())), "Alt+x is a key, sent as ESC x");
    }

    #[test]
    fn terminal_gets_tab_and_options_keep_it() {
        // Any action stands in for gpui-kit's own (root::Tab is private).
        use gpui_kit::component::dock::ToggleZoom as Focus;
        let mut bindings = vec![
            gpui_kit::KeyBinding::new("tab", Focus, Some("Root")),
            gpui_kit::KeyBinding::new("shift-tab", Focus, Some("Root")),
            gpui_kit::KeyBinding::new("ctrl-shift-i", Focus, None),
        ];
        bindings.extend(terminal_keys());
        let keymap = gpui_kit::Keymap::new(bindings);
        let context = |names: &[&str]| names.iter().map(|n| gpui_kit::KeyContext::parse(n).unwrap()).collect::<Vec<_>>();
        let taken = |key: &'static str, names: &[&str]| !keymap.bindings_for_input(&[Keystroke::parse(key).unwrap()], &context(names)).0.is_empty();
        assert!(!taken("tab", &["Root", TERMINAL]));
        assert!(!taken("shift-tab", &["Root", TERMINAL]));
        #[cfg(not(target_os = "macos"))]
        assert!(!taken("ctrl-shift-i", &["Root", TERMINAL]));
        // The Options window, outside the terminal's context.
        assert!(taken("tab", &["Root"]));
        assert!(taken("shift-tab", &["Root"]));
    }

    #[test]
    fn key_events_name_shifted_and_unshifted_keys() {
        let e = key_event(&press("<", Some("<"), Modifiers::control_shift()));
        assert_eq!(e.key_without_modifiers(), Key::Character(",".into()));
        // Linux: Shift used up by the key is not in the modifiers.
        let p = press("<", Some("<"), Modifiers::control());
        assert_eq!(key_event(&p).key_without_modifiers(), Key::Character(",".into()));
        assert_eq!(key_modifiers(&p.keystroke), ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert_eq!(key_modifiers(&press("t", None, Modifiers::control()).keystroke), ModifiersState::CONTROL);
        let e = key_event(&press("t", None, Modifiers::control_shift()));
        assert_eq!((e.logical_key, e.unshifted), (Key::Character("T".into()), Key::Character("t".into())));
        let e = key_event(&press("enter", None, Modifiers::none()));
        assert_eq!(e.logical_key, Key::Named(NamedKey::Enter));
        let e = key_event(&press("x", None, Modifiers::alt()));
        assert_eq!(e.text.as_deref(), Some("x"));
    }
}
