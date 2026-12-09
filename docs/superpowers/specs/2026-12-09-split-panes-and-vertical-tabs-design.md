# Split panes and vertical tabs: design

Two features, built in this order on shared groundwork:

1. **Vertical tabs**: the tab list on the left side of the window instead
   of along the top, chosen in Options.
2. **Split panes**: several shells side by side inside one tab, like
   KDE Konsole's split view but only left/right (no top/bottom).

## Why

The user works with several shells at once and wants them visible
together, the way Konsole does it, and wants a tab list that suits many
tabs. Konsole is the reference for how splitting feels.

## Goals

- Split the focused pane: a new shell opens to its right. Any pane can be
  split again, so a tab can hold several panes in a row.
- Drag the divider between two panes to resize them.
- Click a pane to type in it; keyboard shortcuts move the focus left and
  right.
- Each pane is a full terminal, exactly as a tab is today: its own
  scrollback, search, line-number gutter, bookmarks, code highlighting,
  log and AI chat.
- Closing a pane (its shell exits, or Close) gives its width to its
  neighbours; closing the last pane closes the tab.
- Tabs on the left as a vertical list, switchable in Options and in the
  settings file, applied immediately (hot reload like every other setting).

## Non-goals

- Top/bottom splits, or nested splits of mixed directions.
- Saving or restoring the layout between runs (the app doesn't restore
  tabs today).
- Moving a pane to another tab, or a tab's panes into separate tabs.
- Resizing the vertical tab list by dragging (a fixed width; see below).
- Tabs on the right or at the bottom.

## Anti-goals (would make it a failure even if it works)

- Slower output or frames for a tab with one pane. One pane must cost the
  same as today. Frames still allocate nothing in steady state.
- A pane that doesn't behave like a full terminal (search, selection,
  mouse reporting, scrollbar or chat broken or missing in it).
- Panes resizing their shells just because the focus moved.

## Constraints

- `#![deny(unsafe_code)]` in fastcnsl's own code.
- Everything a user can do goes through `chrome::Action` and
  `App::perform`; new commands get a `shortcuts::Command` with defaults,
  listed in Options and as menu hints.
- Settings live in `config.rs`, saved to the settings file, with
  `Setting::changed`/reset support like the others.
- Linux, Windows and macOS all build (`make check-all`); `make tests` and
  `make clippy` pass.
- Rendering is one draw call per frame from the four instance layers.

## Approaches considered

**A. Each pane is a full `Tab`; a tab-bar entry groups several (chosen).**
`Tab` already holds everything one shell needs. A pane is a `Tab`, and a
tab-bar entry ("group") is a run of `Tab`s shown side by side. `st.active`
stays the index of the focused pane, so the code that acts on "the active
tab" (keys, search, scroll, clipboard, chat, AI Fix, bookmarks) keeps
working on the focused pane unchanged. The work is in the few places that
mean "tab-bar entry": the tab bar, labels, activity bell, closing,
cycling, the tab menu and the remote commands. Chosen by the user.

**B. Split `Tab` into a tab holding `Vec<Pane>`.** The cleaner model, but
nearly every function in the 3,900-line `app.rs` would have to choose
between tab and pane: a large rewrite for one feature. Rejected.

**C. Exactly two halves per tab.** Simplest, but unlike Konsole it can't
split again. Rejected.

## Design

### Groundwork: drawing and input at an offset (both features)

Today the terminal is drawn from x = 0 and only the chat panel narrows it
from the right. Both features need a terminal that starts further right.

- `Painter` gets an origin (whole pixels) added to every quad it pushes,
  and its `width`/`height` become those of the area being drawn.
  `Painter::with_area(rect, |p| ...)` (or set/reset calls) draws one
  pane's grid, flash, bookmarks, gutter, scrollbar and search bar with
  `view.rs` unchanged. The chrome (tab bar, menus, panels, notices, chat)
  is drawn at the window origin as today.
- `view::draw` splits into drawing one terminal area and drawing the
  chrome, so the frame draws every visible pane, then the chrome once.
- Mouse handling converts window coordinates into the coordinates of the
  pane under the pointer before the existing hit tests
  (`cell_at`, `scroll_geometry`, `search_geometry`, gutter), which then
  work as today on a pane-sized area.
- `grid_size` computes a grid for a given area width and height instead
  of the window less the chat panel.

### Layout model

The window is divided once per frame and per input event by one function
(pure, unit-tested), from: window size, tab-bar position, the active
group's panes and their shares, and the chat panel width. It returns:

- the tab bar or tab list rectangle, and the top strip if any;
- the chat panel rectangle, if open;
- one rectangle per pane of the active group, and the divider rectangles
  between them.

Everything that today uses `top()`, `term_width()` or the window width
for the terminal reads these rectangles instead.

### Vertical tabs

Setting `tab_position = "top" | "left"` (default `"top"`), in Options →
General as a two-way choice, resettable like the other settings.

With `"left"`:

- **Tab list** down the left side below the top strip, full height, a
  fixed width of 200 logical pixels (scaled). One row per tab, the height
  of today's tab bar. Each row shows what a top tab shows today: the
  title ("Tab N: app", or the name), the red logging dot, the activity
  bell, the autopilot colour, and × on the selected or hovered row. The
  selected row has the terminal background and merges into the terminal
  on its right, as the selected top tab merges downward today.
- **"+"** is the row after the last tab. When the rows don't fit, the
  list scrolls with the wheel and keeps the selected tab in view.
- **Top strip**, the tab-bar height, across the full width: the window
  title (the active tab's title, as the OS title bar shows), the ⋮ menu
  button and, when the app draws its own title bar, the window buttons.
  Dragging the strip moves the window and a double-click maximizes,
  exactly as the empty part of today's tab bar. On macOS the traffic
  lights sit at the strip's left inset as today.
- Clicks, middle-click close, right-click tab menu and hover work on rows
  as they do on top tabs.

With `"top"` nothing changes.

### Split panes

**Model.** `Tab` gains `group: u64` (the tab-bar entry it belongs to) and
`share: f32` (its fraction of the group's width). A group's panes are
contiguous in `st.tabs`, left to right. Each group remembers its focused
pane, so selecting the tab again focuses that pane; `st.active` is the
focused pane of the selected group.

**Commands** (new `shortcuts::Command`s, `chrome::Action`s and menu
items):

| Command | Default keys (macOS) | What it does |
|---|---|---|
| Split pane | Ctrl+Shift+E (Cmd+D) | New shell to the right of the focused pane, which it halves |
| Close pane | Ctrl+Shift+Q (Cmd+Shift+W) | Closes the focused pane |
| Focus pane left | Ctrl+Shift+Left (Cmd+Alt+Left) | Moves the keyboard to the pane on the left |
| Focus pane right | Ctrl+Shift+Right (Cmd+Alt+Right) | Moves the keyboard to the pane on the right |

Not Alt+Left/Right: shells use them (fish moves by word and through the
directory history with them). Ctrl+Shift+Up/Down already move between
bookmarks, so Left/Right for panes sit beside them.

Close tab (Ctrl+Shift+W, the tab's ×, middle-click) closes the whole tab
with all its panes. Next/previous tab moves between tabs, not panes.
"Split pane" and "Close pane" are added to the ⋮ menu and the right-click
menu. All keys are rebindable in Options → Shortcuts as today.

**Splitting.** The new pane starts the same shell as a new tab (the
`shell`/`shell_args` settings) in the focused pane's working directory
where the platform lets us find it, else the home directory as a new tab.
It is inserted right after the focused pane, takes half of its share, and
gets the focus. If the halves would be narrower than 20 columns, the
split doesn't happen and a notice says the pane is too narrow.

**Dividers.** A divider is a 1-pixel line (ui_dim, like the chat panel's
edge) in the gap between two panes, with a grab zone a few pixels wide.
The cursor becomes the left-right resize cursor over it. Dragging moves
the boundary between those two panes only; each keeps at least 20
columns. Shares are kept as fractions, so window resizes keep the
proportions. Shells are told their new size on release, not on every
pointer move.

**Focus.** Clicking anywhere in a pane focuses it, and the same click
then does what it does today (select, report the mouse, open a menu). The
focused pane draws its cursor as today; the others draw the hollow
unfocused cursor. Only the focused pane's search bar takes typed keys;
every pane shows its own open search highlights.

**Output and redraw.** Output in any pane of the selected tab redraws the
window (paced as today). Output in a tab that isn't selected sets its
activity bell, as today.

**Closing.** When a pane's shell exits or Close pane is used, its share
goes to its left neighbour (or the right one if it was leftmost), and the
focus moves to that neighbour. The last pane's close closes the tab; the
last tab's close quits, as today.

**Per-pane things, unchanged.** Search, scrollback, scrollbar, gutter,
bookmarks, selection, logging, AI Fix and Autopilot all act on the
focused pane, because each pane is a `Tab`.

**Labels and the tab bar.** A tab-bar entry shows the focused pane's
label. Tab numbers ("Tab N") count tab-bar entries, not panes. The logging
dot shows if any pane of the tab is logging; the activity bell if any
pane printed while the tab wasn't selected; autopilot colour if any pane
runs Autopilot. The tab right-click menu's Copy/Save/Log items act on that
tab's focused pane.

**Window title and size notice.** The window title is the focused pane's
title. The "100x30" size notice shows the focused pane's grid.

**AI chat.** A chat belongs to a pane, as it belongs to a tab today. The
chat panel stays at the window's right edge and narrows the whole row of
panes. Each tab shows at most one chat: the one last opened in it.
Opening the chat from another pane switches the panel to that pane's
chat. Moving the focus between panes doesn't open, close or move the
panel, so the panes don't resize.

**Remote commands.** `fastcnsl new-tab` opens a new tab (one pane).
`close-tab N|NAME` closes tab N (counting tab-bar entries), or the tab
with a pane of that name or program, with all its panes.

## Calls made in writing this up (not discussed with the user)

The user chose approach A and side-by-side splits like Konsole. These
were filled in and can be changed:

- Default shortcuts in the table above.
- Vertical tab list 200 logical pixels wide, not draggable.
- A top strip kept in left mode, for the title, ⋮ and the window buttons.
- A new pane opens in the focused pane's directory where it can be found.
- Close tab closes all of a tab's panes; Close pane is a separate command.
- One chat panel per tab, the last one opened, at the window's right edge.
- Minimum pane width of 20 columns.

## Left to the builder

- Exact pixel sizes (grab-zone width, gap, row padding), within the
  existing visual style.
- Where `Group` state lives (fields on `Tab` as above, or a small
  `groups` list on `State`), as long as the behaviour above holds.
- How the working directory of the focused pane is found per platform;
  falling back to the home directory is acceptable everywhere.
- Tests: the layout function, divider dragging limits, share
  redistribution on close, tab numbering with panes, and the vertical tab
  list's hit testing, in the style of the existing unit tests.
