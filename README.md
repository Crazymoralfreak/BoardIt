# BoardIt

Desktop app that finds Raspberry Pi boards on your network and connects to them in one click:
terminal, files, telemetry and board setup, with no cloud. Windows, macOS and Linux.

Status: early development. See [docs/PLAN.md](docs/PLAN.md) for the plan.

## Layout

- `crates/boardit-core` — device model, logging with secret redaction, app paths
- `crates/boardit-cli` — `boardit` command-line tool (debugging and automation)
- `app/` — Tauri 2 desktop app (`src-tauri/` in Rust, `src/` in React + TypeScript)

## Development

Prerequisites: Rust (stable), Node.js LTS, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```sh
cd app
npm install
npm run tauri dev        # run the app with hot reload
```

```sh
cargo test --workspace                                # Rust tests
cargo clippy --workspace --all-targets -- -D warnings  # lints
cargo run -p boardit-cli -- info                       # CLI
```

Set `RUST_LOG=boardit=trace` for verbose logs.

## License

[Apache-2.0](LICENSE)
