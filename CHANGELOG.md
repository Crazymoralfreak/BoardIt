# Changelog

## 0.1.2

- System canvas redrawn: the Layout view shows boards and parts as they look, at their real
  size, with pins in the order of the real header (part drawings from Wokwi Elements, MIT, and
  our own). Pin names sit next to the pins in use; "All labels" shows the rest.
- Wires run straight and at right angles, round parts and captions, and never across another
  pin; links to services join boards from above.
- "Power as labels" swaps supply and ground wires for +5V / GND symbols at the pins.
- "Arrange" lays a system out again; parts turn by 90° (button in the inspector, or R).
- The dotted background covers the whole canvas at any zoom.
- Real header pinouts for ESP32 DevKitC, ESP32-S3, ESP32-C3 and Raspberry Pi Pico.
- A lit LED glows in the emulation; the Blocks view says how many wires join two parts.
- Board list: each board says plainly whether it is online, offline or has SSH off, and offers
  the matching action ("Check connection", "How to turn on SSH") instead of a bare "Why?".
- Systems saved by 0.1.1 are arranged anew when opened (file format 2).

## 0.1.1

- More boards: every Raspberry Pi (5, 4, 400, 500, 3, Zero 2 W, Compute Module 4/5),
  NVIDIA Jetson, other Linux single-board computers (Orange Pi, Radxa Rock, …) and any Linux
  machine over SSH. BoardIt detects the model and shows what it can do; a feature the board
  lacks stays visible, greyed out, with the reason ("Raspberry Pi 5 only").
- GPIO header maps per model; on a board without a known map the lines are read-only.
  Jetson: GPU and power rails in the health view and the power mode (nvpmodel), with
  confirmation. The board's screen also works on X11 desktops (through x11vnc).
- ESP: ESP32 boards over USB to the PC: chip details, flashing, erasing and backing up
  flash without Python, a serial monitor that decodes crashes. MicroPython: install it, REPL,
  files on the board, run a script, live GPIO. ESP on Wi-Fi: found on the network, logs and
  updates over the air. Building Arduino and PlatformIO projects with tools already on the PC.
  MCP tools for ESP.
- System canvas: put boards, ESPs, parts (buttons, LEDs, relays, sensors, displays,
  power) and services (MQTT broker, Home Assistant, Telegram) on one canvas, connect them with
  wires and links (Wi-Fi, MQTT, USB, Bluetooth, UART, Ethernet).
- System: wiring checks — 5 V on a 3.3 V pin, shorts, two outputs on one wire, no common ground,
  I2C address clashes, pin and supply current, battery time, ESP strapping pins.
- System: emulation — press buttons, move sensor sliders, watch levels go along wires and messages
  go over links; rules "when … then …" set what each board does; event log and VCD export.
- System: bind nodes to real boards: live pin levels and temperature, I2C scan suggests parts.
- System: code for every board (Python with gpiozero, MicroPython, Arduino) and deploy it to all
  bound boards with one confirmation.
- System: parts list (CSV), SVG / PNG export, a printable passport, version history and comparison,
  templates (weather station, smart relay, watering, alarm) and lessons on the canvas.
- Agents can build and check systems over MCP.
- New app icon and installer artwork (Windows setup and MSI).
- `BOARDIT_DATA_DIR` runs BoardIt on a separate data folder, for demos and screenshots.
- Verified on a Raspberry Pi 5 and in emulation. Jetson, other SBCs, the X11 screen and ESP
  hardware were checked against recorded outputs and stubs only: please report what you see
  on real hardware.

## 0.1.0

- Finds Raspberry Pi boards on the local network and connects in one click.
- Terminal, files, board health and the board's screen with mouse, keyboard and clipboard.
- "Can't see my board" network diagnostics and the "New board" first-boot setup.
- Settings: language (Russian, English), theme and accent colour, interface scale
  (Ctrl + = / − / 0), tray, start with the system, one running copy, remembered window.
- Updates, side-by-side views (split), command palette (Ctrl + K) and projects; tabs that do
  not fit move into a "⋯" menu.
- GPIO with strict safety: live header, logic analyzer, buses, wiring and code, scenarios,
  virtual board and lessons.
- MCP server for agents, with risky actions confirmed in the window.
- Services, logs, ports, camera, power, snippets, sync, history and alerts, backups, sensors,
  security audit, board settings, Wi-Fi, storage, app catalog, UART, microcontrollers, RTC,
  kiosk, scheduler, MQTT / Home Assistant / Telegram, scripts and debugger, Python packages,
  cross-builds, sound, HDMI-CEC, Bluetooth, AI accelerators, card protection, screen wall,
  terminal recordings, shared access and phone remote, plugins and a support bundle.
