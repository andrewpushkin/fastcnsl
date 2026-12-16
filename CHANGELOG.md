# Changelog

Notable changes to fastcnsl, newest first. Versions are
`0.1.<number of commits>`, so they are not consecutive here: only the tagged
releases have a section.

## 0.1.223 (2026-12-17)

- New Options window: pages in a sidebar with a search box, switches,
  drop-down lists and number fields, and a reset button for each setting.
- Text is now drawn by each system's own font renderer (DirectWrite on
  Windows, Core Text on macOS), so it matches other apps.
- The Graphics setting and `--gpu` are gone: fastcnsl uses Direct3D 11 on
  Windows, Metal on macOS and Vulkan or OpenGL on Linux, and falls back to
  software rendering on Windows by itself. Old settings files still load.
- Bug fixes.

## 0.1.220 (2026-12-16)

- Bug fixes.

## 0.1.217 (2026-12-09)

- Ctrl+= and Ctrl+- zoom only the tab you are in (all of its panes);
  other tabs keep their font size, and the tab bar no longer grows with it.
- The tab list down the left side can be made wider or narrower by
  dragging its right edge; the width is remembered.
- Click the empty part of the tab list, or right-click the empty tab bar,
  to put the tabs on top or on the left.

## 0.1.214 (2026-12-09)

- **Split panes**: Ctrl+Shift+E (Cmd+D on macOS) opens a new shell to the
  right of the focused one, in the same tab and, on Linux, the same folder.
  Click a pane or press Ctrl+Shift+← / → to move between them, drag the line
  between two panes to resize them, and Ctrl+Shift+Q closes one. Also in the
  ⋮ and right-click menus.
- **Tabs down the left side**: Options → General → Tabs → Left (or
  `tab_position = "left"`) shows the tabs as a list beside the terminal,
  with the window title above it.
- Bug fixes.

## 0.1.197 (2026-11-20)

- Middle-click pastes the selected text at the prompt; with nothing
  selected it pastes the clipboard, as before.

## 0.1.193 (2026-11-14)

- **Chat with AI** about a tab: right-click the tab (or press
  Ctrl+Shift+I) and a chat opens beside the terminal. The AI sees the tab's
  commands and output as a fix does, and suggests commands you can insert
  at the prompt or run with one click; after a run, Continue hands it the
  output. Ask AI in chat, beside a command, asks about that one.
- **Autopilot** in the chat: switched on, the AI runs the commands it
  chooses by itself, reads their output once it goes quiet, can wait for
  slow commands and answer prompts, and goes on until the task is done.
  Stop, Esc, typing in the terminal or a full-screen program ends it.
- **Fix a command with AI.** Click the time beside a command and choose
  **Fix this command**, or press Ctrl+Shift+X (or right-click and choose
  **Fix last command with AI**) for the last one: ChatGPT,
  Grok, Claude or a local server reads the command and its output, types
  the corrected command at the prompt (without running it) and says what
  was wrong. The AI sees your recent commands and bookmarked lines, reads
  other output when it needs it, and can bookmark lines for you. Set the
  provider, API key and model in Options → AI.
- **Continue with ChatGPT** in Options → AI: fixes use your ChatGPT Plus or
  Pro plan instead of an API key.
- **Continue with Grok** in Options → AI: fixes use your SuperGrok or X
  Premium plan instead of an API key (enter the code fastcnsl shows on
  xAI's page).
- **Claude Code** provider in Options → AI: fixes run through your
  installed Claude Code (also inside WSL on Windows) and its Pro or Max plan.
- Options → AI lists the providers down the left, with Claude's two ways
  (with API key, with Claude Code) together under **Claude**. The one in
  use is marked; one not set up yet says *not ready* and what it needs.
- **OpenRouter** provider in Options → AI, with free models: **Sign in
  with OpenRouter** (or paste a key) and fixes use `openrouter/free`, which
  picks a free model each time; free models are listed first.
- Jumping to a bookmark scrolls there smoothly and briefly highlights the line.
- `fastcnsl new-tab`, `close-tab` and `quit` only reach windows of the same
  version; `--pid` naming another version's window is refused.
- Bug fixes.

## 0.1.147 (2026-11-13)

- **The time beside an output line is now a count of seconds** since its
  command (or since the tab opened), such as `3` or `65`, instead of
  `00:00:03`. Command lines still show the time of day they were entered.
- **Bookmarked lines are marked with an icon** in the time column instead
  of a tint across the window, so the line's own colours stay as they are.
- Text is drawn by FreeType on every platform, the way wezterm draws it.
  Light text on a dark background looks thinner than before.
- Options → Font: pick an installed monospace font from a list and set the
  size, line height, bold as bright and (on Windows) ClearType or grayscale
  smoothing. Changes apply at once.
- Options: a changed setting shows ↺; click it to put that setting back to
  its default.
- Windows installer (`-setup.exe`) for x64 and ARM: installs for your user
  without admin rights, can add fastcnsl to the Start menu, the desktop and
  PATH, and updates in place.
- The Windows portable zip keeps its settings in `config.toml` next to
  `fastcnsl.exe`. On first run it copies your existing settings from
  `%APPDATA%`.
- Bug fixes.

## 0.1.129 (2026-11-12)

- **A tab's scrollback has no limit any more.** It keeps everything printed
  while the tab is open. Up to 500 MB of a tab's text stays in memory
  (`memory_per_tab_mb`, which replaces `scrollback`); older lines go to a
  temporary file in the cache folder, deleted when the tab closes or
  fastcnsl exits. Scrolling, the scrollbar, search, line numbers, times,
  bookmarks and code colours all reach the oldest lines.
- **Copy all text copies the last 100 000 lines** of a tab, as does copying
  a longer selection. Save text to file and Log to file write the whole
  scrollback.
- The app is now called fastcnsl: its settings are in the `fastcnsl` config
  folder and its environment variables start with `FASTCNSL_`.
- The macOS download is a `.dmg`: open it and drag Fastcnsl onto
  Applications.
- The window's size in columns and lines ("100x30") shows in the bottom
  right corner for 5 s at launch and whenever it changes: resizing the
  window or zooming the font.
- Bug fixes.

## 0.1.84 (2026-11-09)

### Changed

- **The gutter's "Per command" mode, the default, now shows times instead of
  line numbers.** A command's line shows the local time it was entered at,
  and each line of its output how long after that it appeared, both as
  `HH:MM:SS`. For line numbers, choose "Per tab"
  in Options → General (`line_numbers = "tab"`).

### Added

- Bookmarks: right-click a line or its number, or press Ctrl+Shift+B
  (Cmd+B on macOS). Marked lines are tinted and stay marked as they scroll
  and rewrap; Ctrl+Shift+↑ / ↓ (Cmd+↑ / ↓) jump between them.
- Ctrl+1…Ctrl+0 go to tabs 1-10, and the tab menu lists the tabs.
- A bell on a tab means it printed something since you last had it selected.
- `fastcnsl -V` and `--version` print the version.

### Fixed

- With the gutter showing, clicks, selection, mouse reporting and the wheel
  landed about three rows above the pointer.

## 0.1.68 (2026-11-07)

### Added

- Windows: WSL tabs run through the `fastcnsl-wsl` relay instead of the
  console host, so large output comes through faster.
  `wsl_direct = false` goes back to the console host.
- Windows: Microsoft's console host (`conpty.dll`, `OpenConsole.exe`) ships
  with the app and is used for every other tab, about 7 times faster with
  large output than the one built into Windows.

### Changed

- Faster output once the scrollback is full, on x86-64.

## 0.1.65 (2026-11-07)

First tagged release.

### Terminal

- GPU-rendered terminal on wgpu, with a choice of graphics API: auto,
  DirectX, Vulkan, OpenGL, Metal or software.
- Tabs labelled with the last program run in them, numbered when narrow.
- Window buttons in the tab bar, or the OS title bar (`title_bar`).
- Box-drawing and block characters drawn as shapes.
- Text stays readable on coloured backgrounds (`minimum_contrast`).
- Light and dark themes that follow the OS.

### Features

- Syntax highlighting of code printed by `cat`, `head`, `bat`, `git diff`
  and similar commands.
- Search with all matches highlighted, and several search boxes at once,
  each with its own colour.
- Line numbers beside the text that hold as old lines leave the scrollback.
- Tab menu: copy all text, save to a file, or log to a file as output
  arrives (Options → Logging).
- Keyboard shortcuts can be changed in Options.
- Command line control: `fastcnsl new-tab [NAME] [-- COMMAND]`,
  `close-tab`, `quit`.

### Platforms

- Windows x64 and arm64, macOS arm64, Linux `.deb`, `.rpm` and AppImage.
- apt and rpm repositories on GitHub Pages, updated by every release.
- AppImage self-update through zsync.
- Windows: text rasterised with DirectWrite, with ClearType.
- Linux: `display_backend` chooses Wayland or X11.
- Folders, files and links open under WSL and without `xdg-open`.

### Fixed

- Windows: output could stop until a resize or key press, most visibly with
  large output and software rendering.
- Windows: no white window at startup.
