mod alert;
mod app;
mod board_directory;
mod board_editor;
mod cli;
mod command;
mod dialog;
mod event;
mod export;
mod focus;
mod footnote;
mod git_sync;
mod inline_markup;
mod input;
mod insert;
mod model;
mod outline;
mod plural;
mod storage;
mod syntax;
mod tabs;
mod term_caps;
mod term_out;
mod terminal_guard;
mod text_diff;
mod text_units;
mod ui;
mod watch;

#[cfg(test)]
mod test_support;

use std::time::Duration;

use app::App;
use event::{AppEvent, EventHandler};
use terminal_guard::TerminalGuard;

/// Build-stamped version: a release tag (set by `build.rs`) or a
/// `snap-<date>` for untagged builds.
pub const VERSION: &str = env!("TCT_VERSION");

/// How long the TUI waits for input before it ticks (toast expiry, reloads).
const TICK_RATE: Duration = Duration::from_millis(250);

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);

    // `--version` and `--help` are honored anywhere on the line and before
    // anything that could fail, so they always work.
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("tct {VERSION}");
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") || first == Some("help") {
        exit_on_error(cli::help::run(&args));
        return Ok(());
    }

    require_working_dir(first == Some("init"))?;

    if first.is_some_and(|a| !a.starts_with('-')) {
        exit_on_error(cli::run(&args));
        return Ok(());
    }
    if first == Some("--git") {
        exit_on_error(cli::git_flag(&args[1..]));
        return Ok(());
    }
    if let Err(e) = run_tui(&args) {
        // With its causes ("Could not open board: corrupt file: …"), on
        // one line, after the session has restored the terminal.
        errln!("Error: {e:#}");
        std::process::exit(1);
    }
    Ok(())
}

/// A failed CLI command prints one sanitized `Error:` line and exits 1.
fn exit_on_error(result: anyhow::Result<()>) {
    if let Err(e) = result {
        errln!("Error: {e}");
        std::process::exit(1);
    }
}

/// Everything runs from a working directory that must exist — except `init`
/// when `TCT_DATA_DIR` names the target anyway. Otherwise `init` targets
/// `./.tct` (never an ancestor's, unlike the lookup), so it pins
/// `TCT_DATA_DIR` there.
fn require_working_dir(is_init: bool) -> anyhow::Result<()> {
    if is_init && std::env::var_os("TCT_DATA_DIR").is_some() {
        return Ok(());
    }
    let cwd = std::env::current_dir()
        .map_err(|e| anyhow::anyhow!("current working directory is not accessible: {e}"))?;
    if is_init {
        // SAFETY: still single-threaded — no threads have been spawned yet.
        unsafe { std::env::set_var("TCT_DATA_DIR", cwd.join(".tct")) };
    }
    Ok(())
}

fn run_tui(args: &[String]) -> anyhow::Result<()> {
    // Setup runs before the terminal is taken over, so an unknown board
    // name or unreadable data is a plain error on the shell.
    let mut app = App::new(cli::resolve_board_flag(args)?)?;
    // Only the real TUI entry consults the environment — App::new defaults
    // to full caps so tests and goldens stay deterministic.
    app.caps = term_caps::TermCaps::detect();
    if std::env::var_os("TCT_WEB").is_some() {
        app.web_sink = Some(export::web::WebSink::new(Box::new(std::io::stdout())));
    }
    if !args.iter().any(|a| a == "--no-watch") {
        app.watcher = watch::Watcher::start(&storage::paths::base_dir());
    }
    let events = EventHandler::new(TICK_RATE);

    let result = {
        let mut terminal = TerminalGuard::init()?;
        // The Linux console has no alternate screen buffer, so entering it
        // does not blank the screen — without a forced clear, the diff
        // renderer never repaints "empty" cells and stale shell output
        // shines through.
        terminal.clear()?;
        event_loop(&mut terminal, &mut app, &events)
    };

    // Commit-on-quit (`tct --git enable`); a failure must not eat the result.
    if let Some(e) = git_sync::commit_on_quit() {
        errln!("Warning: {e}");
    }
    result
}

/// Ends on quit, on terminal I/O errors, and on the fatal input failures
/// `handle_input`/`handle_paste` return — they toast all others (ADR-0031).
fn event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    events: &EventHandler,
) -> anyhow::Result<()> {
    while !app.should_quit {
        terminal.draw(|frame| ui::render(frame, app))?;
        match events.next()? {
            AppEvent::Key(key) => input::handle_input(app, key)?,
            AppEvent::Paste(text) => input::handle_paste(app, text)?,
            AppEvent::Tick => app.on_tick(),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
