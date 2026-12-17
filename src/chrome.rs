//! Window chrome drawn by the GPU renderer: tab bar, the ⋮ menu, the
//! right-click menu, and the Options and About panels.
//!
//! Each element is a layout function that returns rectangles. The view
//! draws from the layout and the app hit-tests clicks against the same
//! layout, so they never disagree.

use std::sync::Arc;

use crate::ai::Provider;
use crate::config::{Antialiasing, LineNumbers, TabPosition, ThemeMode};
use crate::shortcuts::{Command, Keymap};
use crate::ui::Rect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    /// A new pane to the right of the focused one, in the same tab.
    SplitPane,
    /// Closes the focused pane (the tab too when it was its only pane).
    ClosePane,
    /// Focuses the pane on the right (true) or left (false) of this one.
    FocusPane(bool),
    Find,
    Copy,
    Paste,
    SelectAll,
    Theme(ThemeMode),
    Options,
    /// Enter or leave full screen.
    Fullscreen,
    About,
    OpenSettingsFile,
    /// Open the GitHub project page / its Releases page in the browser.
    OpenProjectPage,
    OpenReleases,
    BoldIsBright(bool),
    Antialiasing(Antialiasing),
    CodeHighlight(bool),
    LineNumbers(LineNumbers),
    /// Tabs along the top or down the left side.
    TabPosition(TabPosition),
    /// Wait for keys to bind to this command (Options → shortcuts).
    Rebind(Command),
    /// Put this command's shortcut back to its default.
    ResetKey(Command),
    /// Put every shortcut back to its default.
    ResetKeys,
    /// Save the shortcuts just captured (see State::pending_keys).
    ApplyKeys,
    ClosePanel,
    Quit,
    /// Tab N's right-click menu: copy all its text, save it to a file
    /// once, start or stop logging it, close it.
    CopyTabText(usize),
    SaveTabText(usize),
    ToggleTabLog(usize),
    CloseTabAt(usize),
    /// Open the folder saved and logged text goes to.
    OpenLogFolder,
    /// Add or remove the bookmark on this global line (see `lines`).
    ToggleBookmark(u64),
    PreviousBookmark,
    NextBookmark,
    /// Options → Logging.
    LogNewTabs(bool),
    LogTimestamps(bool),
    /// Ask the AI to fix the command on this global line (see `lines`),
    /// or the last command.
    AiFix(Option<u64>),
    /// Open the AI chat beside the active tab, or move the focus between
    /// it and the terminal; the same for tab N (from its menu); open it
    /// asking about the command on this global line.
    AiChat,
    AiChatAt(usize),
    AskAiInChat(u64),
    /// The chat panel's divider was dragged: its new share of the window.
    AiChatWidth(f32),
    /// The tab list was dragged to this width (logical pixels).
    TabListWidth(f32),
    /// The one-time question before sending terminal text: go on or not.
    AiConfirm(bool),
    /// Options → AI: the provider, its key from the clipboard, removing
    /// the key, model N of `OptionsState::ai_models`, and a test request.
    AiProvider(Provider),
    AiPasteKey,
    AiRemoveKey,
    AiModel(usize),
    AiTest,
    /// Options → AI with ChatGPT: start (or cancel) signing in, sign out,
    /// and open ChatGPT's usage page.
    AiSignIn,
    AiSignOut,
    AiManageUsage,
    /// Grok: open xAI's page with the sign-in code filled in, again.
    AiOpenSignInPage,
    /// The "You're using your ChatGPT plan" panel's Got it.
    AiWelcomeDone,
}

/// The pages of the Options panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionsPage {
    #[default]
    General,
    Ai,
}

/// Sizes shared by every layout.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub cw: f32,
    pub ch: f32,
}

impl Metrics {
    fn px(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }
}

// ------------------------------------------------------------------ tab bar

pub struct TabSlot {
    pub rect: Rect,
    pub close: Rect,
}

/// Window controls drawn in the tab bar instead of an OS title bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caption {
    /// Draw minimize / maximize / close at the right (Windows, Linux).
    pub buttons: bool,
    /// Space kept free at the left for macOS's traffic-light buttons.
    pub left_inset: f32,
}

impl Caption {
    /// The OS draws the title bar; the tab bar has no window controls.
    pub const NONE: Self = Self { buttons: false, left_inset: 0.0 };
}

pub struct TabBar {
    /// Height of the bar along the top (left: of the row above the list).
    pub height: f32,
    /// The bar along the top, or (left) the row above the tab list with
    /// the menu, the window buttons and room to drag the window.
    pub header: Rect,
    /// The tab list down the left side, when the tabs are there.
    pub list: Option<Rect>,
    /// With the tabs on the left (not on macOS): a small box in the
    /// window's top-right corner, over the terminal, holding ⋮ and the
    /// window buttons.
    pub corner: Option<Rect>,
    pub tabs: Vec<TabSlot>,
    pub plus: Rect,
    pub menu: Rect,
    /// Window controls, when the app draws its own title bar.
    pub minimize: Option<Rect>,
    pub maximize: Option<Rect>,
    pub close: Option<Rect>,
    /// The tab list's right edge, where it is dragged wider or narrower.
    pub edge: Option<Rect>,
}

impl TabBar {
    /// (x, y) is on the bar, or the strip and the list.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.header.contains(x, y) || self.list.is_some_and(|l| l.contains(x, y)) || self.corner.is_some_and(|c| c.contains(x, y))
    }
}

/// The tab list's width in logical pixels for a drag of its edge to
/// window x `x`, within `config::TAB_LIST_WIDTHS`.
pub fn list_width_at(x: f32, scale: f32) -> f32 {
    let r = crate::config::TAB_LIST_WIDTHS;
    (x / scale).round().clamp(*r.start(), *r.end())
}

/// The first row the tab list shows, from the one shown now (`scroll`),
/// so that tab `selected` is in view and the list doesn't scroll past its
/// last row (the + row after the tabs). `rows` fit in the list.
pub fn list_scroll(count: usize, rows: usize, selected: usize, scroll: usize) -> usize {
    let max = (count + 1).saturating_sub(rows.max(1));
    let mut first = scroll.min(max);
    if selected < first {
        first = selected;
    } else if rows > 0 && selected >= first + rows {
        first = selected + 1 - rows;
    }
    first.min(max)
}

pub fn tab_bar_height(m: &Metrics) -> f32 {
    (m.ch + m.px(14.0)).round()
}

/// Width of one window-control button.
fn caption_button_width(m: &Metrics) -> f32 {
    m.px(46.0)
}

/// Room to drag the window by, beside ⋮ in the row above the tab list.
fn drag_strip(m: &Metrics) -> f32 {
    m.px(20.0)
}

/// The tab list's width in pixels: `list_w` logical pixels, or (macOS)
/// wider if the row above it needs more for the traffic lights, the menu
/// and room to drag.
pub fn list_px(m: &Metrics, caption: &Caption, list_w: f32) -> f32 {
    let need = if corner_box(caption) { 0.0 } else { caption.left_inset + tab_bar_height(m) + drag_strip(m) };
    m.px(list_w).max(need.ceil()).min(m.width)
}

/// With the tabs on the left, ⋮ and the window buttons go in a box at
/// the top right; on macOS they stay at the top left, by the traffic
/// lights.
fn corner_box(caption: &Caption) -> bool {
    caption.left_inset <= 0.0
}

/// The tab bar for `count` tabs: along the top, or a list of tabs down
/// the left side whose first row shows tab `scroll`, under a row with the
/// menu and window buttons; the terminal beside the list then reaches the
/// top of the window.
/// `list_w` is the tab list's width in logical pixels (left only).
pub fn tab_bar(m: &Metrics, count: usize, caption: &Caption, position: TabPosition, list_w: f32, scroll: usize) -> TabBar {
    let h = tab_bar_height(m);
    let button = h;
    let header_w = if position == TabPosition::Left { list_px(m, caption, list_w) } else { m.width };
    let header = Rect { x: 0.0, y: 0.0, w: header_w, h };
    let left_mode = position == TabPosition::Left;
    let corner = (left_mode && corner_box(caption)).then(|| {
        let w = button + if caption.buttons { 3.0 * caption_button_width(m) } else { 0.0 };
        let x = (m.width - w).max(header_w);
        Rect { x, y: 0.0, w: (m.width - x).max(0.0), h }
    });
    let (mut right, mut minimize, mut maximize, mut close) = (corner.map_or(header_w, |c| c.x + c.w), None, None, None);
    if caption.buttons {
        let bw = caption_button_width(m);
        close = Some(Rect { x: right - bw, y: 0.0, w: bw, h });
        maximize = Some(Rect { x: right - 2.0 * bw, y: 0.0, w: bw, h });
        minimize = Some(Rect { x: right - 3.0 * bw, y: 0.0, w: bw, h });
        right -= 3.0 * bw;
    }
    if position == TabPosition::Left {
        // ⋮ first in the corner box, or (macOS) after the traffic lights,
        // then room to drag the window.
        let menu = match corner {
            Some(c) => Rect { x: c.x, y: 0.0, w: button, h },
            None => Rect { x: caption.left_inset, y: 0.0, w: button, h },
        };
        let w = header_w;
        let list = Rect { x: 0.0, y: h, w, h: (m.height - h).max(0.0) };
        let row = |k: usize| Rect { x: 0.0, y: h + (k as f32 - scroll as f32) * h, w, h };
        let tabs = (0..count)
            .map(|i| {
                // Rows scrolled off the top can't be pointed at.
                let rect = if i < scroll { Rect::default() } else { row(i) };
                let cs = m.ch;
                let close = Rect { x: rect.x + rect.w - cs - m.px(8.0), y: rect.y + (rect.h - cs) / 2.0, w: cs, h: cs };
                TabSlot { rect, close }
            })
            .collect();
        // "+" is a row like the tabs'.
        let plus = if count < scroll { Rect::default() } else { row(count) };
        let grab = m.px(4.0);
        let edge = Some(Rect { x: w - grab, y: h, w: 2.0 * grab, h: list.h });
        return TabBar { height: h, header, list: Some(list), corner, tabs, plus, menu, minimize, maximize, close, edge };
    }
    let menu = Rect { x: right - button, y: 0.0, w: button, h };
    let gap = m.px(4.0);
    let left = caption.left_inset + gap;
    // Keep a strip of empty bar after "+" so there is always somewhere to
    // grab the window.
    let grab = if caption.buttons || caption.left_inset > 0.0 { m.px(48.0) } else { 0.0 };
    let avail = (menu.x - left - button - gap - grab).max(0.0);
    let tab_w = (avail / count.max(1) as f32).min(m.px(220.0)).floor();
    let tabs = (0..count)
        .map(|i| {
            let rect = Rect { x: left + i as f32 * tab_w, y: m.px(4.0), w: tab_w - m.px(2.0), h: h - m.px(4.0) };
            let cs = m.ch;
            let close = Rect { x: rect.x + rect.w - cs - m.px(6.0), y: rect.y + (rect.h - cs) / 2.0, w: cs, h: cs };
            TabSlot { rect, close }
        })
        .collect();
    let plus = Rect { x: left + count as f32 * tab_w, y: 0.0, w: button, h };
    TabBar { height: h, header, list: None, corner: None, tabs, plus, menu, minimize, maximize, close, edge: None }
}

/// Which window edge or corner (x, y) is on, for resizing a window without
/// an OS frame. `border` is the grab width in pixels.
pub fn resize_edge(x: f32, y: f32, width: f32, height: f32, border: f32) -> Option<crate::platform::window::ResizeDirection> {
    use crate::platform::window::ResizeDirection as D;
    let (l, r, t, b) = (x < border, x >= width - border, y < border, y >= height - border);
    Some(match (l, r, t, b) {
        (true, _, true, _) => D::NorthWest,
        (_, true, true, _) => D::NorthEast,
        (true, _, _, true) => D::SouthWest,
        (_, true, _, true) => D::SouthEast,
        (true, ..) => D::West,
        (_, true, ..) => D::East,
        (_, _, true, _) => D::North,
        (_, _, _, true) => D::South,
        _ => return None,
    })
}

// -------------------------------------------------------------------- menus

pub struct MenuItem {
    pub label: String,
    pub hint: String,
    /// None draws a separator, or a grey caption if there is a label.
    pub action: Option<Action>,
    pub enabled: bool,
}

impl MenuItem {
    pub fn new(label: &str, action: Action) -> Self {
        Self { label: label.to_owned(), hint: String::new(), action: Some(action), enabled: true }
    }

    pub fn separator() -> Self {
        Self { label: String::new(), hint: String::new(), action: None, enabled: false }
    }

    /// A grey line of text that can't be picked.
    pub fn caption(label: &str, hint: String) -> Self {
        Self { label: label.to_owned(), hint, action: None, enabled: false }
    }

    pub fn is_separator(&self) -> bool {
        self.action.is_none() && self.label.is_empty()
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}

/// What the right-click menu can do with bookmarks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BookmarkMenu {
    /// The line under the pointer and whether it is bookmarked; None if
    /// there is no line to bookmark there.
    pub target: Option<(u64, bool)>,
    /// The tab has bookmarks to jump to.
    pub any: bool,
}

pub struct Menu {
    pub items: Vec<MenuItem>,
    /// Anchor point; the menu opens below it.
    pub x: f32,
    pub y: f32,
    /// Grow leftwards from the anchor (the ⋮ menu at the window's edge).
    pub align_right: bool,
    pub hover: Option<usize>,
}

pub struct MenuLayout {
    pub rect: Rect,
    pub rows: Vec<Rect>,
    pub pad: f32,
    /// Column where shortcut hints start.
    pub hint_x: f32,
}

impl Menu {
    /// The ⋮ menu.
    pub fn main(x: f32, y: f32, has_selection: bool, tabs: usize, keys: &Keymap) -> Self {
        let items = vec![
            MenuItem::new("New tab", Action::NewTab),
            MenuItem::new("Close tab", Action::CloseTab).enabled(tabs > 0),
            MenuItem::new("Split pane", Action::SplitPane),
            MenuItem::new("Close pane", Action::ClosePane).enabled(tabs > 0),
            MenuItem::separator(),
            MenuItem::new("Find…", Action::Find),
            MenuItem::new("Copy", Action::Copy).enabled(has_selection),
            MenuItem::new("Paste", Action::Paste),
            MenuItem::new("Chat with AI", Action::AiChat),
            MenuItem::separator(),
            MenuItem::new("Full screen", Action::Fullscreen),
            MenuItem::new("Options…", Action::Options),
            MenuItem::new("About", Action::About),
        ];
        Self { items, x, y, align_right: true, hover: None }.with_hints(keys)
    }

    /// The right-click menu.
    pub fn context(x: f32, y: f32, has_selection: bool, bookmarks: BookmarkMenu, keys: &Keymap) -> Self {
        let (line, marked) = bookmarks.target.unwrap_or_default();
        let toggle = if marked { "Remove bookmark" } else { "Add bookmark" };
        let items = vec![
            MenuItem::new("Copy", Action::Copy).enabled(has_selection),
            MenuItem::new("Paste", Action::Paste),
            MenuItem::new("Select all", Action::SelectAll),
            MenuItem::separator(),
            MenuItem::new("Find…", Action::Find),
            MenuItem::new("Fix last command with AI", Action::AiFix(None)),
            MenuItem::new("Chat with AI", Action::AiChat),
            MenuItem::separator(),
            MenuItem::new("Split pane", Action::SplitPane),
            MenuItem::new("Close pane", Action::ClosePane),
            MenuItem::separator(),
            MenuItem::new(toggle, Action::ToggleBookmark(line)).enabled(bookmarks.target.is_some()),
            MenuItem::new("Previous bookmark", Action::PreviousBookmark).enabled(bookmarks.any),
            MenuItem::new("Next bookmark", Action::NextBookmark).enabled(bookmarks.any),
        ];
        Self { items, x, y, align_right: false, hover: None }.with_hints(keys)
    }

    /// The menu of a click in the gutter beside global line `line`;
    /// `marked` if that line is bookmarked.
    pub fn gutter(x: f32, y: f32, line: u64, marked: bool, keys: &Keymap) -> Self {
        let toggle = if marked { "Remove bookmark" } else { "Add bookmark" };
        let items = vec![
            MenuItem::new("Fix this command", Action::AiFix(Some(line))),
            MenuItem::new("Ask AI in chat", Action::AskAiInChat(line)),
            MenuItem::separator(),
            MenuItem::new(toggle, Action::ToggleBookmark(line)),
        ];
        Self { items, x, y, align_right: false, hover: None }.with_hints(keys)
    }

    /// The menu of a click on the empty part of the tab bar or list: where
    /// the tabs go; the place they are in now is greyed.
    pub fn tab_position(x: f32, y: f32, current: TabPosition) -> Self {
        let item = |label, pos| MenuItem::new(label, Action::TabPosition(pos)).enabled(pos != current);
        let items = vec![MenuItem::caption("Tabs", String::new()), MenuItem::separator(), item("Tabs on top", TabPosition::Top), item("Tabs on the left", TabPosition::Left)];
        Self { items, x, y, align_right: false, hover: None }
    }

    /// The right-click menu of tab `index`, headed by its `title`; `logging`
    /// if it is being logged, `tabs` how many tabs are open.
    pub fn tab(x: f32, y: f32, index: usize, title: &str, logging: bool, tabs: usize, keys: &Keymap) -> Self {
        let log = if logging { "Stop logging" } else { "Log to file" };
        let items = vec![
            MenuItem::caption(title, keys.tab_hint(index)),
            MenuItem::separator(),
            MenuItem::new("Previous tab", Action::PreviousTab).enabled(tabs > 1),
            MenuItem::new("Next tab", Action::NextTab).enabled(tabs > 1),
            MenuItem::new("Chat with AI", Action::AiChatAt(index)),
            MenuItem::separator(),
            MenuItem::new("Copy all text", Action::CopyTabText(index)),
            MenuItem::new("Save text to file", Action::SaveTabText(index)),
            MenuItem::new(log, Action::ToggleTabLog(index)),
            MenuItem::new("Open logs folder", Action::OpenLogFolder),
            MenuItem::separator(),
            MenuItem::new("Close tab", Action::CloseTabAt(index)),
        ];
        Self { items, x, y, align_right: false, hover: None }.with_hints(keys)
    }

    /// Shows each item's current shortcut next to it.
    fn with_hints(mut self, keys: &Keymap) -> Self {
        for item in &mut self.items {
            if let Some(a) = item.action {
                item.hint = keys.hint(a);
            }
        }
        self
    }

    pub fn layout(&self, m: &Metrics) -> MenuLayout {
        let pad = m.px(6.0);
        let row_h = m.ch + m.px(8.0);
        let sep_h = m.px(9.0);
        let label = self.items.iter().map(|i| i.label.chars().count()).max().unwrap_or(0) as f32;
        let hint = self.items.iter().map(|i| i.hint.chars().count()).max().unwrap_or(0) as f32;
        // margin, label, hint, margin
        let w = (2.0 + label + if hint > 0.0 { 3.0 + hint } else { 1.0 }) * m.cw + 2.0 * pad;
        let h: f32 = self.items.iter().map(|i| if i.is_separator() { sep_h } else { row_h }).sum::<f32>() + 2.0 * pad;

        let mut x = if self.align_right { self.x - w } else { self.x };
        x = x.clamp(0.0, (m.width - w).max(0.0));
        let mut y = self.y;
        if y + h > m.height {
            y = (m.height - h).max(0.0);
        }
        let mut rows = Vec::with_capacity(self.items.len());
        let mut ry = y + pad;
        for item in &self.items {
            let rh = if item.is_separator() { sep_h } else { row_h };
            rows.push(Rect { x: x + pad / 2.0, y: ry, w: w - pad, h: rh });
            ry += rh;
        }
        let hint_x = x + pad + (1.0 + label + 3.0) * m.cw;
        MenuLayout { rect: Rect { x, y, w, h }, rows, pad, hint_x }
    }

    /// Index of the enabled item under (x, y).
    pub fn hit(&self, l: &MenuLayout, x: f32, y: f32) -> Option<usize> {
        l.rows
            .iter()
            .position(|r| r.contains(x, y))
            .filter(|&i| self.items[i].action.is_some() && self.items[i].enabled)
    }

    /// Moves the keyboard highlight to the next enabled item.
    pub fn step(&mut self, down: bool) {
        let n = self.items.len();
        let mut i = self.hover.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if self.items[i].action.is_some() && self.items[i].enabled {
                self.hover = Some(i);
                return;
            }
        }
    }
}

// ------------------------------------------------------------------- panels

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Title,
    Normal,
    Dim,
}

pub struct TextLine {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub style: TextStyle,
}

pub struct Button {
    pub rect: Rect,
    pub label: String,
    pub action: Action,
    pub active: bool,
    pub style: ButtonStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Normal,
    /// A page tab: text, underlined when active.
    Tab,
    /// The × in the header.
    Close,
    /// A small one-character button with no background until hovered;
    /// `active` draws it in the accent colour.
    Icon,
    /// A row of a list: left-aligned text, a background only when chosen
    /// or hovered.
    Item,
    /// A row of a one-of-many list: a ring before the text, filled and
    /// with the row tinted when `active`.
    Choice,
}

pub struct Panel {
    pub rect: Rect,
    /// The title strip: dragging it moves the panel.
    pub header: Rect,
    /// Thin separator lines.
    pub rules: Vec<Rect>,
    pub buttons: Vec<Button>,
    pub lines: Vec<TextLine>,
}

impl Panel {
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.buttons.iter().find(|b| b.rect.contains(x, y)).map(|b| b.action)
    }
}

/// Helper that lays out rows of text and buttons on a character grid.
struct PanelBuilder<'a> {
    m: &'a Metrics,
    rect: Rect,
    pad: f32,
    y: f32,
    row_h: f32,
    header: Rect,
    rules: Vec<Rect>,
    buttons: Vec<Button>,
    lines: Vec<TextLine>,
}

impl<'a> PanelBuilder<'a> {
    /// A panel `cols` characters wide and `rows` rows tall, centred and
    /// then moved by `offset`, kept inside the window.
    fn new(m: &'a Metrics, cols: f32, rows: f32, offset: (f32, f32)) -> Self {
        let pad = m.px(18.0);
        let row_h = m.ch + m.px(10.0);
        let w = (cols * m.cw + 2.0 * pad).min(m.width - m.px(16.0));
        let h = (rows * row_h + 2.0 * pad).min(m.height - m.px(16.0));
        let x = ((m.width - w) / 2.0 + offset.0).clamp(0.0, (m.width - w).max(0.0)).round();
        let y = ((m.height - h) / 2.0 + offset.1).clamp(0.0, (m.height - h).max(0.0)).round();
        let rect = Rect { x, y, w, h };
        Self {
            m,
            rect,
            pad,
            y: rect.y + pad,
            row_h,
            header: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            rules: Vec::new(),
            buttons: Vec::new(),
            lines: Vec::new(),
        }
    }

    fn left(&self) -> f32 {
        self.rect.x + self.pad
    }

    fn text(&mut self, col: f32, text: impl Into<String>, style: TextStyle) {
        let x = self.left() + col * self.m.cw;
        let y = self.y + (self.row_h - self.m.ch) / 2.0;
        self.lines.push(TextLine { x, y, text: text.into(), style });
    }

    fn add_button(&mut self, col: f32, label: &str, action: Action, active: bool, style: ButtonStyle) -> f32 {
        let w = (label.chars().count() as f32 + 2.0) * self.m.cw;
        let rect = Rect { x: self.left() + col * self.m.cw, y: self.y + self.m.px(2.0), w, h: self.row_h - self.m.px(4.0) };
        self.buttons.push(Button { rect, label: label.to_owned(), action, active, style });
        col + label.chars().count() as f32 + 3.0
    }

    /// Adds a button at column `col`; returns the column after it.
    fn button(&mut self, col: f32, label: &str, action: Action, active: bool) -> f32 {
        self.add_button(col, label, action, active, ButtonStyle::Normal)
    }

    /// The title strip: `title`, the × and a rule under them. Dragging the
    /// strip moves the panel.
    fn header(&mut self, title: &str) {
        self.text(0.0, title, TextStyle::Title);
        let s = self.m.ch + self.m.px(8.0);
        let close = Rect {
            x: self.rect.x + self.rect.w - s - self.m.px(10.0),
            y: self.y + (self.row_h - s) / 2.0,
            w: s,
            h: s,
        };
        self.buttons.push(Button { rect: close, label: "×".to_owned(), action: Action::ClosePanel, active: false, style: ButtonStyle::Close });
        self.next();
        self.header = Rect { x: self.rect.x, y: self.rect.y, w: self.rect.w, h: self.y - self.rect.y + self.row_h / 4.0 };
        self.rule();
    }

    /// A thin line across the panel, with half a row of space around it.
    fn rule(&mut self) {
        let y = (self.y + self.row_h / 4.0).round();
        self.rules.push(Rect { x: self.rect.x + self.m.px(1.0), y, w: self.rect.w - self.m.px(2.0), h: self.m.scale.round().max(1.0) });
        self.y += self.row_h / 2.0;
    }

    fn next(&mut self) {
        self.y += self.row_h;
    }

    fn gap(&mut self) {
        self.y += self.row_h / 2.0;
    }

    fn finish(self) -> Panel {
        Panel { rect: self.rect, header: self.header, rules: self.rules, buttons: self.buttons, lines: self.lines }
    }
}

#[derive(Clone)]
pub struct OptionsState {
    pub theme: ThemeMode,
    pub font_size: f32,
    pub font_family: String,
    pub code_highlight: bool,
    pub keys: Keymap,
    /// The command waiting for new keys, if any.
    pub capturing: Option<Command>,
    pub line_numbers: LineNumbers,
    pub tab_position: TabPosition,
    /// Options → Logging: the folder (as shown) and the two switches.
    pub log_folder: String,
    pub log_new_tabs: bool,
    pub log_timestamps: bool,
    /// Options → Font: the installed monospace families, the first one
    /// the list shows, and the family drawn (the one asked for may not be
    /// installed).
    pub font_families: Arc<[String]>,
    pub font_in_use: String,
    pub line_height: f32,
    pub bold_is_bright: bool,
    pub antialiasing: Antialiasing,
    /// Options → AI: the provider; its key from `ai-keys.toml`, masked;
    /// else the environment variable that has one; the model; the custom
    /// provider's address; the models the key can use and the first one
    /// the list shows; and a line on the last request (loading, an error).
    pub ai_provider: Provider,
    pub ai_key: Option<String>,
    pub ai_key_env: Option<&'static str>,
    pub ai_model: String,
    pub ai_base_url: String,
    pub ai_models: Arc<[String]>,
    pub ai_status: String,
    /// ChatGPT: the email signed in, and whether a sign-in is waiting for
    /// the browser.
    pub ai_account: Option<String>,
    pub ai_signing_in: bool,
    /// Grok: the code to enter on xAI's page, once known.
    pub ai_sign_in_code: Option<String>,
}

impl Default for OptionsState {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            font_size: 11.0,
            font_family: String::new(),
            code_highlight: true,
            keys: Keymap::default(),
            capturing: None,
            line_numbers: LineNumbers::Command,
            tab_position: TabPosition::Top,
            log_folder: String::new(),
            log_new_tabs: false,
            log_timestamps: false,
            font_families: Vec::new().into(),
            font_in_use: String::new(),
            line_height: 1.2,
            bold_is_bright: false,
            antialiasing: Antialiasing::Auto,
            ai_provider: Provider::Off,
            ai_key: None,
            ai_key_env: None,
            ai_model: String::new(),
            ai_base_url: String::new(),
            ai_models: Vec::new().into(),
            ai_status: String::new(),
            ai_account: None,
            ai_signing_in: false,
            ai_sign_in_code: None,
        }
    }
}

pub fn ai_confirm_panel(m: &Metrics, provider: &str, offset: (f32, f32)) -> Panel {
    let mut b = PanelBuilder::new(m, 76.0, 9.0, offset);
    b.header(&format!("Send to {provider}?"));
    b.text(0.0, format!("Fix sends {provider} the list of your recent commands, your bookmarked"), TextStyle::Normal);
    b.next();
    b.text(0.0, "lines, the last command's output, and other output the AI asks for.", TextStyle::Normal);
    b.next();
    b.text(0.0, "Passwords or tokens shown in that output are sent too.", TextStyle::Normal);
    b.next();
    b.text(0.0, "This is asked once per provider.", TextStyle::Dim);
    b.next();
    b.gap();
    let c = b.button(0.0, "Send", Action::AiConfirm(true), true);
    b.button(c, "Cancel", Action::AiConfirm(false), false);
    b.finish()
}

/// What the chosen provider still needs before Fix can use it, if
/// anything. Only the chosen provider's key and sign-in are known.
pub(crate) fn ai_missing(s: &OptionsState) -> Option<&'static str> {
    let has_key = s.ai_key.is_some() || s.ai_key_env.is_some();
    match s.ai_provider {
        Provider::Off | Provider::ClaudeCode => None,
        Provider::Custom if s.ai_base_url.is_empty() => Some("set base_url in config.toml"),
        Provider::OpenAi | Provider::Xai if s.ai_account.is_none() && !has_key => Some("sign in or paste a key"),
        Provider::OpenRouter if !has_key => Some("sign in or paste a key"),
        Provider::Anthropic if !has_key => Some("paste a key"),
        _ if s.ai_model.is_empty() => Some("pick a model"),
        _ => None,
    }
}

/// Shown once, after the first ChatGPT sign-in.
pub fn ai_welcome_panel(m: &Metrics, offset: (f32, f32)) -> Panel {
    let mut b = PanelBuilder::new(m, 70.0, 8.0, offset);
    b.header("You're using your ChatGPT plan");
    b.text(0.0, "Fix now uses your ChatGPT plan's allowance instead of an API key.", TextStyle::Normal);
    b.next();
    b.text(0.0, "You can see and limit what fastcnsl uses in Manage usage.", TextStyle::Normal);
    b.next();
    b.gap();
    let c = b.button(0.0, "Got it", Action::AiWelcomeDone, true);
    b.button(c, "Manage usage", Action::AiManageUsage, false);
    b.finish()
}

pub fn about_panel(m: &Metrics, gpu: &str, startup: &str, config_path: &str, offset: (f32, f32)) -> Panel {
    let mut b = PanelBuilder::new(m, 66.0, 12.0, offset);
    b.header("Fastcnsl");
    let build = crate::VERSION.rsplit('.').next().unwrap_or("0");
    b.text(0.0, format!("Version {} (build {build})", crate::VERSION), TextStyle::Dim);
    b.next();
    b.gap();
    b.text(0.0, "Fast GPU-accelerated terminal with search and code highlighting.", TextStyle::Normal);
    b.next();
    b.text(0.0, "GitHub", TextStyle::Dim);
    b.text(10.0, crate::REPOSITORY, TextStyle::Normal);
    b.next();
    b.text(0.0, "GPU", TextStyle::Dim);
    b.text(10.0, gpu, TextStyle::Normal);
    b.next();
    b.text(0.0, "Startup", TextStyle::Dim);
    b.text(10.0, startup, TextStyle::Normal);
    b.next();
    b.text(0.0, "Settings", TextStyle::Dim);
    b.text(10.0, config_path, TextStyle::Normal);
    b.next();
    b.text(0.0, "License", TextStyle::Dim);
    b.text(10.0, env!("CARGO_PKG_LICENSE"), TextStyle::Normal);
    b.next();
    b.text(0.0, "Built on", TextStyle::Dim);
    b.text(10.0, "GPUI, gpui-kit, alacritty_terminal, syntect", TextStyle::Normal);
    b.next();
    b.gap();
    let c = b.button(0.0, "GitHub page", Action::OpenProjectPage, false);
    let c = b.button(c, "Download updates", Action::OpenReleases, false);
    b.button(c, "Close", Action::ClosePanel, false);
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> Metrics {
        Metrics { width: 1000.0, height: 700.0, scale: 1.0, cw: 8.0, ch: 17.0 }
    }

    #[test]
    fn panels_move_by_their_header_and_stay_in_the_window() {
        // Tall enough for the panel to have room to move in.
        let m = || Metrics { height: 1000.0, ..m() };
        let panel = |offset| about_panel(&m(), "gpu", "1 ms", "/cfg", offset);
        let centred = panel((0.0, 0.0));
        let h = centred.header;
        assert!(h.w == centred.rect.w && h.y == centred.rect.y && h.h > 0.0, "header across the top");
        assert!(centred.buttons.iter().filter(|b| b.style == ButtonStyle::Normal).all(|b| b.rect.y > h.y + h.h), "controls below it");
        let moved = panel((-50.0, -20.0));
        assert_eq!((moved.rect.x, moved.rect.y), (centred.rect.x - 50.0, centred.rect.y - 20.0));
        let close = |p: &Panel| p.buttons.iter().find(|b| b.style == ButtonStyle::Close).unwrap().rect;
        assert_eq!(close(&moved).x - close(&centred).x, -50.0, "contents move with it");
        let far = panel((5000.0, -5000.0));
        assert!(far.rect.x + far.rect.w <= 1000.0 && far.rect.y >= 0.0, "kept inside the window");
    }

    #[test]
    fn left_tabs_are_rows_under_the_strip() {
        let m = Metrics { width: 1000.0, height: 600.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let bar = tab_bar_height(&m);
        let t = tab_bar(&m, 3, &Caption::NONE, TabPosition::Left, 200.0, 0);
        assert_eq!(t.height, bar);
        assert_eq!(t.list, Some(Rect { x: 0.0, y: bar, w: 200.0, h: 600.0 - bar }));
        assert_eq!((t.tabs[1].rect.y, t.tabs[1].rect.w, t.tabs[1].rect.h), (2.0 * bar, 200.0, bar));
        assert_eq!(t.plus.y, bar + 3.0 * bar);
        assert!(t.tabs[1].rect.contains(t.tabs[1].close.x + 1.0, t.tabs[1].close.y + 1.0), "close inside its row");
        // The row above the list is only as wide as the list: the
        // terminal beside it reaches the top of the window.
        assert_eq!(t.header, Rect { x: 0.0, y: 0.0, w: 200.0, h: bar });
        assert!(t.contains(10.0, 2.5 * bar) && t.contains(150.0, 5.0) && !t.contains(900.0, 5.0) && !t.contains(500.0, 300.0));
    }

    #[test]
    fn the_tab_list_is_as_wide_as_asked_and_its_edge_can_be_grabbed() {
        let m = Metrics { width: 1000.0, height: 600.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let t = tab_bar(&m, 3, &Caption::NONE, TabPosition::Left, 300.0, 0);
        assert_eq!((t.list.unwrap().w, t.tabs[0].rect.w), (300.0, 300.0));
        let edge = t.edge.unwrap();
        assert!(edge.contains(300.0, 200.0) && edge.contains(298.0, 200.0) && !edge.contains(290.0, 200.0));
        assert!(tab_bar(&m, 3, &Caption::NONE, TabPosition::Top, 300.0, 0).edge.is_none());
    }

    #[test]
    fn list_width_follows_the_pointer_within_limits() {
        assert_eq!(list_width_at(250.0, 1.0), 250.0);
        assert_eq!(list_width_at(1000.0, 2.0), 500.0, "logical pixels");
        assert_eq!(list_width_at(10.0, 1.0), 120.0);
        assert_eq!(list_width_at(5000.0, 1.0), 600.0);
    }

    #[test]
    fn tab_position_menu_offers_top_and_left() {
        let menu = Menu::tab_position(10.0, 10.0, TabPosition::Left);
        let item = |pos| menu.items.iter().find(|i| i.action == Some(Action::TabPosition(pos))).unwrap();
        assert!(item(TabPosition::Top).enabled);
        assert!(!item(TabPosition::Left).enabled, "the current one is greyed");
    }

    #[test]
    fn rows_scrolled_away_cannot_be_hit() {
        let m = Metrics { width: 1000.0, height: 600.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let bar = tab_bar_height(&m);
        let t = tab_bar(&m, 30, &Caption::NONE, TabPosition::Left, 200.0, 5);
        assert_eq!(t.tabs[5].rect.y, bar, "the first row shown is tab 6");
        assert!(!t.tabs.iter().take(5).any(|s| s.rect.contains(10.0, bar / 2.0) || s.rect.contains(10.0, bar + 1.0)));
    }

    #[test]
    fn left_mode_puts_menu_and_buttons_in_a_small_box_at_the_top_right() {
        let m = Metrics { width: 1000.0, height: 600.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let cap = Caption { buttons: true, left_inset: 0.0 };
        let t = tab_bar(&m, 3, &cap, TabPosition::Left, 200.0, 0);
        let (min, close, corner) = (t.minimize.unwrap(), t.close.unwrap(), t.corner.unwrap());
        // ⋮, –, □, × side by side, ending at the window's right edge.
        let w = tab_bar_height(&m) + 3.0 * caption_button_width(&m);
        assert_eq!(corner, Rect { x: 1000.0 - w, y: 0.0, w, h: t.height });
        assert_eq!((t.menu.x, t.menu.y, min.x, close.x + close.w), (corner.x, 0.0, corner.x + t.menu.w, 1000.0));
        assert!(t.contains(close.x + 1.0, 5.0) && !t.contains(corner.x - 2.0, 5.0));
        // The row above the list is all room to drag; the list keeps its width.
        assert_eq!(t.header, Rect { x: 0.0, y: 0.0, w: 200.0, h: t.height });
        assert_eq!(tab_bar(&m, 3, &cap, TabPosition::Left, 120.0, 0).list.unwrap().w, 120.0);
        // No window buttons (the OS draws the title bar): ⋮ alone.
        assert_eq!(tab_bar(&m, 3, &Caption::NONE, TabPosition::Left, 200.0, 0).corner.unwrap().w, tab_bar_height(&m));
        // macOS: its buttons, then ⋮, at the top left; no box.
        let mac = tab_bar(&m, 3, &Caption { buttons: false, left_inset: 78.0 }, TabPosition::Left, 200.0, 0);
        assert_eq!((mac.menu.x, mac.corner), (78.0, None));
        assert!(tab_bar(&m, 3, &cap, TabPosition::Top, 200.0, 0).corner.is_none());
    }

    #[test]
    fn list_scroll_keeps_the_selected_row_visible() {
        assert_eq!(list_scroll(30, 10, 25, 0), 16);
        assert_eq!(list_scroll(30, 10, 3, 16), 3);
        assert_eq!(list_scroll(5, 10, 4, 2), 0);
        // Never further than shows the + row last.
        assert_eq!(list_scroll(30, 10, 29, 25), 21);
    }

    #[test]
    fn tab_bar_fits_window() {
        let t = tab_bar(&m(), 30, &Caption::NONE, TabPosition::Top, 200.0, 0);
        let last = t.tabs.last().unwrap().rect;
        assert!(last.x + last.w <= t.menu.x);
        assert!(t.menu.x + t.menu.w <= 1000.0);
    }

    #[test]
    fn main_menu_offers_split_and_close_pane() {
        let menu = Menu::main(1000.0, 30.0, false, 1, &Keymap::default());
        let actions: Vec<_> = menu.items.iter().filter_map(|i| i.action).collect();
        assert!(actions.contains(&Action::SplitPane));
        assert!(actions.contains(&Action::ClosePane));
    }

    #[test]
    fn menu_stays_inside_window_and_hits_items() {
        let menu = Menu::main(1000.0, 30.0, false, 1, &Keymap::default());
        let l = menu.layout(&m());
        assert!(l.rect.x >= 0.0 && l.rect.x + l.rect.w <= 1000.0);
        let first = l.rows[0];
        assert_eq!(menu.hit(&l, first.x + 2.0, first.y + 2.0), Some(0));
        // "Copy" is disabled without a selection.
        let copy = l.rows[6];
        assert_eq!(menu.hit(&l, copy.x + 2.0, copy.y + 2.0), None);
    }

    #[test]
    fn keyboard_navigation_skips_separators_and_disabled() {
        let mut menu = Menu::context(10.0, 10.0, false, BookmarkMenu::default(), &Keymap::default());
        menu.step(true);
        assert_eq!(menu.hover, Some(1)); // Copy disabled → Paste
        menu.step(true);
        assert_eq!(menu.hover, Some(2));
        menu.step(true);
        assert_eq!(menu.hover, Some(4)); // separator skipped
    }

    #[test]
    fn tab_close_buttons_sit_inside_their_tabs() {
        let t = tab_bar(&m(), 3, &Caption::NONE, TabPosition::Top, 200.0, 0);
        for slot in &t.tabs {
            let (r, c) = (slot.rect, slot.close);
            assert!(c.x >= r.x && c.x + c.w <= r.x + r.w && c.y >= r.y && c.y + c.h <= r.y + r.h);
        }
        // + follows the last tab; the menu button is at the right edge.
        let last = t.tabs[2].rect;
        assert!(t.plus.x >= last.x + last.w);
        assert_eq!(t.menu.x + t.menu.w, 1000.0);
        assert_eq!(t.height, tab_bar_height(&m()));
    }

    #[test]
    fn window_controls_sit_right_of_the_menu_button() {
        let cap = Caption { buttons: true, left_inset: 0.0 };
        let t = tab_bar(&m(), 4, &cap, TabPosition::Top, 200.0, 0);
        let (min, max, close) = (t.minimize.unwrap(), t.maximize.unwrap(), t.close.unwrap());
        assert_eq!(close.x + close.w, 1000.0, "close at the right edge");
        assert!(min.x + min.w <= max.x && max.x + max.w <= close.x);
        assert!(t.menu.x + t.menu.w <= min.x, "⋮ before the window buttons");
        assert!(t.plus.x + t.plus.w < t.menu.x, "free strip to drag the window");
        assert!(tab_bar(&m(), 4, &Caption::NONE, TabPosition::Top, 200.0, 0).close.is_none());
    }

    #[test]
    fn macos_inset_moves_tabs_right() {
        let cap = Caption { buttons: false, left_inset: 78.0 };
        let t = tab_bar(&m(), 2, &cap, TabPosition::Top, 200.0, 0);
        assert!(t.tabs[0].rect.x >= 78.0);
        assert!(t.close.is_none());
    }

    #[test]
    fn resize_edges_and_corners() {
        use crate::platform::window::ResizeDirection as D;
        let e = |x, y| resize_edge(x, y, 800.0, 600.0, 6.0);
        assert_eq!(e(400.0, 300.0), None);
        assert_eq!(e(2.0, 300.0), Some(D::West));
        assert_eq!(e(798.0, 300.0), Some(D::East));
        assert_eq!(e(400.0, 1.0), Some(D::North));
        assert_eq!(e(400.0, 599.0), Some(D::South));
        assert_eq!(e(1.0, 1.0), Some(D::NorthWest));
        assert_eq!(e(799.0, 599.0), Some(D::SouthEast));
    }

    #[test]
    fn menus_open_inside_the_window() {
        // Right-click near the bottom-right corner: shifted up and left.
        let menu = Menu::context(995.0, 695.0, true, BookmarkMenu::default(), &Keymap::default());
        let l = menu.layout(&m());
        assert!(l.rect.x + l.rect.w <= 1000.0);
        assert!(l.rect.y + l.rect.h <= 700.0);
        // The ⋮ menu grows leftwards from its anchor.
        let main = Menu::main(1000.0, 31.0, true, 1, &Keymap::default());
        let l = main.layout(&m());
        assert_eq!(l.rect.x + l.rect.w, 1000.0);
        assert_eq!(l.rect.y, 31.0);
        // No theme choices or Quit: those are in Options and the window's ×.
        assert!(!main.items.iter().any(|i| matches!(i.action, Some(Action::Theme(_) | Action::Quit))));
        assert!(l.hint_x > l.rect.x);
    }

    #[test]
    fn copy_is_enabled_only_with_a_selection() {
        for sel in [false, true] {
            let menu = Menu::context(0.0, 0.0, sel, BookmarkMenu::default(), &Keymap::default());
            let copy = menu.items.iter().find(|i| i.action == Some(Action::Copy)).unwrap();
            assert_eq!(copy.enabled, sel);
        }
    }

    #[test]
    fn gutter_menu_offers_fix_then_bookmark() {
        let menu = Menu::gutter(10.0, 50.0, 42, false, &Keymap::default());
        assert_eq!(menu.items[0].action, Some(Action::AiFix(Some(42))));
        assert!(menu.items.iter().any(|i| i.action == Some(Action::ToggleBookmark(42)) && i.label == "Add bookmark"));
        let marked = Menu::gutter(10.0, 50.0, 42, true, &Keymap::default());
        assert!(marked.items.iter().any(|i| i.label == "Remove bookmark"));
    }

    #[test]
    fn menus_offer_the_chat() {
        let k = Keymap::default();
        let ctx = Menu::context(0.0, 0.0, false, BookmarkMenu::default(), &k);
        let labels: Vec<_> = ctx.items.iter().map(|i| i.label.as_str()).collect();
        let fix = labels.iter().position(|l| *l == "Fix last command with AI").unwrap();
        assert_eq!(labels[fix + 1], "Chat with AI");
        assert_eq!(ctx.items[fix + 1].action, Some(Action::AiChat));
        let gutter = Menu::gutter(0.0, 0.0, 41, false, &k);
        assert_eq!(gutter.items[1].action, Some(Action::AskAiInChat(41)));
        assert!(Menu::main(0.0, 0.0, false, 1, &k).items.iter().any(|i| i.label == "Chat with AI" && i.action == Some(Action::AiChat)));
        assert!(Menu::tab(0.0, 0.0, 2, "t", false, 3, &k).items.iter().any(|i| i.label == "Chat with AI" && i.action == Some(Action::AiChatAt(2))));
    }

    #[test]
    fn context_menu_fixes_the_last_command() {
        let menu = Menu::context(0.0, 0.0, false, BookmarkMenu::default(), &Keymap::default());
        let fix = menu.items.iter().find(|i| matches!(i.action, Some(Action::AiFix(_)))).unwrap();
        assert!(fix.enabled && fix.action == Some(Action::AiFix(None)) && fix.label == "Fix last command with AI");
    }

    #[test]
    fn ai_confirm_panel_has_send_and_cancel() {
        let p = ai_confirm_panel(&m(), "Claude", (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiConfirm(true)));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiConfirm(false)));
        assert!(p.lines.iter().any(|l| l.text.contains("Claude")));
    }

    fn bookmark_items(b: BookmarkMenu) -> Vec<(String, Option<Action>, bool)> {
        let menu = Menu::context(0.0, 0.0, false, b, &Keymap::default());
        let items = menu.items.iter().filter(|i| matches!(i.action, Some(Action::ToggleBookmark(_) | Action::PreviousBookmark | Action::NextBookmark)));
        items.map(|i| (i.label.clone(), i.action, i.enabled)).collect()
    }

    #[test]
    fn the_context_menu_adds_a_bookmark_on_the_line_clicked() {
        let items = bookmark_items(BookmarkMenu { target: Some((42, false)), any: false });
        assert_eq!(items[0], ("Add bookmark".to_owned(), Some(Action::ToggleBookmark(42)), true));
    }

    #[test]
    fn the_context_menu_removes_a_bookmark_already_there() {
        let items = bookmark_items(BookmarkMenu { target: Some((42, true)), any: true });
        assert_eq!(items[0], ("Remove bookmark".to_owned(), Some(Action::ToggleBookmark(42)), true));
    }

    #[test]
    fn nothing_to_bookmark_or_jump_to_disables_the_items() {
        let items = bookmark_items(BookmarkMenu::default());
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|(_, _, enabled)| !enabled));
        let items = bookmark_items(BookmarkMenu { target: None, any: true });
        assert!(!items[0].2 && items[1].2 && items[2].2);
    }

    #[test]
    fn the_add_bookmark_item_shows_its_shortcut_for_any_line() {
        let keys = Keymap::default();
        let menu = Menu::context(0.0, 0.0, false, BookmarkMenu { target: Some((42, false)), any: false }, &keys);
        let item = menu.items.iter().find(|i| i.action == Some(Action::ToggleBookmark(42))).unwrap();
        assert!(!item.hint.is_empty());
    }

    #[test]
    fn jump_items_show_their_shortcuts() {
        let keys = Keymap::default();
        let menu = Menu::context(0.0, 0.0, false, BookmarkMenu { target: None, any: true }, &keys);
        for action in [Action::PreviousBookmark, Action::NextBookmark] {
            let item = menu.items.iter().find(|i| i.action == Some(action)).unwrap();
            assert!(!item.hint.is_empty(), "{action:?}");
        }
    }

    #[test]
    fn about_panel_shows_version_gpu_and_close() {
        let p = about_panel(&m(), "Test GPU (Vulkan)", "300 ms (GPU 100 ms, fonts 0 ms)", "/home/x/.config/fastcnsl/config.toml", (0.0, 0.0));
        let text: Vec<&str> = p.lines.iter().map(|l| l.text.as_str()).collect();
        assert!(text.iter().any(|t| t.contains(crate::VERSION) && t.contains("build")));
        assert!(text.contains(&crate::REPOSITORY));
        let actions: Vec<Action> = p.buttons.iter().map(|b| b.action).collect();
        assert!(actions.contains(&Action::OpenProjectPage) && actions.contains(&Action::OpenReleases));
        assert!(text.contains(&"Test GPU (Vulkan)"));
        assert!(text.contains(&"300 ms (GPU 100 ms, fonts 0 ms)"));
        assert!(p.buttons.iter().filter(|b| b.action == Action::ClosePanel).count() == 2, "× and Close");
        assert!(p.rect.x >= 0.0 && p.rect.x + p.rect.w <= 1000.0);
    }

    #[test]
    fn tab_menu_saves_logs_and_closes_that_tab() {
        let menu = Menu::tab(50.0, 30.0, 2, "Tab 3: fish", false, 4, &Keymap::default());
        let actions: Vec<_> = menu.items.iter().filter_map(|i| i.action).collect();
        assert_eq!(
            actions,
            [
                Action::PreviousTab,
                Action::NextTab,
                Action::AiChatAt(2),
                Action::CopyTabText(2),
                Action::SaveTabText(2),
                Action::ToggleTabLog(2),
                Action::OpenLogFolder,
                Action::CloseTabAt(2)
            ]
        );
        assert!(menu.items.iter().any(|i| i.label == "Log to file"));
        let logging = Menu::tab(50.0, 30.0, 2, "Tab 3: fish", true, 4, &Keymap::default());
        assert!(logging.items.iter().any(|i| i.label == "Stop logging"));
        let l = menu.layout(&m());
        assert_eq!((l.rect.x, l.rect.y), (50.0, 30.0), "opens below the pointer");
    }

    #[test]
    fn tab_menu_is_headed_by_a_caption_that_cant_be_picked() {
        let keys = Keymap::default();
        let mut menu = Menu::tab(50.0, 30.0, 2, "Tab 3: fish", false, 4, &keys);
        let caption = &menu.items[0];
        assert_eq!((caption.label.as_str(), caption.action, caption.enabled), ("Tab 3: fish", None, false));
        assert_eq!(caption.hint, keys.tab_hint(2));
        assert!(!caption.hint.is_empty() && !caption.is_separator() && menu.items[1].is_separator());

        let l = menu.layout(&m());
        assert_eq!(l.rows[0].h, l.rows[2].h, "as tall as a normal row");
        assert!(l.rows[1].h < l.rows[0].h, "separators stay thin");
        assert_eq!(menu.hit(&l, l.rows[0].x + 1.0, l.rows[0].y + 1.0), None);

        // The keyboard skips it too: up from the first item wraps to the last.
        menu.hover = Some(2);
        menu.step(false);
        assert_eq!(menu.items[menu.hover.unwrap()].action, Some(Action::CloseTabAt(2)));
    }

    #[test]
    fn tab_menu_previous_and_next_show_keys_and_need_another_tab() {
        let keys = Keymap::default();
        let item = |menu: &Menu, a: Action| {
            let i = menu.items.iter().find(|i| i.action == Some(a)).unwrap();
            (i.hint.clone(), i.enabled)
        };
        let menu = Menu::tab(0.0, 0.0, 0, "Tab 1: fish", false, 2, &keys);
        assert_eq!(item(&menu, Action::PreviousTab), (keys.hint(Action::PreviousTab), true));
        assert_eq!(item(&menu, Action::NextTab), (keys.hint(Action::NextTab), true));
        assert!(!keys.hint(Action::NextTab).is_empty());
        let alone = Menu::tab(0.0, 0.0, 0, "Tab 1: fish", false, 1, &keys);
        assert!(!item(&alone, Action::PreviousTab).1 && !item(&alone, Action::NextTab).1);
    }

    #[test]
    fn tabs_past_the_tenth_have_a_caption_without_a_key() {
        let keys = Keymap::default();
        let menu = Menu::tab(0.0, 0.0, 10, "Tab 11: fish", false, 11, &keys);
        assert_eq!((menu.items[0].label.as_str(), menu.items[0].hint.as_str()), ("Tab 11: fish", ""));
    }

    #[test]
    fn welcome_panel_says_plan_and_got_it() {
        let p = ai_welcome_panel(&m(), (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiWelcomeDone && b.label == "Got it"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiManageUsage));
    }









}
