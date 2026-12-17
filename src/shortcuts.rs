//! Keyboard shortcuts: the commands that can be bound to keys, their
//! default keys, the user's changes from the `[keys]` table of the
//! settings file, and matching key presses against them. The Options panel
//! lists and edits them; menus show them as hints.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::platform::event::KeyEvent;
use crate::platform::keyboard::{Key, ModifiersState, NamedKey};

use crate::chrome::Action;

/// Something a key can be bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Command {
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    SplitPane,
    ClosePane,
    FocusPaneLeft,
    FocusPaneRight,
    Find,
    Copy,
    Paste,
    Options,
    CycleTheme,
    FontBigger,
    FontSmaller,
    FontReset,
    ScrollPageUp,
    ScrollPageDown,
    ScrollTop,
    ScrollBottom,
    ToggleBookmark,
    PreviousBookmark,
    NextBookmark,
    AiFix,
    AiChat,
    Fullscreen,
}

impl Command {
    /// Every command, in the order the Options panel lists them.
    pub const ALL: [Command; 26] = [
        Command::NewTab,
        Command::CloseTab,
        Command::NextTab,
        Command::PreviousTab,
        Command::SplitPane,
        Command::ClosePane,
        Command::FocusPaneLeft,
        Command::FocusPaneRight,
        Command::Find,
        Command::Copy,
        Command::Paste,
        Command::Options,
        Command::CycleTheme,
        Command::FontBigger,
        Command::FontSmaller,
        Command::FontReset,
        Command::ScrollPageUp,
        Command::ScrollPageDown,
        Command::ScrollTop,
        Command::ScrollBottom,
        Command::ToggleBookmark,
        Command::PreviousBookmark,
        Command::NextBookmark,
        Command::AiFix,
        Command::AiChat,
        Command::Fullscreen,
    ];

    /// The name in the settings file's `[keys]` table.
    pub fn name(self) -> &'static str {
        match self {
            Command::NewTab => "new_tab",
            Command::CloseTab => "close_tab",
            Command::NextTab => "next_tab",
            Command::PreviousTab => "previous_tab",
            Command::SplitPane => "split_pane",
            Command::ClosePane => "close_pane",
            Command::FocusPaneLeft => "focus_pane_left",
            Command::FocusPaneRight => "focus_pane_right",
            Command::Find => "find",
            Command::Copy => "copy",
            Command::Paste => "paste",
            Command::Options => "options",
            Command::CycleTheme => "cycle_theme",
            Command::FontBigger => "font_bigger",
            Command::FontSmaller => "font_smaller",
            Command::FontReset => "font_reset",
            Command::ScrollPageUp => "scroll_page_up",
            Command::ScrollPageDown => "scroll_page_down",
            Command::ScrollTop => "scroll_top",
            Command::ScrollBottom => "scroll_bottom",
            Command::ToggleBookmark => "toggle_bookmark",
            Command::PreviousBookmark => "previous_bookmark",
            Command::NextBookmark => "next_bookmark",
            Command::AiFix => "ai_fix",
            Command::AiChat => "ai_chat",
            Command::Fullscreen => "fullscreen",
        }
    }

    /// What it does, for the Options panel.
    pub fn label(self) -> &'static str {
        match self {
            Command::NewTab => "New tab",
            Command::CloseTab => "Close tab",
            Command::NextTab => "Next tab",
            Command::PreviousTab => "Previous tab",
            Command::SplitPane => "Split pane",
            Command::ClosePane => "Close pane",
            Command::FocusPaneLeft => "Focus pane on the left",
            Command::FocusPaneRight => "Focus pane on the right",
            Command::Find => "Find",
            Command::Copy => "Copy",
            Command::Paste => "Paste",
            Command::Options => "Options",
            Command::CycleTheme => "Cycle theme",
            Command::FontBigger => "Font larger",
            Command::FontSmaller => "Font smaller",
            Command::FontReset => "Font size reset",
            Command::ScrollPageUp => "Scroll a page up",
            Command::ScrollPageDown => "Scroll a page down",
            Command::ScrollTop => "Scroll to top",
            Command::ScrollBottom => "Scroll to bottom",
            Command::ToggleBookmark => "Add / remove bookmark",
            Command::PreviousBookmark => "Previous bookmark",
            Command::NextBookmark => "Next bookmark",
            Command::AiFix => "Fix last command with AI",
            Command::AiChat => "Chat with AI",
            Command::Fullscreen => "Full screen",
        }
    }

    fn from_name(name: &str) -> Option<Command> {
        Command::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The keys it has unless the settings file says otherwise.
    fn defaults(self) -> &'static [&'static str] {
        let mac = cfg!(target_os = "macos");
        match self {
            Command::NewTab if mac => &["Cmd+T"],
            Command::NewTab => &["Ctrl+Shift+T"],
            Command::CloseTab if mac => &["Cmd+W"],
            Command::CloseTab => &["Ctrl+Shift+W"],
            Command::NextTab if mac => &["Cmd+Shift+]", "Ctrl+Tab"],
            Command::NextTab => &["Ctrl+Tab", "Ctrl+PageDown"],
            Command::PreviousTab if mac => &["Cmd+Shift+[", "Ctrl+Shift+Tab"],
            Command::PreviousTab => &["Ctrl+Shift+Tab", "Ctrl+PageUp"],
            Command::SplitPane if mac => &["Cmd+D"],
            Command::SplitPane => &["Ctrl+Shift+E"],
            Command::ClosePane if mac => &["Cmd+Shift+W"],
            Command::ClosePane => &["Ctrl+Shift+Q"],
            Command::FocusPaneLeft if mac => &["Cmd+Alt+Left"],
            Command::FocusPaneLeft => &["Ctrl+Shift+Left"],
            Command::FocusPaneRight if mac => &["Cmd+Alt+Right"],
            Command::FocusPaneRight => &["Ctrl+Shift+Right"],
            Command::Find if mac => &["Cmd+F"],
            Command::Find => &["Ctrl+Shift+F"],
            Command::Copy if mac => &["Cmd+C"],
            Command::Copy => &["Ctrl+Shift+C"],
            Command::Paste if mac => &["Cmd+V"],
            Command::Paste => &["Ctrl+Shift+V"],
            Command::Options if mac => &["Cmd+,"],
            Command::Options => &["Ctrl+Shift+,"],
            Command::CycleTheme if mac => &["Cmd+Shift+L"],
            Command::CycleTheme => &["Ctrl+Shift+L"],
            Command::FontBigger if mac => &["Cmd+=", "Cmd+Shift+="],
            Command::FontBigger => &["Ctrl+=", "Ctrl+Shift+=", "Ctrl++"],
            Command::FontSmaller if mac => &["Cmd+-"],
            Command::FontSmaller => &["Ctrl+-"],
            // Not Ctrl+0: that is tab 10. Not Ctrl+Shift+0 either: Windows can
            // take it for switching keyboard layouts.
            Command::FontReset if mac => &["Cmd+Shift+0"],
            Command::FontReset => &["Ctrl+Shift+Backspace"],
            Command::ScrollPageUp => &["Shift+PageUp"],
            Command::ScrollPageDown => &["Shift+PageDown"],
            Command::ScrollTop => &["Shift+Home"],
            Command::ScrollBottom => &["Shift+End"],
            Command::ToggleBookmark if mac => &["Cmd+B"],
            Command::ToggleBookmark => &["Ctrl+Shift+B"],
            Command::PreviousBookmark if mac => &["Cmd+Up"],
            Command::PreviousBookmark => &["Ctrl+Shift+Up"],
            Command::NextBookmark if mac => &["Cmd+Down"],
            Command::NextBookmark => &["Ctrl+Shift+Down"],
            Command::AiFix if mac => &["Cmd+Shift+X"],
            Command::AiFix => &["Ctrl+Shift+X"],
            Command::AiChat if mac => &["Cmd+Shift+I"],
            Command::AiChat => &["Ctrl+Shift+I"],
            // macOS's own full-screen key, and F11 as elsewhere.
            Command::Fullscreen if mac => &["Ctrl+Cmd+F", "F11"],
            Command::Fullscreen => &["F11"],
        }
    }

    /// The menu action with the same effect, for menu hints.
    fn action(self) -> Option<Action> {
        Some(match self {
            Command::NewTab => Action::NewTab,
            Command::CloseTab => Action::CloseTab,
            Command::NextTab => Action::NextTab,
            Command::PreviousTab => Action::PreviousTab,
            Command::SplitPane => Action::SplitPane,
            Command::ClosePane => Action::ClosePane,
            Command::FocusPaneLeft => Action::FocusPane(false),
            Command::FocusPaneRight => Action::FocusPane(true),
            Command::Find => Action::Find,
            Command::Copy => Action::Copy,
            Command::Paste => Action::Paste,
            Command::Options => Action::Options,
            Command::Fullscreen => Action::Fullscreen,
            Command::PreviousBookmark => Action::PreviousBookmark,
            Command::NextBookmark => Action::NextBookmark,
            _ => return None,
        })
    }

    /// This command does what the menu action does. The menu's bookmark
    /// item carries its line, so it can't be compared with `action`.
    fn runs(self, action: Action) -> bool {
        match (self, action) {
            (Command::ToggleBookmark, Action::ToggleBookmark(_))
            | (Command::AiFix, Action::AiFix(_))
            | (Command::AiChat, Action::AiChat | Action::AiChatAt(_)) => true,
            _ => self.action() == Some(action),
        }
    }
}

/// A key with modifiers, e.g. Ctrl+Shift+T.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Cmd on macOS, the Windows key elsewhere.
    pub logo: bool,
    /// Lowercase character ("t", ",") or key name ("Tab", "PageDown", "F3").
    pub key: String,
}

/// Named keys that can be part of a shortcut, as written in settings.
const NAMED: [(NamedKey, &str); 26] = [
    (NamedKey::Tab, "Tab"),
    (NamedKey::Enter, "Enter"),
    (NamedKey::Space, "Space"),
    (NamedKey::Backspace, "Backspace"),
    (NamedKey::Delete, "Delete"),
    (NamedKey::Insert, "Insert"),
    (NamedKey::Home, "Home"),
    (NamedKey::End, "End"),
    (NamedKey::PageUp, "PageUp"),
    (NamedKey::PageDown, "PageDown"),
    (NamedKey::ArrowUp, "Up"),
    (NamedKey::ArrowDown, "Down"),
    (NamedKey::ArrowLeft, "Left"),
    (NamedKey::ArrowRight, "Right"),
    (NamedKey::F1, "F1"),
    (NamedKey::F2, "F2"),
    (NamedKey::F3, "F3"),
    (NamedKey::F4, "F4"),
    (NamedKey::F5, "F5"),
    (NamedKey::F6, "F6"),
    (NamedKey::F7, "F7"),
    (NamedKey::F8, "F8"),
    (NamedKey::F9, "F9"),
    (NamedKey::F10, "F10"),
    (NamedKey::F11, "F11"),
    (NamedKey::F12, "F12"),
];

impl Combo {
    /// The combo a key press makes, or None for modifier keys alone and
    /// keys that can't be bound. `key` is the key without modifiers applied
    /// (Shift+, is ",", not "<").
    pub fn from_key(key: &Key, mods: ModifiersState) -> Option<Combo> {
        let key = match key {
            Key::Character(c) => c.to_lowercase(),
            Key::Named(n) => NAMED.iter().find(|(k, _)| k == n)?.1.to_owned(),
        };
        Some(Combo { ctrl: mods.control_key(), shift: mods.shift_key(), alt: mods.alt_key(), logo: mods.super_key(), key })
    }

    /// The combo of a key event.
    pub fn from_event(event: &KeyEvent, mods: ModifiersState) -> Option<Combo> {
        Combo::from_key(&event.key_without_modifiers(), mods)
    }

    /// Parses "Ctrl+Shift+T", "Cmd+,", "Ctrl++" (any case).
    pub fn parse(text: &str) -> Option<Combo> {
        let text = text.trim();
        let (mods, key) = if let Some(m) = text.strip_suffix("++") {
            (m, "+")
        } else if text == "+" {
            ("", "+")
        } else {
            match text.rsplit_once('+') {
                Some((m, k)) => (m, k),
                None => ("", text),
            }
        };
        let mut c = Combo { ctrl: false, shift: false, alt: false, logo: false, key: String::new() };
        for m in mods.split('+').map(str::trim).filter(|m| !m.is_empty()) {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "shift" => c.shift = true,
                "alt" | "option" | "opt" => c.alt = true,
                "cmd" | "command" | "super" | "win" | "meta" | "logo" => c.logo = true,
                _ => return None,
            }
        }
        let key = key.trim();
        c.key = match NAMED.iter().find(|(_, name)| name.eq_ignore_ascii_case(key)) {
            Some((_, name)) => (*name).to_owned(),
            None if key.eq_ignore_ascii_case("pgup") => "PageUp".to_owned(),
            None if key.eq_ignore_ascii_case("pgdn") => "PageDown".to_owned(),
            None if key.chars().count() == 1 => key.to_lowercase(),
            None => return None,
        };
        Some(c)
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let logo = if cfg!(target_os = "macos") { "Cmd" } else { "Win" };
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.logo, logo), (self.shift, "Shift")] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        match self.key.as_str() {
            "PageUp" => write!(f, "PgUp"),
            "PageDown" => write!(f, "PgDn"),
            k if k.chars().count() == 1 => write!(f, "{}", k.to_uppercase()),
            k => write!(f, "{k}"),
        }
    }
}

/// Writes combos as the settings file has them: "Ctrl+Tab, Ctrl+PageDown".
fn settings_text(combos: &[Combo]) -> String {
    combos
        .iter()
        .map(|c| {
            let shown = c.to_string();
            // The file uses full key names; the panel abbreviates.
            shown.replace("PgUp", "PageUp").replace("PgDn", "PageDown")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The shortcuts in effect: defaults with the settings file's changes.
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: Vec<(Command, Vec<Combo>)>,
    lookup: HashMap<Combo, Command>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap::new(&BTreeMap::new())
    }
}

impl Keymap {
    /// From the `[keys]` table: command name -> comma-separated combos
    /// ("" turns a command off). Unknown names and keys are logged and
    /// ignored.
    pub fn new(overrides: &BTreeMap<String, String>) -> Self {
        for name in overrides.keys() {
            if Command::from_name(name).is_none() {
                log::warn!("[keys]: unknown command {name:?}");
            }
        }
        let bindings: Vec<(Command, Vec<Combo>)> = Command::ALL
            .into_iter()
            .map(|cmd| {
                let combos = match overrides.get(cmd.name()) {
                    Some(text) => text
                        .split(',')
                        .map(str::trim)
                        .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("none"))
                        .filter_map(|t| {
                            let c = Combo::parse(t);
                            if c.is_none() {
                                log::warn!("[keys] {}: can't read {t:?}", cmd.name());
                            }
                            c
                        })
                        .collect(),
                    None => cmd.defaults().iter().filter_map(|t| Combo::parse(t)).collect(),
                };
                (cmd, combos)
            })
            .collect();
        let mut lookup = HashMap::new();
        for (cmd, combos) in &bindings {
            for c in combos {
                lookup.entry(c.clone()).or_insert(*cmd);
            }
        }
        Keymap { bindings, lookup }
    }

    /// The command a key press runs, if any.
    pub fn command(&self, combo: &Combo) -> Option<Command> {
        self.lookup.get(combo).copied()
    }

    pub fn combos(&self, cmd: Command) -> &[Combo] {
        self.bindings.iter().find(|(c, _)| *c == cmd).map(|(_, v)| v.as_slice()).unwrap_or(&[])
    }

    /// "Ctrl+Tab, Ctrl+PgDn", or "—" for none.
    pub fn keys_text(&self, cmd: Command) -> String {
        let combos = self.combos(cmd);
        if combos.is_empty() {
            "—".to_owned()
        } else {
            combos.iter().map(Combo::to_string).collect::<Vec<_>>().join(", ")
        }
    }

    /// The first key of a menu action's command, as a menu hint.
    pub fn hint(&self, action: Action) -> String {
        Command::ALL
            .into_iter()
            .find(|c| c.runs(action))
            .and_then(|c| self.combos(c).first())
            .map(Combo::to_string)
            .unwrap_or_default()
    }

    /// The index of the tab a key press goes to. A key the user bound to
    /// a command stays with that command.
    pub fn tab_number(&self, combo: &Combo) -> Option<usize> {
        (0..10).find(|&i| tab_combo(i).as_ref() == Some(combo)).filter(|_| self.command(combo).is_none())
    }

    /// The key that goes to tab `index`, as a menu hint; empty if it has none.
    pub fn tab_hint(&self, index: usize) -> String {
        tab_combo(index).filter(|c| self.tab_number(c).is_some()).map(|c| c.to_string()).unwrap_or_default()
    }

    /// The `[keys]` table after binding `cmd` to just `combo` (or to
    /// nothing): other commands lose that combo, and entries equal to the
    /// defaults are dropped.
    pub fn rebind(&self, cmd: Command, combo: Option<Combo>) -> BTreeMap<String, String> {
        self.table_with(cmd, combo.into_iter().collect())
    }

    /// The `[keys]` table after putting `cmd` back to its default keys;
    /// other commands lose those keys.
    pub fn reset(&self, cmd: Command) -> BTreeMap<String, String> {
        self.table_with(cmd, default_combos(cmd))
    }

    /// `cmd` has its default keys.
    pub fn is_default(&self, cmd: Command) -> bool {
        self.combos(cmd) == default_combos(cmd).as_slice()
    }

    /// The `[keys]` table with `cmd` bound to `keys`, taken from any other
    /// command that had them. Entries equal to the defaults are dropped.
    fn table_with(&self, cmd: Command, keys: Vec<Combo>) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (c, combos) in &self.bindings {
            let new: Vec<Combo> = if *c == cmd {
                keys.clone()
            } else {
                combos.iter().filter(|k| !keys.contains(k)).cloned().collect()
            };
            if new != default_combos(*c) {
                out.insert(c.name().to_owned(), settings_text(&new));
            }
        }
        out
    }
}

/// The fixed key of tab `index`: Ctrl+1 to Ctrl+9, then Ctrl+0 for the
/// tenth (Cmd on macOS). Later tabs have none.
fn tab_combo(index: usize) -> Option<Combo> {
    let digit = match index {
        0..=8 => index + 1,
        9 => 0,
        _ => return None,
    };
    let mac = cfg!(target_os = "macos");
    Some(Combo { ctrl: !mac, shift: false, alt: false, logo: mac, key: digit.to_string() })
}

fn default_combos(cmd: Command) -> Vec<Combo> {
    cmd.defaults().iter().filter_map(|t| Combo::parse(t)).collect()
}

/// Keys that can't be changed, for the Options panel: they only mean
/// something in one place (search) or are mouse actions.
pub fn fixed() -> Vec<(&'static str, &'static str)> {
    let tab_keys = if cfg!(target_os = "macos") { "Cmd+1…9, Cmd+0" } else { "Ctrl+1…9, Ctrl+0" };
    vec![
        (tab_keys, "Go to tab 1…9, tab 10"),
        ("Enter / Shift+Enter", "Previous / next match"),
        ("F3 / Shift+F3", "Previous / next match"),
        ("Ctrl+R (in search)", "Toggle regex search"),
        ("Tab (in search)", "Next search box"),
        ("Esc", "Close search, menu or panel"),
        ("Right click", "Copy / paste / bookmark menu"),
        ("Middle click", "Paste selection (or clipboard); close tab on tab bar"),
        ("Shift+drag", "Select inside mouse apps (vim, htop)"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(s: &str) -> Combo {
        Combo::parse(s).unwrap_or_else(|| panic!("parses {s}"))
    }

    #[test]
    fn combos_parse_and_print() {
        let c = combo("ctrl+shift+t");
        assert!(c.ctrl && c.shift && !c.alt && !c.logo && c.key == "t");
        assert_eq!(c.to_string(), "Ctrl+Shift+T");
        assert_eq!(combo("Ctrl++").key, "+");
        assert_eq!(combo("Ctrl+,").key, ",");
        assert_eq!(combo("Shift+PgDn"), combo("Shift+PageDown"));
        assert_eq!(combo("Shift+PageDown").to_string(), "Shift+PgDn");
        assert_eq!(combo("cmd+f3"), Combo { ctrl: false, shift: false, alt: false, logo: true, key: "F3".into() });
        assert!(Combo::parse("Ctrl+Hyper+T").is_none());
        assert!(Combo::parse("Ctrl+NoSuchKey").is_none());
    }

    #[test]
    fn key_presses_match_with_shift_ignored_in_the_key() {
        let k = Keymap::default();
        let shift_ctrl = ModifiersState::CONTROL | ModifiersState::SHIFT;
        let ctrl = if cfg!(target_os = "macos") { ModifiersState::SUPER } else { ModifiersState::CONTROL };
        if !cfg!(target_os = "macos") {
            // Ctrl+Shift+T arrives as "t" from key_without_modifiers.
            let c = Combo::from_key(&Key::Character("t".into()), shift_ctrl).unwrap();
            assert_eq!(k.command(&c), Some(Command::NewTab));
        }
        let c = Combo::from_key(&Key::Character("-".into()), ctrl).unwrap();
        assert_eq!(k.command(&c), Some(Command::FontSmaller));
        assert!(Combo::from_key(&Key::Named(NamedKey::Shift), ModifiersState::SHIFT).is_none(), "modifiers alone");
    }

    /// The modifier of the tab keys on this platform.
    fn tab_mod() -> &'static str {
        if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" }
    }

    #[test]
    fn number_keys_go_to_tabs_one_to_ten() {
        let k = Keymap::default();
        let m = tab_mod();
        for (key, index) in [("1", 0), ("2", 1), ("9", 8), ("0", 9)] {
            assert_eq!(k.command(&combo(&format!("{m}+{key}"))), None, "{key} isn't a command");
            assert_eq!(k.tab_number(&combo(&format!("{m}+{key}"))), Some(index), "{key}");
        }
        assert_eq!(k.tab_number(&combo(&format!("{m}+Shift+1"))), None, "exact modifiers only");
        assert_eq!(k.tab_number(&combo(&format!("{m}+a"))), None);
        assert_eq!(k.tab_number(&combo("1")), None, "plain digits are typing");
    }

    #[test]
    fn tab_hints_name_the_key_of_the_first_ten_tabs() {
        let k = Keymap::default();
        let m = tab_mod();
        assert_eq!(k.tab_hint(0), format!("{m}+1"));
        assert_eq!(k.tab_hint(8), format!("{m}+9"));
        assert_eq!(k.tab_hint(9), format!("{m}+0"));
        assert_eq!(k.tab_hint(10), "", "no key past the tenth tab");
    }

    #[test]
    fn a_number_key_bound_to_a_command_stays_with_it() {
        let m = tab_mod();
        let mut o = BTreeMap::new();
        o.insert("font_reset".to_owned(), format!("{m}+3"));
        let k = Keymap::new(&o);
        assert_eq!(k.command(&combo(&format!("{m}+3"))), Some(Command::FontReset));
        assert_eq!(k.tab_number(&combo(&format!("{m}+3"))), None);
        assert_eq!(k.tab_hint(2), "", "the menu doesn't promise a key that does something else");
        assert_eq!(k.tab_number(&combo(&format!("{m}+4"))), Some(3), "the others still work");
    }

    #[test]
    fn next_and_previous_tab_have_menu_hints() {
        let k = Keymap::default();
        assert_eq!(k.hint(Action::NextTab), k.combos(Command::NextTab)[0].to_string());
        assert_eq!(k.hint(Action::PreviousTab), k.combos(Command::PreviousTab)[0].to_string());
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn pane_commands_have_their_default_keys() {
        let k = Keymap::default();
        assert_eq!(k.hint(Action::SplitPane), "Ctrl+Shift+E");
        assert_eq!(k.hint(Action::ClosePane), "Ctrl+Shift+Q");
        assert_eq!(k.combos(Command::FocusPaneLeft)[0].to_string(), "Ctrl+Shift+Left");
        assert_eq!(k.combos(Command::FocusPaneRight)[0].to_string(), "Ctrl+Shift+Right");
    }

    #[test]
    fn pane_commands_have_settings_names() {
        assert_eq!(Command::from_name("split_pane"), Some(Command::SplitPane));
        assert_eq!(Command::from_name("close_pane"), Some(Command::ClosePane));
        assert_eq!(Command::from_name("focus_pane_left"), Some(Command::FocusPaneLeft));
        assert_eq!(Command::from_name("focus_pane_right"), Some(Command::FocusPaneRight));
    }

    #[test]
    fn settings_change_and_turn_off_keys() {
        let mut o = BTreeMap::new();
        o.insert("new_tab".to_owned(), "Ctrl+T, Alt+N".to_owned());
        o.insert("find".to_owned(), "".to_owned());
        o.insert("no_such_thing".to_owned(), "Ctrl+X".to_owned());
        let k = Keymap::new(&o);
        assert_eq!(k.command(&combo("Ctrl+T")), Some(Command::NewTab));
        assert_eq!(k.command(&combo("Alt+N")), Some(Command::NewTab));
        assert!(k.combos(Command::Find).is_empty());
        assert_eq!(k.keys_text(Command::Find), "—");
        assert_eq!(k.hint(Action::NewTab), "Ctrl+T");
    }

    #[test]
    fn rebinding_moves_a_key_and_keeps_only_changes() {
        let k = Keymap::default();
        let next = k.combos(Command::NextTab)[0].clone();
        // Give Next tab's first key to New tab.
        let table = k.rebind(Command::NewTab, Some(next.clone()));
        assert_eq!(table.get("new_tab"), Some(&next.to_string()));
        assert!(!table["next_tab"].contains(&next.to_string()), "taken from Next tab");
        assert_eq!(table.len(), 2, "untouched commands stay at their defaults");
        let k2 = Keymap::new(&table);
        assert_eq!(k2.command(&next), Some(Command::NewTab));
        // Clearing.
        let cleared = k.rebind(Command::Find, None);
        assert_eq!(cleared.get("find").map(String::as_str), Some(""));
        // Next tab keeps its other keys.
        assert_eq!(k2.combos(Command::NextTab), &k.combos(Command::NextTab)[1..]);
    }

    #[test]
    fn resetting_one_command_leaves_the_others_changed() {
        let mut o = BTreeMap::new();
        o.insert("new_tab".to_owned(), "Alt+N".to_owned());
        o.insert("find".to_owned(), "Alt+F".to_owned());
        let k = Keymap::new(&o);
        assert!(!k.is_default(Command::NewTab) && k.is_default(Command::Copy));
        let table = k.reset(Command::NewTab);
        assert!(!table.contains_key("new_tab"), "back to its defaults");
        assert_eq!(table.get("find").map(String::as_str), Some("Alt+F"), "others keep their change");
        assert!(Keymap::new(&table).is_default(Command::NewTab));

        // A default key now used by another command is taken back from it.
        let new_tab = Keymap::default().combos(Command::NewTab)[0].clone();
        let mut o = BTreeMap::new();
        o.insert("new_tab".to_owned(), "Alt+N".to_owned());
        o.insert("find".to_owned(), new_tab.to_string());
        let table = Keymap::new(&o).reset(Command::NewTab);
        let k = Keymap::new(&table);
        assert_eq!(k.command(&new_tab), Some(Command::NewTab));
        assert!(k.combos(Command::Find).is_empty());
    }

    #[test]
    fn fix_with_ai_has_a_key_and_a_menu_hint() {
        let k = Keymap::default();
        assert_eq!(Command::AiFix.name(), "ai_fix");
        let key = if cfg!(target_os = "macos") { "Cmd+Shift+X" } else { "Ctrl+Shift+X" };
        assert_eq!(k.keys_text(Command::AiFix), key);
        assert_eq!(k.hint(Action::AiFix(Some(3))), key);
        assert_eq!(k.hint(Action::AiFix(None)), key);
    }

    #[test]
    fn chat_with_ai_has_a_key_and_a_menu_hint() {
        let k = Keymap::default();
        assert_eq!(Command::AiChat.name(), "ai_chat");
        assert_eq!(Command::AiChat.label(), "Chat with AI");
        let key = if cfg!(target_os = "macos") { "Cmd+Shift+I" } else { "Ctrl+Shift+I" };
        assert_eq!(k.keys_text(Command::AiChat), key);
        assert_eq!(k.hint(Action::AiChat), key);
        assert_eq!(k.hint(Action::AiChatAt(1)), key);
    }

    #[test]
    fn every_default_parses_and_no_two_commands_share_a_key() {
        let k = Keymap::default();
        let mut seen = HashMap::new();
        for cmd in Command::ALL {
            assert_eq!(k.combos(cmd).len(), cmd.defaults().len(), "{cmd:?} defaults parse");
            for c in k.combos(cmd) {
                assert!(seen.insert(c.clone(), cmd).is_none(), "{c} bound twice");
            }
        }
    }
}
