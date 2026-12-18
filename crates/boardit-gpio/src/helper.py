#!/usr/bin/env python3
"""BoardIt GPIO helper. Runs on the board over an SSH exec channel and speaks
JSON lines: requests on stdin, replies and events on stdout.

Safety rules kept here, whatever the app asks:
  * lines 0/1 (HAT EEPROM), lines used by the kernel or another program, and
    lines switched to another function (I2C, SPI, UART, PWM...) are locked;
  * before a line becomes an output it is probed: with the pull-up and then
    the pull-down on, a free line follows the pull; a line that does not is
    driven from outside and is refused (a short circuit otherwise);
  * an output starts at the level the line already has;
  * every output has a deadline and goes back to input when it passes;
  * if the app stops talking (no message for WATCHDOG_S) or stdin closes,
    every line this helper took is set back to input and released.
"""
import base64, fcntl, json, os, select, subprocess, sys, termios, threading, time

try:
    import lgpio
except ImportError:  # reported in the hello message
    lgpio = None
try:
    import gpiod
except ImportError:
    gpiod = None

WATCHDOG_S = 15.0
MAX_EVENTS = 200_000
MAX_CAPTURE_MS = 10_000
CHIP_LABELS = ("pinctrl-rp1", "pinctrl-bcm2711", "pinctrl-bcm2835")

# Boards other than a Raspberry Pi: the app passes which gpiochip line each header pin is,
# as {"label": ..., "lines": {"<pin>": [chip, line]}}. Without it the helper looks for the
# Raspberry Pi GPIO chip and uses BCM numbers 0..27 on it.
try:
    PIN_MAP = json.loads(base64.b64decode(os.environ.get("BOARDIT_GPIO_MAP_B64") or "") or b"null")
except ValueError:
    PIN_MAP = None

out_lock = threading.Lock()


def send(obj):
    with out_lock:
        sys.stdout.write(json.dumps(obj, separators=(",", ":")) + "\n")
        sys.stdout.flush()


def find_chip():
    for n in range(0, 16):
        path = f"/sys/bus/gpio/devices/gpiochip{n}"
        try:
            with open(f"/dev/gpiochip{n}", "rb"):
                pass
        except OSError:
            continue
        label = ""
        if gpiod is not None:
            try:
                with gpiod.Chip(f"/dev/gpiochip{n}") as c:
                    label = c.get_info().label
            except Exception:
                label = ""
        if label in CHIP_LABELS:
            return n, label
    return None, ""


def pinctrl():
    """Function, pull and level of every header line, as pinctrl reports them."""
    out = {}
    try:
        text = subprocess.run(
            ["pinctrl", "get", "0-27"], capture_output=True, text=True, timeout=3
        ).stdout
    except Exception:
        return out
    for line in text.splitlines():
        # " 4: ip    pu | hi // GPIO4 = input"
        try:
            head, _, rest = line.partition("//")
            num, _, cfg = head.partition(":")
            left, _, level = cfg.partition("|")
            parts = left.split()
            func = parts[0] if parts else "no"
            pull = parts[1] if len(parts) > 1 else "pn"
            name = rest.split("=")[1].strip() if "=" in rest else func
            out[int(num)] = {
                "func": func,
                "pull": pull,
                "level": {"hi": 1, "lo": 0}.get(level.strip()),
                "desc": name,
            }
        except (ValueError, IndexError):
            continue
    return out


def by_chip(lines):
    """{chip: [(pin, line), ...]} so each chip is opened once."""
    out = {}
    for pin, (chip, line) in lines.items():
        out.setdefault(chip, []).append((pin, line))
    return out


def consumers(lines):
    used = {}
    if gpiod is None:
        return used
    for chip, pins in by_chip(lines).items():
        try:
            with gpiod.Chip(f"/dev/gpiochip{chip}") as c:
                for pin, line in pins:
                    info = c.get_line_info(line)
                    if info.used:
                        used[pin] = info.consumer or "kernel"
        except Exception:
            pass
    return used


def line_funcs(lines):
    """What pinctrl reports on a Pi, read from the GPIO character device on other boards."""
    out = {}
    if gpiod is None:
        return out
    for chip, pins in by_chip(lines).items():
        try:
            with gpiod.Chip(f"/dev/gpiochip{chip}") as c:
                for pin, line in pins:
                    info = c.get_line_info(line)
                    output = str(info.direction).upper().endswith("OUTPUT")
                    bias = str(info.bias).upper()
                    out[pin] = {
                        "func": "op" if output else "ip",
                        "pull": "pu" if bias.endswith("PULL_UP") else "pd" if bias.endswith("PULL_DOWN") else "pn",
                        "level": None,
                        "desc": info.name or f"gpiochip{chip}:{line}",
                    }
        except Exception:
            pass
    return out


class Helper:
    def __init__(self):
        self.pi = PIN_MAP is None
        if self.pi:
            chip_no, self.label = find_chip()
            self.lines = {p: (chip_no, p) for p in range(0, 28)} if chip_no is not None else {}
        else:
            self.label = str(PIN_MAP.get("label") or "gpiochip")
            self.lines = {int(k): (int(v[0]), int(v[1])) for k, v in PIN_MAP.get("lines", {}).items()}
        self.pins = sorted(self.lines)
        self.handles = {}
        self.h = None
        if lgpio is not None and self.lines:
            try:
                for chip in {c for c, _ in self.lines.values()}:
                    self.handles[chip] = lgpio.gpiochip_open(chip)
                self.h = self.handles
            except Exception:
                self.h = None
        # pin -> {"mode": "in"|"out"|"pwm", "pull":..., "deadline": t or None}
        self.owned = {}
        self.watch = set()
        self.levels = {}
        self.funcs = {}
        self.used = {}
        self.last_msg = time.monotonic()
        self.uart_fd = None
        self.lock = threading.RLock()
        self.capturing = False

    def hl(self, pin):
        """(lgpio chip handle, line offset) of a header pin."""
        chip, line = self.lines[pin]
        return self.handles[chip], line

    # ---- state ----
    def locked_reason(self, pin):
        if self.pi and pin in (0, 1):
            return "eeprom"
        if pin in self.used and pin not in self.owned and pin not in self.watch:
            return "used:" + self.used[pin]
        f = self.funcs.get(pin, {}).get("func", "no")
        if f.startswith("a") and pin not in self.owned and pin not in self.watch:
            return "func:" + self.funcs[pin].get("desc", f)
        return None

    def refresh(self):
        self.funcs = pinctrl() if self.pi else line_funcs(self.lines)
        self.used = consumers(self.lines)
        if not getattr(self, "boot_pull", None):
            self.boot_pull = {
                p: {"pu": "up", "pd": "down", "pn": "none"}.get(f.get("pull", ""), None)
                for p, f in self.funcs.items()
            }

    def state(self):
        pins = []
        for pin in self.pins:
            f = self.funcs.get(pin, {})
            o = self.owned.get(pin)
            pins.append(
                {
                    "pin": pin,
                    "func": f.get("func", "no"),
                    "desc": f.get("desc", ""),
                    "pull": (o or {}).get("pull") or f.get("pull", "pn"),
                    "level": self.levels.get(pin, f.get("level")),
                    "mode": o["mode"] if o else None,
                    "deadline": round(o["deadline"] - time.monotonic(), 1)
                    if o and o.get("deadline")
                    else None,
                    "duty": o.get("duty") if o else None,
                    "freq": o.get("freq") if o else None,
                    "locked": self.locked_reason(pin),
                }
            )
        return {"chip": self.label, "lgpio": self.h is not None, "pi": self.pi, "pins": pins}

    # ---- lines ----
    def pull_flag(self, pull):
        return {
            "up": lgpio.SET_PULL_UP,
            "down": lgpio.SET_PULL_DOWN,
            "none": lgpio.SET_PULL_NONE,
        }.get(pull, 0)

    def claim_input(self, pin, pull=None):
        try:
            lgpio.gpio_free(*self.hl(pin))
        except Exception:
            pass
        lgpio.gpio_claim_input(*self.hl(pin), self.pull_flag(pull) if pull else 0)

    def watch_free_lines(self):
        """Read-only view: free plain lines are watched as inputs with their pull kept."""
        if self.h is None:
            return
        for pin in self.pins:
            if pin in self.owned or pin in self.watch or self.locked_reason(pin):
                continue
            f = self.funcs.get(pin, {}).get("func", "no")
            if f not in ("no", "ip"):
                continue  # an output left by someone else: leave it alone
            try:
                lgpio.gpio_claim_input(*self.hl(pin), 0)
                self.watch.add(pin)
            except Exception:
                pass

    def probe(self, pin):
        """True when something outside drives the line (it ignores both pulls)."""
        self.claim_input(pin, "up")
        time.sleep(0.003)
        up = lgpio.gpio_read(*self.hl(pin))
        self.claim_input(pin, "down")
        time.sleep(0.003)
        down = lgpio.gpio_read(*self.hl(pin))
        # Back to the pull the line had before the probe.
        orig = self.funcs.get(pin, {}).get("pull", "pn")
        self.claim_input(pin, {"pu": "up", "pd": "down"}.get(orig, "none"))
        return {"external": not (up == 1 and down == 0), "up": up, "down": down}

    def to_input(self, pin):
        try:
            if self.owned.get(pin, {}).get("mode") == "pwm":
                lgpio.tx_pwm(*self.hl(pin), 0, 0)
            self.claim_input(pin, getattr(self, "boot_pull", {}).get(pin))
            self.watch.add(pin)
        except Exception:
            pass
        self.owned.pop(pin, None)

    def release_all(self):
        for pin in list(self.owned):
            self.to_input(pin)
        for pin in list(self.watch):
            try:
                # Leave every line with the pull it had before BoardIt touched it.
                self.claim_input(pin, getattr(self, "boot_pull", {}).get(pin))
                lgpio.gpio_free(*self.hl(pin))
            except Exception:
                pass
        self.watch.clear()

    def check_free(self, pin):
        if pin not in self.lines:
            raise ValueError("bad_pin")
        reason = self.locked_reason(pin)
        if reason:
            raise ValueError("locked:" + reason)
        if self.h is None:
            raise ValueError("no_lgpio")

    def op_output(self, pin, value, timeout_s):
        self.check_free(pin)
        if self.owned.get(pin, {}).get("mode") not in ("out", "pwm"):
            p = self.probe(pin)
            if p["external"]:
                return {"ok": False, "error": "driven", "probe": p}
        level = int(value) if value is not None else lgpio.gpio_read(*self.hl(pin))
        lgpio.gpio_free(*self.hl(pin))
        lgpio.gpio_claim_output(*self.hl(pin), level, 0)
        self.watch.discard(pin)
        deadline = time.monotonic() + max(1.0, min(float(timeout_s), 3600.0))
        self.owned[pin] = {"mode": "out", "pull": "pn", "deadline": deadline}
        self.levels[pin] = level
        return {"ok": True, "level": level}

    def op_write(self, pin, value):
        o = self.owned.get(pin)
        if not o or o["mode"] != "out":
            return {"ok": False, "error": "not_output"}
        lgpio.gpio_write(*self.hl(pin), 1 if value else 0)
        self.levels[pin] = 1 if value else 0
        return {"ok": True}

    def op_pwm(self, pin, freq, duty):
        o = self.owned.get(pin)
        if not o or o["mode"] not in ("out", "pwm"):
            return {"ok": False, "error": "not_output"}
        freq = max(0.1, min(float(freq), 10000.0))
        duty = max(0.0, min(float(duty), 100.0))
        lgpio.tx_pwm(*self.hl(pin), freq, duty)
        o.update(mode="pwm", freq=freq, duty=duty)
        return {"ok": True}

    def op_input(self, pin, pull):
        self.check_free(pin)
        if pin in self.owned and self.owned[pin]["mode"] == "pwm":
            lgpio.tx_pwm(*self.hl(pin), 0, 0)
        self.claim_input(pin, pull)
        self.watch.discard(pin)
        self.owned[pin] = {"mode": "in", "pull": {"up": "pu", "down": "pd"}.get(pull, "pn")}
        return {"ok": True}

    def op_capture(self, pins, ms):
        ms = max(10, min(int(ms), MAX_CAPTURE_MS))
        events, initial = [], {}
        cbs = []
        for pin in pins:
            if pin not in self.lines or (self.locked_reason(pin) and pin not in self.owned):
                continue
            if self.owned.get(pin, {}).get("mode") in ("out", "pwm"):
                continue  # our own outputs are not watched
            try:
                h, line = self.hl(pin)
                lgpio.gpio_free(h, line)
                o = self.owned.get(pin)
                pull = {"pu": "up", "pd": "down", "pn": "none"}.get((o or {}).get("pull", ""))
                lgpio.gpio_claim_alert(h, line, lgpio.BOTH_EDGES, self.pull_flag(pull) if pull else 0)
                initial[pin] = lgpio.gpio_read(*self.hl(pin))

                def cb(chip, gpio, level, tick, events=events, pin=pin):
                    if level < 2 and len(events) < MAX_EVENTS:
                        events.append((tick, pin, level))

                cbs.append(lgpio.callback(h, line, lgpio.BOTH_EDGES, cb))
            except Exception:
                continue
        start = time.monotonic_ns()
        time.sleep(ms / 1000.0)
        for c in cbs:
            c.cancel()
        for pin in initial:
            try:
                o = self.owned.get(pin)
                pull = {"pu": "up", "pd": "down", "pn": "none"}.get((o or {}).get("pull", ""))
                self.claim_input(pin, pull)
                if pin not in self.owned:
                    self.watch.add(pin)
            except Exception:
                pass
        events.sort()
        t0 = events[0][0] if events else 0
        return {
            "ok": True,
            "start": start,
            "ms": ms,
            "initial": initial,
            "events": [[t, p, l] for t, p, l in events],
            "truncated": len(events) >= MAX_EVENTS,
            "t0": t0,
        }

    # ---- buses ----
    def op_i2c_scan(self, bus):
        path = f"/dev/i2c-{int(bus)}"
        if not os.path.exists(path):
            return {"ok": False, "error": "no_bus"}
        found = []
        fd = os.open(path, os.O_RDWR)
        try:
            for addr in range(0x08, 0x78):
                try:
                    fcntl.ioctl(fd, 0x0703, addr)  # I2C_SLAVE
                    os.read(fd, 1)
                    found.append(addr)
                except OSError:
                    pass
        finally:
            os.close(fd)
        return {"ok": True, "found": found}

    def op_buses(self):
        def ls(prefix):
            try:
                return sorted(d for d in os.listdir("/dev") if d.startswith(prefix))
            except OSError:
                return []

        return {
            "ok": True,
            "i2c": ls("i2c-"),
            "spi": ls("spidev"),
            "serial": [d for d in ("serial0", "serial1", "ttyAMA0", "ttyAMA10", "ttyS0", "ttyTHS0", "ttyTHS1", "ttyS1", "ttyS2") if os.path.exists("/dev/" + d)],
            "w1": sorted(os.listdir("/sys/bus/w1/devices")) if os.path.isdir("/sys/bus/w1/devices") else [],
        }

    def op_uart_open(self, dev, baud):
        self.op_uart_close()
        rates = {9600: termios.B9600, 19200: termios.B19200, 38400: termios.B38400,
                 57600: termios.B57600, 115200: termios.B115200}
        if baud not in rates or "/" in dev:
            return {"ok": False, "error": "bad_args"}
        fd = os.open("/dev/" + dev, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
        attrs = termios.tcgetattr(fd)
        attrs[0] = 0
        attrs[1] = 0
        attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
        attrs[3] = 0
        attrs[4] = attrs[5] = rates[baud]
        termios.tcsetattr(fd, termios.TCSANOW, attrs)
        self.uart_fd = fd
        threading.Thread(target=self.uart_loop, args=(fd,), daemon=True).start()
        return {"ok": True}

    def uart_loop(self, fd):
        while self.uart_fd == fd:
            r, _, _ = select.select([fd], [], [], 0.2)
            if r:
                try:
                    data = os.read(fd, 4096)
                except OSError:
                    break
                if data:
                    send({"t": "uart", "data": base64.b64encode(data).decode()})

    def op_uart_close(self):
        fd, self.uart_fd = self.uart_fd, None
        if fd is not None:
            os.close(fd)
        return {"ok": True}

    # ---- loops ----
    def tick(self):
        now = time.monotonic()
        changed = {}
        with self.lock:
            for pin, o in list(self.owned.items()):
                if o.get("deadline") and now > o["deadline"]:
                    self.to_input(pin)
                    send({"t": "expired", "pin": pin})
            if not self.capturing:
                for pin in list(self.watch) + [p for p, o in self.owned.items() if o["mode"] == "in"]:
                    try:
                        v = lgpio.gpio_read(*self.hl(pin))
                    except Exception:
                        continue
                    if self.levels.get(pin) != v:
                        self.levels[pin] = v
                        changed[pin] = v
        if changed:
            send({"t": "levels", "v": {str(k): v for k, v in changed.items()}})

    def handle(self, req):
        op = req.get("op")
        pin = req.get("pin")
        if op == "ping":
            return {"ok": True}
        if op == "state":
            self.refresh()
            return {"ok": True, "state": self.state()}
        if self.h is None and op not in ("buses", "i2c_scan", "uart_open", "uart_close"):
            return {"ok": False, "error": "no_lgpio"}
        if op == "probe":
            self.check_free(pin)
            return {"ok": True, **self.probe(pin)}
        if op == "output":
            return self.op_output(pin, req.get("value"), req.get("timeout", 300))
        if op == "write":
            return self.op_write(pin, req.get("value"))
        if op == "pwm":
            return self.op_pwm(pin, req.get("freq", 1000), req.get("duty", 50))
        if op == "input":
            return self.op_input(pin, req.get("pull"))
        if op == "release":
            self.to_input(pin)
            return {"ok": True}
        if op == "release_all":
            for p in list(self.owned):
                self.to_input(p)
            return {"ok": True}
        if op == "extend":
            o = self.owned.get(pin)
            if o and o.get("deadline"):
                o["deadline"] = time.monotonic() + max(1.0, min(float(req.get("timeout", 300)), 3600.0))
            return {"ok": True}
        if op == "capture":
            self.capturing = True
            try:
                return self.op_capture(req.get("pins", []), req.get("ms", 1000))
            finally:
                self.capturing = False
        if op == "i2c_scan":
            return self.op_i2c_scan(req.get("bus", 1))
        if op == "buses":
            return self.op_buses()
        if op == "uart_open":
            return self.op_uart_open(req.get("dev", "serial0"), int(req.get("baud", 115200)))
        if op == "uart_close":
            return self.op_uart_close()
        return {"ok": False, "error": "unknown_op"}


def main():
    hp = Helper()
    hp.refresh()
    hp.watch_free_lines()
    send({"t": "hello", "version": 2, "lgpio": hp.h is not None, "chip": hp.label, "pi": hp.pi,
          "state": hp.state()})
    stop = threading.Event()

    def ticker():
        while not stop.is_set():
            try:
                hp.tick()
            except Exception:
                pass
            if time.monotonic() - hp.last_msg > WATCHDOG_S and hp.owned:
                with hp.lock:
                    hp.release_all()
                    hp.watch_free_lines()
                send({"t": "watchdog"})
            time.sleep(0.05)

    threading.Thread(target=ticker, daemon=True).start()
    try:
        for line in sys.stdin:
            hp.last_msg = time.monotonic()
            line = line.strip()
            if not line:
                continue
            try:
                req = json.loads(line)
            except ValueError:
                continue
            try:
                with hp.lock:
                    reply = hp.handle(req)
            except ValueError as e:
                reply = {"ok": False, "error": str(e)}
            except Exception as e:  # lgpio.error and the like
                reply = {"ok": False, "error": "failed", "detail": str(e)}
            reply["t"] = "reply"
            reply["id"] = req.get("id")
            send(reply)
    finally:
        stop.set()
        with hp.lock:
            hp.op_uart_close()
            hp.release_all()
        for h in hp.handles.values():
            try:
                lgpio.gpiochip_close(h)
            except Exception:
                pass


if __name__ == "__main__":
    main()
