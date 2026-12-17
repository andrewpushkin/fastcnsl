//! The window system as the app sees it: keys, mouse buttons, cursors and
//! the window, in the app's own types. `host.rs` turns GPUI's events into
//! these and carries out what the app asks of the window.

pub mod keyboard {
    /// A key, with the keyboard layout and Shift applied.
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    pub enum Key {
        Named(NamedKey),
        Character(String),
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum NamedKey {
        Enter,
        Backspace,
        Tab,
        Escape,
        Space,
        ArrowUp,
        ArrowDown,
        ArrowLeft,
        ArrowRight,
        Home,
        End,
        Insert,
        Delete,
        PageUp,
        PageDown,
        F1,
        F2,
        F3,
        F4,
        F5,
        F6,
        F7,
        F8,
        F9,
        F10,
        F11,
        F12,
        Shift,
        Control,
        Alt,
        Super,
    }

    /// Modifier keys held down.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct ModifiersState(u8);

    impl ModifiersState {
        pub const SHIFT: Self = Self(1);
        pub const CONTROL: Self = Self(2);
        pub const ALT: Self = Self(4);
        /// Cmd on macOS, the Windows key elsewhere.
        pub const SUPER: Self = Self(8);

        pub const fn empty() -> Self {
            Self(0)
        }
        pub fn is_empty(self) -> bool {
            self.0 == 0
        }
        pub fn shift_key(self) -> bool {
            self.0 & Self::SHIFT.0 != 0
        }
        pub fn control_key(self) -> bool {
            self.0 & Self::CONTROL.0 != 0
        }
        pub fn alt_key(self) -> bool {
            self.0 & Self::ALT.0 != 0
        }
        pub fn super_key(self) -> bool {
            self.0 & Self::SUPER.0 != 0
        }
    }

    impl std::ops::BitOr for ModifiersState {
        type Output = Self;
        fn bitor(self, rhs: Self) -> Self {
            Self(self.0 | rhs.0)
        }
    }

    impl std::ops::BitOrAssign for ModifiersState {
        fn bitor_assign(&mut self, rhs: Self) {
            self.0 |= rhs.0;
        }
    }
}

pub mod event {
    use super::keyboard::Key;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ElementState {
        Pressed,
        Released,
    }

    /// A key press or release.
    #[derive(Debug, Clone, PartialEq)]
    pub struct KeyEvent {
        /// The key with Shift and the layout applied (Shift+a is "A").
        pub logical_key: Key,
        /// The text the key types, if any.
        pub text: Option<String>,
        pub state: ElementState,
        pub repeat: bool,
        /// The key without Shift applied (Shift+, is ",", not "<").
        pub unshifted: Key,
    }

    impl KeyEvent {
        pub fn key_without_modifiers(&self) -> Key {
            self.unshifted.clone()
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MouseButton {
        Left,
        Right,
        Middle,
        Back,
        Forward,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct PhysicalPosition {
        pub x: f64,
        pub y: f64,
    }

    /// Mouse wheel movement: in lines (a notched wheel) or in pixels (a
    /// touchpad); positive is up.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum MouseScrollDelta {
        LineDelta(f32, f32),
        PixelDelta(PhysicalPosition),
    }

    /// Text from an input method (or a key that typed it).
    #[derive(Debug, Clone, PartialEq)]
    pub enum Ime {
        Commit(String),
    }

    /// What happened to the window. Positions are in physical pixels.
    #[derive(Debug, Clone, PartialEq)]
    pub enum WindowEvent {
        CloseRequested,
        RedrawRequested,
        /// The new size in physical pixels.
        Resized((u32, u32)),
        ScaleFactorChanged,
        /// The system theme changed: dark or not.
        ThemeChanged(bool),
        Focused(bool),
        ModifiersChanged(super::keyboard::ModifiersState),
        KeyboardInput { event: KeyEvent },
        Ime(Ime),
        CursorMoved { position: PhysicalPosition },
        CursorLeft,
        MouseInput { state: ElementState, button: MouseButton },
        MouseWheel { delta: MouseScrollDelta },
    }
}

pub mod window {
    use std::cell::{Cell, RefCell};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum CursorIcon {
        #[default]
        Default,
        Text,
        Pointer,
        ColResize,
        Grab,
        Grabbing,
        EResize,
        WResize,
        NResize,
        SResize,
        NeResize,
        NwResize,
        SeResize,
        SwResize,
    }

    /// A window edge or corner, for resizing by dragging it.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ResizeDirection {
        East,
        North,
        NorthEast,
        NorthWest,
        South,
        SouthEast,
        SouthWest,
        West,
    }

    impl From<ResizeDirection> for CursorIcon {
        fn from(d: ResizeDirection) -> Self {
            match d {
                ResizeDirection::East => CursorIcon::EResize,
                ResizeDirection::West => CursorIcon::WResize,
                ResizeDirection::North => CursorIcon::NResize,
                ResizeDirection::South => CursorIcon::SResize,
                ResizeDirection::NorthEast => CursorIcon::NeResize,
                ResizeDirection::NorthWest => CursorIcon::NwResize,
                ResizeDirection::SouthEast => CursorIcon::SeResize,
                ResizeDirection::SouthWest => CursorIcon::SwResize,
            }
        }
    }

    /// Something the app asked of the window, done after the event.
    #[derive(Debug, Clone, PartialEq)]
    pub enum Request {
        Move,
        Resize(ResizeDirection),
        Minimize,
        /// Maximize, or restore.
        Maximize(bool),
        Title(String),
        Attention,
        /// Full screen, or back.
        Fullscreen,
    }

    /// The window as the app sees it: its size and scale as of the last
    /// frame, and the requests it made, which the host carries out after
    /// each event (see `host.rs`).
    #[derive(Debug, Default)]
    pub struct Window {
        redraw: Cell<bool>,
        /// Window size in physical pixels.
        size: Cell<(u32, u32)>,
        scale: Cell<f64>,
        maximized: Cell<bool>,
        dark: Cell<Option<bool>>,
        cursor: Cell<CursorIcon>,
        requests: RefCell<Vec<Request>>,
    }

    impl Window {
        pub fn new(size: (u32, u32), scale: f64, maximized: bool, dark: Option<bool>) -> Self {
            let w = Self::default();
            w.update(size, scale, maximized, dark);
            w
        }

        /// The host's view of the window, before each event and frame.
        pub fn update(&self, size: (u32, u32), scale: f64, maximized: bool, dark: Option<bool>) {
            self.size.set(size);
            self.scale.set(scale);
            self.maximized.set(maximized);
            self.dark.set(dark);
        }

        pub fn request_redraw(&self) {
            self.redraw.set(true);
        }

        /// Whether a frame was asked for since the last call.
        pub fn take_redraw(&self) -> bool {
            self.redraw.replace(false)
        }

        pub fn take_requests(&self) -> Vec<Request> {
            std::mem::take(&mut self.requests.borrow_mut())
        }

        fn push(&self, r: Request) {
            self.requests.borrow_mut().push(r);
        }

        pub fn inner_size(&self) -> (u32, u32) {
            self.size.get()
        }

        pub fn scale_factor(&self) -> f64 {
            self.scale.get()
        }

        pub fn is_maximized(&self) -> bool {
            self.maximized.get()
        }

        /// Whether the system theme is dark, if the system says.
        pub fn theme_dark(&self) -> Option<bool> {
            self.dark.get()
        }

        pub fn set_cursor(&self, icon: CursorIcon) {
            self.cursor.set(icon);
        }

        pub fn cursor(&self) -> CursorIcon {
            self.cursor.get()
        }

        pub fn set_title(&self, title: &str) {
            self.push(Request::Title(title.to_owned()));
        }

        pub fn drag_window(&self) {
            self.push(Request::Move);
        }

        pub fn drag_resize_window(&self, d: ResizeDirection) {
            self.push(Request::Resize(d));
        }

        pub fn set_minimized(&self, _: bool) {
            self.push(Request::Minimize);
        }

        pub fn set_maximized(&self, on: bool) {
            if on != self.is_maximized() {
                self.push(Request::Maximize(on));
            }
        }

        pub fn request_user_attention(&self) {
            self.push(Request::Attention);
        }

        /// Enters full screen, or leaves it.
        pub fn toggle_fullscreen(&self) {
            self.push(Request::Fullscreen);
        }
    }

    /// Whether the app is shutting down; `exit` asks for it.
    #[derive(Debug, Default)]
    pub struct ActiveEventLoop {
        exiting: Cell<bool>,
    }

    impl ActiveEventLoop {
        pub fn exit(&self) {
            self.exiting.set(true);
        }

        pub fn exiting(&self) -> bool {
            self.exiting.get()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::keyboard::ModifiersState;
    use super::window::{Request, Window};

    #[test]
    fn modifiers_combine() {
        let m = ModifiersState::CONTROL | ModifiersState::SHIFT;
        assert!(m.control_key() && m.shift_key() && !m.alt_key() && !m.super_key());
        assert!(ModifiersState::empty().is_empty());
    }

    #[test]
    fn window_requests_are_kept_until_taken() {
        let w = Window::new((800, 600), 1.0, false, None);
        w.request_redraw();
        w.set_maximized(false);
        w.set_maximized(true);
        assert!(w.take_redraw() && !w.take_redraw());
        assert_eq!(w.take_requests(), [Request::Maximize(true)]);
        assert!(w.take_requests().is_empty());
    }
}
