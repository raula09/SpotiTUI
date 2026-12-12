# AGENTS.md

Guidance for AI coding agents (and humans) working on **SpotiTUI** (`spotitui`), a terminal user interface (TUI) Spotify client written in Rust.

Rename `spotitui` throughout if the project gets a different name.

---

## 1. Project overview

spotitui lets users browse their library, search, and control Spotify playback entirely from the terminal. Optionally, it can act as its own Spotify Connect playback device via `librespot`.

**Goals**
- Fast startup, low memory use, responsive UI that never blocks on the network.
- Keyboard-first navigation with sensible, configurable keybindings.
- Safe handling of credentials and tokens.
- Ships as a single binary on Linux, macOS, and Windows.

**Non-goals**
- Downloading, ripping, or caching audio content in any form.
- Circumventing Spotify's terms of service or API limits.
- A GUI or web frontend.

---

## 2. Tech stack

| Concern | Choice |
|---|---|
| Language | Rust (stable toolchain, edition 2021 or newer; MSRV pinned in `Cargo.toml` via `rust-version`) |
| TUI rendering | `ratatui` |
| Terminal backend / input | `crossterm` |
| Async runtime | `tokio` |
| Spotify Web API | `rspotify` (Authorization Code flow with PKCE) |
| Native playback (optional) | `librespot`, behind the `native-playback` Cargo feature |
| Serialization / config | `serde`, `toml` |
| Config/data paths | `directories` |
| Errors | `thiserror` in library-style modules, `anyhow` in `main` and top-level glue |
| Logging | `tracing` + `tracing-subscriber` (to a file, never stdout) |
| Secret storage | `keyring` where available, with a 0600-permission file fallback |
| Testing | built-in test harness, `insta` for snapshot tests, `wiremock` or similar for HTTP mocking |

Do not add a new dependency without a clear reason. Prefer the existing crates above, and check maintenance status and license before adding anything new.

---

## 3. Commands

Run these from the repository root.

```bash
cargo build                         # debug build
cargo build --release               # release build
cargo build --features native-playback

cargo run                           # run the app
cargo run -- --help                 # CLI flags

cargo test                          # all tests
cargo test --all-features           # include optional features

cargo fmt --all                     # format
cargo fmt --all -- --check          # CI format check
cargo clippy --all-targets --all-features -- -D warnings
```

**Before considering any task done, the following must pass:**
1. `cargo fmt --all -- --check`
2. `cargo clippy --all-targets --all-features -- -D warnings`
3. `cargo test --all-features`

If a command cannot run in your environment (for example, no network or no audio device), say so explicitly instead of claiming success.

---

## 4. Repository layout

```
.
├── AGENTS.md
├── Cargo.toml
├── README.md
├── src/
│   ├── lib.rs             # library root re-exporting core modules
│   ├── main.rs            # entry point: arg parsing, terminal setup/teardown, runtime start
│   ├── app.rs             # App state and the update (reducer) logic
│   ├── event.rs           # Event/Action/Message types, input -> action mapping
│   ├── ui/                # rendering only; no I/O, no state mutation
│   │   ├── mod.rs
│   │   ├── layout.rs
│   │   ├── theme.rs
│   │   └── widgets/       # reusable widgets (track list, progress bar, etc.)
│   │       ├── mod.rs
│   │       └── playback_bar.rs
│   ├── spotify/           # Web API client wrapper, auth, models, rate-limit handling
│   │   ├── mod.rs
│   │   ├── auth.rs
│   │   └── client.rs
│   ├── playback/          # optional native playback (librespot), feature-gated
│   │   └── mod.rs
│   ├── config/            # config loading, keybindings, defaults
│   │   └── mod.rs
│   └── util/              # text sanitization and display-width truncation
│       └── mod.rs
└── tests/                 # integration tests
```

If the actual layout drifts from this, update this section in the same change.

---

## 5. Architecture

spotitui follows a **unidirectional data flow** (Elm/Redux style):

```
 input events ─┐
 timer ticks  ─┼─► Action ──► App::update(&mut self, Action) ──► state changes
 network results┘                         │
                                          └─► Effects (spawn async tasks) ──► Action
 
 App state ──► ui::draw(&App, &mut Frame)   (pure render, every tick/dirty frame)
```

**Rules**
1. **Rendering is pure.** Code in `ui/` reads state and draws. It does not call the network, touch the filesystem, or mutate app state (except for ratatui's own widget state such as `ListState`, which lives in `App`).
2. **The UI thread never awaits network I/O.** All Spotify calls run in spawned tokio tasks and report back through an `mpsc` channel as `Action`s.
3. **One owner of state.** `App` is owned by the main loop. Do not wrap it in `Arc<Mutex<_>>` to share across tasks; send messages instead.
4. **Loading and error states are first-class.** Every async data source has an explicit state (idle, loading, loaded, failed) that the UI renders.
5. **Cancel stale work.** If the user navigates away or types a new search query, drop or ignore results for the old request.
6. **Restore the terminal on every exit path**, including panics and signals (raw mode off, leave the alternate screen, show the cursor). Install a panic hook that does this before printing the panic message.

---

## 6. Spotify integration

### Authentication
- Use the **Authorization Code flow with PKCE**. Do not use the Implicit Grant flow, and never embed a client secret in the binary.
- The Spotify **client ID** is not secret and may be configurable; a default can ship with the app, but users must be able to override it.
- Redirect URI: a loopback address on a fixed or configurable port (for example `http://127.0.0.1:8888/callback`). Use the exact loopback IP form Spotify currently requires, and verify against the current developer docs when changing it.
- Request the **minimum scopes** needed. Document every scope in `docs/scopes.md` (or the README) with the feature that needs it.
- Persist refresh tokens; refresh access tokens proactively before expiry and on `401`.

### API usage
- Handle `429 Too Many Requests` by honoring the `Retry-After` header. Never retry in a tight loop.
- Paginate; do not assume a single page contains everything.
- Cache cheap, stable data (for example, playlist metadata) in memory with sensible invalidation. Do not persist Spotify content to disk beyond what is needed for the app to function, and respect the Spotify Developer Terms.
- Playback control endpoints require a **Premium** account and an **active device**. Handle the "no active device" case with a clear message and a device picker, not a crash.
- Spotify's API availability, quotas, and endpoint set change over time. Before depending on a specific endpoint, check the current Web API reference and note any restriction in code comments.

### Native playback (feature `native-playback`)
- Isolated in `src/playback/`. The rest of the app talks to it through a small trait so the Web-API-only build still compiles and works.
- Must be fully optional: `cargo build` without the feature must succeed with no librespot dependency.

---

## 7. Security and secrets

- **Never** commit tokens, client secrets, refresh tokens, `.env` files with real values, or user data.
- **Never** log access tokens, refresh tokens, authorization codes, or full auth URLs. Redact them in `tracing` output and error messages.
- Store credentials via the OS keyring when available. The file fallback must be created with owner-only permissions (0600) and live in the platform data directory, not the config directory.
- Treat all data from the Spotify API as untrusted input: it may contain control characters or very long strings. Sanitize or truncate before rendering to the terminal to avoid escape-sequence injection and layout breakage.
- Do not shell out with interpolated user or API data.
- Keep dependencies current; run `cargo audit` (and `cargo deny` if configured) when changing dependencies.

---

## 8. Code style and conventions

- Follow `rustfmt` defaults. Do not hand-format around it.
- `clippy` warnings are errors. Fix them rather than adding `#[allow]`; if an `allow` is truly justified, add a comment explaining why.
- No `unwrap()` or `expect()` in non-test code unless the invariant is documented in a comment immediately above. Propagate errors with `?`.
- No `println!`/`eprintln!` while the TUI is active; it corrupts the screen. Use `tracing`.
- Prefer small, focused modules and functions. Avoid files over roughly 500 lines without a reason.
- Public items get doc comments (`///`). Explain *why*, not just *what*.
- Use strong types (newtypes, enums) for IDs, URIs, and states instead of raw `String`s and booleans.
- Prefer `&str`/slices in function parameters, and avoid needless clones in hot render paths.
- Keep `unsafe` out. If it becomes unavoidable, isolate it, document the safety invariants, and call it out in the PR.
- Naming: `snake_case` for functions and modules, `CamelCase` for types, `SCREAMING_SNAKE_CASE` for constants.

### UI and UX conventions
- Everything must be reachable by keyboard. Mouse support is optional and additive.
- Default keybindings (all user-configurable):
    - `j`/`k` or arrows: move; `h`/`l`: back/forward between panes
    - `Enter`: select/play; `Space`: play/pause
    - `n` / `p`: next / previous track
    - `/`: search; `Esc`: cancel/back
    - `?`: help overlay; `q`: quit
- Show a visible key hint bar or help overlay; do not rely on users memorizing keys.
- Handle small terminal sizes gracefully (show a "terminal too small" message instead of panicking).
- Respect `NO_COLOR` and support terminals without truecolor by degrading the theme.
- Handle wide Unicode (CJK, emoji) correctly when truncating and aligning; use `unicode-width`.

---

## 9. Testing

- **Unit tests** live next to the code in `#[cfg(test)]` modules. Test `App::update` heavily: it is pure state-in, state-out logic and should be the best-covered part of the codebase.
- **Render tests**: use ratatui's `TestBackend` with `insta` snapshots for key screens and layouts. Review snapshot diffs carefully; do not blindly accept them.
- **API tests**: mock HTTP. Tests must **never** call the real Spotify API or require real credentials.
- **Integration tests** go in `tests/`.
- Add a regression test with every bug fix.
- Tests must be deterministic: no sleeping on real time (use tokio's paused time where needed), no dependence on terminal size from the environment, no audio device requirement.

---

## 10. Configuration

- Config file: TOML, in the platform config directory from the `directories` crate (for example `~/.config/spotitui/config.toml` on Linux).
- Every option has a documented default; the app must run with no config file at all.
- Invalid config produces a clear error that names the file, the key, and the problem. It never silently falls back for malformed values.
- Document every option in `docs/config.md` (or the README) when adding it.
- Support overriding the config path with a CLI flag and an environment variable.

---

## 11. Git and PR workflow

- Small, focused commits with imperative-mood messages (for example, "Add device picker pane"). Conventional Commits prefixes are welcome but not required.
- One logical change per PR. Do not mix refactors with behavior changes.
- Update docs (`README.md`, this file, config docs) in the same PR as the change that affects them.
- Do not bump dependency versions or the MSRV as a side effect of unrelated work.
- Do not rewrite history on shared branches.

---

## 12. Guidance for AI agents specifically

**Do**
- Read the relevant module and its tests before changing it. Match the existing patterns.
- Make the smallest change that solves the problem, then run the checks in section 3.
- Explain non-obvious decisions in code comments or the PR description.
- Ask for clarification when a requirement is ambiguous rather than guessing at product behavior.
- Report honestly what you ran and what you could not run.

**Do not**
- Do not call the live Spotify API, open real auth flows, or use real credentials during automated work.
- Do not add network calls to the render path or block the event loop.
- Do not introduce new dependencies, features, or top-level modules without justification.
- Do not delete or weaken tests to make them pass.
- Do not log, print, or commit secrets, even temporarily for debugging.
- Do not make sweeping reformatting or renaming changes unrelated to the task.
- Do not invent Spotify API endpoints or response fields; verify against the official docs or the `rspotify` types.

**When in doubt:** keep the UI pure, the state owned by `App`, the I/O in spawned tasks, and the secrets out of the logs.

---
## 14. Multi-Agent Orchestration Protocol

- **Main Agent (Orchestrator):** Act as Technical Architect and Reviewer. Inspect the codebase, clarify requirements, design module interfaces/types, and verify `cargo fmt`, `cargo clippy`, and `cargo test` after changes. **Do not write or edit application source files directly.**
- **Delegation (`coder` subagent):** Delegate all Rust implementation, file creation, refactoring, and unit test writing to the `coder` subagent. Provide a self-contained specification referencing the exact rules in Sections 3–9 (pure `ui/`, no `unwrap()`, `thiserror`/`anyhow`, and `App::update` tests).
## 13. Known constraints and open questions

- Spotify Web API access rules, rate limits, and available endpoints can change; verify current behavior before relying on any endpoint.
- Native playback via `librespot` is optional and depends on its own upstream stability and Spotify's policies; treat it as best-effort.
- Windows terminal behavior (legacy console vs. Windows Terminal) should be tested separately before releases.

Keep this section updated as questions get resolved.