# Split Panes and Vertical Tabs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tabs listed down the left side as an option, and several shells side by side inside one tab (Konsole-style left/right splits).

**Architecture:** Each pane is an ordinary `Tab` (approach A of the spec); a tab-bar entry ("group") is a contiguous run of `Tab`s with the same `group` id, laid out left to right by relative weights. A pure layout module divides the window into tab bar/list, panes, dividers and chat. `Painter` gains a drawing area (origin + size) so `view.rs` draws a pane anywhere unchanged; mouse input is converted to pane-local coordinates before the existing hit tests.

**Tech Stack:** Rust 2024, winit 0.30, wgpu 30, alacritty_terminal (vendored).

**Spec:** `docs/superpowers/specs/2026-12-09-split-panes-and-vertical-tabs-design.md`

## Global Constraints

- `#![deny(unsafe_code)]`: no new `unsafe`.
- Every user command is a `chrome::Action` handled in `App::perform`; bindable ones are a `shortcuts::Command` with defaults, listed in Options → Shortcuts and shown as menu hints.
- New setting `tab_position = "top" | "left"`, default `"top"`, a `Setting` variant with `is_default`/`reset`, shown in Options → General, hot-reloaded.
- Vertical tab list: 200 logical px wide (`m.px(200.0)`), rows the height of `chrome::tab_bar_height`.
- Minimum pane width: 20 columns.
- Default keys: Split pane `Ctrl+Shift+E` (mac `Cmd+D`); Close pane `Ctrl+Shift+Q` (mac `Cmd+Shift+W`); Focus pane left/right `Ctrl+Shift+Left`/`Ctrl+Shift+Right` (mac `Cmd+Alt+Left`/`Cmd+Alt+Right`).
- A tab with one pane draws and behaves exactly as today.
- Build and checks (rustup toolchain, see memory): `export PATH="$HOME/.cargo/bin:$PATH"`; `cargo test`; `cargo clippy --all-targets -- -D warnings` may report 5 errors that already exist on `main` (`remote.rs:303`, `freetype.rs:220,296`, `glyphs.rs:412`, `ai/chat.rs:668`): no new ones. Windows type-check: `make windows-x86_64`.

## Review Focus

1. **Window resize with several panes:** every pane keeps its proportion, each shell gets its new size once, and no pane drops below 20 columns (tested in Task 2: `shrinking_keeps_the_proportions`).
2. **A pane's shell exits while its tab is in the background:** the pane closes, the tab stays, its neighbour takes the width and becomes the tab's focused pane (Task 6: `closing_a_pane_gives_its_weight_to_the_left_neighbour`, `closing_the_leftmost_gives_to_the_right`).
3. **Mouse reporting (vim, htop) in a right-hand pane:** reported cells are relative to that pane, not the window (Task 8: `pane_local_point_subtracts_the_pane_origin`).
4. **Many tabs in the left list:** rows past the window bottom are reachable by wheel, the selected row stays visible after Ctrl+Tab (Task 5: `list_scroll_keeps_the_selected_row_visible`).
5. **Tab numbering and `fastcnsl close-tab 2` with split tabs:** numbers count tab-bar entries, not panes (Task 6: `group_numbers_count_entries_not_panes`).

---

### Task 1: Painter drawing area

**Files:**
- Modify: `src/render/mod.rs` (`Painter` struct ~L211, `Painter::new`, every `push` in `rect`, `rounded`, `cross`, `arc`, `glyph`, `icon`; test module ~L781)

**Interfaces:**
- Produces: `Painter::set_area(&mut self, x: f32, y: f32, w: f32, h: f32)` — from now on every quad is offset by `(x, y)` (rounded to whole pixels) and `self.width/self.height` are `w/h`; `Painter::full_area(&mut self)` — back to origin `(0, 0)` and the window size.

- [ ] **Step 1: Write the failing test** in the `#[cfg(test)]` module at ~L781, with `testing::Canvas` (~L745):

```rust
#[test]
fn an_area_offsets_quads_and_sets_the_size() {
    let Some(mut t) = testing::Canvas::new() else { return };
    t.paint(800.0, 600.0, |p| {
        p.set_area(100.4, 30.0, 300.0, 200.0);
        assert_eq!((p.width, p.height), (300.0, 200.0));
        p.rect(Layer::UiShapes, 5.0, 6.0, 10.0, 10.0, [1.0; 4]);
        p.full_area();
        assert_eq!((p.width, p.height), (800.0, 600.0));
        p.rect(Layer::UiShapes, 5.0, 6.0, 10.0, 10.0, [1.0; 4]);
    });
    let q = t.layer(Layer::UiShapes);
    assert_eq!(q[0].pos, [105.0, 36.0]);
    assert_eq!(q[1].pos, [5.0, 6.0]);
}
```

- [ ] **Step 2: Run** `cargo test an_area_offsets` — expected FAIL: no method `set_area`.
- [ ] **Step 3: Implement** fields `origin: [f32; 2]`, `full: (f32, f32)` on `Painter`; one private `push(&mut self, layer, mut inst: Instance)` that adds `origin` to `inst.pos` and is used by all six primitives (glyph and icon positions stay whole pixels because the origin is rounded).
- [ ] **Step 4: Run** `cargo test` — all pass.
- [ ] **Step 5: Commit** `git commit -am "Painter: draw into an area of the window"`

### Task 2: Layout module

**Files:**
- Create: `src/layout.rs` (add `mod layout;` in `src/main.rs`)
- Modify: `src/config.rs` (add `TabPosition`)

**Interfaces:**
- Produces in `config.rs`: `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)] #[serde(rename_all = "lowercase")] pub enum TabPosition { #[default] Top, Left }`.
- Produces in `layout.rs` (uses `crate::ui::Rect`):

```rust
pub struct Input<'a> {
    pub width: f32, pub height: f32,
    pub bar: f32,          // chrome::tab_bar_height
    pub position: TabPosition,
    pub list: f32,         // left list width in px (m.px(200.0))
    pub chat: f32,         // chat panel width in px, 0 when closed
    pub weights: &'a [f32],// the group's panes, left to right
    pub gap: f32,          // px between panes; the divider is drawn in it
}
#[derive(Default)]
pub struct Layout {
    pub bar: Rect,           // top: the tab bar; left: the top strip
    pub list: Option<Rect>,  // left: the tab list
    pub chat: Option<Rect>,
    pub panes: Vec<Rect>,    // reused between calls
    pub dividers: Vec<Rect>, // dividers[k] lies between panes k and k+1
}
pub fn compute(i: &Input, out: &mut Layout);
/// Moves divider `k` so its centre is at window x, keeping both panes at least `min_w` px.
pub fn drag(weights: &mut [f32], k: usize, x: f32, l: &Layout, min_w: f32);
/// Whether pane `i` can be halved with both halves at least `min_w` px.
pub fn can_split(l: &Layout, i: usize, gap: f32, min_w: f32) -> bool;
```

Layout rules: top mode — `bar = (0,0,width,bar)`, panes area `(0, bar, width - chat, height - bar)`; left mode — `bar = (0,0,width,bar)` strip, `list = (0, bar, list, height - bar)`, panes area `(list, bar, width - list - chat, height - bar)`; chat `(width - chat, bar, chat, height - bar)`. Pane widths are `weight / sum * (area.w - gap * (n-1))`, rounded, the last pane takes the remainder; divider `k` is the gap rectangle after pane `k`, widened by `gap` on both sides for grabbing.

- [ ] **Step 1: Write failing tests** in `layout.rs`:
  - `one_pane_fills_the_area_below_the_bar`: top, 1000×600, bar 30, weights `[1.0]` → `panes == [Rect{x:0,y:30,w:1000,h:570}]`, no dividers.
  - `left_list_and_chat_take_their_strips`: left, list 200, chat 300, 1000×600 → `list == Some(Rect{x:0,y:30,w:200,h:570})`, `chat == Some(Rect{x:700,..})`, `panes[0] == Rect{x:200,y:30,w:500,h:570}`.
  - `weights_divide_the_width_and_gaps_sit_between`: top, width 1000, gap 6, weights `[1.0, 1.0]` → pane widths `497` and `497`, `panes[1].x == 503`, one divider centred at x 500.
  - `shrinking_keeps_the_proportions`: weights `[1.0, 3.0]`, width 1000 then 500 → pane width ratios 1:3 (±1 px).
  - `dragging_stops_at_the_minimum_width`: weights `[1.0,1.0]`, drag to x 5 with `min_w` 160 → `panes[0].w >= 160` after recompute; drag to x 995 → `panes[1].w >= 160`.
  - `split_needs_two_minimum_halves`: pane 300 px wide, gap 6, `min_w` 160 → false; 400 px → true.
- [ ] **Step 2: Run** `cargo test layout::` — FAIL (module empty).
- [ ] **Step 3: Implement** `compute`, `drag`, `can_split` (clear and refill the two `Vec`s, no new allocation once their capacity is enough).
- [ ] **Step 4: Run** `cargo test layout::` — PASS.
- [ ] **Step 5: Commit** `git commit -am "Layout of the tab bar, panes, dividers and chat"`

### Task 3: The tab_position setting

**Files:**
- Modify: `src/config.rs` (`Config` ~L104: field `pub tab_position: TabPosition` with doc comment `/// "top" (tabs along the top) or "left" (a list down the left side).`; `Default`; `Setting::TabPosition` in the enum, `ALL` (13), `is_default`, `reset`; the commented header written by `save`, if it lists options)
- Modify: `src/chrome.rs` (`Action::TabPosition(TabPosition)`; `OptionsState.tab_position`; General page row after "Line numbers"; `GENERAL_ROWS` +1; the page→settings table ~L2084 gets `Setting::TabPosition`)
- Modify: `src/app.rs` (`options_state` fills it; `perform`: `Action::TabPosition(p) => self.change_config(|c| c.tab_position = p)`; `apply_config`: a change calls `st.resize_grid(cfg)`)

- [ ] **Step 1: Write failing tests:**
  - config: `tab_position_setting` — default `Top`; `toml::from_str("tab_position = \"left\"")` gives `Left`; `Setting::TabPosition.is_default` false after setting `Left`, true after `reset`.
  - chrome: `general_page_offers_the_tab_position` — `options_panel` on General has buttons `Action::TabPosition(TabPosition::Top)` (active by default) and `Action::TabPosition(TabPosition::Left)`, labels "Top" and "Left", row label "Tabs".
- [ ] **Step 2: Run** `cargo test tab_position general_page_offers` — FAIL.
- [ ] **Step 3: Implement** as listed under Files.
- [ ] **Step 4: Run** `cargo test` — PASS.
- [ ] **Step 5: Commit** `git commit -am "Setting: tabs at the top or on the left"`

### Task 4: Draw and click through the layout (one pane per tab, no visible change)

The terminal is drawn into its pane rectangle and mouse handling works in pane-local coordinates, still with exactly one pane per tab and tabs on top. Behaviour must be identical to before.

**Files:**
- Modify: `src/app.rs`, `src/view.rs`

**Interfaces:**
- Consumes: `Painter::set_area/full_area` (Task 1); `layout::{Input, Layout, compute}` (Task 2); `cfg.tab_position` (Task 3).
- Produces (in `app.rs`, on `State`):
  - field `layout: layout::Layout`, recomputed by `fn relayout(&mut self, cfg: &Config)` on resize, tab switch, chat open/close/drag, setting change, before each frame and at the start of each mouse event.
  - `fn pane_rect(&self, i: usize) -> Option<ui::Rect>` — the rectangle of tab `i` if it is shown.
  - `fn local(&self, x: f32, y: f32) -> (f32, f32)` — window → active pane coordinates.
  - `fn grid_for(r: &Renderer, cfg: &Config, scale: f64, area: ui::Rect) -> WindowSize` replacing `grid_size` (rows from `area.h`, columns from `area.w` with `columns(...)` and `panel = 0`).
- Produces (in `view.rs`): `pub fn draw_terminal(p, term, v: &View)` (grid, flash, bookmarks, gutter, scrollbar, search bar) and `pub fn draw_chrome(p, v_palette_scale..., c: &ChromeView)` (chat, tab bar, panel, menu, notices); `View.top` is 0 and `View.width` is `None` inside a pane area.

- [ ] **Step 1: Write failing test** in `app.rs` tests: `grid_for_matches_the_old_window_grid` — for a renderer-free check, test the pure part: `columns(1000.0, 6.0, 0.0, 10.0, 8.0, 0.0)` equals the column count derived for `Rect{x:0,y:30,w:1000,h:570}`; move the arithmetic into `fn grid_dims(area: ui::Rect, pad, gutter, sb, cell: (f32, f32)) -> (u16, u16)` and assert `grid_dims(Rect{x:200.0,y:30.0,w:1000.0,h:570.0}, 6.0, 0.0, 10.0, (8.0, 17.0)) == (columns(1000.0, 6.0, 0.0, 10.0, 8.0, 0.0), ((570.0 - 12.0) / 17.0) as u16)` (x does not matter).
- [ ] **Step 2: Run** — FAIL (no `grid_dims`).
- [ ] **Step 3: Implement**:
  - `redraw`: `relayout`, then `p.set_area(pane)`, `view::draw_terminal`, `p.full_area()`, `view::draw_chrome`. `chat_layout` takes `self.layout.chat` as its area.
  - `resize_grid`: each tab's grid is `grid_for` of its pane rectangle, computed with its own group's weights and chat (until Task 6 every tab is a group of one).
  - Mouse: `mouse_cell` uses `self.local(self.mouse)` and `top = 0`; `on_mouse_move`, `on_mouse_button`, `on_wheel` pass local coordinates and the pane's `w`/`h` to `scroll_geometry`/`search_geometry`; `in_gutter` takes local x; `term_width` goes away; the "is it the tab bar" test becomes `self.tab_bar().contains(x, y)` (add `TabBar::contains`).
- [ ] **Step 4: Run** `cargo test` — PASS; then `cargo build` and a smoke run on WSLg: `RUST_LOG=fastcnsl=info target/debug/fastcnsl &`, `target/debug/fastcnsl new-tab`, `target/debug/fastcnsl quit` — no panic in the log. Capture a screenshot with the PowerShell capture scripts in the session scratchpad (`cap.tmpl.ps1`, `crop.ps1`) and compare with `main`: same picture.
- [ ] **Step 5: Commit** `git commit -am "Draw and click the terminal through the layout"`

### Task 5: Vertical tab list

**Files:**
- Modify: `src/chrome.rs` (`tab_bar`), `src/view.rs` (`draw_tab_bar`, `ChromeView`), `src/app.rs` (`tab_bar()`, wheel, `select_tab`)

**Interfaces:**
- Consumes: `TabPosition` (Task 3), `Layout.list` (Task 2).
- Produces: `chrome::tab_bar(m: &Metrics, count: usize, caption: &Caption, position: TabPosition, scroll: usize) -> TabBar`; `TabBar` gains `list: Option<Rect>` and `pub fn contains(&self, x: f32, y: f32) -> bool` (strip or list). In left mode: `tabs[i].rect` are rows `(0, bar + (i - scroll) * h, list_w, h)` (rows above `scroll` are off-list and not hit), `plus` is the row after the last tab, `menu` and caption buttons are in the strip at the right as today. `pub fn list_scroll(count: usize, rows_fit: usize, selected: usize, scroll: usize) -> usize` keeps `selected` visible. `ChromeView` gains `position: TabPosition` and `title: &str` (the window title, drawn in the strip after the macOS inset).
- `State` gains `tab_scroll: usize`; the wheel over the list changes it (clamped); `select_tab` calls `list_scroll`.

- [ ] **Step 1: Write failing tests** in `chrome.rs`:
  - `left_tabs_are_rows_under_the_strip`: `Metrics{width:1000,height:600,scale:1,cw:8,ch:17}`, 3 tabs, left, scroll 0 → `tabs[1].rect.y == bar + bar` (row height = bar height), `rect.w == 200.0`, `plus.y == bar + 3.0 * bar`, `list == Some(Rect{x:0,y:bar,w:200,h:600-bar})`.
  - `left_mode_keeps_menu_and_buttons_in_the_strip`: with `Caption{buttons:true,..}` → `menu.y == 0`, `close.unwrap().x + close.unwrap().w == 1000.0`.
  - `list_scroll_keeps_the_selected_row_visible`: `list_scroll(30, 10, 25, 0) == 16`; `list_scroll(30, 10, 3, 16) == 3`; `list_scroll(5, 10, 4, 2) == 0`.
  - `top_mode_is_unchanged`: `tab_bar(.., TabPosition::Top, 0)` equals today's slots for 3 tabs (copy the expected rects from the current function's output).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** the layout above and the drawing: strip background like today's bar, title text dim, rows with the existing title/dot/bell/×/autopilot drawing (factor today's per-tab body into `draw_tab(p, pal, m, slot, i, title, c)` used by both modes); the selected row is drawn with the terminal background and extends `r` px into the pane area on the right. The empty strip drags the window and double-click maximizes (reuse the `Hover::None` branch).
- [ ] **Step 4: Run** `cargo test`; smoke run with `tab_position = "left"` in the settings file (hot reload): open 3 tabs, screenshot shows the list; switch back to `"top"` and screenshot shows today's bar.
- [ ] **Step 5: Commit** `git commit -am "Tabs in a list down the left side"`

### Task 6: Groups of panes (model)

**Files:**
- Create: `src/groups.rs` (pure helpers over the tabs' group ids and weights; `mod groups;` in `main.rs`)
- Modify: `src/app.rs` (`Tab` gains `group: u64`, `weight: f32` (1.0), `focused_at: u64`; `State` gains `next_focus: u64`)

**Interfaces:**
- Produces in `groups.rs`:

```rust
/// Index ranges of `ids` that hold the same id, in order (groups are contiguous).
pub fn ranges(ids: impl Iterator<Item = u64>) -> Vec<std::ops::Range<usize>>;
/// The group index of tab `i` and its range.
pub fn of(ranges: &[std::ops::Range<usize>], i: usize) -> (usize, std::ops::Range<usize>);
/// Weights after closing pane `k` of a group: its weight goes to the left neighbour, or the right one if `k == 0`. Returns the new focus within the group.
pub fn close(weights: &mut Vec<f32>, k: usize) -> usize;
/// Halves pane `k`'s weight and inserts the new pane after it.
pub fn split(weights: &mut Vec<f32>, k: usize);
```

- `State` methods (app.rs): `fn groups(&self) -> Vec<Range<usize>>`; `fn group_of(&self, i: usize) -> (usize, Range<usize>)`; `fn group_focus(&self, g: usize) -> usize` (the tab in group `g` with the largest `focused_at`); `fn select_group(&mut self, g: usize)` (focuses `group_focus(g)`); `fn focus_pane(&mut self, i: usize)` (sets `active`, bumps `focused_at`, clears selection/reported button, updates title and `grid`); `fn close_group(&mut self, g: usize) -> bool` (closes all its panes; true when it was the last tab); `close_tab(i)` keeps closing one pane and moves the weight with `groups::close`.
- Tab-bar data per group: `titles` = focused pane's label; `logging/activity/autopilot` = any pane; labels "Tab N" with N = group index + 1 (`relabel`); `Hover::Tab(g)`, `Menu::tab(.., g, ..)`, `Action::CloseTabAt(g)`, `CopyTabText(g)`, `SaveTabText(g)`, `ToggleTabLog(g)`, `AiChatAt(g)` all carry the group index and act on `group_focus(g)`; `cycle_tab`, Ctrl+1…0 and `find_tab` (remote) work on groups; `CloseTab` → `close_group(current)`; `TermEvent::Exit` → `close_tab(i)` (one pane). Output in any pane of the shown group redraws (`on_term_event`: `active` becomes "same group as `self.active`"); `mark_activity` only for other groups.

- [ ] **Step 1: Write failing tests** in `groups.rs`:
  - `ranges_follow_runs_of_ids`: `[1,1,2,3,3,3]` → `[0..2, 2..3, 3..6]`.
  - `group_numbers_count_entries_not_panes`: `of(&ranges, 4) == (2, 3..6)`.
  - `closing_a_pane_gives_its_weight_to_the_left_neighbour`: `[1.0, 0.5, 0.5]`, close 2 → `[1.0, 1.0]`, returns 1.
  - `closing_the_leftmost_gives_to_the_right`: `[0.5, 0.5]`, close 0 → `[1.0]`, returns 0.
  - `splitting_halves_the_pane`: `[1.0, 2.0]`, split 1 → `[1.0, 1.0, 1.0]`.
- [ ] **Step 2: Run** `cargo test groups::` — FAIL.
- [ ] **Step 3: Implement** `groups.rs`, then the `State` changes above (new tabs get a fresh group id from `next_tab_id`).
- [ ] **Step 4: Run** `cargo test` — PASS; smoke run: tabs, Ctrl+Tab, Ctrl+2, close by ×, `fastcnsl close-tab 2` all as before.
- [ ] **Step 5: Commit** `git commit -am "Tabs as groups of panes"`

### Task 7: Split, close and focus commands

**Files:**
- Modify: `src/shortcuts.rs` (`Command::{SplitPane, ClosePane, FocusPaneLeft, FocusPaneRight}`, `ALL` 25, `name` `split_pane`/`close_pane`/`focus_pane_left`/`focus_pane_right`, `label` "Split pane"/"Close pane"/"Focus pane on the left"/"Focus pane on the right", defaults from Global Constraints, `action`)
- Modify: `src/chrome.rs` (`Action::{SplitPane, ClosePane, FocusPane(bool /*right*/)}`; `Menu::main` and `Menu::context` get "Split pane" and "Close pane" after "Close tab" / before the bookmark section)
- Modify: `src/session.rs` (`Session::spawn(cfg, size, proxy, cwd: Option<PathBuf>)`, default `dirs::home_dir()`; `pub fn cwd(&self) -> Option<PathBuf>`: Linux `std::fs::read_link(format!("/proc/{pid}/cwd"))` of the shell's pid kept from the pty at spawn; other platforms `None`)
- Modify: `src/app.rs` (`on_key` maps the commands; `perform` handles the actions)

**Interfaces:**
- Consumes: `groups::split`, `layout::can_split` (Tasks 2, 6); `focus_pane`, `close_tab` (Task 6).
- `State::split_pane(&mut self, cfg: &Config) -> Result<(), String>`: refuses with `self.show("Too narrow to split".into())` when `!can_split(.., 20 columns in px)`; spawns with the active pane's `session.cwd()`, inserts the new `Tab` at `active + 1` with the same `group`, applies `groups::split`, focuses it, `resize_grid`.

- [ ] **Step 1: Write failing tests** in `shortcuts.rs`:
  - `pane_commands_have_their_default_keys`: `Keymap::default()` hints — `k.hint(Action::SplitPane) == "Ctrl+Shift+E"`, `ClosePane == "Ctrl+Shift+Q"`, `k.combos(Command::FocusPaneLeft)[0].to_string() == "Ctrl+Shift+Left"`, right likewise (non-mac; gate with `#[cfg(not(target_os = "macos"))]`).
  - `pane_commands_have_settings_names`: `Command::from_name("split_pane") == Some(Command::SplitPane)` for all four.
  - in chrome: `main_menu_offers_split_and_close_pane` — `Menu::main(..)` items include actions `SplitPane` and `ClosePane`.
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** as listed. `ClosePane` on the last pane of the last tab quits, like Close tab.
- [ ] **Step 4: Run** `cargo test` — PASS.
- [ ] **Step 5: Commit** `git commit -am "Split pane, close pane and pane focus commands"`

### Task 8: Several panes on screen

**Files:**
- Modify: `src/app.rs`, `src/view.rs`

**Interfaces:**
- Consumes: everything above.
- Produces: `State.divider_drag: Option<usize>` (index of the left pane's tab); `Hover::Divider(usize)` in `view.rs`; `fn pane_at(&self, x: f32, y: f32) -> Option<usize>` (tab index); `fn pane_local(rect: ui::Rect, x: f32, y: f32) -> (f32, f32)` (pure, for the test).

- [ ] **Step 1: Write failing tests** in `app.rs`:
  - `pane_local_point_subtracts_the_pane_origin`: `pane_local(Rect{x:503.0,y:30.0,w:497.0,h:570.0}, 600.0, 100.0) == (97.0, 70.0)`.
  - in view tests: `an_unfocused_pane_draws_a_hollow_cursor` — `View{focused:false, ..}` gives the same cursor quads as an unfocused window today (reuse the existing cursor test's setup).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement**:
  - `redraw` draws every pane of the shown group into its rectangle (lock each pane's terminal in turn, the same per-pane work the active tab gets today: glide, sync, numbers, code colours, search refresh), `focused` only for `self.active`; dividers as a 1-px `ui_dim` line (0.9 alpha when hovered or dragged, 0.35 otherwise) centred in each gap.
  - Mouse: a press inside another pane of the group first `focus_pane`s it, then goes on as a click in it; over a divider the cursor is `CursorIcon::ColResize`, a press starts `divider_drag`, moves call `layout::drag` with `min_w` = 20 columns in px, the release calls `resize_grid`. Wheel scrolls the pane under the pointer.
  - Chat: opening a pane's chat (`open_chat`, `toggle_chat`, `AiChatAt`) sets `chat.open = false` on the other panes of its group; the group's chat width is reserved while any pane of it has `chat.open`; `chat_layout` shows that pane's chat; a press on the chat panel focuses its pane. `resize_grid` uses the group's chat width for all its panes.
  - Size notice and window title follow `self.active`.
- [ ] **Step 4: Run** `cargo test` — PASS. Smoke run on WSLg: split twice (Ctrl+Shift+E), type in each pane after clicking it, Ctrl+Shift+Left/Right, drag a divider, run `htop` in the right pane and click in it, open search in the middle pane, `exit` in one pane, then Close tab. Screenshots of: three panes; after the drag; left tab list with a split tab.
- [ ] **Step 5: Windows check:** `make windows-x86_64` builds; run the exe from a temp copy as in the startup-flash check and split once (screenshot).
- [ ] **Step 6: Commit** `git commit -am "Several panes side by side in a tab"`

### Task 9: Documentation

**Files:**
- Modify: `README.md` (features and shortcut list: split panes, tab position), `CHANGELOG.md` (Unreleased, via the `update-changelog` skill)

- [ ] **Step 1:** Add the four shortcuts and the `tab_position` setting where the README lists shortcuts and settings; one feature line each.
- [ ] **Step 2:** Run the `update-changelog` skill.
- [ ] **Step 3: Commit** `git commit -am "Docs: split panes and vertical tabs"`
