"""Drive a Raspberry Pi's GPIO from Python on your computer, through BoardIt.

Turn on "GPIO API" in BoardIt → Settings, copy the token, open the GPIO tab of the board
and unlock control there. Then:

    from gpiozero import LED, Button
    from boardit_gpio import BoardItFactory

    factory = BoardItFactory(token="...", board="virtual")   # or a board name / id
    led = LED(17, pin_factory=factory)
    led.blink()

Every safety rule of the GPIO tab still applies: blocked pins stay blocked, outputs need
the unlock in BoardIt, and an output turns off by itself 30 s after this script stops.
Only the standard library and gpiozero are needed.
"""

import http.client
import json
import threading
import time

from gpiozero.pins.pi import PiFactory, PiPin
from gpiozero.exc import PinInvalidFunction, PinSetInput, PinFixedPull

__all__ = ["BoardIt", "BoardItFactory", "BoardItError"]

OUTPUT_TIMEOUT_S = 30
# Revision codes only pick the header layout (all 40-pin boards share it).
# Board revision codes gpiozero uses to know the header; the Pi 500/CM5 share the Pi 5 one,
# the 400/CM4 the Pi 4 one (same 40-pin header).
REVISIONS = {"5": 0xD04170, "4": 0xC03111, "3": 0xA020D3, "zero 2": 0x902120}


def model_key(model):
    """'Raspberry Pi 4 Model B' -> '4'; unknown or another board -> '5' (same header)."""
    m = (model or "").lower()
    if "zero 2" in m:
        return "zero 2"
    for key, words in (("5", ("pi 5", "pi 500", "compute module 5")),
                       ("4", ("pi 4", "pi 400", "compute module 4")),
                       ("3", ("pi 3",))):
        if any(w in m for w in words):
            return key
    return "5"


class BoardItError(RuntimeError):
    pass


class BoardIt:
    """The raw API: `call("boards")` and `gpio(board, {"op": ...})`."""

    def __init__(self, token, port=8765, host="127.0.0.1"):
        self._conn = http.client.HTTPConnection(host, port, timeout=20)
        self._token = token
        self._lock = threading.Lock()

    def _post(self, body):
        data = json.dumps(body).encode()
        headers = {"Authorization": f"Bearer {self._token}", "Content-Type": "application/json"}
        with self._lock:
            for attempt in (1, 2):
                try:
                    self._conn.request("POST", "/call", data, headers)
                    resp = self._conn.getresponse()
                    reply = json.loads(resp.read() or b"{}")
                    break
                except (ConnectionError, http.client.HTTPException, OSError):
                    self._conn.close()
                    if attempt == 2:
                        raise BoardItError("BoardIt is not running or the GPIO API is off")
        if resp.status == 401:
            raise BoardItError("wrong token: copy it from BoardIt -> Settings -> GPIO API")
        return reply

    def boards(self):
        return self._post({"op": "boards"}).get("boards", [])

    def gpio(self, board, request):
        reply = self._post({"op": "gpio", "board": board, "request": request})
        if not reply.get("ok", False):
            err = reply.get("error", "failed")
            if err == "locked_ui":
                err = "control is locked: unlock it in the board's GPIO tab in BoardIt"
            raise BoardItError(err)
        return reply


class BoardItPin(PiPin):
    def __init__(self, factory, info):
        super().__init__(factory, info)
        self._num = info.name if isinstance(info.name, int) else int(str(info.name).replace("GPIO", ""))
        self._function = "input"
        self._pull = "floating"
        self._freq = None
        self._duty = 0.0
        self._edges = "both"
        self._bounce = None
        self._last = None
        factory._call({"op": "input", "pin": self._num, "pull": None})

    def close(self):
        self.frequency = None
        self.when_changed = None
        try:
            self.factory._call({"op": "release", "pin": self._num})
        except BoardItError:
            pass
        self.factory._outputs.discard(self._num)

    def _get_function(self):
        return self._function

    def _set_function(self, value):
        if value not in ("input", "output"):
            raise PinInvalidFunction(f"invalid function {value} for pin {self.info.name}")
        if value == "output":
            self.factory._call({"op": "output", "pin": self._num, "value": None, "timeout": OUTPUT_TIMEOUT_S})
            self.factory._outputs.add(self._num)
        else:
            self.factory._call({"op": "input", "pin": self._num, "pull": self._pull_arg()})
            self.factory._outputs.discard(self._num)
        self._function = value

    def _pull_arg(self):
        return {"up": "up", "down": "down"}.get(self._pull)

    def _get_state(self):
        if self._freq:
            return self._duty
        reply = self.factory._call({"op": "state"})
        for p in reply["state"]["pins"]:
            if p["pin"] == self._num:
                return p["level"]
        return 0

    def _set_state(self, value):
        if self._function == "input":
            raise PinSetInput(f"cannot set state of pin {self.info.name}")
        if self._freq:
            self._duty = float(value)
            self.factory._call({"op": "pwm", "pin": self._num, "freq": self._freq, "duty": self._duty * 100})
        else:
            self.factory._call({"op": "write", "pin": self._num, "value": 1 if value else 0})

    def _get_pull(self):
        return self._pull

    def _set_pull(self, value):
        if self._function != "input":
            raise PinFixedPull(f"cannot set pull on non-input pin {self.info.name}")
        self._pull = value
        self.factory._call({"op": "input", "pin": self._num, "pull": self._pull_arg() or "none"})

    def _get_frequency(self):
        return self._freq

    def _set_frequency(self, value):
        if value:
            if self._function != "output":
                self._set_function("output")
            self._freq = float(value)
            self.factory._call({"op": "pwm", "pin": self._num, "freq": self._freq, "duty": self._duty * 100})
        elif self._freq:
            self._freq = None
            self.factory._call({"op": "write", "pin": self._num, "value": 0})

    def _get_bounce(self):
        return self._bounce

    def _set_bounce(self, value):
        self._bounce = value

    def _get_edges(self):
        return self._edges

    def _set_edges(self, value):
        self._edges = value

    def _enable_event_detect(self):
        self.factory._watch[self._num] = self

    def _disable_event_detect(self):
        self.factory._watch.pop(self._num, None)


class BoardItFactory(PiFactory):
    """gpiozero pin factory that sends every pin operation to a board through BoardIt."""

    def __init__(self, token, board="virtual", port=8765, host="127.0.0.1", poll_hz=50):
        super().__init__()
        self.api = BoardIt(token, port, host)
        self.board, model = self._find(board)
        self.pin_class = BoardItPin
        self._model = model
        self._outputs = set()
        self._watch = {}
        self._levels = {}
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._loop, args=(1.0 / poll_hz,), daemon=True)
        self._thread.start()

    def _find(self, board):
        boards = self.api.boards()
        for b in boards:
            if b["board"] == board or str(b["board"]) == str(board) or b["title"] == board or b.get("profileId") == board:
                return b["board"], model_key(b.get("model"))
        names = ", ".join(str(b["title"]) for b in boards)
        raise BoardItError(f"no connected board {board!r} in BoardIt (connected: {names})")

    def _call(self, request):
        return self.api.gpio(self.board, request)

    def _get_revision(self):
        return REVISIONS.get(self._model, REVISIONS["5"])

    def ticks(self):
        return time.monotonic()

    @staticmethod
    def ticks_diff(later, earlier):
        return later - earlier

    def close(self):
        self._stop.set()
        super().close()

    def _loop(self, period):
        last_extend = 0.0
        while not self._stop.wait(period):
            try:
                now = time.monotonic()
                if self._outputs and now - last_extend > OUTPUT_TIMEOUT_S / 3:
                    last_extend = now
                    for pin in list(self._outputs):
                        self._call({"op": "extend", "pin": pin, "timeout": OUTPUT_TIMEOUT_S})
                if not self._watch:
                    continue
                pins = self._call({"op": "state"})["state"]["pins"]
                for p in pins:
                    pin = self._watch.get(p["pin"])
                    if pin is None:
                        continue
                    old = self._levels.get(p["pin"])
                    self._levels[p["pin"]] = p["level"]
                    if old is None or old == p["level"]:
                        continue
                    edge = "rising" if p["level"] else "falling"
                    if pin._edges in ("both", edge):
                        pin._call_when_changed(now, p["level"])
            except BoardItError:
                time.sleep(1)
