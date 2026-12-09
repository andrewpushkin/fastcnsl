//! Window chrome drawn by the GPU renderer: tab bar, the ⋮ menu, the
//! right-click menu, and the Options and About panels.
//!
//! Each element is a layout function that returns rectangles. The view
//! draws from the layout and the app hit-tests clicks against the same
//! layout, so they never disagree.

use std::sync::Arc;

use crate::ai::Provider;
use crate::config::{Antialiasing, GpuBackend, LineNumbers, Setting, TabPosition, ThemeMode};
use crate::shortcuts::{Command, Keymap};
use crate::shortcuts;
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
    About,
    OpenSettingsFile,
    /// Open the GitHub project page / its Releases page in the browser.
    OpenProjectPage,
    OpenReleases,
    FontBigger,
    FontSmaller,
    /// Options → Font: use family N of `OptionsState::font_families`.
    FontFamily(usize),
    /// Line height 0.1 taller (true) or shorter.
    LineHeight(bool),
    BoldIsBright(bool),
    Antialiasing(Antialiasing),
    CodeHighlight(bool),
    LineNumbers(LineNumbers),
    /// Tabs along the top or down the left side.
    TabPosition(TabPosition),
    /// Switch the Options panel to this page.
    OptionsPage(OptionsPage),
    /// Graphics API for the next start.
    Gpu(GpuBackend),
    /// Wait for keys to bind to this command (Options → shortcuts).
    Rebind(Command),
    /// Put this command's shortcut back to its default.
    ResetKey(Command),
    /// Put every shortcut back to its default.
    ResetKeys,
    /// Put this setting back to its default.
    ResetSetting(Setting),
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
    Font,
    Shortcuts,
    Logging,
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
    /// Height of the bar along the top (left: of the strip above the list).
    pub height: f32,
    /// The tab list down the left side, when the tabs are there.
    pub list: Option<Rect>,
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
        y < self.height || self.list.is_some_and(|l| l.contains(x, y))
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

/// The tab bar for `count` tabs: along the top, or a strip with the menu
/// and window buttons over a list of tabs down the left side whose first
/// row shows tab `scroll`.
/// `list_w` is the tab list's width in logical pixels (left only).
pub fn tab_bar(m: &Metrics, count: usize, caption: &Caption, position: TabPosition, list_w: f32, scroll: usize) -> TabBar {
    let h = tab_bar_height(m);
    let button = h;
    let (mut right, mut minimize, mut maximize, mut close) = (m.width, None, None, None);
    if caption.buttons {
        let bw = caption_button_width(m);
        close = Some(Rect { x: right - bw, y: 0.0, w: bw, h });
        maximize = Some(Rect { x: right - 2.0 * bw, y: 0.0, w: bw, h });
        minimize = Some(Rect { x: right - 3.0 * bw, y: 0.0, w: bw, h });
        right -= 3.0 * bw;
    }
    let menu = Rect { x: right - button, y: 0.0, w: button, h };
    if position == TabPosition::Left {
        let w = m.px(list_w);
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
        let plus = if count < scroll { Rect::default() } else { Rect { w: button, ..row(count) } };
        let grab = m.px(4.0);
        let edge = Some(Rect { x: w - grab, y: h, w: 2.0 * grab, h: list.h });
        return TabBar { height: h, list: Some(list), tabs, plus, menu, minimize, maximize, close, edge };
    }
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
    TabBar { height: h, list: None, tabs, plus, menu, minimize, maximize, close, edge: None }
}

/// Which window edge or corner (x, y) is on, for resizing a window without
/// an OS frame. `border` is the grab width in pixels.
pub fn resize_edge(x: f32, y: f32, width: f32, height: f32, border: f32) -> Option<winit::window::ResizeDirection> {
    use winit::window::ResizeDirection as D;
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
    Key,
    /// Something needs doing first (a provider chosen but not ready).
    Warn,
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
    /// The scrolling list on the page, if it has one.
    pub list: Option<ListView>,
}

/// Which part of a scrolling list a panel shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListView {
    /// The rows, for the mouse wheel.
    pub rect: Rect,
    /// Index of the first row shown.
    pub first: usize,
    /// How many rows fit.
    pub rows: usize,
    /// How many items there are.
    pub len: usize,
}

impl ListView {
    /// The first row to show for the list to move by `delta` rows
    /// (negative: up), kept inside it.
    pub fn scrolled(&self, delta: i64) -> usize {
        (self.first as i64 + delta).clamp(0, self.len.saturating_sub(self.rows) as i64) as usize
    }

    /// The first row to show for item `i` to be in view.
    pub fn revealing(&self, i: usize) -> usize {
        if i < self.first {
            i
        } else if i >= self.first + self.rows {
            i + 1 - self.rows.max(1)
        } else {
            self.first
        }
    }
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
    list: Option<ListView>,
    /// Columns from the panel's left edge to the column being laid out
    /// (see `column`).
    indent: f32,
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
            list: None,
            indent: 0.0,
        }
    }

    fn left(&self) -> f32 {
        self.rect.x + self.pad + self.indent * self.m.cw
    }

    /// Lays out from here on in a column `indent` characters from the
    /// panel's left edge, starting again at `y`.
    fn column(&mut self, indent: f32, y: f32) {
        self.indent = indent;
        self.y = y;
    }

    /// How many characters fit from the column's left edge to the
    /// panel's right one.
    fn cols_left(&self) -> f32 {
        ((self.rect.x + self.rect.w - self.pad - self.left()) / self.m.cw).floor().max(0.0)
    }

    /// The panel's bottom edge, inside its padding.
    fn bottom(&self) -> f32 {
        self.rect.y + self.rect.h - self.pad
    }

    /// True if `n` more rows fit inside the panel.
    fn fits_rows(&self, n: usize) -> bool {
        self.rows_left() >= n
    }

    /// How many more rows fit inside the panel.
    fn rows_left(&self) -> usize {
        ((self.rect.y + self.rect.h - self.pad + 1.0 - self.y) / self.row_h).max(0.0).floor() as usize
    }

    /// A scrolling list of `items` filling the rest of the panel, from
    /// item `first` (moved back if that leaves rows empty), with item
    /// `chosen` lit; clicking item i performs `action(i)`.
    fn list(&mut self, items: &[String], first: usize, chosen: Option<usize>, action: impl Fn(usize) -> Action) {
        let rows = self.rows_left();
        if rows == 0 {
            return;
        }
        let first = first.min(items.len().saturating_sub(rows));
        let top = self.y;
        let bar = self.m.px(4.0);
        let w = self.rect.w - 2.0 * self.pad - self.indent * self.m.cw - bar - self.m.px(4.0);
        for (i, name) in items.iter().enumerate().skip(first).take(rows) {
            let rect = Rect { x: self.left(), y: self.y + self.m.px(1.0), w, h: self.row_h - self.m.px(2.0) };
            self.buttons.push(Button { rect, label: name.clone(), action: action(i), active: chosen == Some(i), style: ButtonStyle::Item });
            self.next();
        }
        let shown = rows.min(items.len());
        let h = shown as f32 * self.row_h;
        if items.len() > rows {
            // A scrollbar thumb at the right.
            let x = self.rect.x + self.rect.w - self.pad - bar;
            let len = items.len() as f32;
            let thumb = (h * rows as f32 / len).max(self.m.px(16.0)).min(h);
            let y = top + (h - thumb) * first as f32 / (len - rows as f32);
            self.rules.push(Rect { x, y: y.round(), w: bar, h: thumb.round() });
        }
        let rect = Rect { x: self.left(), y: top, w: self.rect.x + self.rect.w - self.left(), h };
        self.list = Some(ListView { rect, first, rows, len: items.len() });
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

    /// A row of a one-of-many list at column `col`, `cols` characters
    /// wide (see ButtonStyle::Choice).
    fn choice(&mut self, col: f32, cols: f32, label: &str, action: Action, active: bool) {
        let rect = Rect { x: self.left() + col * self.m.cw, y: self.y + self.m.px(1.0), w: cols * self.m.cw, h: self.row_h - self.m.px(2.0) };
        self.buttons.push(Button { rect, label: label.to_owned(), action, active, style: ButtonStyle::Choice });
    }

    /// A thin upright line at column `col`, from `y` to `bottom`.
    fn vrule(&mut self, col: f32, y: f32, bottom: f32) {
        let x = (self.left() + col * self.m.cw).round();
        self.rules.push(Rect { x, y: y.round(), w: self.m.scale.round().max(1.0), h: (bottom - y).max(0.0).round() });
    }

    /// A small icon button (see ButtonStyle::Icon).
    fn icon_button(&mut self, col: f32, label: &str, action: Action, active: bool) {
        self.add_button(col, label, action, active, ButtonStyle::Icon);
    }

    /// A ↺ at column `col` that puts `setting` back to its default, if
    /// `s` says it was changed.
    fn reset(&mut self, col: f32, s: &OptionsState, setting: Setting) {
        if s.changed.contains(&setting) {
            self.icon_button(col, "↺", Action::ResetSetting(setting), true);
        }
    }

    /// A page tab; returns the column after it.
    fn tab(&mut self, col: f32, label: &str, action: Action, active: bool) -> f32 {
        self.add_button(col, label, action, active, ButtonStyle::Tab)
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

    /// Compact rows from here on, for long lists.
    fn dense(&mut self) {
        self.row_h = self.m.ch + self.m.px(5.0);
    }

    fn gap(&mut self) {
        self.y += self.row_h / 2.0;
    }

    fn finish(self) -> Panel {
        Panel { rect: self.rect, header: self.header, rules: self.rules, buttons: self.buttons, lines: self.lines, list: self.list }
    }
}

#[derive(Clone)]
pub struct OptionsState {
    pub page: OptionsPage,
    pub theme: ThemeMode,
    pub font_size: f32,
    pub font_family: String,
    pub code_highlight: bool,
    pub gpu: GpuBackend,
    /// `gpu` differs from what this run started with.
    pub gpu_pending: bool,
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
    pub font_scroll: usize,
    pub font_in_use: String,
    pub line_height: f32,
    pub bold_is_bright: bool,
    pub antialiasing: Antialiasing,
    /// The settings that differ from their defaults: each gets a ↺.
    pub changed: Vec<Setting>,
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
    pub ai_scroll: usize,
    pub ai_status: String,
    /// ChatGPT: the email signed in, and whether a sign-in is waiting for
    /// the browser.
    pub ai_account: Option<String>,
    pub ai_signing_in: bool,
    /// Grok: the code to enter on xAI's page, once known.
    pub ai_sign_in_code: Option<String>,
}

impl OptionsState {
    /// Where the family in use is in `font_families`.
    pub fn font_index(&self) -> Option<usize> {
        let find = |name: &str| self.font_families.iter().position(|f| f.eq_ignore_ascii_case(name));
        find(&self.font_family).or_else(|| find(&self.font_in_use))
    }
}

impl Default for OptionsState {
    fn default() -> Self {
        Self {
            page: OptionsPage::General,
            theme: ThemeMode::System,
            font_size: 11.0,
            font_family: String::new(),
            code_highlight: true,
            gpu: GpuBackend::Auto,
            gpu_pending: false,
            keys: Keymap::default(),
            capturing: None,
            line_numbers: LineNumbers::Command,
            tab_position: TabPosition::Top,
            log_folder: String::new(),
            log_new_tabs: false,
            log_timestamps: false,
            font_families: Vec::new().into(),
            font_scroll: 0,
            font_in_use: String::new(),
            line_height: 1.2,
            bold_is_bright: false,
            antialiasing: Antialiasing::Auto,
            changed: Vec::new(),
            ai_provider: Provider::Off,
            ai_key: None,
            ai_key_env: None,
            ai_model: String::new(),
            ai_base_url: String::new(),
            ai_models: Vec::new().into(),
            ai_scroll: 0,
            ai_status: String::new(),
            ai_account: None,
            ai_signing_in: false,
            ai_sign_in_code: None,
        }
    }
}

/// The Options panel, moved by `offset` from the centre. Both pages have
/// the same size, set by the longer one.
pub fn options_panel(m: &Metrics, s: &OptionsState, offset: (f32, f32)) -> Panel {
    let fixed = shortcuts::fixed();
    let label_w = 22.0f32;
    let keys_w = Command::ALL.iter().map(|c| s.keys.keys_text(*c).chars().count()).max().unwrap_or(0).max(16) as f32 + 2.0;
    let fixed_w = fixed.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0) as f32;
    let what_w = fixed.iter().map(|(_, w)| w.chars().count()).max().unwrap_or(0) as f32;
    // Each shortcut row: label, keys, and a ↺ that resets just that one.
    let cols = 88.0f32.max(label_w + keys_w + 5.0).max(fixed_w + 2.0 + what_w);
    // The shortcuts page uses compact rows (see PanelBuilder::dense); in
    // normal rows it needs about four fifths of its row count.
    let list_rows = Command::ALL.len() + 1 + fixed.len();
    let shortcut_rows = (list_rows as f32 * 0.8).ceil() as usize;
    // Header, tabs and rules take 3 rows; General needs 10.
    const GENERAL_ROWS: usize = 11;
    let mut b = PanelBuilder::new(m, cols, 3.0 + shortcut_rows.max(GENERAL_ROWS) as f32, offset);
    b.header("Options");

    let c = b.tab(0.0, "General", Action::OptionsPage(OptionsPage::General), s.page == OptionsPage::General);
    let c = b.tab(c, "Font", Action::OptionsPage(OptionsPage::Font), s.page == OptionsPage::Font);
    let c = b.tab(c, "Keyboard shortcuts", Action::OptionsPage(OptionsPage::Shortcuts), s.page == OptionsPage::Shortcuts);
    let c = b.tab(c, "Logging", Action::OptionsPage(OptionsPage::Logging), s.page == OptionsPage::Logging);
    b.tab(c, "AI", Action::OptionsPage(OptionsPage::Ai), s.page == OptionsPage::Ai);
    if s.page == OptionsPage::Shortcuts {
        if s.capturing.is_some() {
            // The command's button says "Press keys…".
            let hint = "Esc cancels · Backspace clears";
            b.text(cols - hint.chars().count() as f32 - 1.0, hint, TextStyle::Dim);
        } else {
            let reset = "Reset all";
            b.button(cols - reset.chars().count() as f32 - 2.0, reset, Action::ResetKeys, false);
        }
    }
    b.next();
    b.rule();

    match s.page {
        OptionsPage::General => {
            // In a small window: no section headings or spacing, and rows
            // that still don't fit are left out rather than drawn outside.
            let compact = !b.fits_rows(GENERAL_ROWS - 3);
            let label_w = 20.0;
            if !compact {
                b.text(0.0, "APPEARANCE", TextStyle::Dim);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Theme", TextStyle::Normal);
                let mut c = label_w;
                for (name, mode) in [("System", ThemeMode::System), ("Dark", ThemeMode::Dark), ("Light", ThemeMode::Light)] {
                    c = b.button(c, name, Action::Theme(mode), s.theme == mode);
                }
                b.reset(c, s, Setting::Theme);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Font", TextStyle::Normal);
                let label = format!("{}, {} pt", s.font_in_use, s.font_size);
                b.button(label_w, &label, Action::OptionsPage(OptionsPage::Font), false);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Code highlighting", TextStyle::Normal);
                let c = b.button(label_w, "On", Action::CodeHighlight(true), s.code_highlight);
                let c = b.button(c, "Off", Action::CodeHighlight(false), !s.code_highlight);
                b.reset(c, s, Setting::CodeHighlight);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Line numbers", TextStyle::Normal);
                let mut c = label_w;
                for (name, mode) in [("Per command", LineNumbers::Command), ("Per tab", LineNumbers::Tab), ("Off", LineNumbers::Off)] {
                    c = b.button(c, name, Action::LineNumbers(mode), s.line_numbers == mode);
                }
                b.reset(c, s, Setting::LineNumbers);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Tabs", TextStyle::Normal);
                let mut c = label_w;
                for (name, pos) in [("Top", TabPosition::Top), ("Left", TabPosition::Left)] {
                    c = b.button(c, name, Action::TabPosition(pos), s.tab_position == pos);
                }
                b.reset(c, s, Setting::TabPosition);
                b.next();
            }
            if !compact {
                b.gap();
                b.text(0.0, "SYSTEM", TextStyle::Dim);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Graphics", TextStyle::Normal);
                let mut c = label_w;
                for &g in GpuBackend::choices() {
                    c = b.button(c, g.label(), Action::Gpu(g), s.gpu == g);
                }
                b.reset(c, s, Setting::Gpu);
                b.next();
            }
            if s.gpu_pending && b.fits_rows(1) {
                b.text(label_w, "Takes effect when fastcnsl restarts", TextStyle::Dim);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Settings file", TextStyle::Normal);
                b.button(label_w, "Open config.toml", Action::OpenSettingsFile, false);
                b.next();
            }
        }
        OptionsPage::Font => font_page(&mut b, s),
        OptionsPage::Ai => ai_page(&mut b, s),
        OptionsPage::Shortcuts => {
            b.dense();
            for cmd in Command::ALL {
                if !b.fits_rows(1) {
                    break;
                }
                b.text(0.0, cmd.label(), TextStyle::Normal);
                let waiting = s.capturing == Some(cmd);
                let keys = if waiting { "Press keys…".to_owned() } else { s.keys.keys_text(cmd) };
                b.button(label_w, &keys, Action::Rebind(cmd), waiting);
                // Only commands whose keys were changed have something to reset.
                if !s.keys.is_default(cmd) {
                    b.icon_button(label_w + keys_w + 1.0, "↺", Action::ResetKey(cmd), true);
                }
                b.next();
            }
            if b.fits_rows(2) {
                b.gap();
                b.text(0.0, "FIXED", TextStyle::Dim);
                b.next();
            }
            for (n, (k, what)) in fixed.iter().enumerate() {
                if !b.fits_rows(2) && n + 1 < fixed.len() {
                    b.text(0.0, "… more in the README", TextStyle::Dim);
                    b.next();
                    break;
                }
                b.text(0.0, *k, TextStyle::Key);
                b.text(fixed_w + 2.0, *what, TextStyle::Normal);
                b.next();
            }
        }
        OptionsPage::Logging => {
            let label_w = 20.0;
            let compact = !b.fits_rows(8);
            if !compact {
                b.text(0.0, "FILES", TextStyle::Dim);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Folder", TextStyle::Normal);
                b.text(label_w, &s.log_folder, TextStyle::Normal);
                // Next to the label: a long path would push it out of the panel.
                b.reset(7.0, s, Setting::LogFolder);
                b.next();
            }
            if b.fits_rows(1) {
                let c = b.button(label_w, "Open folder", Action::OpenLogFolder, false);
                b.text(c, "log_folder in config.toml sets it", TextStyle::Dim);
                b.next();
            }
            if !compact {
                b.gap();
                b.text(0.0, "LOGGING", TextStyle::Dim);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Log new tabs", TextStyle::Normal);
                let c = b.button(label_w, "On", Action::LogNewTabs(true), s.log_new_tabs);
                let c = b.button(c, "Off", Action::LogNewTabs(false), !s.log_new_tabs);
                b.reset(c, s, Setting::LogNewTabs);
                b.next();
            }
            if b.fits_rows(1) {
                b.text(0.0, "Timestamps", TextStyle::Normal);
                let c = b.button(label_w, "On", Action::LogTimestamps(true), s.log_timestamps);
                let c = b.button(c, "Off", Action::LogTimestamps(false), !s.log_timestamps);
                b.reset(c, s, Setting::LogTimestamps);
                b.next();
            }
            if !compact {
                b.gap();
                b.text(0.0, "Right-click a tab to save its text or log it to a file.", TextStyle::Dim);
                b.next();
            }
        }
    }
    b.finish()
}

/// Options → Font: size, line height, bold, smoothing, and the list of
/// installed monospace fonts. Every change applies at once, so the
/// terminal behind the panel shows it; the panel keeps its own font.
fn font_page(b: &mut PanelBuilder<'_>, s: &OptionsState) {
    let label_w = 20.0;
    // Smoothing: sub-pixel text is drawn on Windows only.
    let smoothing = cfg!(windows);
    let compact = !b.fits_rows(if smoothing { 11 } else { 10 });
    if !compact {
        b.text(0.0, "TEXT", TextStyle::Dim);
        b.next();
    }
    if b.fits_rows(1) {
        b.text(0.0, "Size", TextStyle::Normal);
        let c = b.button(label_w, "−", Action::FontSmaller, false);
        b.text(c, format!("{:>4}", s.font_size), TextStyle::Normal);
        let c = b.button(c + 5.0, "+", Action::FontBigger, false);
        b.text(c, "points", TextStyle::Dim);
        b.reset(c + 7.0, s, Setting::FontSize);
        b.next();
    }
    if b.fits_rows(1) {
        b.text(0.0, "Line height", TextStyle::Normal);
        let c = b.button(label_w, "−", Action::LineHeight(false), false);
        b.text(c, format!("{:>4}", s.line_height), TextStyle::Normal);
        let c = b.button(c + 5.0, "+", Action::LineHeight(true), false);
        b.text(c, "× the font size", TextStyle::Dim);
        b.reset(c + 16.0, s, Setting::LineHeight);
        b.next();
    }
    if b.fits_rows(1) {
        b.text(0.0, "Bold text", TextStyle::Normal);
        let c = b.button(label_w, "Bold", Action::BoldIsBright(false), !s.bold_is_bright);
        let c = b.button(c, "Bold and bright", Action::BoldIsBright(true), s.bold_is_bright);
        b.reset(c, s, Setting::BoldIsBright);
        b.next();
    }
    if smoothing && b.fits_rows(1) {
        b.text(0.0, "Smoothing", TextStyle::Normal);
        let mut c = label_w;
        for (name, aa) in [("Auto", Antialiasing::Auto), ("ClearType", Antialiasing::Subpixel), ("Grayscale", Antialiasing::Grayscale)] {
            c = b.button(c, name, Action::Antialiasing(aa), s.antialiasing == aa);
        }
        b.reset(c, s, Setting::Antialiasing);
        b.next();
    }
    if !b.fits_rows(2) {
        return;
    }
    if !compact {
        b.gap();
    }
    b.text(0.0, "FAMILY", TextStyle::Dim);
    b.reset(7.0, s, Setting::FontFamily);
    let chosen = s.font_index();
    if !s.font_family.eq_ignore_ascii_case(&s.font_in_use) {
        b.text(label_w, format!("{} is not installed: using {}", s.font_family, s.font_in_use), TextStyle::Dim);
    } else {
        b.text(label_w, "↑ ↓ pick the previous or next one", TextStyle::Dim);
    }
    b.next();
    b.dense();
    b.list(&s.font_families, s.font_scroll, chosen, Action::FontFamily);
}

/// Asked once per provider before a Fix first sends terminal text to it.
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

/// `text` in lines of at most `width` characters, broken between words.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// Options → AI: the width of the provider list, in characters.
const AI_LIST_COLS: f32 = 33.0;

/// What the chosen provider still needs before Fix can use it, if
/// anything. Only the chosen provider's key and sign-in are known.
fn ai_missing(s: &OptionsState) -> Option<&'static str> {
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

/// Options → AI: the providers on the left, one of them chosen, and on
/// the right what the chosen one is and needs: its account or key, its
/// model and the models it has.
fn ai_page(b: &mut PanelBuilder<'_>, s: &OptionsState) {
    let top = b.y;
    let missing = ai_missing(s);
    ai_providers(b, s, missing);
    b.vrule(AI_LIST_COLS + 1.0, top, b.bottom());
    b.column(AI_LIST_COLS + 2.0, top);
    ai_details(b, s, missing);
}

/// The left column: every provider, the two ways to use Claude together
/// under "Claude", and a note on what Fix sends at the bottom.
fn ai_providers(b: &mut PanelBuilder<'_>, s: &OptionsState, missing: Option<&str>) {
    const W: f32 = AI_LIST_COLS;
    if b.fits_rows(1) {
        b.text(0.0, "PROVIDER", TextStyle::Dim);
        b.next();
    }
    let row = |b: &mut PanelBuilder<'_>, col: f32, label: &str, p: Provider| {
        if !b.fits_rows(1) {
            return;
        }
        let chosen = s.ai_provider == p;
        b.choice(col, W - col, label, Action::AiProvider(p), chosen);
        if chosen && p != Provider::Off {
            let (tag, style) = if missing.is_some() { ("not ready", TextStyle::Warn) } else { ("in use", TextStyle::Normal) };
            b.text(W - tag.chars().count() as f32 - 1.0, tag, style);
        }
        b.next();
    };
    row(b, 0.0, "Off", Provider::Off);
    row(b, 0.0, "ChatGPT", Provider::OpenAi);
    row(b, 0.0, "Grok", Provider::Xai);
    if b.fits_rows(1) {
        b.text(1.0, "Claude", TextStyle::Normal);
        b.next();
        let y = b.y;
        row(b, 2.5, "with API key", Provider::Anthropic);
        row(b, 2.5, "with Claude Code", Provider::ClaudeCode);
        b.vrule(1.5, y, b.y);
    }
    row(b, 0.0, "OpenRouter", Provider::OpenRouter);
    row(b, 0.0, "Custom", Provider::Custom);

    // At the bottom of the column, if there is room below the list.
    let note = wrap("Fix sends your recent commands and the output the AI asks for.", (W - 2.0) as usize);
    if b.fits_rows(note.len() + 1) {
        b.y = b.bottom() - note.len() as f32 * b.row_h;
        for line in note {
            b.text(1.0, line, TextStyle::Dim);
            b.next();
        }
    }
}

/// `text` wrapped to the column's width from `col`, a row each.
fn wrapped(b: &mut PanelBuilder<'_>, col: f32, text: &str, style: TextStyle) {
    let width = (b.cols_left() - col).max(16.0) as usize;
    for line in wrap(text, width) {
        if !b.fits_rows(1) {
            return;
        }
        b.text(col, line, style);
        b.next();
    }
}

/// `text` at `col` with `buttons` after it, or on the next row when they
/// don't fit beside it.
fn text_and_buttons(b: &mut PanelBuilder<'_>, col: f32, text: &str, style: TextStyle, buttons: &[(&str, Action, bool)]) {
    if !b.fits_rows(1) {
        return;
    }
    let len = text.chars().count() as f32;
    let need: f32 = buttons.iter().map(|(l, _, _)| l.chars().count() as f32 + 3.0).sum();
    let mut c = col;
    if !text.is_empty() {
        b.text(col, text, style);
        c = col + len + 2.0;
        if !buttons.is_empty() && c + need > b.cols_left() {
            b.next();
            if !b.fits_rows(1) {
                return;
            }
            c = col;
        }
    }
    for (label, action, lit) in buttons {
        c = b.button(c, label, *action, *lit);
    }
    b.next();
}

/// The right column: the chosen provider, whether it is ready, and its
/// settings.
fn ai_details(b: &mut PanelBuilder<'_>, s: &OptionsState, missing: Option<&str>) {
    // Where the values start, after "Account", "API key"…
    const V: f32 = 10.0;
    let p = s.ai_provider;
    if !b.fits_rows(1) {
        return;
    }
    if p == Provider::Off {
        b.text(0.0, "AI is off", TextStyle::Title);
        b.next();
        wrapped(b, 0.0, "Nothing is chosen.", TextStyle::Dim);
        b.gap();
        wrapped(b, 0.0, "Pick a provider on the left to fix commands with AI. OpenRouter has free models.", TextStyle::Normal);
        return;
    }
    let title = match p {
        Provider::Anthropic => "Claude · with API key".to_owned(),
        Provider::ClaudeCode => "Claude · with Claude Code".to_owned(),
        _ => p.label().to_owned(),
    };
    b.text(0.0, title, TextStyle::Title);
    b.next();
    match missing {
        Some(what) => wrapped(b, 0.0, &format!("Chosen, but not ready: {what}."), TextStyle::Warn),
        None => wrapped(b, 0.0, &format!("In use · model {}", s.ai_model), TextStyle::Normal),
    }
    let compact = !b.fits_rows(8);
    if !compact {
        b.gap();
    }

    let grok = p == Provider::Xai;
    if (p == Provider::OpenAi || grok) && b.fits_rows(1) {
        b.text(0.0, "Account", TextStyle::Normal);
        if s.ai_signing_in {
            let text = match &s.ai_sign_in_code {
                Some(code) => format!("Enter code {code} at accounts.x.ai"),
                None if grok => "Asking xAI for a code…".to_owned(),
                None => "Waiting for the browser…".to_owned(),
            };
            let style = if s.ai_sign_in_code.is_some() { TextStyle::Normal } else { TextStyle::Dim };
            let mut buttons = Vec::new();
            if s.ai_sign_in_code.is_some() {
                buttons.push(("Open page", Action::AiOpenSignInPage, false));
            }
            buttons.push(("Cancel", Action::AiSignIn, false));
            text_and_buttons(b, V, &text, style, &buttons);
        } else if let Some(email) = &s.ai_account {
            let plan = format!(" · Using {} plan", p.label());
            // A long address is cut to leave room for the plan.
            let room = ((b.cols_left() - V) as usize).saturating_sub(plan.chars().count()).clamp(8, 28);
            let email: String = match email.chars().count() {
                0 => "Signed in".to_owned(),
                n if n > room => format!("{}…", email.chars().take(room - 1).collect::<String>()),
                _ => email.clone(),
            };
            b.text(V, format!("{email}{plan}"), TextStyle::Normal);
            b.next();
            let mut buttons = Vec::new();
            if !grok {
                buttons.push(("Manage usage", Action::AiManageUsage, false));
            }
            buttons.push(("Sign out", Action::AiSignOut, false));
            text_and_buttons(b, V, "", TextStyle::Normal, &buttons);
        } else {
            let (label, plan) = if grok {
                ("Continue with Grok", "uses your SuperGrok or X Premium plan")
            } else {
                ("Continue with ChatGPT", "uses your Plus or Pro plan")
            };
            text_and_buttons(b, V, "", TextStyle::Normal, &[(label, Action::AiSignIn, true)]);
            wrapped(b, V, plan, TextStyle::Dim);
            if grok && !compact {
                wrapped(b, V, "xAI's page names this app Grok Build (xAI's shared sign-in)", TextStyle::Dim);
            }
        }
    }

    if p == Provider::ClaudeCode {
        if b.fits_rows(1) {
            b.text(0.0, "Account", TextStyle::Normal);
            wrapped(b, V, "your installed Claude Code and its sign-in (Pro or Max plan)", TextStyle::Normal);
        }
        if !compact {
            wrapped(b, V, "fastcnsl runs claude -p and never sees the sign-in. Test checks it.", TextStyle::Dim);
        }
    } else if b.fits_rows(1) {
        b.text(0.0, "API key", TextStyle::Normal);
        if s.ai_account.is_some() {
            wrapped(b, V, "not used while signed in", TextStyle::Dim);
        } else if p == Provider::OpenRouter && s.ai_signing_in {
            text_and_buttons(b, V, "Waiting for the browser…", TextStyle::Dim, &[("Cancel", Action::AiSignIn, false)]);
        } else {
            let key = match (&s.ai_key, s.ai_key_env) {
                (Some(k), _) => k.clone(),
                (None, Some(var)) => format!("from {var}"),
                (None, None) if p == Provider::Custom => "none (a local server needs none)".to_owned(),
                (None, None) => "not set".to_owned(),
            };
            let mut buttons = Vec::new();
            if p == Provider::OpenRouter && s.ai_key.is_none() {
                // OpenRouter makes a key for fastcnsl when the user signs in.
                buttons.push(("Sign in with OpenRouter", Action::AiSignIn, true));
            }
            buttons.push(("Paste key", Action::AiPasteKey, false));
            if s.ai_key.is_some() {
                buttons.push(("Remove", Action::AiRemoveKey, false));
            }
            text_and_buttons(b, V, &key, TextStyle::Normal, &buttons);
        }
        if p == Provider::OpenRouter && !compact {
            wrapped(b, V, "openrouter/free picks a free model each time; models ending in :free are free too", TextStyle::Dim);
        }
    }

    if p == Provider::Custom && b.fits_rows(1) {
        b.text(0.0, "Address", TextStyle::Normal);
        if s.ai_base_url.is_empty() {
            b.text(V, "set base_url in config.toml", TextStyle::Dim);
        } else {
            b.text(V, &s.ai_base_url, TextStyle::Normal);
        }
        b.next();
    }

    if b.fits_rows(1) {
        b.text(0.0, "Model", TextStyle::Normal);
        let model = if s.ai_model.is_empty() { "none chosen" } else { s.ai_model.as_str() };
        b.text(V, model, TextStyle::Normal);
        let c = b.button(V + model.chars().count() as f32 + 2.0, "Test", Action::AiTest, false);
        if s.ai_status.chars().count() as f32 <= b.cols_left() - c {
            b.text(c, &s.ai_status, TextStyle::Dim);
            b.next();
        } else {
            // A long message (a failed sign-in says why) gets rows of its own.
            b.next();
            wrapped(b, V, &s.ai_status, TextStyle::Dim);
        }
    }

    if !b.fits_rows(2) || s.ai_models.is_empty() {
        return;
    }
    if !compact {
        b.gap();
    }
    b.text(0.0, "MODELS", TextStyle::Dim);
    b.next();
    b.dense();
    let chosen = s.ai_models.iter().position(|m| *m == s.ai_model);
    b.list(&s.ai_models, s.ai_scroll, chosen, Action::AiModel);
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
    b.text(10.0, "wgpu, winit, alacritty_terminal, cosmic-text, syntect", TextStyle::Normal);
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
    fn left_tabs_are_rows_under_the_strip() {
        let m = Metrics { width: 1000.0, height: 600.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let bar = tab_bar_height(&m);
        let t = tab_bar(&m, 3, &Caption::NONE, TabPosition::Left, 200.0, 0);
        assert_eq!(t.height, bar);
        assert_eq!(t.list, Some(Rect { x: 0.0, y: bar, w: 200.0, h: 600.0 - bar }));
        assert_eq!((t.tabs[1].rect.y, t.tabs[1].rect.w, t.tabs[1].rect.h), (2.0 * bar, 200.0, bar));
        assert_eq!(t.plus.y, bar + 3.0 * bar);
        assert!(t.tabs[1].rect.contains(t.tabs[1].close.x + 1.0, t.tabs[1].close.y + 1.0), "close inside its row");
        assert!(t.contains(10.0, 2.5 * bar) && t.contains(900.0, 5.0) && !t.contains(500.0, 300.0));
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
    fn left_mode_keeps_menu_and_buttons_in_the_strip() {
        let m = Metrics { width: 1000.0, height: 600.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let cap = Caption { buttons: true, left_inset: 0.0 };
        let t = tab_bar(&m, 3, &cap, TabPosition::Left, 200.0, 0);
        let close = t.close.unwrap();
        assert_eq!((t.menu.y, close.x + close.w), (0.0, 1000.0));
        assert_eq!(t.menu.x + t.menu.w, t.minimize.unwrap().x);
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
        use winit::window::ResizeDirection as D;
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
    fn panels_move_by_their_header_and_stay_in_the_window() {
        let st = OptionsState { page: OptionsPage::General, theme: ThemeMode::Dark, font_size: 11.0, font_family: "X".into(), code_highlight: true, gpu: GpuBackend::Auto, gpu_pending: false, keys: Keymap::default(), capturing: None, ..OptionsState::default() };
        // Tall enough for the panel to have room to move in.
        let m = || Metrics { height: 1000.0, ..m() };
        let centred = options_panel(&m(), &st, (0.0, 0.0));
        let h = centred.header;
        assert!(h.w == centred.rect.w && h.y == centred.rect.y && h.h > 0.0, "header across the top");
        assert!(centred.buttons.iter().filter(|b| b.style == ButtonStyle::Normal).all(|b| b.rect.y > h.y + h.h), "controls below it");
        let moved = options_panel(&m(), &st, (-50.0, -20.0));
        assert_eq!((moved.rect.x, moved.rect.y), (centred.rect.x - 50.0, centred.rect.y - 20.0));
        let close = |p: &Panel| p.buttons.iter().find(|b| b.style == ButtonStyle::Close).unwrap().rect;
        assert_eq!(close(&moved).x - close(&centred).x, -50.0, "contents move with it");
        let far = options_panel(&m(), &st, (5000.0, -5000.0));
        assert!(far.rect.x + far.rect.w <= 1000.0 && far.rect.y >= 0.0, "kept inside the window");
    }

    #[test]
    fn shortcuts_page_has_a_button_per_command_and_shows_capture() {
        let mut st = OptionsState { page: OptionsPage::Shortcuts, theme: ThemeMode::Dark, font_size: 11.0, font_family: "X".into(), code_highlight: true, gpu: GpuBackend::Auto, gpu_pending: false, keys: Keymap::default(), capturing: None, ..OptionsState::default() };
        let p = options_panel(&m(), &st, (0.0, 0.0));
        for cmd in Command::ALL {
            let b = p.buttons.iter().find(|b| b.action == Action::Rebind(cmd)).unwrap_or_else(|| panic!("{cmd:?} button"));
            assert_eq!(b.label, st.keys.keys_text(cmd));
            assert!(b.rect.y + b.rect.h <= p.rect.y + p.rect.h, "{cmd:?} inside the panel");
        }
        assert!(p.buttons.iter().any(|b| b.action == Action::ResetKeys));
        // No resets while every shortcut is at its default.
        assert!(!p.buttons.iter().any(|b| matches!(b.action, Action::ResetKey(_))));
        // A changed shortcut gets a ↺ right of its keys; the others don't.
        let mut o = std::collections::BTreeMap::new();
        o.insert("find".to_owned(), "Alt+F".to_owned());
        let changed = options_panel(&m(), &OptionsState { keys: Keymap::new(&o), ..st.clone() }, (0.0, 0.0));
        let resets: Vec<&Button> = changed.buttons.iter().filter(|b| matches!(b.action, Action::ResetKey(_))).collect();
        assert_eq!(resets.len(), 1, "only the changed command");
        let reset = resets[0];
        assert_eq!(reset.action, Action::ResetKey(Command::Find));
        assert_eq!(reset.style, ButtonStyle::Icon);
        let keys = changed.buttons.iter().find(|b| b.action == Action::Rebind(Command::Find)).unwrap().rect;
        assert!(reset.rect.y == keys.y && reset.rect.x > keys.x + keys.w, "reset right of its keys");
        assert!(reset.rect.x + reset.rect.w <= changed.rect.x + changed.rect.w, "reset inside the panel");
        st.capturing = Some(Command::Find);
        let q = options_panel(&m(), &st, (0.0, 0.0));
        let find = q.buttons.iter().find(|b| b.action == Action::Rebind(Command::Find)).unwrap();
        assert!(find.active && find.label.starts_with("Press keys"));
        assert!(q.lines.iter().any(|l| l.text.contains("Esc cancels")));
    }

    #[test]
    fn logging_page_shows_the_folder_and_its_switches() {
        let s = OptionsState { page: OptionsPage::Logging, log_folder: "~/logs".into(), log_timestamps: true, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text == "~/logs"));
        let lit = |a: Action| p.buttons.iter().find(|b| b.action == a).unwrap_or_else(|| panic!("{a:?}")).active;
        assert!(lit(Action::LogNewTabs(false)) && !lit(Action::LogNewTabs(true)));
        assert!(lit(Action::LogTimestamps(true)) && !lit(Action::LogTimestamps(false)));
        assert!(p.buttons.iter().any(|b| b.action == Action::OpenLogFolder));
        assert!(lit(Action::OptionsPage(OptionsPage::Logging)));
        assert!(p.buttons.iter().all(|b| b.rect.x + b.rect.w <= p.rect.x + p.rect.w), "inside the panel");
        let general = options_panel(&m(), &OptionsState::default(), (0.0, 0.0));
        assert_eq!(p.rect, general.rect, "same size as the other pages");
    }

    fn font_state(n: usize) -> OptionsState {
        let families: Vec<String> = (0..n).map(|i| format!("Mono {i:02}")).collect();
        OptionsState {
            page: OptionsPage::Font,
            font_family: "Mono 05".into(),
            font_in_use: "Mono 05".into(),
            font_families: families.into(),
            ..OptionsState::default()
        }
    }

    #[test]
    fn font_page_lists_the_families_and_lights_the_one_in_use() {
        let s = font_state(4);
        let p = options_panel(&m(), &OptionsState { font_family: "mono 02".into(), font_in_use: "Mono 02".into(), ..s }, (0.0, 0.0));
        let items: Vec<&Button> = p.buttons.iter().filter(|b| b.style == ButtonStyle::Item).collect();
        assert_eq!(items.iter().map(|b| b.label.as_str()).collect::<Vec<_>>(), ["Mono 00", "Mono 01", "Mono 02", "Mono 03"]);
        assert_eq!(items.iter().map(|b| b.action).collect::<Vec<_>>(), (0..4).map(Action::FontFamily).collect::<Vec<_>>());
        assert!(items[2].active && items.iter().filter(|b| b.active).count() == 1, "case doesn't matter");
        let list = p.list.expect("a list");
        assert_eq!((list.first, list.len), (0, 4));
        assert!(items.iter().all(|b| list.rect.contains(b.rect.x + 1.0, b.rect.y + 1.0)));
        for a in [Action::FontBigger, Action::FontSmaller, Action::LineHeight(true), Action::LineHeight(false), Action::BoldIsBright(true)] {
            assert!(p.buttons.iter().any(|b| b.action == a), "{a:?}");
        }
        assert!(p.buttons.iter().any(|b| b.action == Action::BoldIsBright(false) && b.active));
        assert!(p.buttons.iter().all(|b| b.rect.y + b.rect.h <= p.rect.y + p.rect.h), "inside the panel");
        assert_eq!(p.rect, options_panel(&m(), &OptionsState::default(), (0.0, 0.0)).rect, "same size as the other pages");
    }

    #[test]
    fn a_long_font_list_scrolls_and_stays_inside_the_panel() {
        let s = OptionsState { font_scroll: 1000, ..font_state(200) };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        let list = p.list.unwrap();
        assert!(list.rows > 3 && list.rows < 200);
        assert_eq!(list.first, 200 - list.rows, "scrolled no further than the last row");
        let items: Vec<&Button> = p.buttons.iter().filter(|b| b.style == ButtonStyle::Item).collect();
        assert_eq!(items.len(), list.rows);
        assert_eq!(items.last().unwrap().label, "Mono 199");
        assert!(items.iter().all(|b| b.rect.y + b.rect.h <= p.rect.y + p.rect.h));
        // The wheel and the keys move the view inside the list.
        assert_eq!(list.scrolled(-3), list.first - 3);
        assert_eq!(list.scrolled(10), list.first);
        assert_eq!(ListView { first: 2, ..list }.scrolled(-5), 0);
        let top = ListView { first: 0, ..list };
        assert_eq!(top.revealing(1), 0, "already shown");
        assert_eq!(top.revealing(list.rows), 1, "one past the bottom");
        assert_eq!(ListView { first: 50, ..list }.revealing(10), 10);
        // A scrollbar thumb, as a rule inside the list.
        assert!(p.rules.iter().any(|r| r.y >= list.rect.y && r.y + r.h <= list.rect.y + list.rect.h + 1.0 && r.h > 1.0));
    }

    #[test]
    fn font_page_says_when_the_font_asked_for_is_missing() {
        let s = OptionsState { font_family: "Nope Mono".into(), ..font_state(10) };
        assert_eq!(s.font_index(), Some(5), "the fallback in use is lit");
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("Nope Mono is not installed")));
        let small = Metrics { width: 500.0, height: 260.0, ..m() };
        let p = options_panel(&small, &font_state(50), (0.0, 0.0));
        assert!(p.buttons.iter().all(|b| b.rect.y + b.rect.h <= p.rect.y + p.rect.h), "small window: nothing below the panel");
        assert!(p.lines.iter().all(|l| l.y + small.ch <= p.rect.y + p.rect.h));
    }

    #[test]
    fn general_page_offers_the_tab_position() {
        let m = Metrics { width: 1200.0, height: 900.0, scale: 1.0, cw: 8.0, ch: 17.0 };
        let p = options_panel(&m, &OptionsState { page: OptionsPage::General, ..OptionsState::default() }, (0.0, 0.0));
        let find = |pos| p.buttons.iter().find(|b| b.action == Action::TabPosition(pos)).expect("a tab position button");
        assert!(find(TabPosition::Top).active, "top by default");
        assert!(!find(TabPosition::Left).active);
        assert_eq!((find(TabPosition::Top).label.as_str(), find(TabPosition::Left).label.as_str()), ("Top", "Left"));
        assert!(p.lines.iter().any(|l| l.text == "Tabs"));
    }

    #[test]
    fn general_page_links_to_the_font_page() {
        let p = options_panel(&m(), &OptionsState { font_in_use: "Mono".into(), font_size: 12.0, ..OptionsState::default() }, (0.0, 0.0));
        let b = p.buttons.iter().find(|b| b.style == ButtonStyle::Normal && b.action == Action::OptionsPage(OptionsPage::Font)).unwrap();
        assert_eq!(b.label, "Mono, 12 pt");
        assert!(p.list.is_none());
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
    fn options_panel_fits_small_windows() {
        let small = Metrics { width: 500.0, height: 300.0, ..m() };
        let p = options_panel(&small, &OptionsState { page: OptionsPage::General, theme: ThemeMode::System, font_size: 11.0, font_family: "X".into(), code_highlight: false, gpu: GpuBackend::Auto, gpu_pending: false, keys: Keymap::default(), capturing: None, ..OptionsState::default() }, (0.0, 0.0));
        assert!(p.rect.w <= 500.0 && p.rect.h <= 300.0);
        assert!(p.lines.iter().all(|l| l.y + small.ch <= p.rect.y + p.rect.h), "no text below the panel");
        let off = p.buttons.iter().find(|b| b.action == Action::CodeHighlight(false)).unwrap();
        assert!(off.active);
        let normal = options_panel(&m(), &OptionsState::default(), (0.0, 0.0));
        assert!(normal.buttons.iter().any(|b| b.action == Action::LineNumbers(LineNumbers::Command) && b.active));
    }

    fn ai_state() -> OptionsState {
        OptionsState {
            page: OptionsPage::Ai,
            ai_provider: Provider::Anthropic,
            ai_key: Some("sk-…wxyz".into()),
            ai_model: "claude-opus-5-5".into(),
            ai_models: vec!["claude-opus-5-5".to_owned(), "claude-sonnet-5-5".to_owned()].into(),
            ..OptionsState::default()
        }
    }

    #[test]
    fn ai_page_shows_key_model_and_list() {
        let p = options_panel(&m(), &ai_state(), (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiProvider(Provider::Anthropic) && b.active));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiPasteKey));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiRemoveKey));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiTest));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiModel(0) && b.active));
        assert!(p.lines.iter().any(|l| l.text.contains("sk-…wxyz")));
        assert_eq!(p.list.map(|l| l.len), Some(2));
    }

    #[test]
    fn ai_page_without_key_says_not_set_and_has_no_remove() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenAi, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("not set")));
        assert!(!p.buttons.iter().any(|b| b.action == Action::AiRemoveKey));
        let env = OptionsState { ai_key_env: Some("OPENAI_API_KEY"), ..s };
        let p = options_panel(&m(), &env, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("from OPENAI_API_KEY")));
    }

    #[test]
    fn chatgpt_signed_out_offers_continue() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenAi, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignIn && b.label == "Continue with ChatGPT"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiPasteKey), "a key still works instead");
        let waiting = OptionsState { ai_signing_in: true, ..s.clone() };
        let p = options_panel(&m(), &waiting, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("Waiting for the browser")));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignIn && b.label == "Cancel"));
        let claude = OptionsState { ai_provider: Provider::Anthropic, ..s };
        assert!(!options_panel(&m(), &claude, (0.0, 0.0)).buttons.iter().any(|b| b.action == Action::AiSignIn));
    }

    #[test]
    fn chatgpt_signed_in_shows_plan_and_sign_out() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenAi, ai_account: Some("me@x.org".into()), ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("me@x.org · Using ChatGPT plan")));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiManageUsage && b.label == "Manage usage"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignOut));
        assert!(!p.buttons.iter().any(|b| b.action == Action::AiPasteKey));
        assert!(p.lines.iter().any(|l| l.text.contains("not used while signed in")));
    }

    #[test]
    fn grok_signed_out_offers_continue_and_says_xai_names_it_grok_build() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::Xai, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignIn && b.label == "Continue with Grok"));
        assert!(p.lines.iter().any(|l| l.text.contains("SuperGrok or X Premium")));
        assert!(p.lines.iter().any(|l| l.text.contains("xAI's page names this app Grok Build")));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiPasteKey), "a key still works instead");
    }

    #[test]
    fn grok_waiting_shows_the_code_with_open_page_and_cancel() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::Xai, ai_signing_in: true, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("Asking xAI")), "before the code comes");
        let s = OptionsState { ai_sign_in_code: Some("ABCD-1234".into()), ..s };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("Enter code ABCD-1234 at accounts.x.ai")));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiOpenSignInPage && b.label == "Open page"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignIn && b.label == "Cancel"));
    }

    #[test]
    fn grok_signed_in_shows_plan_and_sign_out() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::Xai, ai_account: Some("me@x.org".into()), ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("me@x.org · Using Grok plan")));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignOut));
        assert!(!p.buttons.iter().any(|b| b.action == Action::AiManageUsage), "ChatGPT's usage page is not Grok's");
        assert!(p.lines.iter().any(|l| l.text.contains("not used while signed in")));
        let nameless = OptionsState { ai_account: Some(String::new()), ..s };
        let p = options_panel(&m(), &nameless, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("Signed in · Using Grok plan")));
    }

    #[test]
    fn claude_code_needs_no_key_and_says_whose_sign_in_it_uses() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::ClaudeCode, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiProvider(Provider::ClaudeCode) && b.label == "with Claude Code"));
        assert!(!p.buttons.iter().any(|b| matches!(b.action, Action::AiPasteKey | Action::AiSignIn)));
        assert!(p.lines.iter().any(|l| l.text.contains("your installed Claude Code and its sign-in")));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiTest));
    }

    #[test]
    fn openrouter_offers_sign_in_or_a_key_and_says_what_is_free() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenRouter, ai_model: "openrouter/free".into(), ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiProvider(Provider::OpenRouter) && b.label == "OpenRouter"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignIn && b.label == "Sign in with OpenRouter"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiPasteKey));
        assert!(p.lines.iter().any(|l| l.text.contains("openrouter/free picks a free model")));

        // Waiting for the browser: Cancel, no other way in meanwhile.
        let waiting = OptionsState { ai_signing_in: true, ..s.clone() };
        let p = options_panel(&m(), &waiting, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text == "Waiting for the browser…"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiSignIn && b.label == "Cancel"));
        assert!(!p.buttons.iter().any(|b| b.action == Action::AiPasteKey));

        // With a key: no sign-in, and it can be removed.
        let keyed = OptionsState { ai_key: Some("sk-…abcd".into()), ..s };
        let p = options_panel(&m(), &keyed, (0.0, 0.0));
        assert!(!p.buttons.iter().any(|b| b.action == Action::AiSignIn));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiRemoveKey));
    }

    #[test]
    fn welcome_panel_says_plan_and_got_it() {
        let p = ai_welcome_panel(&m(), (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiWelcomeDone && b.label == "Got it"));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiManageUsage));
    }

    #[test]
    fn ai_page_off_says_so_and_has_only_the_providers() {
        let s = OptionsState { page: OptionsPage::Ai, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.buttons.iter().any(|b| b.action == Action::AiProvider(Provider::Off) && b.active));
        assert!(p.lines.iter().any(|l| l.text == "AI is off" && l.style == TextStyle::Title));
        assert!(!p.lines.iter().any(|l| l.text == "in use" || l.text == "not ready"), "Off is not in use");
        assert!(!p.buttons.iter().any(|b| b.style != ButtonStyle::Choice && b.style != ButtonStyle::Tab && b.style != ButtonStyle::Close));
    }

    /// The provider rows of an AI page.
    fn provider_rows(p: &Panel) -> Vec<&Button> {
        p.buttons.iter().filter(|b| b.style == ButtonStyle::Choice).collect()
    }

    #[test]
    fn ai_page_lists_every_provider_with_only_the_chosen_one_lit() {
        let all: Vec<Provider> = std::iter::once(Provider::Off).chain(Provider::CHOICES).collect();
        for chosen in &all {
            let s = OptionsState { page: OptionsPage::Ai, ai_provider: *chosen, ..OptionsState::default() };
            let p = options_panel(&m(), &s, (0.0, 0.0));
            let rows = provider_rows(&p);
            let offered: Vec<Action> = rows.iter().map(|b| b.action).collect();
            assert_eq!(offered, all.iter().map(|p| Action::AiProvider(*p)).collect::<Vec<_>>(), "each once, in order");
            let lit: Vec<Action> = rows.iter().filter(|b| b.active).map(|b| b.action).collect();
            assert_eq!(lit, [Action::AiProvider(*chosen)]);
        }
    }

    #[test]
    fn claude_and_claude_code_are_one_group_under_claude() {
        let p = options_panel(&m(), &ai_state(), (0.0, 0.0));
        let row = |p: Provider| *provider_rows(&options_panel(&m(), &ai_state(), (0.0, 0.0))).iter().find(|b| b.action == Action::AiProvider(p)).map(|b| &b.rect).unwrap();
        let heading = p.lines.iter().find(|l| l.text == "Claude").expect("a Claude heading");
        let (api, code, grok, router) = (row(Provider::Anthropic), row(Provider::ClaudeCode), row(Provider::Xai), row(Provider::OpenRouter));
        assert!(heading.y < api.y && api.y < code.y, "both under the heading");
        assert!(api.x > grok.x && code.x == api.x && router.x == grok.x, "indented, the others not");
        let labels: Vec<&str> = provider_rows(&p).iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["Off", "ChatGPT", "Grok", "with API key", "with Claude Code", "OpenRouter", "Custom"]);
    }

    #[test]
    fn the_chosen_provider_says_in_use_or_what_it_needs() {
        let tag = |p: &Panel| {
            let row = provider_rows(p).into_iter().find(|b| b.active).unwrap().rect;
            p.lines.iter().find(|l| l.y > row.y && l.y < row.y + row.h && l.x > row.x + row.w / 2.0).map(|l| (l.text.clone(), l.style))
        };
        // Ready: "in use" on its row, its model on the right.
        let p = options_panel(&m(), &ai_state(), (0.0, 0.0));
        assert_eq!(tag(&p), Some(("in use".to_owned(), TextStyle::Normal)));
        assert!(p.lines.iter().any(|l| l.text == "Claude · with API key" && l.style == TextStyle::Title));
        assert!(p.lines.iter().any(|l| l.text == "In use · model claude-opus-5-5"));
        // No key, no sign-in: "not ready", and what to do.
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenAi, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert_eq!(tag(&p), Some(("not ready".to_owned(), TextStyle::Warn)));
        assert!(p.lines.iter().any(|l| l.text == "Chosen, but not ready: sign in or paste a key." && l.style == TextStyle::Warn));
        // Signed in, or a key in the environment, is enough.
        for ready in [OptionsState { ai_account: Some("me@x.org".into()), ai_model: "gpt-5".into(), ..s.clone() }, OptionsState { ai_key_env: Some("OPENAI_API_KEY"), ai_model: "gpt-5".into(), ..s.clone() }] {
            assert_eq!(tag(&options_panel(&m(), &ready, (0.0, 0.0))).map(|t| t.0), Some("in use".to_owned()));
        }
        // A key but no model yet.
        let p = options_panel(&m(), &OptionsState { ai_key: Some("sk-…abcd".into()), ..s }, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text == "Chosen, but not ready: pick a model."));
        // Claude Code brings its own sign-in.
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::ClaudeCode, ai_model: "sonnet".into(), ..OptionsState::default() };
        assert_eq!(tag(&options_panel(&m(), &s, (0.0, 0.0))).map(|t| t.0), Some("in use".to_owned()));
    }

    #[test]
    fn ai_details_are_right_of_the_providers_and_inside_the_panel() {
        let states = [
            ai_state(),
            OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenAi, ai_account: Some("someone.with.a.long.name@example.org".into()), ..OptionsState::default() },
            OptionsState { page: OptionsPage::Ai, ai_provider: Provider::OpenRouter, ..OptionsState::default() },
            OptionsState { page: OptionsPage::Ai, ai_provider: Provider::Custom, ..OptionsState::default() },
            OptionsState { page: OptionsPage::Ai, ai_provider: Provider::Xai, ai_signing_in: true, ai_sign_in_code: Some("ABCD-1234".into()), ..OptionsState::default() },
        ];
        for s in states {
            let p = options_panel(&m(), &s, (0.0, 0.0));
            let list_right = provider_rows(&p).iter().map(|b| b.rect.x + b.rect.w).fold(0.0, f32::max);
            for b in p.buttons.iter().filter(|b| matches!(b.style, ButtonStyle::Normal | ButtonStyle::Item)) {
                assert!(b.rect.x > list_right, "{:?} right of the providers", b.action);
                assert!(b.rect.x + b.rect.w <= p.rect.x + p.rect.w, "{:?} inside the panel", b.action);
            }
            let tab_bottom = p.buttons.iter().filter(|b| b.style == ButtonStyle::Tab).map(|b| b.rect.y + b.rect.h).fold(0.0, f32::max);
            for l in p.lines.iter().filter(|l| l.y > tab_bottom && l.x > list_right) {
                assert!(l.x + l.text.chars().count() as f32 * m().cw <= p.rect.x + p.rect.w, "{} inside", l.text);
            }
        }
    }

    #[test]
    fn ai_page_custom_shows_its_address() {
        let s = OptionsState { page: OptionsPage::Ai, ai_provider: Provider::Custom, ai_base_url: "http://localhost:11434/v1".into(), ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        assert!(p.lines.iter().any(|l| l.text.contains("http://localhost:11434/v1")));
    }

    #[test]
    fn a_long_ai_status_wraps_inside_the_panel() {
        let status = "OpenAI didn't allow this sign-in. Using a ChatGPT plan in other apps needs Plus or Pro (OpenAI's page may have said a required permission is unavailable for your plan).";
        let s = OptionsState { ai_status: status.into(), ..ai_state() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        let lines: Vec<&TextLine> = p.lines.iter().filter(|l| status.contains(l.text.trim()) && l.text.len() > 10).collect();
        assert!(lines.len() >= 2, "wrapped onto rows of its own");
        let joined: Vec<&str> = lines.iter().map(|l| l.text.trim()).collect();
        assert_eq!(joined.join(" "), status);
        for l in &lines {
            assert!(l.x + l.text.chars().count() as f32 * m().cw <= p.rect.x + p.rect.w, "{} inside", l.text);
        }
    }

    #[test]
    fn ai_page_stays_inside_a_small_window() {
        let small = Metrics { width: 500.0, height: 260.0, ..m() };
        let p = options_panel(&small, &ai_state(), (0.0, 0.0));
        for b in &p.buttons {
            assert!(b.rect.y + b.rect.h <= p.rect.y + p.rect.h + 0.5, "{:?} below the panel", b.action);
        }
    }

    #[test]
    fn changed_settings_get_a_reset_button_on_their_row() {
        let overlaps = |a: Rect, b: Rect| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
        let smoothing = if cfg!(windows) { vec![Setting::Antialiasing] } else { vec![] };
        let pages = [
            (OptionsPage::General, vec![Setting::Theme, Setting::CodeHighlight, Setting::LineNumbers, Setting::TabPosition, Setting::Gpu]),
            (OptionsPage::Font, [vec![Setting::FontSize, Setting::LineHeight, Setting::BoldIsBright], smoothing, vec![Setting::FontFamily]].concat()),
            (OptionsPage::Logging, vec![Setting::LogFolder, Setting::LogNewTabs, Setting::LogTimestamps]),
        ];
        for (page, settings) in pages {
            // Nothing changed: no ↺ at all.
            let p = options_panel(&m(), &OptionsState { page, ..OptionsState::default() }, (0.0, 0.0));
            assert!(!p.buttons.iter().any(|b| matches!(b.action, Action::ResetSetting(_))), "{page:?}");
            // Everything changed: one ↺ per setting on the page, inside the
            // panel and clear of the other buttons.
            let s = OptionsState { page, log_folder: "~/a/rather/long/folder/for/the/logs".into(), changed: Setting::ALL.to_vec(), ..OptionsState::default() };
            let p = options_panel(&m(), &s, (0.0, 0.0));
            let resets: Vec<&Button> = p.buttons.iter().filter(|b| matches!(b.action, Action::ResetSetting(_))).collect();
            let shown: Vec<Action> = resets.iter().map(|b| b.action).collect();
            assert_eq!(shown, settings.iter().map(|s| Action::ResetSetting(*s)).collect::<Vec<_>>(), "{page:?}");
            for r in &resets {
                assert_eq!(r.style, ButtonStyle::Icon);
                assert!(r.rect.x + r.rect.w <= p.rect.x + p.rect.w, "{:?} inside the panel", r.action);
                for b in p.buttons.iter().filter(|b| b.action != r.action) {
                    assert!(!overlaps(r.rect, b.rect), "{:?} clear of {:?}", r.action, b.action);
                }
                for l in p.lines.iter().filter(|l| (l.y - r.rect.y).abs() < m().ch) {
                    let text = Rect { x: l.x, y: r.rect.y, w: l.text.chars().count() as f32 * m().cw, h: r.rect.h };
                    assert!(!overlaps(r.rect, text), "{:?} clear of {:?}", r.action, l.text);
                }
            }
        }
        // Only the changed setting gets one.
        let p = options_panel(&m(), &OptionsState { changed: vec![Setting::LineNumbers], ..OptionsState::default() }, (0.0, 0.0));
        let resets: Vec<Action> = p.buttons.iter().map(|b| b.action).filter(|a| matches!(a, Action::ResetSetting(_))).collect();
        assert_eq!(resets, [Action::ResetSetting(Setting::LineNumbers)]);
    }

    #[test]
    fn options_panel_has_a_general_page_and_a_shortcuts_page() {
        let mut s = OptionsState { page: OptionsPage::General, theme: ThemeMode::Dark, font_size: 11.0, font_family: "X".into(), code_highlight: true, gpu: GpuBackend::Auto, gpu_pending: false, keys: Keymap::default(), capturing: None, ..OptionsState::default() };
        let p = options_panel(&m(), &s, (0.0, 0.0));
        let dark = p.buttons.iter().find(|b| b.action == Action::Theme(ThemeMode::Dark)).unwrap();
        assert!(dark.active);
        assert_eq!(p.hit(dark.rect.x + 1.0, dark.rect.y + 1.0), Some(Action::Theme(ThemeMode::Dark)));
        let tab = p.buttons.iter().find(|b| b.action == Action::OptionsPage(OptionsPage::Shortcuts)).unwrap();
        assert!(!tab.active);
        assert!(!p.lines.iter().any(|l| l.text == "New tab"), "shortcuts are on their own page");

        // Graphics: every API of this platform, the chosen one lit; a
        // change waiting for a restart says so.
        let gpus: Vec<_> = p.buttons.iter().filter(|b| matches!(b.action, Action::Gpu(_))).collect();
        assert_eq!(gpus.len(), GpuBackend::choices().len());
        assert!(gpus.iter().any(|b| b.active && b.action == Action::Gpu(GpuBackend::Auto)));
        assert!(!p.lines.iter().any(|l| l.text.contains("restarts")));
        let pending = options_panel(&m(), &OptionsState { gpu: GpuBackend::Software, gpu_pending: true, ..s.clone() }, (0.0, 0.0));
        assert!(pending.lines.iter().any(|l| l.text.contains("restarts")));

        s.page = OptionsPage::Shortcuts;
        // In a small window the list is cut, and says so inside the panel.
        let small = Metrics { width: 600.0, height: 300.0, ..m() };
        let cut = options_panel(&small, &s, (0.0, 0.0));
        let more = cut.lines.iter().find(|l| l.text.starts_with("… more")).expect("cut list says so");
        assert!(more.y + small.ch <= cut.rect.y + cut.rect.h, "the note is inside the panel");
        let q = options_panel(&m(), &s, (0.0, 0.0));
        assert!(q.lines.iter().any(|l| l.text == "New tab"));
        assert!(!q.buttons.iter().any(|b| matches!(b.action, Action::Theme(_))));
        assert_eq!(p.rect, q.rect, "every page has the same size");
    }
}
