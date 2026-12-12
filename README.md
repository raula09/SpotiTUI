# SpotiTUI

`spotitui` is a fast, keyboard-first terminal user interface (TUI) Spotify client written in Rust.
It browses your library, runs searches, and controls Spotify playback entirely from the terminal
without ever blocking the UI thread on the network.

The architecture follows a unidirectional Elm/Redux-style loop: terminal input and timer ticks are
mapped to `Action`s, `App::update` performs pure state transitions and returns `Effect`s, and
`ui::draw` renders the current state without any I/O. All Spotify calls run in spawned `tokio`
tasks that report results back over an `mpsc` channel as `Action`s.

## Build and run

```bash
cargo build                      # debug build
cargo build --release            # release build
cargo run                        # start the TUI
cargo run -- --help              # CLI flags
```

## Test and lint

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

## Configuration

Configuration is optional TOML; the app runs with built-in defaults when no file exists.

- Default path: `~/.config/spotitui/config.toml` (platform config directory on other OSes).
- Override with the CLI flag: `spotitui --config <PATH>` (also `-c <PATH>` and `--config=<PATH>`).
- Override with the environment variable: `SPOTITUI_CONFIG=<PATH>`. The CLI flag takes precedence,
  and an empty `SPOTITUI_CONFIG` is ignored.
- An explicitly requested config file must exist and be readable; a missing explicit path is an
  error rather than a silent fallback to defaults.

| Key | Default | Validation |
|---|---|---|
| `client_id` | unset (uses the app's built-in default) | Optional, but must not be empty or whitespace-only if specified |
| `redirect_uri` | `http://127.0.0.1:8888/callback` | Must not be empty or whitespace-only |
| `tick_rate_ms` | `250` | Must be greater than `0` |

Unknown keys are rejected with an error naming the file and the offending key.

## Default keybindings

| Key | Action |
|---|---|
| `j` / `k` / `Down` / `Up` | Move selection down / up in the focused pane |
| `h` / `l` / `Left` / `Right` | Focus previous / next pane |
| `Enter` | Select item or submit the search query |
| `Space` | Play / pause playback |
| `n` / `p` | Next / previous track |
| `/` | Enter search mode |
| `Esc` | Cancel search, close the help overlay, or clear messages |
| `?` | Toggle the help overlay |
| `q` / `Ctrl+c` | Quit |

## Terminal behavior

- `NO_COLOR` is honored: the theme degrades to modifiers only.
- Terminals smaller than 40x12 show a "terminal too small" message instead of panicking.
- Logs are written to `spotitui.log` in the platform local data directory, never to stdout or
  stderr while the TUI is active. Tokens and secrets are never logged.
- The terminal is restored (raw mode off, alternate screen exited, cursor shown) on every exit
  path, including panics.
