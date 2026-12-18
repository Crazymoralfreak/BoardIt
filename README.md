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

### Work side by side

Drag a tab to the edge of the window, or use the split buttons, to put up to four views next to
each other: the screen of one board beside the terminal of another, GPIO beside the camera.
The layout is remembered. **Ctrl+K** opens the command palette: connect, open a view in a split,
run a snippet, reboot, switch project and more.

### GPIO without burning the board

The **GPIO** tab shows the 40-pin header live. Pins are read-only until you unlock control; system
pins and pins of enabled buses stay blocked, a pin becomes an output only after a check that
nothing outside drives it, and every output returns to input when the tab closes or the link
drops. There is also a logic analyzer (VCD export for PulseView), I2C/SPI/UART tools, a wiring
editor that picks resistors and warns about dangerous circuits and writes gpiozero code, and pin
scenarios. Try it all on the **virtual board** first, or follow the built-in **lessons**.

### More for the board

Services and logs, web panels through an SSH tunnel, camera (with Hailo / AI Camera detection),
reboot and OS updates, snippets, folder sync, state history with alerts, backups, HAT and sensor
detection, security audit, board settings (interfaces, `config.txt`, fan, EEPROM), Wi-Fi, power
and stress test, storage health, an app catalog and Docker, Tailscale, a UART rescue console,
microcontroller flashing, the Pi 5 clock and timed wake-up, kiosk mode, a task scheduler,
MQTT / Home Assistant / Telegram, scripts with a debugger, Python environments, cross-builds,
projects, sound from the board, HDMI-CEC, Bluetooth, card protection (read-only overlay, journal
in RAM, watchdog), a wall of all boards' screens, terminal recordings (asciicast) and plugins.

### Agents (MCP)

BoardIt is also an MCP server for Claude Code and other agents. Turn it on in
**Settings → Agents**, choose what agents may do, and add this to the agent's MCP config:

```json
{ "mcpServers": { "boardit": { "command": "<path to BoardIt>", "args": ["mcp"] } } }
```

Risky calls (commands with side effects, writing files, driving pins, reboots) are confirmed in
the BoardIt window; with no window open they are refused.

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
- `crates/boardit-gpio` — header map, GPIO safety rules, wiring advice, virtual board, VCD
- `crates/boardit-recipes` — vetted board scripts (with their risk level) and plugins
- `crates/boardit-mcp` — MCP server for agents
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
