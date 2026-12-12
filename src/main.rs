//! Binary entry point for `spotitui`: wires the pure library core to the real terminal.
//!
//! This module owns everything that touches the outside world, so the rest of the crate can
//! stay testable and side-effect free:
//! - **Startup**: parses CLI arguments (`--config` / `SPOTITUI_CONFIG`, `--help`, `--version`) and
//!   loads the TOML `Config`, falling back to the platform default path or built-in defaults.
//! - **Logging**: initializes `tracing` to a file in the platform local data directory, falling
//!   back to `io::sink()` so stdout and stderr are never written while the TUI is active.
//! - **Terminal safety**: installs a panic hook and holds a `TerminalGuard` (RAII) so raw mode is
//!   disabled, the alternate screen is exited, and the cursor is restored on every exit path.
//! - **Event loop**: runs the async `tokio` loop that translates `crossterm` events and ticks
//!   into `Action`s, applies the pure state transitions in `App::update`, renders dirty frames
//!   through `spotitui::ui::draw`, and spawns returned `Effect`s on background tasks that report
//!   back over an `mpsc` channel instead of blocking the UI thread.

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use crossterm::event::{Event as CrosstermEvent, EventStream};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use directories::ProjectDirs;
use futures_util::StreamExt;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;
use tokio::time::{interval, MissedTickBehavior};
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::EnvFilter;

use spotitui::app::{App, Effect};
use spotitui::config::Config;
use spotitui::event::{map_event, Action, Event};
use spotitui::ui;

const HELP_TEXT: &str = "\
spotitui — keyboard-first terminal Spotify client

USAGE:
    spotitui [OPTIONS]

OPTIONS:
    -c, --config <PATH>    Path to TOML configuration file (or set SPOTITUI_CONFIG)
    -h, --help             Print help information
    -V, --version          Print version information
";

/// Parsed command-line invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CliCommand {
    /// Start the TUI, optionally with an explicitly requested config file.
    Run {
        /// Explicit config path from `--config` or `SPOTITUI_CONFIG`.
        config_path: Option<PathBuf>,
    },
    /// Print [`HELP_TEXT`] and exit without entering the TUI.
    Help,
    /// Print the version and exit without entering the TUI.
    Version,
}

/// Parses CLI arguments, falling back to `env_config` when no `--config` is given.
///
/// Kept pure (no process-global reads) so it is deterministically testable; `env_config`
/// is the already-resolved `SPOTITUI_CONFIG` value. CLI flags win over the environment,
/// and an empty environment value is ignored.
fn parse_args_with_env<I>(args: I, env_config: Option<std::ffi::OsString>) -> Result<CliCommand>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let _program = iter.next();
    let mut config_path: Option<PathBuf> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "-V" | "--version" => return Ok(CliCommand::Version),
            "-c" | "--config" => {
                let path = iter.next().context("missing value for --config <PATH>")?;
                config_path = Some(PathBuf::from(path));
            }
            other => match other.strip_prefix("--config=") {
                Some(value) if !value.is_empty() => config_path = Some(PathBuf::from(value)),
                Some(_) => bail!("missing value for --config <PATH>"),
                None => bail!("unknown argument '{other}'. Run with --help for usage."),
            },
        }
    }

    if config_path.is_none() {
        if let Some(env_path) = env_config {
            if !env_path.is_empty() {
                config_path = Some(PathBuf::from(env_path));
            }
        }
    }

    Ok(CliCommand::Run { config_path })
}

/// Parses CLI arguments from the process, reading `SPOTITUI_CONFIG` as the env fallback.
fn parse_args<I>(args: I) -> Result<CliCommand>
where
    I: IntoIterator<Item = String>,
{
    parse_args_with_env(args, std::env::var_os("SPOTITUI_CONFIG"))
}

/// Initializes file-based tracing in the platform data directory, falling back to `io::sink()`.
///
/// Logs are never written to stdout or stderr while the TUI is active.
fn init_tracing() {
    let writer: BoxMakeWriter = match open_log_file() {
        Some(file) => BoxMakeWriter::new(Mutex::new(file)),
        None => BoxMakeWriter::new(io::sink),
    };

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(writer)
        .try_init();
}

fn open_log_file() -> Option<std::fs::File> {
    let dirs = ProjectDirs::from("", "", "spotitui")?;
    let data_dir = dirs.data_local_dir();
    std::fs::create_dir_all(data_dir).ok()?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("spotitui.log"))
        .ok()
}

/// Restores the terminal out of raw mode and the alternate screen.
fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut stdout = io::stdout();
    let _ = execute!(stdout, LeaveAlternateScreen, crossterm::cursor::Show);
}

/// Installs a panic hook that restores the terminal before printing the panic report.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        restore_terminal();
        previous(panic_info);
    }));
}

/// RAII guard guaranteeing terminal restoration on every exit path.
struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode().context("failed to enable terminal raw mode")?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)
            .context("failed to enter alternate terminal screen")?;
        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend).context("failed to create ratatui terminal")?;
        Ok(Self { terminal })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let config_path = match parse_args(std::env::args())? {
        CliCommand::Help => {
            print!("{HELP_TEXT}");
            return Ok(());
        }
        CliCommand::Version => {
            println!("spotitui {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        CliCommand::Run { config_path } => config_path,
    };

    let config = match config_path {
        Some(path) => Config::load_required_from_path(&path)
            .with_context(|| format!("failed to load configuration from '{}'", path.display()))?,
        None => match Config::default_path() {
            Some(path) => Config::load_from_path(&path).context("failed to load configuration")?,
            None => Config::default(),
        },
    };

    init_tracing();
    install_panic_hook();

    let mut guard = TerminalGuard::enter()?;
    run_event_loop(&mut guard.terminal, &config).await
}

async fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    config: &Config,
) -> Result<()> {
    let mut app = App::new().with_tick_rate_ms(config.tick_rate_ms);
    if let Ok((width, height)) = crossterm::terminal::size() {
        app.terminal_size = (width, height);
    }

    let (action_tx, mut action_rx) = mpsc::channel::<Action>(256);
    let mut event_stream = EventStream::new();
    let mut tick_timer = interval(Duration::from_millis(config.tick_rate_ms));
    tick_timer.set_missed_tick_behavior(MissedTickBehavior::Skip);

    let mut dirty = true;

    loop {
        if dirty {
            terminal
                .draw(|frame| ui::draw(&mut app, frame))
                .context("failed to draw terminal frame")?;
            dirty = false;
        }

        if app.should_quit {
            break;
        }

        tokio::select! {
            maybe_ev = event_stream.next() => {
                match maybe_ev {
                    Some(Ok(crossterm_ev)) => {
                        if let Some(ev) = translate_crossterm_event(crossterm_ev) {
                            if let Some(action) = map_event(ev, app.input_mode) {
                                dispatch_action(&mut app, action, &action_tx);
                                dirty = true;
                            }
                        }
                    }
                    Some(Err(err)) => {
                        tracing::warn!(error = %err, "terminal event stream error");
                    }
                    None => break,
                }
            }
            _ = tick_timer.tick() => {
                if let Some(action) = map_event(Event::Tick, app.input_mode) {
                    dispatch_action(&mut app, action, &action_tx);
                    dirty = true;
                }
            }
            Some(action) = action_rx.recv() => {
                dispatch_action(&mut app, action, &action_tx);
                dirty = true;
            }
        }
    }

    Ok(())
}

fn translate_crossterm_event(event: CrosstermEvent) -> Option<Event> {
    match event {
        CrosstermEvent::Key(key) => Some(Event::Key(key)),
        CrosstermEvent::Resize(w, h) => Some(Event::Resize(w, h)),
        _ => None,
    }
}

fn dispatch_action(app: &mut App, action: Action, action_tx: &mpsc::Sender<Action>) {
    let effects = app.update(action);
    for effect in effects {
        spawn_effect(effect, action_tx.clone());
    }
}

fn spawn_effect(effect: Effect, action_tx: mpsc::Sender<Action>) {
    tokio::spawn(async move {
        let message = match effect {
            Effect::TogglePlayback => {
                "Playback toggled (Web API client not yet connected)".to_string()
            }
            Effect::NextTrack => {
                "Skipped to next track (Web API client not yet connected)".to_string()
            }
            Effect::PreviousTrack => {
                "Skipped to previous track (Web API client not yet connected)".to_string()
            }
            Effect::RunSearch { request_id, query } => {
                let error = format!(
                    "Search for \"{query}\" unavailable: Spotify Web API client not yet connected"
                );
                let _ = action_tx
                    .send(Action::SearchFailed { request_id, error })
                    .await;
                return;
            }
        };
        let _ = action_tx.send(Action::StatusMessage(message)).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env: Option<&str>) -> Result<CliCommand> {
        parse_args_with_env(
            std::iter::once("spotitui".to_string()).chain(args.iter().map(|a| (*a).to_string())),
            env.map(std::ffi::OsString::from),
        )
    }

    #[test]
    fn help_and_version_flags_are_recognized() {
        assert_eq!(parse(&["-h"], None).expect("parse -h"), CliCommand::Help);
        assert_eq!(
            parse(&["--help"], None).expect("parse --help"),
            CliCommand::Help
        );
        assert_eq!(parse(&["-V"], None).expect("parse -V"), CliCommand::Version);
        assert_eq!(
            parse(&["--version"], None).expect("parse --version"),
            CliCommand::Version
        );
    }

    #[test]
    fn config_flags_accept_all_supported_forms() {
        let expected = CliCommand::Run {
            config_path: Some(PathBuf::from("/tmp/a.toml")),
        };
        assert_eq!(
            parse(&["-c", "/tmp/a.toml"], None).expect("parse -c"),
            expected
        );
        assert_eq!(
            parse(&["--config", "/tmp/a.toml"], None).expect("parse --config"),
            expected
        );
        assert_eq!(
            parse(&["--config=/tmp/a.toml"], None).expect("parse --config="),
            expected
        );
    }

    #[test]
    fn no_arguments_and_no_env_yields_run_without_config() {
        assert_eq!(
            parse(&[], None).expect("parse empty"),
            CliCommand::Run { config_path: None }
        );
    }

    #[test]
    fn env_config_is_used_when_no_flag_is_present() {
        assert_eq!(
            parse(&[], Some("/tmp/env.toml")).expect("parse env"),
            CliCommand::Run {
                config_path: Some(PathBuf::from("/tmp/env.toml"))
            }
        );
    }

    #[test]
    fn cli_config_takes_precedence_over_env() {
        assert_eq!(
            parse(&["--config", "/tmp/cli.toml"], Some("/tmp/env.toml")).expect("parse precedence"),
            CliCommand::Run {
                config_path: Some(PathBuf::from("/tmp/cli.toml"))
            }
        );
    }

    #[test]
    fn empty_env_config_is_ignored() {
        assert_eq!(
            parse(&[], Some("")).expect("parse empty env"),
            CliCommand::Run { config_path: None }
        );
    }

    #[test]
    fn missing_config_value_is_an_error() {
        let err = parse(&["--config"], None).expect_err("missing value must fail");
        assert!(err.to_string().contains("missing value for --config"));

        let err = parse(&["-c"], None).expect_err("missing value must fail");
        assert!(err.to_string().contains("missing value for --config"));

        let err = parse(&["--config="], None).expect_err("empty value must fail");
        assert!(err.to_string().contains("missing value for --config"));
    }

    #[test]
    fn unknown_flags_are_rejected() {
        let err = parse(&["--bogus"], None).expect_err("unknown flag must fail");
        assert!(err.to_string().contains("unknown argument '--bogus'"));
    }

    #[test]
    fn help_text_mentions_spotitui_and_env_var() {
        assert!(HELP_TEXT.contains("spotitui"));
        assert!(HELP_TEXT.contains("SPOTITUI_CONFIG"));
    }
}
