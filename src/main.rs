//! fastcnsl: a fast, GPU-accelerated terminal.
// Denied rather than forbidden so that Windows builds can read the
// system's ClearType settings and attach to the parent console.
#![deny(unsafe_code)]
// No console window behind the terminal on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ai;
mod app;
mod chat_ui;
mod chrome;
mod config;
mod detect;
mod groups;
mod highlight;
mod history;
mod host;
mod input;
mod layout;
mod lines;
mod links;
mod logging;
mod open;
mod options;
mod platform;
mod proxy;
mod remote;
mod render;
mod search;
mod session;
#[cfg(test)]
mod testterm;
mod textinput;
mod shortcuts;
mod theme;
mod ui;
#[cfg(test)]
mod vendor_vte_tests;
mod view;
#[cfg(windows)]
mod wsl;

/// Version shown to users: 0.1.<commits on main>, set by the build
/// (scripts/get_version.sh through the Makefile or CI), else Cargo's version.
pub const VERSION: &str = match option_env!("FASTCNSL_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// The project's home page.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// When the process started, for the startup time in the About panel.
pub static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Set once the window exists; read by the startup watchdog.
pub static WINDOW_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long to wait for a window before explaining the hang.
const STARTUP_WATCHDOG: std::time::Duration = std::time::Duration::from_secs(10);

/// The message printed when no window appeared in time.
fn startup_hang_message() -> String {
    let display = std::env::var("WAYLAND_DISPLAY")
        .map(|w| format!("Wayland display {w}"))
        .or_else(|_| std::env::var("DISPLAY").map(|d| format!("X display {d}")))
        .unwrap_or_else(|_| "display server".to_owned());
    let mut msg = format!(
        "fastcnsl: still waiting for the {display} after {}s; it is not responding.",
        STARTUP_WATCHDOG.as_secs()
    );
    if theme::is_wsl() {
        msg.push_str(" WSLg seems stuck: run `wsl --shutdown` in Windows, then start WSL again.");
    }
    msg
}

/// Number of terminal columns a character occupies (1 or 2).
pub fn grid_width(c: char) -> usize {
    unicode_width::UnicodeWidthChar::width(c).unwrap_or(1).max(1)
}

/// The X11 backend needs libxkbcommon-x11; check first so a missing
/// library doesn't stop the app.
#[cfg(target_os = "linux")]
fn x11_keyboard_library_installed() -> bool {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("LD_LIBRARY_PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(
        ["/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/usr/lib64", "/usr/lib", "/lib/x86_64-linux-gnu", "/lib64", "/lib"]
            .map(std::path::PathBuf::from),
    );
    dirs.iter().any(|d| d.join("libxkbcommon-x11.so.0").exists() || d.join("libxkbcommon-x11.so").exists())
}

/// Runs `fastcnsl new-tab/close-tab/quit` against a running window.
/// Returns the first tab to open when there is no window to send a
/// new-tab to, so that this process becomes the window.
fn run_command(inv: remote::Invocation) -> (Option<String>, Vec<String>) {
    match remote::send(inv.pid, &inv.command) {
        Ok(Ok(msg)) => {
            println!("{msg}");
            std::process::exit(0);
        }
        Ok(Err(msg)) => {
            eprintln!("fastcnsl: {msg}");
            std::process::exit(1);
        }
        Err(remote::SendError::NoInstance) if inv.pid.is_none() => match inv.command {
            remote::Command::NewTab { name, command } => (name, command),
            _ => {
                eprintln!("fastcnsl: no window is running");
                std::process::exit(1);
            }
        },
        Err(remote::SendError::NoInstance) => {
            eprintln!("fastcnsl: no window with process id {}", inv.pid.unwrap_or_default());
            std::process::exit(1);
        }
        Err(remote::SendError::Failed(e)) => {
            eprintln!("fastcnsl: {e}");
            std::process::exit(1);
        }
    }
}

fn main() {
    STARTED.get_or_init(std::time::Instant::now);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match remote::parse_args(&args) {
        Ok(a) => a,
        Err(msg) if msg == remote::USAGE || msg == VERSION => {
            remote::attach_console();
            println!("{msg}");
            std::process::exit(0);
        }
        Err(msg) => {
            remote::attach_console();
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };
    let first_tab = match parsed.invocation() {
        None => (None, Vec::new()),
        Some(inv) => {
            remote::attach_console();
            run_command(inv)
        }
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    highlight::preload();

    // A hung display server blocks window creation forever without any
    // error; say so instead of sitting there silently.
    std::thread::spawn(|| {
        std::thread::sleep(STARTUP_WATCHDOG);
        if !WINDOW_UP.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("{}", startup_hang_message());
        }
    });

    let cfg = config::Config::load_or_create();
    #[cfg(target_os = "linux")]
    let backend = {
        use config::DisplayBackend;
        let x11_libs = x11_keyboard_library_installed();
        if cfg.display_backend == DisplayBackend::X11 && !x11_libs {
            log::warn!("display_backend = \"x11\" needs libxkbcommon-x11 (e.g. sudo apt install libxkbcommon-x11-0); using the default");
        }
        cfg.display_backend.resolve(x11_libs)
    };
    #[cfg(not(target_os = "linux"))]
    let backend = None;
    let (proxy, events) = proxy::channel();
    let app = app::App::new(cfg, proxy, first_tab, parsed.gpu);
    let error = app.error_slot();
    host::run(app, events, backend);
    if let Some(e) = error.lock().unwrap_or_else(|e| e.into_inner()).take() {
        eprintln!("fastcnsl: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hang_message_names_the_display_and_the_timeout() {
        let m = super::startup_hang_message();
        assert!(m.contains("not responding"));
        assert!(m.contains("10s"));
    }
}
