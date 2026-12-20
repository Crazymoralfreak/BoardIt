# Changelog

## 0.1.4

- Deploy all now leaves the code running. For each Raspberry Pi it asks how: copy only, run now
  (until a reboot) or install as a systemd service that starts with the board; the choice is
  remembered per node. A MicroPython ESP gets `main.py` and is restarted with a soft reboot (it also
  works on the chip's own USB, where the reset line does not reach EN); an Arduino Uno sketch is
  built and flashed with arduino-cli. An ESP can also be bound to its network address and get
  `main.py` over WebREPL.
- Before anything is sent the board is checked: its model, whether I2C/SPI/1-Wire are on, whether
  the I2C sensors answer, whether another program holds the GPIO, whether the ESP port is there.
  Errors need an explicit "deploy anyway".
- What a program needs (Python libraries, MicroPython modules, Arduino core and libraries) is
  read from its code; what is missing is listed and installed only when you tick it (Python into
  the system's own `.venv`).
- Journal tab: the output of every deployed node in one place (service logs from the Pi, the
  ESP's serial port with panics explained), with a filter, pause and save. An error marks its node
  on the canvas. Opening another system or deleting this one stops it and frees the port.
- The inspector shows a deployed node's program: running or not, Stop, Restart, Logs, "Compare
  with the board" (finds files changed by hand), the difference with today's code and "Deploy
  this node".
- Mini-guides: how to deploy to a Pi, how to flash an ESP or Arduino, how to check before
  deploying, safety, connecting a board. A "?" next to the actions opens them on the side; all of
  them are in Lessons and in "⋯ → Guides". The safety guide opens once before the first deploy.
- Checks: each finding has "Why" and a link to its guide; missing ground or supply wires, I2C on
  the wrong pins, unsafe ESP pins and 5 V into a 3.3 V pin have a "Fix" button (with undo).
- Build mode ends with a pre-power checklist made from the circuit (polarity, divider, relay
  supply, flyback diodes, common ground with a 12 V supply); Deploy all reminds you if it is not
  done.
- A five-step tour of the System page for newcomers (again from Lessons).
- Microcontrollers on the Boards page: your saved ESP boards and the ESP ports plugged in now,
  without opening any port. After "Read chip" a board can be saved under a name; it is kept by
  its MAC and found again on whatever COM port it gets (by its USB serial number, or the port it
  was last seen on). Rename, forget, "Open" goes to the ESP page; a port can be marked as one of
  your boards by hand. USB-serial adapters that may be anything (CH340, CP210x) sit folded below.
- An ESP on its own USB changes its COM port when it enters or leaves the bootloader: the ESP
  page waits for it and follows it, and a saved board keeps both ports. When the chip does not
  answer, the page shows how to enter the bootloader with BOOT and RST for this kind of board.
- Questions and messages ("Open COM13?", "Delete…?") are BoardIt's own dialogs instead of the
  system boxes; reading the chip asks once instead of twice.
- A System node can be bound to a saved ESP: Deploy all, the live status and "Compare with the
  board" use the port that board is on now, and the deploy window names the board.
- From a test on real boards: the deploy window connects an offline Pi without leaving System,
  a stopped program has Start, a program's unit name keeps systems with non-Latin names apart,
  an open "Why" stays with its finding, and on an ESP's own USB the Flash tab reminds you to
  press RST if the program did not start again.
- Install MicroPython in one click: the ESP tab finds the chip and, on an ESP32-S3, whether its
  PSRAM is octal (from eFuse), downloads the newest stable build for it from micropython.org,
  erases the flash and writes it at the right address, in one bootloader session.
- Backup, erase and flash show what they are doing: the step, a progress bar (the backup is read
  in pieces to report it, each still checked by MD5), the percentage and the seconds so far,
  in the card the step was started from. A backup is offered in Documents, named after the
  board and the date; a chosen file shows its name, the whole path in a tooltip. The flash
  message names the chip (ESP32-S3, not esp32s3).
- Fixed: the New System window squeezed the canvas into a strip when a system was open; it now
  opens over it. Captions with a path or a count no longer show stray braces. Text fields grow
  only downwards and stay inside their card; long paths in messages wrap.

## 0.1.3

- System panel: drag the splitter above the bottom panel (double-click folds it), or open it to
  the full height; the size is remembered. The toolbar no longer wraps: what does not fit goes
  under "⋯".
- Code tab: a real editor (highlighting, line numbers, search, wrap) with Copy and Save. Edits
  are kept in the system and used by Deploy all; when the wiring changes after an edit, BoardIt
  says so and shows the difference. "Open in VS Code" opens the programs as a folder, or the
  board itself over Remote-SSH. Agents read and change the code over MCP (`system_code_set`).
- Bend points on wires: double-click a wire to add one, drag it, double-click it to remove it.
  Parallel wires keep apart and captions no longer overlap.
- 25 new parts: potentiometer, photoresistor, MQ-2/MQ-135, water level and float sensors, reed
  switch, touch button, slide switch, WS2812 strip, RGB LED, TM1637, LCD 2004, HX711, INA219,
  ADS1115, RC522 RFID, L298N with motors, ULN2003 stepper, fan, 12 V lock, MOSFET module, 12 V
  supply, DS1307, microSD, breadboard. Each one is drawn, emulated, checked and in the code.
- 15 new templates in four groups (home and greenhouse, security, learning, monitoring), each with a
  working diagram, rules and code; the New System window groups them and has a search.
- Canvas: hover or click a pin or wire to light up its whole net; select with a frame or
  Shift-click, move, align, delete, copy and paste with the wires (also between systems).
- Build mode: the wiring as numbered steps, power first, with check marks; a step with an I2C
  sensor can be checked on the bound board with a bus scan.
- Breadboard: parts plugged into its holes join through its rows and rails, in checks,
  emulation and code.
- Emulation: sensor scenarios (ramp, day curve, steps, noise), speed up to ×1000, and graphs of
  pin levels and sensor values; switches and RFID cards are worked from the canvas.
- Rules without code: "When → If → Do" cards, with conditions (sensor, pin level, time of day),
  RFID cards, PWM, strip colour and stepper actions.
- Wokwi: open a Wokwi `diagram.json` (with its sketch or `main.py`) as a system, and save an
  ESP32 or Arduino Uno with its parts as a Wokwi project to run the real firmware there.
- Deploy history: Deploy all keeps what went where; Versions shows it, compares the code with
  today's and puts an earlier version back after a confirmation.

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
