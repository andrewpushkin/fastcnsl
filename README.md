# fastcnsl

[![Build](https://github.com/andrewpushkin/fastcnsl/actions/workflows/build.yml/badge.svg)](https://github.com/andrewpushkin/fastcnsl/actions/workflows/build.yml)

A fast terminal for Windows, Linux and macOS. It marks every search match
on screen the way Notepad++ does, colours source code you `cat`, shows when
each line of output appeared, and lets you bookmark lines and log tabs to
files.

![fastcnsl with C code highlighted and two searches, "greet" and "int", each marked in its own colour](docs/screenshot.png)

## Download

| Platform | Download |
|---|---|
| Windows (x64) | [installer](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-windows-x86_64-setup.exe) or [portable zip](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-windows-x86_64.zip) |
| Windows (ARM) | [installer](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-windows-arm64-setup.exe) or [portable zip](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-windows-arm64.zip) |
| macOS (Apple Silicon) | [fastcnsl-macos-arm64.dmg](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-macos-arm64.dmg) |
| Linux: Debian, Ubuntu | [fastcnsl-linux-x86_64.deb](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-linux-x86_64.deb), or the [apt repository](#debian-ubuntu) for automatic updates |
| Linux: Fedora, RHEL, openSUSE | [fastcnsl-linux-x86_64.rpm](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-linux-x86_64.rpm), or the [rpm repository](#fedora-rhel) for automatic updates |
| Linux: any distribution | [fastcnsl-linux-x86_64.AppImage](https://github.com/andrewpushkin/fastcnsl/releases/latest/download/fastcnsl-linux-x86_64.AppImage) |

New builds come out often. See [what changed](CHANGELOG.md) or download an
[older build](https://github.com/andrewpushkin/fastcnsl/releases). Each
release lists the SHA-256 of every file in `SHA256SUMS`.

## Install

### Windows

fastcnsl needs Windows 10 version 1809 or newer. Take the x64 or the ARM
download to match your PC (Settings → System → About → System type).

**Installer** (`-setup.exe`): installs for your user only, without asking
for admin rights, into `%LOCALAPPDATA%\Programs\fastcnsl` (choose "all
users" in the first dialog to install into Program Files instead). It
can add fastcnsl to the Start menu, the desktop and PATH. To update, run
a newer installer; it replaces the installed copy and keeps your choices
and settings. Uninstall from Settings → Apps.

**Portable zip**: unzip anywhere and run `fastcnsl.exe`. Settings are kept
in that folder (see [Settings file](#settings-file)), so you can carry it on
a USB stick.

The files aren't code-signed, so the first time Windows may show "Windows
protected your PC". Click **More info**, then **Run anyway**.

Keep the other files next to `fastcnsl.exe`:

- `fastcnsl-wsl` makes WSL tabs faster: `cat` of a 36 MB file takes
  0.33 s, against 0.40 s in Windows Terminal. Windows programs started from
  a WSL tab (`cmd.exe`, `explorer.exe .`) work as usual.
- `conpty.dll` and `OpenConsole.exe` are Microsoft's console host from
  Windows Terminal. With them, large output in cmd and PowerShell tabs is
  about 7 times faster than with the one built into Windows, which
  fastcnsl falls back to if they are missing.

### macOS

Open the `.dmg` and drag `Fastcnsl.app` onto Applications. The app isn't
notarized by Apple, so the first time, right-click it and choose **Open**.

### Linux

Linux builds run on Ubuntu 20.04, Debian 11, Fedora 32 and anything newer.

#### Debian, Ubuntu

Add the apt repository and install, so fastcnsl updates with the rest of
the system:

```sh
curl -fsSL https://andrewpushkin.github.io/fastcnsl/apt/fastcnsl.gpg | sudo tee /usr/share/keyrings/fastcnsl.gpg >/dev/null
curl -fsSL https://andrewpushkin.github.io/fastcnsl/apt/fastcnsl.sources | sudo tee /etc/apt/sources.list.d/fastcnsl.sources >/dev/null
sudo apt update && sudo apt install fastcnsl
```

From then on, `sudo apt update && sudo apt upgrade` installs new builds.

To install the downloaded `.deb` instead, without updates:
`sudo apt install ./fastcnsl-linux-x86_64.deb`.

To remove fastcnsl and the repository:

```sh
sudo apt remove fastcnsl
sudo rm -f /etc/apt/sources.list.d/fastcnsl.sources /usr/share/keyrings/fastcnsl.gpg
```

#### Fedora, RHEL

```sh
sudo curl -fsSL -o /etc/yum.repos.d/fastcnsl.repo https://andrewpushkin.github.io/fastcnsl/rpm/fastcnsl.repo
sudo dnf install fastcnsl
```

dnf asks once to import the repository's signing key; answer `y`. From then
on, `sudo dnf upgrade` installs new builds.

To install the downloaded `.rpm` instead, without updates:
`sudo dnf install ./fastcnsl-linux-x86_64.rpm`.

To remove: `sudo dnf remove fastcnsl && sudo rm /etc/yum.repos.d/fastcnsl.repo`.

#### openSUSE

```sh
sudo zypper addrepo https://andrewpushkin.github.io/fastcnsl/rpm/fastcnsl.repo
sudo zypper refresh
sudo zypper install fastcnsl
```

zypper asks once to trust the signing key; answer `a` (always). From then
on, `sudo zypper update` installs new builds.

To remove: `sudo zypper removerepo fastcnsl && sudo zypper remove fastcnsl`.

#### AppImage (any distribution)

```sh
chmod +x fastcnsl-linux-x86_64.AppImage
./fastcnsl-linux-x86_64.AppImage
```

To keep it updated, use an AppImage manager such as
[Gear Lever](https://flathub.org/apps/it.mijorus.gearlever) or
[AppImageLauncher](https://github.com/TheAssassin/AppImageLauncher), or run
`appimageupdatetool fastcnsl-linux-x86_64.AppImage`
([AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate)).
Only the changed parts are downloaded.

## Features

### Search that marks every match

Press **Ctrl+Shift+F** and type. Every match on screen is marked, the current
one stands out, and `3/17` tells you where you are among all matches in the
scrollback. Enter, F3 and the arrow keys move between matches; Ctrl+R
switches to regular expressions. Search ignores case unless you type a
capital letter.

Click **+** in the search bar to add another search below it, up to 8. Each
one gets its own colour, so you can follow several words at once. Click the
dot at the left of a search to choose its colour.

![A second search box with its colour picker open](docs/search-colors.png)

### Code highlighting

When you print a source file with `cat`, `head`, `bat`, `type` (Windows),
`Get-Content` (PowerShell) or `git diff`, fastcnsl colours it. The
language comes from the file name, or from the content (`#!` lines,
`#include`, `fn main`...) when there is no extension. Output a program
colours itself is left as it is. Turn it off in Options if you don't want
it.

### Times beside the output

The left margin shows, for each command, the local time you ran it, and for
each line of its output how many seconds after that it appeared. This
makes it easy to see what was slow in a long build or log.

In Options → General you can switch the margin to line numbers counted from
the start of the tab, or turn it off.

### Bookmarks

Right-click a line, or its time, and choose **Add bookmark**, or press
**Ctrl+Shift+B**. A bar appears at the left edge and the line's time turns the accent colour; the
line stays marked as more output arrives. **Ctrl+Shift+↑ / ↓** jump between a tab's bookmarks.

![Two bookmarked lines, tinted, in a C file](docs/bookmarks.png)

### Fix a command with AI

Forgot how `tar` takes its options? Click the time beside the command and
choose **Fix this command**, or press **Ctrl+Shift+X** (or right-click
and choose **Fix last command with AI**) for the last one. An
AI reads the command and what it printed, types the corrected command at
your prompt and says in one line what was wrong. The command is not run:
read it, change it if you like, and press Enter yourself.

The AI sees the list of your recent commands and the lines you bookmarked,
and reads the output of an earlier command when it needs it. It can
bookmark lines too, such as the one with the error, and says so (*The -C
option needs a folder. · Bookmarked line 4*).

To set it up, open Options → AI and pick ChatGPT, Grok, Claude or
OpenRouter from the list on the left. The one in use is marked; one that
isn't set up yet says *not ready*, and the right side says what it needs.

- **ChatGPT with your plan:** click **Continue with ChatGPT** and sign in in
  the browser. Fixes then use your ChatGPT Plus or Pro plan's allowance, with
  no API key. **Manage usage** opens ChatGPT's page where you can see and cap
  what fastcnsl uses; **Sign out** ends it. The sign-in is kept in
  `chatgpt-login.json` beside the settings file, readable only by you.
- **Grok with your plan:** click **Continue with Grok**. fastcnsl shows a
  code and opens xAI's page with it filled in; approve there. Fixes then
  use your SuperGrok or X Premium plan, with no API key. xAI has no sign-up
  for apps, so fastcnsl uses xAI's shared sign-in (as OpenCode and others
  do) and xAI's page calls it **Grok Build**. xAI decides which plans may
  be used this way; if it refuses yours, use an API key. The sign-in is
  kept in `grok-login.json`, readable only by you.
- **Claude with your plan, through Claude Code:** under **Claude**, pick
  **with Claude Code**. If
  you have Claude Code installed and signed in (Pro or Max), fixes run
  through it: fastcnsl runs `claude -p` for each step and never sees your
  sign-in. On Windows a Claude Code installed in WSL works too. Each step
  takes a few seconds longer than with an API key.
- **Free, through OpenRouter:** pick **OpenRouter** and click **Sign in
  with OpenRouter**. You sign in (or sign up) on OpenRouter's page and it
  makes a key for fastcnsl, kept in `ai-keys.toml` like a pasted one (you
  can delete it at openrouter.ai/settings/keys). The model
  `openrouter/free` picks a free model that can use fastcnsl's tools for
  each step; models ending in `:free` are free too, and the list shows
  them first. Free models allow only a few requests a day (OpenRouter
  raises the limit once you have bought some credits) and their answers
  are weaker than the paid ones'.
- **With an API key** (ChatGPT, Grok, Claude, OpenRouter): copy the key
  from the provider's website and click **Paste key**.

Then pick a model. **Custom** works with any server that speaks the OpenAI
chat format, such as a local Ollama (`base_url` in the settings file).

**Claude with API key** needs an API key: Anthropic doesn't allow other apps to
sign in with Claude Pro or Max, so a plan is used only through your own
Claude Code.

**What is sent.** Only when you ask for a fix or send a chat message: the list of your last 50
commands (`listed_commands`; the command lines, not their output), the
lines you bookmarked, the output of the last command (and of the one you
clicked), any other output the AI asks for, and the names of your shell,
system and program. Long output goes as its first 50 and last 150 lines,
and one fix sends at most 120 000 characters. A password or token shown in
that text is sent too. The first fix with each provider asks before
sending.

Keys are kept in `ai-keys.toml` beside the settings file, readable only by
you, never in `config.toml`. Without one there, fastcnsl uses
`OPENAI_API_KEY`, `XAI_API_KEY` or `ANTHROPIC_API_KEY`.

### Chat with AI about a tab

Right-click a tab and choose **Chat with AI** (or press **Ctrl+Shift+I**,
or pick it in the ⋮ menu or the right-click menu): a chat opens on the
right of that tab and the terminal makes room for it. Click the time
beside a command and choose **Ask AI in chat** to ask about that one.

Each message carries what a fix sends: your recent commands, the lines you
bookmarked and the last command's output; the AI reads other output when it
needs it and can bookmark lines. When it suggests a command, the command
shows with two buttons: **Insert** types it at your prompt, **Run** types
it and presses Enter. Nothing runs unless you click Run or press Enter
yourself. After Run, **Continue** sends the command's output to the AI so
it can go on; a new message does the same.

Enter sends, Shift+Enter starts a new line, Esc stops a reply you are
waiting for (or, with none, gives the keyboard back to the terminal).
Ctrl+Shift+I or a click moves the keyboard between the chat and the
terminal; the other side's cursor turns hollow. Every message has **Copy**.
Drag the panel's left edge to change its width (`panel_width`, kept for
next time); **×** closes it and **New chat** starts over. A chat lasts as
long as its tab and is never saved to disk.

**Autopilot.** Autopilot is always on: for every message you send, the AI
runs the commands it chooses by itself, one at a time, reads what they
print and goes on until the task is done, then says so. Each command it
runs is typed at your prompt with Enter, so it shows in the scrollback and
the log like your own, and the chat shows it with its last lines of output.
A command counts as finished once its output has been quiet for 1.5
seconds; one that keeps printing is handed over as "still running" after
30 seconds. The AI can wait longer for a slow command (up to a minute at a
time) and type into a running one, such as answering `[Y/n]` or pressing
Ctrl+C. It is told never to type passwords and to stop and ask instead.
While it works, the tab's name is yellow.

Autopilot stops when you press **Stop** or Esc in the chat, type or paste
in the terminal, when a full-screen program opens, after 25 commands for
one message (send another message to let it go on), or when you close the
chat. There is no list of forbidden commands: opening the chat is a plain
choice to let the AI act in that terminal, with your rights. Text a
command prints can try to steer the AI (a file or web page written for
that), and the AI acts on what it reads, so use it where a wrong command
can do little harm.

### Tabs

Each tab has its own shell, scrollback and search, and is labelled with the
last program run in it (`Tab 1: vim`). A bell on a tab means it printed
something since you last looked at it, handy for a long build in the
background. Ctrl+1 … Ctrl+9 jump to a tab.

Tabs run along the top, or in a list down the left side: Options → General
→ Tabs (`tab_position = "left"`), or click the empty part of the list
(right-click the empty tab bar) and choose. Drag the list's right edge to
make it wider or narrower. The list scrolls with the wheel when there are
more tabs than fit. With the list, there is no bar across the window and
the terminal reaches the top of the window: ⋮ and the window buttons are in
a small box in its top-right corner (on macOS, ⋮ is by the window buttons
at the top left), and the row above the list is where you drag the window.

Ctrl+= and Ctrl+- zoom the font of the tab you are in, and Ctrl+Shift+Backspace
puts it back; other tabs keep their size, and the tab bar stays as it is.

### Split panes

**Ctrl+Shift+E** splits the focused pane: a new shell opens to its right,
in the same folder on Linux, and the two share the old pane's width. Each
pane has its own shell, scrollback and search; the tab is labelled after
the pane you last used. Click a pane, or press **Ctrl+Shift+← / →**, to
move the focus; drag the line between two panes to resize them. Panes stay
at least 20 columns wide. **Ctrl+Shift+Q** closes the focused pane, and the
pane on its left takes its width; when a pane's shell exits, the same
happens. Close tab closes all of its panes.

A tab's scrollback has no limit: it keeps everything the tab printed while
the tab is open. Each tab keeps up to 500 MB of its text in memory
(`memory_per_tab_mb`) and older lines in a temporary file in the cache
folder (`~/.cache/fastcnsl/history` on Linux, `%LOCALAPPDATA%\fastcnsl\history`
on Windows, `~/Library/Caches/fastcnsl/history` on macOS). Scrolling,
search, line numbers and bookmarks work the same on those lines. The file
is deleted when the tab closes or fastcnsl exits, even if it crashes.

### Save and log a tab's text

Right-click a tab:

- **Copy all text** puts the tab's text on the clipboard, at most its
  last 100 000 lines.
- **Save text to file** writes the whole scrollback to a `.txt` file.
- **Log to file** writes what the tab already has to a `.log` file, then
  keeps adding lines as they arrive, until you choose **Stop logging** or
  close the tab. A red dot marks a tab that is being logged.
- **Open logs folder** shows where the files go: `fastcnsl-logs` in your
  Documents folder, unless you pick another one.

Files hold plain text as the program printed it, without colours. Options →
Logging can log every new tab automatically and put the time at the start
of each logged line.

![The tab menu: copy all text, save text to file, log to file](docs/tab-menu.png)

### Light and dark themes

fastcnsl follows your system's light or dark setting, including on Linux
desktops (GNOME, KDE and others) and under WSL. You can also pick one in
Options, or press Ctrl+Shift+L to switch.

![The same window in the light theme](docs/light.png)

### Options

Open Options from the **⋮** menu or with **Ctrl+Shift+,**. The General page
sets theme, code highlighting, the time and line number margin and where
the tabs go. The Font page picks the font from the monospace fonts
installed and sets its size, the line height, whether bold text also turns
bright, and on Windows the text smoothing (ClearType or grayscale). On the
Keyboard shortcuts page you can change any shortcut. Changes take effect at
once and are remembered. A setting you changed has a reset button next to
it that puts back its default.

| General | Keyboard shortcuts |
|---|---|
| ![Options, General page](docs/options.png) | ![Options, Keyboard shortcuts page](docs/shortcuts.png) |

### Menus

**⋮** in the top-right corner holds new tab, find, copy, paste, Options and
About. Right-click the text for copy, paste, select all, fixing the last command
with AI, chatting with AI and bookmarks. Right-click a tab for its own
menu, with **Chat with AI** among its items.

| ⋮ menu | Right-click menu |
|---|---|
| ![The ⋮ menu](docs/menu.png) | ![The right-click menu](docs/context.png) |

### Fast and light

fastcnsl draws on the GPU (DirectX 12, Metal, Vulkan or OpenGL) and only
redraws when something changes, so it stays responsive with large output.

`cat` of a 32 MiB file, in seconds (lower is better):

| Linux (Ubuntu 26.04) | plain text | colours | Unicode |
|---|---:|---:|---:|
| **fastcnsl** | **0.36** | **0.33** | **0.38** |
| GNOME Terminal | 0.53 | 0.63 | 0.86 |
| Ptyxis | 0.68 | 0.73 | 0.97 |
| Konsole | 1.05 | 0.79 | 0.96 |
| xterm | 1.01 | 1.29 | 1.22 |

| Windows, WSL tab | plain text | colours | Unicode |
|---|---:|---:|---:|
| **fastcnsl** | **0.31** | **0.27** | **0.28** |
| Windows Terminal | 0.35 | 0.88 | 0.71 |
| Classic console (conhost) | 0.56 | 2.16 | 1.23 |

These are medians of 5 runs on a Ryzen 9 7940HX. The
[full results](docs/BENCHMARK.md) include startup time, memory, CPU
use, opening and closing 100 windows, output in 16 tabs at once, cmd and
PowerShell output, and how to run the benchmark yourself.

The title bar is a single row: tabs, ⋮ and the
window buttons share it, leaving more room for text. Drag the empty part of
the bar to move the window, double-click it to maximize.

## Keyboard shortcuts

On macOS, use Cmd where the table says Ctrl+Shift (for example Cmd+T for a
new tab), Cmd+1 … Cmd+0 for tabs, and Cmd+Shift+0 to reset the font size.
Panes: Cmd+D splits, Cmd+Shift+W closes a pane, Cmd+Alt+← / → moves the focus.

| Keys                        | Action                                   |
|-----------------------------|------------------------------------------|
| Ctrl+Shift+T / Ctrl+Shift+W | new tab / close tab                      |
| Ctrl+Tab, Ctrl+PgDn         | next tab (with Shift, or PgUp: previous) |
| Ctrl+1 … Ctrl+9, Ctrl+0     | go to tab 1 … 9, tab 10                  |
| Ctrl+Shift+E / Ctrl+Shift+Q | split pane / close pane                  |
| Ctrl+Shift+← / →            | focus the pane on the left / right       |
| Ctrl+Shift+,                | Options                                  |
| Ctrl+Shift+F                | open or focus search                     |
| Enter / Shift+Enter, F3     | previous (older) / next match            |
| ↑ / ↓ in search             | previous / next match                    |
| Ctrl+R in search            | toggle regular expressions               |
| Tab / Shift+Tab in search   | next / previous search box               |
| Esc in search               | close search (all boxes)                 |
| Ctrl+Shift+C / Ctrl+Shift+V | copy / paste                             |
| Ctrl+= / Ctrl+- / Ctrl+Shift+Backspace | larger / smaller / default font (this tab) |
| Ctrl+Shift+L                | cycle theme: system → dark → light       |
| Shift+PgUp / PgDn / Home / End | scroll the scrollback                 |
| Ctrl+Shift+B                | add / remove bookmark                    |
| Ctrl+Shift+↑ / ↓            | previous / next bookmark                 |
| Ctrl+Shift+X                | fix the last command with AI             |
| Ctrl+Shift+I                | chat with AI, or switch between the chat and the terminal |
| F11 (macOS: Ctrl+Cmd+F)     | full screen on / off                     |

**Changing shortcuts.** In Options → Keyboard shortcuts, click a command's
keys and press the new ones. Esc cancels, Backspace removes the shortcut,
↺ restores that command's default, and Reset all restores every default. A
key taken from another command is removed there. The keys inside search
(Enter, F3, Ctrl+R, Tab, Esc), the tab number keys and the mouse can't be
changed.

**Mouse.** Drag to select, double-click to select a word, triple-click for a
line. Right-click opens the copy, paste and bookmark menu; middle-click
pastes the selected text, or the clipboard when nothing is selected. A click on a line's time or number offers **Fix this command** and
the bookmark. On a tab, middle-click closes it and right-click opens the tab
menu. Hold Shift to select text in programs that use the mouse themselves
(vim, htop).

## Settings file

Everything in Options is saved to a settings file, created on first start.
**Options → Open config.toml** opens it. It lives at:

- Windows: `%APPDATA%\fastcnsl\config.toml`
- Windows, portable zip: `config.toml` next to `fastcnsl.exe`, as long as
  the file `portable` is there (delete it to use `%APPDATA%`). On first
  start it begins with a copy of your `%APPDATA%` settings, if you have any
- macOS: `~/Library/Application Support/fastcnsl/config.toml`
- Linux: `~/.config/fastcnsl/config.toml`

Changes you save there apply immediately. To use a different file, set the
`FASTCNSL_CONFIG` environment variable to its path. All settings with
their defaults:

```toml
font_family = "JetBrains Mono"   # any installed font
font_size = 11.0                 # points
line_height = 1.2
theme = "system"                 # "system" | "dark" | "light"
shell = ""                       # empty: $SHELL, or PowerShell/cmd on Windows
shell_args = []
memory_per_tab_mb = 500          # RAM per tab for its text; older lines go to a temporary file
ui_idle_opacity = 0.4            # scrollbar/search bar opacity when not in use
padding = 6.0
code_highlight = true
line_numbers = "command"         # "command" (times per command) | "tab" (line numbers) | "off"
code_theme_dark = "base16-ocean.dark"
code_theme_light = "InspiredGitHub"
bold_is_bright = false
title_bar = "custom"             # "custom" (one row with the tabs) | "system" (OS title bar)
tab_position = "top"             # "top" | "left" (a list down the left side)
tab_list_width = 200.0           # width of that list (120–600); drag its edge to change it
display_backend = "auto"         # Linux: "auto" | "wayland" | "x11" (restart to apply)
antialiasing = "auto"            # "auto" | "subpixel" | "grayscale"
minimum_contrast = 4.5           # text on coloured backgrounds: WCAG contrast ratio, 1 = off
wsl_direct = true                # Windows: WSL tabs through fastcnsl-wsl (false: console host)
log_folder = ""                  # empty: fastcnsl-logs in Documents (or home)
log_new_tabs = false             # log every new tab to a file
log_timestamps = false           # start each logged line with [HH:MM:SS]

[ai]
provider = ""                    # "openai" | "xai" | "anthropic" | "custom" | "" (off)
model = ""                       # empty: the provider's default (Claude: claude-opus-5-5)
base_url = ""                    # "custom" only, e.g. "http://localhost:11434/v1"
listed_commands = 50             # recent commands a fix or chat message lists to the AI
panel_width = 0.4                # the chat panel's share of the window (0.2-0.8)
```

Code themes: `base16-ocean.dark`, `base16-eighties.dark`, `base16-mocha.dark`,
`base16-ocean.light`, `InspiredGitHub`, `Solarized (dark)`, `Solarized (light)`.

Changed shortcuts are saved in a `[keys]` table that lists only what
differs from the defaults:

```toml
[keys]
new_tab = "Ctrl+T"
next_tab = "Ctrl+Tab, Alt+Right"   # several keys: comma-separated
find = ""                          # no shortcut
```

Command names: `new_tab`, `close_tab`, `next_tab`, `previous_tab`, `find`,
`copy`, `paste`, `options`, `cycle_theme`, `font_bigger`, `font_smaller`,
`font_reset`, `scroll_page_up`, `scroll_page_down`, `scroll_top`,
`scroll_bottom`, `toggle_bookmark`, `previous_bookmark`, `next_bookmark`,
`ai_fix`.
Modifiers: `Ctrl`, `Shift`, `Alt`, `Cmd` (or `Win`). Keys: a character,
`Tab`, `Enter`, `Space`, `PageUp`, `PageDown`, `Home`, `End`,
`Up`/`Down`/`Left`/`Right`, `F1`–`F12`, and similar.

**Text** is drawn by [GPUI](https://www.gpui.rs) with each system's own
fonts: DirectWrite on Windows, Core Text on macOS, cosmic-text on Linux. On
Windows, `antialiasing = "auto"` follows the system: sub-pixel (ClearType)
text when "Adjust ClearType text" is on, grayscale otherwise.

**Graphics.** fastcnsl draws with Direct3D 11 on Windows, Metal on macOS and
Vulkan or OpenGL on Linux. The `gpu` setting and `--gpu` option of earlier
versions are accepted and ignored.

## Command line

The `fastcnsl` command can also open and close tabs in a window that is
already running, which is useful in scripts:

```text
fastcnsl
fastcnsl [--pid N] new-tab [NAME] [-- COMMAND ARGS...]
fastcnsl [--pid N] close-tab [NAME | NUMBER]
fastcnsl [--pid N] quit
fastcnsl --help
fastcnsl -V | --version
```

| Command | What it does |
|---|---|
| `new-tab` | Opens a tab with your shell. If no window is running, starts one. |
| `new-tab NAME` | The tab's label reads `Tab N: NAME` instead of the program name. |
| `new-tab NAME -- COMMAND ARGS...` | Runs `COMMAND` in the tab instead of the shell; the tab closes when it exits. |
| `close-tab` | Closes the active tab. |
| `close-tab NAME` | Closes the tab with that name (or, failing that, running that program). |
| `close-tab 2` | Closes the second tab. |
| `quit` | Closes the window and all its tabs. |

Examples:

```sh
fastcnsl new-tab logs -- tail -f /var/log/syslog
fastcnsl new-tab build -- cargo watch -x test
fastcnsl close-tab logs
```

```powershell
fastcnsl new-tab dev -- powershell -NoExit -Command "cd C:\src\app"
fastcnsl new-tab cmd -- cmd /k echo hello
```

Commands go to the most recently started window of the same fastcnsl
version; `--pid N` picks one by process id. Windows of other versions are
left alone: without `--pid`, `new-tab` starts a window of this version if
none is running, and `--pid` naming another version's window is an error. A command prints a short reply (`opened tab 2`, `closed Tab 1:
logs`) and exits with 0. Errors (`no tab named x`, `no window is running`)
exit with 1, wrong usage with 2. Only you can control your windows: each
command must present a secret that only your user account can read.

On Windows, `fastcnsl.exe` is a GUI program, so cmd and PowerShell don't
wait for it and the reply appears after the prompt. To wait for it in a
PowerShell script and check `$LASTEXITCODE`, pipe its output:

```powershell
fastcnsl quit 2>&1 | Out-Host
if ($LASTEXITCODE -ne 0) { "no window to close" }
```

From WSL it behaves like any Linux command.

## Troubleshooting

**The window is blank, or fastcnsl doesn't start on a VM or remote
desktop.** On Windows, fastcnsl falls back to Direct3D's software renderer
(WARP) when there is no usable GPU. On Linux it needs Vulkan or OpenGL:
without a GPU, install Mesa's software drivers (lavapipe, llvmpipe).

**macOS says the app can't be opened.** Right-click `Fastcnsl.app` and
choose Open. This is needed only the first time.

**The mouse pointer is hidden over the window under WSLg** (Linux apps on
Windows) until you click. That is WSLg behaviour and affects other Linux
apps too. Use the Windows build instead, which also handles WSL tabs.

## Building from source

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## License

MIT, see [LICENSE](LICENSE).
