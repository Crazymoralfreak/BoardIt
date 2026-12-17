# BoardIt

Desktop app that finds Raspberry Pi boards on your network and connects to them in one click:
the board's screen with mouse and keyboard, a terminal, files, health, and new-board setup.
Everything goes over SSH on your local network, with no cloud account. Windows, macOS and Linux.

Status: early development. See [docs/PLAN.md](docs/PLAN.md) for the plan.

## Using BoardIt

### Find your board

BoardIt lists boards it already knows under **Мои** (including hosts from your `~/.ssh/config`)
and boards it finds on the network under **Рядом**. A green dot means the board answers right now.
Press **Подключиться** to open it. If a board is missing, **Не вижу плату** runs a step-by-step
check of the network, the name, the address and SSH, and tells you what to fix.

![Board list](docs/screenshots/main.jpg)

### Control the board's screen

The **Экран** tab shows the board's desktop with mouse and keyboard, like a remote-desktop app.
Text you copy on your computer can be pasted on the board (Ctrl+V, or Ctrl+Shift+V in a terminal),
and text copied on the board lands in your clipboard. **Только просмотр** turns input off,
**1:1 / По окну** switches scaling, **Во весь экран** fills your monitor.

No VNC setup or password is needed: BoardIt starts a private `wayvnc` on the board through the
SSH connection and stops it when you close the tab. Nothing is opened to the network. The board
needs Raspberry Pi OS with the desktop (Bookworm or newer, Wayland, which is the default); a Lite
image has no desktop to show.

It works without a monitor plugged into the board too: the desktop then runs on a virtual
1920×1080 screen. If you plug or unplug the monitor while the tab is open, the picture drops for
a second and BoardIt reconnects by itself.

![Board screen](docs/screenshots/screen.jpg)

### Terminal, files and health

- **Терминал** — a shell on the board. Ctrl+C copies selected text (otherwise interrupts),
  Ctrl+V pastes.
- **Файлы** — browse the board, upload and download files, create, rename and delete.
- **Состояние** — model, OS, CPU temperature and load, throttling and power problems, memory,
  disk, Wi-Fi signal and fan, refreshed every 5 seconds.

![Terminal](docs/screenshots/terminal.jpg)

### Set up a new board

**Новая плата** downloads Raspberry Pi OS, writes it to an SD card and pre-configures the user,
Wi-Fi and SSH, so the board shows up in BoardIt on first boot.

### Settings

The ⚙ button opens settings: language (Russian or English), light or dark theme, accent colour,
interface scale (also Ctrl+= / Ctrl+− / Ctrl+0), start with the system, keep running in the tray
when the window is closed, and update checks. BoardIt remembers the window size and position.
Only one copy runs at a time: starting it again brings the open window to the front.
The tray icon lists your boards for a one-click connect.

![Settings](docs/screenshots/settings.jpg)

## Layout

- `crates/boardit-core` — device model, profiles, logging with secret redaction, app paths
- `crates/boardit-discovery` — mDNS, ARP and subnet sweep to find boards
- `crates/boardit-ssh` — SSH sessions, `~/.ssh/config`, host keys, SFTP, remote desktop launcher
- `crates/boardit-telemetry` — board health in one command
- `crates/boardit-diag` — "can't see my board" diagnostics
- `crates/boardit-provision` — OS images, SD card writing, first-boot settings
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
