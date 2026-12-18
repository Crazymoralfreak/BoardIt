# Remote GPIO for code on your computer

BoardIt can let Python or JavaScript on this computer drive the pins of a connected board.

1. BoardIt → Settings → **GPIO API**: turn it on and copy the token.
2. Connect to the board, open its **GPIO** tab and press **Unlock control**.
3. Run your code. It talks to `http://127.0.0.1:8765/call`; only this computer can reach it.

The same safety rules as in the GPIO tab apply: system and bus pins stay blocked, a pin
that something outside drives is not turned into an output, and every output switches off
by itself 30 seconds after your program stops sending to it.

* Python with gpiozero: [`boardit_gpio.py`](boardit_gpio.py) — `BoardItFactory(token=..., board="virtual")`.
* JavaScript: [`blink.mjs`](blink.mjs).

The API: `POST /call` with `Authorization: Bearer <token>` and a JSON body —
`{"op":"boards"}` or `{"op":"gpio","board":<id>,"request":{"op":"output","pin":17,"value":1,"timeout":30}}`.
Requests: `state`, `input` (`pull`: `up`/`down`/`none`), `output`, `write`, `pwm` (`freq`, `duty` 0–100),
`extend`, `release`, `probe`.
