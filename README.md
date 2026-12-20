<div align="center">

# BoardIt

**Your Raspberry Pi, Jetson and ESP, one click away.**

Find every Raspberry Pi and other single-board computer on your network and open it in one
window: its screen with mouse and keyboard, a terminal, files, health and GPIO. Flash and talk to
ESP32 boards, and put boards, ESPs and parts together on the System canvas to check and emulate a
whole product. No cloud account, no VNC setup, nothing exposed to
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
- [Supported boards](#supported-boards)
- [ESP](#esp)
- [The System canvas](#the-system-canvas)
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
| 🧩 **System canvas** | Boards, ESPs, parts and services wired together: checks, emulation, code for every board, deploy |
| 📟 **ESP** | ESP32 over USB or Wi-Fi: flash, serial monitor, MicroPython, OTA, Arduino and PlatformIO builds |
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

![The GPIO header of a virtual Raspberry Pi: live levels, pin details, outputs locked](docs/screenshots/gpio.jpg)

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

## Supported boards

| Board | What works |
|---|---|
| Raspberry Pi 5, 500, CM5 | Everything, including the power readout, the fan curve, the RTC, PCIe and EEPROM settings |
| Raspberry Pi 4, 400, CM4, 3, Zero 2 W | Everything except what the model lacks: such cards stay greyed out with the reason |
| NVIDIA Jetson (Orin Nano and others) | Terminal, files, health with GPU and power rails, the power mode (nvpmodel), GPIO with the Jetson header map |
| Other Linux single-board computers (Orange Pi, Radxa Rock, …) | Terminal, files, health, services, Docker; GPIO lines are read-only unless BoardIt knows the header |
| Any Linux machine over SSH | Terminal, files, services, Docker, the scheduler, health and MCP |
| ESP32, ESP32-S3, ESP32-C3, ESP8266 | Over USB or Wi-Fi, see [ESP](#esp) |

BoardIt reads the model from the board itself, so there is nothing to choose. The board's screen
works on Wayland (Raspberry Pi OS) and on X11 desktops, through `x11vnc` on the board.

## ESP

Plug an ESP into your computer and it shows up under **Microcontrollers** on the Boards page and
on the **ESP** page. After "Read chip" you can save it under a name: BoardIt keeps it by its MAC
and finds it again on whatever COM port it gets, without opening the port, and a System node can
be bound to it.

![The ESP page: ports, chip details, flashing and MicroPython](docs/screenshots/esp.jpg)

- **Chip details, flashing, erasing and backing up flash** without Python or esptool: BoardIt
  checks that the image matches the chip before writing it.
- **Serial monitor** with reset, speed and crash decoding (backtrace addresses become
  function names when the firmware's ELF file and the toolchain's `addr2line` are at hand).
- **MicroPython**: install it, a REPL in the terminal, the board's files in the file manager,
  run a script, and a live GPIO view that keeps the flash and strapping pins out of reach.
- **On Wi-Fi**: ESPHome, Arduino OTA, WebREPL and Tasmota devices are found on the network;
  read their logs and update them over the air.
- **Arduino and PlatformIO**: build a sketch or a project with `arduino-cli` or `pio` already
  installed on your PC, then upload it over USB or OTA.

Opening a serial port resets most ESP boards, and writing flash replaces what is on it: BoardIt
asks before both.

## The System canvas

**System** is a canvas for a whole product: boards, ESPs, parts and services on one sheet.

![The System canvas: a button on a Raspberry Pi switches a relay on an ESP32 over MQTT](docs/screenshots/system.jpg)

- **Build it.** Drag Raspberry Pi, Jetson, ESP32, Pico or Arduino boards, buttons, LEDs, relays,
  servos, pumps, sensors (BME280, DHT22, PIR, HC-SR04, DS18B20, soil moisture), displays, power
  supplies and batteries, an MQTT broker, Home Assistant or Telegram. Draw wires from pin to pin
  and links for Wi-Fi, MQTT, USB, Bluetooth, UART and Ethernet. Two views of the same system:
  **Layout** with every pin and **Blocks** with nodes and links only. Plug parts into a
  breadboard; double-click a wire to add a bend you can drag aside; select with a frame, copy
  and paste with the wires, and hover a pin to light up its whole net.
- **Check it.** BoardIt flags 5 V on a 3.3 V pin, shorts, two outputs on one wire, a missing
  common ground, I2C address clashes, pin and total current, the power-supply budget and battery
  time, and ESP strapping pins, right on the canvas. Each finding says **why** it is dangerous,
  links to a guide and, where BoardIt can do it itself, offers **Fix**: add the missing ground,
  move a wire to a safe pin, put a level divider in front of a 3.3 V input. Fixes can be undone.
- **Emulate it.** Press buttons with the mouse, move sensor sliders and watch levels travel
  along wires and messages along links. What each board does is set by rules: "when GPIO17
  falls, publish `toggle` to `home/relay`", built as "When → If → Do" cards without code.
  Sensors can follow a scenario (a day, steps, noise), time can run 1000× faster, and graphs
  show pin levels and readings. The event log exports to VCD.
- **Connect real boards.** Bind a node to a connected board or an ESP port: the canvas shows
  live pin levels and temperature, and an I2C scan offers to add the sensors it finds.
- **Ship it.** BoardIt writes the code for every board from the diagram (Python with gpiozero,
  MicroPython or Arduino, with pins and MQTT topics filled in). Edit it in the built-in editor
  or open it in VS Code (also on the board itself over Remote-SSH). **Build** mode walks you
  through the wiring step by step and ends with a checklist to go through before power goes on.
- **Learn as you go.** A **?** next to Deploy all, Emulation, the checks, Build and the ESP
  tools opens a short guide beside the canvas: how to upload code to a Raspberry Pi, how to
  flash an ESP or an Arduino, how to check a system before uploading, safety when wiring, and
  the first connection of a board. All guides are under **Guides**; a five-step tour shows a
  newcomer around the canvas the first time.
- **Wokwi.** Open a Wokwi project (`diagram.json`) as a system, and save an ESP32 or an Arduino
  Uno with its parts as a Wokwi project to try the real firmware in its simulator.
- **Document it.** Parts list with CSV export, SVG and PNG export, a printable passport,
  version history with a comparison, 19 ready-made templates in four groups (smart greenhouse,
  thermostat, RFID lock, gas alarm, traffic light, scales, robot car, power meter and more) and
  lessons that check what you built.

### Upload the code and run it

**Deploy all** turns the diagram into running boards, the way the Arduino IDE does for one
board.

![Deploy all: checks for an ESP32 bound over Wi-Fi, a missing MicroPython module to install](docs/screenshots/deploy.jpg)

- **Raspberry Pi and Linux boards.** For each board you choose: only copy the program, run it
  now, or install it as a service that starts with the board and restarts after a crash. The
  inspector of the node then shows its state, with Stop, Restart and Logs.
- **ESP with MicroPython** gets `main.py` and a restart, over USB or over Wi-Fi (WebREPL; the
  password is asked each time and never saved). **Arduino Uno and ESP sketches** are compiled and
  flashed with `arduino-cli`.
- **Checked first.** Before anything is written, BoardIt compares the diagram with the real
  board: the board model, I2C, SPI and 1-Wire turned on, the I2C sensors present on the bus,
  GPIOs not taken by another program, the ESP port in place. Errors need an explicit "upload
  anyway".
- **What is missing, with your consent.** Python libraries go into the system's own virtual
  environment on the board, MicroPython modules are installed with `mip`, Arduino cores and
  libraries with `arduino-cli`. Nothing is installed without a tick.
- **Watch it run.** The **Journal** tab shows the output of every board at once: service logs
  from the Pi, the ESP port with panics explained, filtered by node. A line with an error marks
  its node on the canvas.
- **Know what is on the board.** BoardIt remembers what it uploaded. When the diagram or the
  file on the board changes, the node is marked as out of date, with the difference and an
  upload of that one node.

![Before the power goes on: a checklist built from the greenhouse diagram](docs/screenshots/checklist.jpg)

![A finding with Why, a guide and Fix; the guide stays open beside the canvas](docs/screenshots/checks-guide.jpg)

Systems are plain `*.boardit-system.json` files, so they fit in git, and agents can build and
check them over MCP (`system_new`, `system_add_node`, `system_connect`, `system_check`,
`system_simulate`, `system_code`, …).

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
- **The board:** Raspberry Pi OS (Bookworm or newer) or another Linux with SSH enabled. The
  **Screen** view needs a desktop (Wayland, or X11 with `x11vnc`); everything else also works
  without one. See [Supported boards](#supported-boards).
- **GPIO:** `python3` and `gpiod` on the board (`lgpio` too on a Raspberry Pi); Raspberry Pi OS
  ships them.
- **ESP:** a USB cable (and the CP210x or CH340 driver on Windows if the port does not appear).

## Build from source

Installers are on the [Releases](https://github.com/Crazymoralfreak/BoardIt/releases) page.
To build it yourself you need Rust (stable), Node.js LTS and the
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
| `crates/boardit-esp` | ESP: serial ports, flashing, MicroPython raw REPL, network discovery, OTA, builds |
| `crates/boardit-system` | The System canvas: parts library, checks, emulator, code generation, templates |
| `crates/boardit-mcp` | The MCP server |
| `crates/boardit-cli` | The `boardit` command-line tool |
| `tools/` | Plugin examples and the remote GPIO adapter for gpiozero |

## Status and roadmap

BoardIt is in early development: the features above work and have been tried on a Raspberry Pi 5,
but expect rough edges. Jetson, other boards, the X11 screen and ESP hardware have so far been
checked only against recorded outputs and in emulation: reports from real hardware help a lot. Writing a new OS image to a card is experimental. The plan lives in
[docs/PLAN.md](docs/PLAN.md), and changes are listed in [CHANGELOG.md](CHANGELOG.md).

Bug reports are welcome. The **support bundle** (Settings → Support) collects logs and a
diagnostics report with personal data removed, ready to attach to an issue.

## License

[Apache-2.0](LICENSE)

Part drawings on the System canvas come from [Wokwi Elements](https://github.com/wokwi/wokwi-elements)
(MIT License, © Uri Shaked); the boards are drawn by BoardIt.
