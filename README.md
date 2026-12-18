<div align="center">

# BoardIt

**Your Raspberry Pi, one click away.**

Find every Raspberry Pi on your network and open it in one window: its screen with mouse and
keyboard, a terminal, files, health and GPIO. No cloud account, no VNC setup, nothing exposed to
the network. Everything runs over SSH on your local network.

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-informational)
![Built with Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB)
![Status](https://img.shields.io/badge/status-early%20development-orange)

**English** · [Русский](README.ru.md)

![BoardIt: the list of boards](docs/screenshots/main.jpg)

</div>

---

## Contents

- [Why BoardIt](#why-boardit)
- [Features](#features)
- [A quick tour](#a-quick-tour)
- [GPIO without burning the board](#gpio-without-burning-the-board)
- [Agents and MCP](#agents-and-mcp)
- [Privacy and safety](#privacy-and-safety)
- [Requirements](#requirements)
- [Build from source](#build-from-source)
- [Project layout](#project-layout)
- [Status and roadmap](#status-and-roadmap)
- [License](#license)

## Why BoardIt

Working with a Raspberry Pi usually means juggling an IP scanner, an SSH client, a VNC viewer,
an SFTP client and a dozen terminal commands just to see whether the board is overheating.
BoardIt puts all of that in one desktop app that knows what a Raspberry Pi is:

- **It finds the board for you.** mDNS, ARP and a subnet sweep, plus the hosts already in your
  `~/.ssh/config`. A green dot means the board answers right now.
- **It shows the board's screen** like a remote-desktop app, even with no monitor plugged in.
- **It explains problems.** When a board is missing, a step-by-step check tells you whether it is
  the network, the name, the address or SSH, and what to do about it.
- **It protects the hardware.** GPIO starts read-only, and every safety check runs before a pin
  is driven.

## Features

| | |
|---|---|
| 🔎 **Discovery** | mDNS, ARP, subnet sweep and `~/.ssh/config`; online status at a glance |
| 🖥️ **Board screen** | Desktop with mouse, keyboard and a shared clipboard; works headless on a virtual 1920×1080 screen |
| ⌨️ **Terminal** | A shell on the board; sessions survive a dropped link (tmux); recordings in asciicast v2 |
| 📁 **Files** | Browse, upload, download, rename, delete; drag and drop; a built-in text editor |
| 🌡️ **Health** | Model, OS, temperature, load, throttling and power problems, memory, disk, Wi-Fi, fan; history and alerts |
| 🔌 **GPIO** | Live 40-pin header, logic analyzer with VCD export, I2C/SPI/UART, wiring advice, gpiozero code, scenarios |
| 🧪 **Virtual board** | Try GPIO circuits and lessons without hardware: press buttons, watch LEDs and servos |
| 🪟 **Split views** | Up to four views side by side, from any boards; the layout is remembered |
| ⚡ **Command palette** | **Ctrl+K** for everything: connect, open a view, run a snippet, open a project |
| 🤖 **MCP server** | Agents such as Claude Code can work with your boards; risky actions are confirmed in the window |
| 🛠️ **Board toolbox** | Services and logs, ports and web panels, camera, Wi-Fi, board settings, apps and Docker, backups, security audit and more |
| 🆕 **New board** | Pre-configures a fresh SD card (user, Wi-Fi, SSH and your key) so the board appears on first boot |

## A quick tour

### Find and connect

Boards you know are listed under **Mine**, boards found on the network under **Nearby**. Press
**Connect** to open one. If a board is missing, **Can't see my board** walks through the network,
the name, the address and SSH, and tells you what to fix. No board yet? **Virtual board** opens a
simulated one, and **Lessons** teach the basics on it.

### Control the board's screen

The **Screen** view shows the board's desktop with mouse and keyboard. Text copied on your
computer can be pasted on the board, and text copied on the board lands in your clipboard.
**View only** turns input off; the picture can be scaled 1:1 or to the window, or go full screen.

No VNC setup and no password: BoardIt starts a private `wayvnc` on the board through the SSH
connection and stops it when you close the view. Nothing is opened to the network. Without a
monitor the desktop runs on a virtual 1920×1080 screen, and if you plug or unplug a monitor,
BoardIt reconnects by itself.

![The board's desktop in BoardIt](docs/screenshots/screen.jpg)

### Terminal, files and health

- **Terminal**: a shell on the board. Ctrl+C copies the selection (otherwise it interrupts) and
  Ctrl+V pastes. With tmux on the board a long command keeps running when the link drops, and you
  come back to the same session.
- **Files**: browse the board, upload and download, create, rename and delete, and edit text files.
- **Health**: model, OS, CPU temperature and load, throttling and power problems, memory, disk,
  Wi-Fi signal and fan, refreshed every few seconds, with history charts and alerts.

![A terminal on the board](docs/screenshots/terminal.jpg)

### Work side by side

Drag a view to the edge of the window, or use the split buttons, to put up to four views next to
each other: the screen of one board beside the terminal of another, GPIO beside the camera.
When a row of tabs gets too narrow, the extra tabs move into a **⋯** menu and come back when
there is room. Save a set of boards, views and commands as a **project** and reopen it in one click.

### The board toolbox

Each board has views for the jobs you would otherwise do in the terminal:

- **Services**: systemd units with start, stop and autostart, a live journal and a process list.
- **Ports**: web panels on the board (Node-RED, Home Assistant, Grafana, Jupyter…) opened through
  an SSH tunnel, even when the port is closed to the network.
- **Camera**: preview, snapshot and recording; Hailo and AI Camera detection.
- **System**: reboot and shut down with a wait for the board to come back, OS updates with progress.
- **Board settings**: interfaces, `config.txt` with a backup and rollback, fan curve, PCIe, boot
  order and EEPROM; Wi-Fi networks; power draw and a stress test; storage health.
- **Apps**: a catalog of one-click installs and a Docker view.
- **Sync & backup**: keep a local folder in sync with the board, back up folders or the whole card.
- **Development**: run a script with live output, attach the VS Code debugger, manage Python
  environments, cross-build on your computer and deploy.
- **Microcontrollers**, **Schedule**, **Plugins**, **Passport** (notes and wiring per board),
  **Assistant** (a local or OpenAI-compatible LLM) and **Peripherals** (sound, HDMI-CEC, Bluetooth).

Not every board has every piece of hardware. A view that needs something missing says so plainly
instead of failing.

### Settings

The ⚙ button opens the settings: language (English or Russian), light or dark theme, accent colour,
interface scale (also Ctrl+= / Ctrl+− / Ctrl+0), start with the system, keep running in the tray,
and update checks. BoardIt remembers the window. Only one copy runs at a time, and the tray icon
lists your boards for a one-click connect.

![Settings](docs/screenshots/settings.jpg)

## GPIO without burning the board

The GPIO view is built so that a mistake in the app cannot damage the board:

- **Read-only until you unlock it.** You see live levels, modes and pulls; driving a pin needs an
  explicit unlock, with a reminder of the limits (3.3 V logic, about 16 mA per pin).
- **System pins stay blocked.** The ID EEPROM pins, pins used by the kernel, pins of enabled
  I2C/SPI/UART buses and pins claimed by a HAT cannot be driven.
- **A pin becomes an output only after a check** that nothing outside is driving it.
- **Outputs fall back to inputs** when the view closes, when the link drops, or when the timer
  you set runs out.
- **Agents ask first.** A pin write from an agent is confirmed in the BoardIt window.

Then the fun part: a **logic analyzer** with zoom, cursors and VCD export for PulseView; an **I2C
scan** that names known chips; a **UART monitor**; a **wiring editor** that picks resistors, warns
about dangerous circuits (a relay or motor straight on a pin) and writes gpiozero code; and
**scenarios** such as "the button on GPIO27 toggles GPIO17". All of it works on the virtual board too.

## Agents and MCP

BoardIt is an MCP server, so Claude Code and other agents can work with your boards: list them,
read their status, run commands, read and write files, take a screenshot of the desktop, drive
GPIO, run snippets and plugins, and more.

1. Turn agents on in **Settings → Agents** and choose what they may do, per board.
2. Add BoardIt to the agent's MCP config:

```json
{ "mcpServers": { "boardit": { "command": "<path to BoardIt>", "args": ["mcp"] } } }
```

The server runs without the window. Risky calls (commands with side effects, writing or deleting
files, driving pins, reboots) need a confirmation in the BoardIt window and are refused when no
window is open. Every call goes into a journal you can review in the settings.

## Privacy and safety

- **Local only.** BoardIt talks to your boards over SSH on your network. There is no BoardIt cloud,
  account or telemetry.
- **Your keys stay yours.** BoardIt uses your SSH keys and `~/.ssh/config`; tokens for
  integrations are kept in the system keychain.
- **Logs are redacted.** Passwords, keys, addresses, board names, user names and Wi-Fi names are
  replaced with placeholders. The **support bundle** shows every file before it is saved.
- **Changes on the board are explicit.** Installing software, editing `config.txt`, changing Wi-Fi
  or rebooting always asks first, and edits to system files keep a backup to roll back to.

## Requirements

- **Your computer:** Windows 10/11, macOS or Linux.
- **The board:** Raspberry Pi OS (Bookworm or newer) with SSH enabled. The **Screen** view needs
  the desktop edition (Wayland, the default); everything else also works on Lite.
- **GPIO:** Pi 5, Pi 4, Pi 3 or Zero 2 with `python3`, `gpiod` and `lgpio`, which ship with
  Raspberry Pi OS.

## Build from source

There are no releases yet. You need Rust (stable), Node.js LTS and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```sh
cd app
npm install
npm run tauri dev        # run the app with hot reload
npm run tauri build      # build an installer
```

Checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && npm run lint && npm run typecheck && npm run i18n:check && npm test
```

The `boardit` command-line tool is handy for debugging: `cargo run -p boardit-cli -- info`.
Set `RUST_LOG=boardit=trace` for verbose logs.

## Project layout

| Path | What it is |
|---|---|
| `app/` | Tauri 2 desktop app: `src-tauri/` in Rust, `src/` in React + TypeScript |
| `crates/boardit-core` | Device model, profiles, settings, logging with secret redaction, app paths |
| `crates/boardit-discovery` | mDNS, ARP and subnet sweep |
| `crates/boardit-ssh` | SSH sessions, `~/.ssh/config`, host keys, SFTP, the remote desktop launcher |
| `crates/boardit-telemetry` | Board health in one command |
| `crates/boardit-diag` | "Can't see my board" diagnostics |
| `crates/boardit-provision` | OS images, SD cards, first-boot settings |
| `crates/boardit-gpio` | Header map, safety rules, wiring advice, the virtual board, VCD |
| `crates/boardit-recipes` | Vetted board scripts with their risk level, and plugins |
| `crates/boardit-mcp` | The MCP server |
| `crates/boardit-cli` | The `boardit` command-line tool |
| `tools/` | Plugin examples and the remote GPIO adapter for gpiozero |

## Status and roadmap

BoardIt is in early development: the features above work and have been tried on a Raspberry Pi 5,
but expect rough edges. Writing a new OS image to a card is experimental. The plan lives in
[docs/PLAN.md](docs/PLAN.md), and changes are listed in [CHANGELOG.md](CHANGELOG.md).

Bug reports are welcome. The **support bundle** (Settings → Support) collects logs and a
diagnostics report with personal data removed, ready to attach to an issue.

## License

[Apache-2.0](LICENSE)
