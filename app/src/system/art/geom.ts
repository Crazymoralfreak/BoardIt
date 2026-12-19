import type { PartDef, PinDef } from "../api";

/** Canvas pixels per millimetre: every part is drawn at its real size, as on a desk. */
export const MM = 7;
/** Wokwi parts are drawn at 96 dpi; this brings them to the same scale. */
export const WOKWI = MM / (96 / 25.4);
/** Pin header pitch, 2.54 mm. */
export const PITCH = 2.54 * MM;

export type Dir = "l" | "r" | "u" | "d";

export interface ArtPin {
  /** The part's pin; absent for EN, RST and the like, drawn but not wired. */
  id?: string;
  label: string;
  /** Pin centre, relative to the node's top-left corner. */
  x: number;
  y: number;
  /** Which way a wire leaves the pin. */
  dir: Dir;
  /** The wire first steps this far (inner row of a two-row header) before it leaves. */
  jog?: { x: number; y: number };
  /** A name tag beside the pin, toward `tag`; `tagIn`: it lies on the board, not outside. */
  tag?: Dir;
  tagIn?: boolean;
}

export interface Art {
  /** Wokwi element, our own drawing of a board or module, or a service card. */
  kind: "wokwi" | "board" | "module" | "service";
  /** Drawing id: the Wokwi tag, or one of ours. */
  draw: string;
  w: number;
  h: number;
  pins: ArtPin[];
  /** Room the name tags take outside the body, per side. */
  pad: Record<Dir, number>;
  /** Wokwi attributes that do not change (the LCD's I2C pins). */
  attrs?: Record<string, string>;
  /** Turned clockwise by this many degrees; `w` and `h` are then the turned size. */
  rot?: number;
}

const NO_PAD: Record<Dir, number> = { l: 0, r: 0, u: 0, d: 0 };

/** Width of a name tag for `text` at the canvas font, px. */
export const tagWidth = (text: string) => Math.ceil(text.length * 6.6 + 14);
export const TAG_H = 14;

// ---------------------------------------------------------------- Wokwi parts
type WPin = [x: number, y: number, dir: Dir];
interface WokwiSpec {
  tag: string;
  w: number;
  h: number;
  /** Our pin id → Wokwi pin position (Wokwi px). */
  pins: Record<string, WPin>;
  attrs?: Record<string, string>;
}

// Sizes and pin positions read from @wokwi/elements 1.9.2 (pinInfo), in its px.
const unoTop = (n: string, x: number): [string, WPin] => [n, [x, 9, "u"]];
const unoBot = (n: string, x: number): [string, WPin] => [n, [x, 191.5, "d"]];
const WOKWI_PARTS: Record<string, WokwiSpec> = {
  led: { tag: "wokwi-led", w: 40, h: 50, pins: { SIG: [25, 42, "d"], GND: [15, 42, "d"] } },
  button: {
    tag: "wokwi-pushbutton",
    w: 67.28,
    h: 45.35,
    pins: { SIG: [0, 13, "l"], GND: [0, 32, "l"] },
  },
  buzzer: {
    tag: "wokwi-buzzer",
    w: 64.25,
    h: 75.58,
    pins: { GND: [27, 76, "d"], SIG: [37, 76, "d"] },
  },
  servo: {
    tag: "wokwi-servo",
    w: 170.08,
    h: 119.53,
    pins: { GND: [0, 50, "l"], VCC: [0, 59.5, "l"], SIG: [0, 69, "l"] },
  },
  pir: {
    tag: "wokwi-pir-motion-sensor",
    w: 90.7,
    h: 92.39,
    pins: { VCC: [36.18, 92, "d"], OUT: [45.92, 92, "d"], GND: [55.64, 92, "d"] },
  },
  dht22: {
    tag: "wokwi-dht22",
    w: 57.06,
    h: 116.72,
    pins: { VCC: [15, 114.9, "d"], DATA: [24.5, 114.9, "d"], GND: [43.8, 114.9, "d"] },
  },
  hcsr04: {
    tag: "wokwi-hc-sr04",
    w: 170.08,
    h: 94.48,
    pins: {
      VCC: [71.3, 94.5, "d"],
      TRIG: [81.3, 94.5, "d"],
      ECHO: [91.3, 94.5, "d"],
      GND: [101.3, 94.5, "d"],
    },
  },
  lcd1602: {
    tag: "wokwi-lcd1602",
    w: 302.36,
    h: 136.06,
    attrs: { pins: "i2c" },
    pins: { GND: [4, 32, "l"], VCC: [4, 41.5, "l"], SDA: [4, 51, "l"], SCL: [4, 60.5, "l"] },
  },
  lcd2004: {
    tag: "wokwi-lcd2004",
    w: 355.47,
    h: 179.53,
    attrs: { pins: "i2c" },
    pins: { GND: [4, 32, "l"], VCC: [4, 41.5, "l"], SDA: [4, 51, "l"], SCL: [4, 60.5, "l"] },
  },
  rcwl1601: {
    tag: "wokwi-hc-sr04",
    w: 170.08,
    h: 94.48,
    pins: {
      VCC: [71.3, 94.5, "d"],
      TRIG: [81.3, 94.5, "d"],
      ECHO: [91.3, 94.5, "d"],
      GND: [101.3, 94.5, "d"],
    },
  },
  potentiometer: {
    tag: "wokwi-potentiometer",
    w: 75.59,
    h: 75.59,
    pins: { GND: [29, 68.5, "d"], SIG: [39, 68.5, "d"], VCC: [49, 68.5, "d"] },
  },
  ldr: {
    tag: "wokwi-photoresistor-sensor",
    w: 173.67,
    h: 61.48,
    pins: { VCC: [172, 16, "r"], GND: [172, 26, "r"], DO: [172, 35.8, "r"], AO: [172, 45.5, "r"] },
  },
  mq2: {
    tag: "wokwi-gas-sensor",
    w: 136.94,
    h: 62.8,
    pins: {
      AO: [137, 16.5, "r"],
      DO: [137, 26.4, "r"],
      GND: [137, 36.5, "r"],
      VCC: [137, 46.2, "r"],
    },
  },
  mq135: {
    tag: "wokwi-gas-sensor",
    w: 136.94,
    h: 62.8,
    pins: {
      AO: [137, 16.5, "r"],
      DO: [137, 26.4, "r"],
      GND: [137, 36.5, "r"],
      VCC: [137, 46.2, "r"],
    },
  },
  hx711: {
    tag: "wokwi-hx711",
    w: 191.62,
    h: 101.67,
    attrs: { type: "5kg" },
    pins: { GND: [7, 26.5, "l"], DT: [7, 36.3, "l"], SCK: [7, 46.2, "l"], VCC: [7, 55, "l"] },
  },
  "arduino-uno": {
    tag: "wokwi-arduino-uno",
    w: 274.31,
    h: 201.59,
    pins: Object.fromEntries([
      unoTop("GND", 115.5),
      ...[125, 134.5, 144, 153.5, 163, 173, 189, 198.5, 208, 217.5, 227, 236.5, 246, 255.5].map(
        (x, i) => unoTop(`D${13 - i}`, x),
      ),
      unoBot("3V3", 150),
      unoBot("5V", 160),
      unoBot("GND-2", 169.5),
      unoBot("GND-3", 179),
      ...[208, 217.5, 227, 236.5, 246, 255.5].map((x, i) => unoBot(`A${i}`, x)),
    ]),
  },
};

// ---------------------------------------------------------------- Boards with headers
interface BoardSpec {
  draw: string;
  /** Size in mm, portrait (pin 1 at the top). */
  w: number;
  h: number;
  /** "pi": one two-row header on the right edge; "dual": one row down each side. */
  layout: "pi" | "dual";
  /** Columns of a dual board, mm from the left. */
  cols?: [number, number];
  /** First row, mm from the top. */
  y0: number;
}

const pi = (draw: string, w: number, h: number): BoardSpec => ({
  draw,
  w,
  h,
  layout: "pi",
  y0: 8.37,
});
const BOARDS: Record<string, BoardSpec> = {
  rpi5: pi("pi5", 56, 85),
  rpi4: pi("pi4", 56, 85),
  rpi3: pi("pi3", 56, 85),
  rpizero2w: pi("pizero", 30, 65),
  "jetson-orin-nano": { draw: "jetson", w: 79, h: 100, layout: "pi", y0: 16 },
  "esp32-devkitc": {
    draw: "esp32",
    w: 27.9,
    h: 54.4,
    layout: "dual",
    cols: [1.6, 26.3],
    y0: 4.34,
  },
  "esp32s3-devkitc": {
    draw: "esp32s3",
    w: 25.4,
    h: 62.7,
    layout: "dual",
    cols: [1.4, 24],
    y0: 4.68,
  },
  "esp32c3-devkitm": {
    draw: "esp32c3",
    w: 25.4,
    h: 45.5,
    layout: "dual",
    cols: [1.4, 24],
    y0: 4.97,
  },
  pico: { draw: "pico", w: 21, h: 51, layout: "dual", cols: [1.61, 19.39], y0: 1.61 },
};

function boardArt(def: PartDef, spec: BoardSpec): Art {
  const pins: ArtPin[] = [];
  const headers = def.headers ?? [];
  const label = (h: { label: string; pin?: string }) =>
    (h.pin && def.pins.find((p) => p.id === h.pin)?.label) || h.label;
  if (spec.layout === "pi") {
    const xOut = (spec.w - 3.5) * MM;
    const xIn = xOut - PITCH;
    (headers[0]?.pins ?? []).forEach((h, i) => {
      const odd = i % 2 === 0;
      const y = spec.y0 * MM + Math.floor(i / 2) * PITCH;
      pins.push({
        id: h.pin,
        label: label(h),
        x: odd ? xIn : xOut,
        y,
        dir: "r",
        jog: odd ? { x: 0, y: PITCH / 2 } : undefined,
        tag: odd ? "l" : "r",
        tagIn: odd,
      });
    });
  } else {
    headers.slice(0, 2).forEach((hd, side) => {
      const x = (spec.cols?.[side] ?? 0) * MM;
      hd.pins.forEach((h, i) => {
        const d: Dir = side === 0 ? "l" : "r";
        pins.push({ id: h.pin, label: label(h), x, y: spec.y0 * MM + i * PITCH, dir: d, tag: d });
      });
    });
  }
  const pad = { ...NO_PAD };
  for (const p of pins) {
    if (p.tag && !p.tagIn) pad[p.tag] = Math.max(pad[p.tag], tagWidth(p.label) + 6);
  }
  return { kind: "board", draw: spec.draw, w: spec.w * MM, h: spec.h * MM, pins, pad };
}

// ---------------------------------------------------------------- Our modules
type MPin = [id: string | null, label: string, x: number, y: number, dir: Dir];
interface ModuleSpec {
  draw: string;
  w: number;
  h: number;
  pins: MPin[];
}

/** Five header pins centred on `c` along one axis, pitch 2.54 mm. */
const row = (c: number, n: number, i: number) => c + (i - (n - 1) / 2) * 2.54;

/** Half-size breadboard, mm: 30 columns at 2.54, rows a–e and f–j, a +/− rail top and bottom. */
export const BB = {
  w: 82.3,
  h: 55.5,
  col: (c: number) => 4.3 + (c - 1) * 2.54,
  row: (r: number) => (r < 5 ? 11.6 + r * 2.54 : 29.38 + (r - 5) * 2.54),
  rail: { tp: 3.5, tn: 6.04, bn: 49.46, bp: 52.0 } as Record<string, number>,
  /** Rail hole k (1–25): five groups of five, one column apart. */
  railCol: (k: number) => Math.floor((k - 1) / 5) * 6 + ((k - 1) % 5) + 2,
};

function breadboardPins(): MPin[] {
  const pins: MPin[] = [];
  for (let c = 1; c <= 30; c++)
    "abcdefghij".split("").forEach((r, i) => {
      pins.push([`${r}${c}`, `${r}${c}`, BB.col(c), BB.row(i), i < 5 ? "u" : "d"]);
    });
  for (const rail of ["tp", "tn", "bn", "bp"])
    for (let k = 1; k <= 25; k++)
      pins.push([
        `${rail}${k}`,
        `${rail.endsWith("p") ? "+" : "−"}${k}`,
        BB.col(BB.railCol(k)),
        BB.rail[rail],
        rail.startsWith("t") ? "u" : "d",
      ]);
  return pins;
}

const MODULES: Record<string, ModuleSpec> = {
  breadboard: { draw: "breadboard", w: BB.w, h: BB.h, pins: breadboardPins() },
  relay: {
    draw: "relay",
    w: 50,
    h: 26,
    pins: [
      ["VCC", "VCC", 1.8, row(13, 3, 0), "l"],
      ["GND", "GND", 1.8, row(13, 3, 1), "l"],
      ["IN", "IN", 1.8, row(13, 3, 2), "l"],
      ["NO", "NO", 47.6, 8, "r"],
      ["COM", "COM", 47.6, 13, "r"],
      [null, "NC", 47.6, 18, "r"],
    ],
  },
  soil: {
    draw: "soil",
    w: 62,
    h: 20,
    pins: [
      ["VCC", "VCC", 1.8, row(10, 3, 0), "l"],
      ["GND", "GND", 1.8, row(10, 3, 1), "l"],
      ["DO", "DO", 1.8, row(10, 3, 2), "l"],
    ],
  },
  bme280: {
    draw: "bme280",
    w: 13,
    h: 11.5,
    pins: [
      ["VCC", "VIN", row(6.5, 4, 0), 10, "d"],
      ["GND", "GND", row(6.5, 4, 1), 10, "d"],
      ["SCL", "SCL", row(6.5, 4, 2), 10, "d"],
      ["SDA", "SDA", row(6.5, 4, 3), 10, "d"],
    ],
  },
  oled: {
    draw: "oled",
    w: 27,
    h: 27.5,
    pins: [
      ["GND", "GND", row(13.5, 4, 0), 1.6, "u"],
      ["VCC", "VCC", row(13.5, 4, 1), 1.6, "u"],
      ["SCL", "SCL", row(13.5, 4, 2), 1.6, "u"],
      ["SDA", "SDA", row(13.5, 4, 3), 1.6, "u"],
    ],
  },
  ds18b20: {
    draw: "ds18b20",
    w: 7,
    h: 17,
    pins: [
      ["GND", "GND", 1.46, 16.4, "d"],
      ["DQ", "DQ", 3.5, 16.4, "d"],
      ["VCC", "VDD", 5.54, 16.4, "d"],
    ],
  },
  pump: {
    draw: "pump",
    w: 44,
    h: 22,
    pins: [
      ["VCC", "+", 1, 9, "l"],
      ["GND", "−", 1, 13, "l"],
    ],
  },
  "psu-5v": {
    draw: "psu",
    w: 36,
    h: 26,
    pins: [
      ["V5", "+5V", row(18, 2, 0) - 1.27, 2, "u"],
      ["GND", "GND", row(18, 2, 1) + 1.27, 2, "u"],
    ],
  },
  divider: {
    draw: "divider",
    w: 16,
    h: 9,
    pins: [
      ["IN", "IN 5V", 1.4, 4.5, "l"],
      ["OUT", "OUT", 14.6, row(4.5, 2, 0), "r"],
      ["GND", "GND", 14.6, row(4.5, 2, 1), "r"],
    ],
  },
  reed: {
    draw: "reed",
    w: 34,
    h: 8,
    pins: [
      ["SIG", "SIG", 1, 4, "l"],
      ["GND", "GND", 33, 4, "r"],
    ],
  },
  float: {
    draw: "float",
    w: 16,
    h: 34,
    pins: [
      ["SIG", "SIG", row(8, 2, 0), 1, "u"],
      ["GND", "GND", row(8, 2, 1), 1, "u"],
    ],
  },
  ttp223: {
    draw: "ttp223",
    w: 15,
    h: 11,
    pins: [
      ["VCC", "VCC", 1.4, row(5.5, 3, 0), "l"],
      ["OUT", "I/O", 1.4, row(5.5, 3, 1), "l"],
      ["GND", "GND", 1.4, row(5.5, 3, 2), "l"],
    ],
  },
  "buzzer-module": {
    draw: "buzzer-module",
    w: 20,
    h: 15,
    pins: [
      ["VCC", "VCC", 1.4, row(7.5, 3, 0), "l"],
      ["SIG", "I/O", 1.4, row(7.5, 3, 1), "l"],
      ["GND", "GND", 1.4, row(7.5, 3, 2), "l"],
    ],
  },
  ws2812: {
    draw: "ws2812",
    w: 136,
    h: 10,
    pins: [
      ["VCC", "5V", 1, 2.5, "l"],
      ["DIN", "DIN", 1, 5, "l"],
      ["GND", "GND", 1, 7.5, "l"],
    ],
  },
  tm1637: {
    draw: "tm1637",
    w: 42,
    h: 24,
    pins: [
      ["CLK", "CLK", 1.4, row(12, 4, 0), "l"],
      ["DIO", "DIO", 1.4, row(12, 4, 1), "l"],
      ["VCC", "VCC", 1.4, row(12, 4, 2), "l"],
      ["GND", "GND", 1.4, row(12, 4, 3), "l"],
    ],
  },
  ina219: {
    draw: "ina219",
    w: 25.5,
    h: 22.5,
    pins: [
      ["VCC", "VCC", 1.4, row(11.25, 4, 0), "l"],
      ["GND", "GND", 1.4, row(11.25, 4, 1), "l"],
      ["SCL", "SCL", 1.4, row(11.25, 4, 2), "l"],
      ["SDA", "SDA", 1.4, row(11.25, 4, 3), "l"],
      ["VIN+", "VIN+", 23.5, 8.5, "r"],
      ["VIN-", "VIN−", 23.5, 14, "r"],
    ],
  },
  ads1115: {
    draw: "ads1115",
    w: 28,
    h: 18,
    pins: [
      ["VDD", "VDD", 1.4, row(9, 4, 0), "l"],
      ["GND", "GND", 1.4, row(9, 4, 1), "l"],
      ["SCL", "SCL", 1.4, row(9, 4, 2), "l"],
      ["SDA", "SDA", 1.4, row(9, 4, 3), "l"],
      ["A0", "A0", 26.6, row(9, 4, 0), "r"],
      ["A1", "A1", 26.6, row(9, 4, 1), "r"],
      ["A2", "A2", 26.6, row(9, 4, 2), "r"],
      ["A3", "A3", 26.6, row(9, 4, 3), "r"],
    ],
  },
  rc522: {
    draw: "rc522",
    w: 40,
    h: 60,
    pins: ["SDA", "SCK", "MOSI", "MISO", "IRQ", "GND", "RST", "3V3"].map((id, i): MPin => [
      id,
      id === "3V3" ? "3.3V" : id,
      row(20, 8, i),
      58.4,
      "d",
    ]),
  },
  l298n: {
    draw: "l298n",
    w: 43,
    h: 43,
    pins: [
      ["OUT1", "OUT1", 1.5, 12, "l"],
      ["OUT2", "OUT2", 1.5, 17, "l"],
      ["OUT3", "OUT3", 41.5, 12, "r"],
      ["OUT4", "OUT4", 41.5, 17, "r"],
      ["VS", "12V", 6, 41.5, "d"],
      ["GND", "GND", 11, 41.5, "d"],
      ["V5", "5V", 16, 41.5, "d"],
      ...["ENA", "IN1", "IN2", "IN3", "IN4", "ENB"].map((id, i): MPin => [
        id,
        id,
        row(31.5, 6, i),
        41.2,
        "d",
      ]),
    ],
  },
  "dc-motor": {
    draw: "dc-motor",
    w: 66,
    h: 23,
    pins: [
      ["M1", "M1", 1, 9.5, "l"],
      ["M2", "M2", 1, 13.5, "l"],
    ],
  },
  stepper: {
    draw: "stepper",
    w: 72,
    h: 34,
    pins: [
      ...["IN1", "IN2", "IN3", "IN4"].map((id, i): MPin => [id, id, 1.4, row(11, 4, i), "l"]),
      ["VCC", "+5V", 1.4, row(25, 2, 0), "l"],
      ["GND", "GND", 1.4, row(25, 2, 1), "l"],
    ],
  },
  fan: {
    draw: "fan",
    w: 46,
    h: 40,
    pins: [
      ["VCC", "+", 1, 18, "l"],
      ["GND", "−", 1, 22, "l"],
    ],
  },
  lock: {
    draw: "lock",
    w: 60,
    h: 28,
    pins: [
      ["VCC", "+", 1, 12, "l"],
      ["GND", "−", 1, 16, "l"],
    ],
  },
  heater: {
    draw: "heater",
    w: 56,
    h: 36,
    pins: [
      ["VCC", "+", 1, 16, "l"],
      ["GND", "−", 1, 20, "l"],
    ],
  },
  "grow-light": {
    draw: "grow-light",
    w: 104,
    h: 10,
    pins: [
      ["VCC", "+12V", 1, 3.5, "l"],
      ["GND", "−", 1, 6.5, "l"],
    ],
  },
  "psu-12v": {
    draw: "psu12",
    w: 36,
    h: 26,
    pins: [
      ["V12", "+12V", row(18, 2, 0) - 1.27, 2, "u"],
      ["GND", "GND", row(18, 2, 1) + 1.27, 2, "u"],
    ],
  },
  battery: {
    draw: "battery",
    w: 44,
    h: 25,
    pins: [
      ["V5", "+5V", row(22, 2, 0) - 1.27, 2, "u"],
      ["GND", "GND", row(22, 2, 1) + 1.27, 2, "u"],
    ],
  },
};

/** A part we have no drawing for: a plain module with its pins down both sides. */
function genericArt(def: PartDef): Art {
  const l = def.pins.filter((p) => p.side !== "r");
  const r = def.pins.filter((p) => p.side === "r");
  const rows = Math.max(l.length, r.length, 1);
  const longest = Math.max(4, ...def.pins.map((p) => p.label.length));
  const w = Math.max(24 * MM, 2 * (longest * 6 + 24));
  const h = 9 * MM + rows * PITCH;
  const at = (ps: PinDef[], side: Dir): ArtPin[] =>
    ps.map((p, i) => ({
      id: p.id,
      label: p.label,
      x: side === "l" ? 1.8 * MM : w - 1.8 * MM,
      y: 8 * MM + i * PITCH,
      dir: side,
    }));
  return {
    kind: "module",
    draw: def.controller ? "generic-board" : "generic",
    w,
    h,
    pins: [...at(l, "l"), ...at(r, "r")],
    pad: { ...NO_PAD },
  };
}

const SERVICE = { w: 168, h: 64 };

const cache = new WeakMap<PartDef, Art>();

/** How a part looks on the layout view: its size, pins and where wires leave them. */
export function partArt(def: PartDef | undefined): Art {
  if (!def) return { kind: "module", draw: "generic", w: 120, h: 60, pins: [], pad: NO_PAD };
  const hit = cache.get(def);
  if (hit) return hit;
  let art: Art;
  const w = WOKWI_PARTS[def.id];
  const b = BOARDS[def.id];
  const m = MODULES[def.id];
  if (w) {
    art = {
      kind: "wokwi",
      draw: w.tag,
      w: w.w * WOKWI,
      h: w.h * WOKWI,
      attrs: w.attrs,
      pad: { ...NO_PAD },
      pins: Object.entries(w.pins).map(([id, [x, y, dir]]) => ({
        id,
        label: def.pins.find((p) => p.id === id)?.label ?? id,
        x: x * WOKWI,
        y: y * WOKWI,
        dir,
      })),
    };
  } else if (b && def.headers?.length) {
    art = boardArt(def, b);
  } else if (m) {
    art = {
      kind: "module",
      draw: m.draw,
      w: m.w * MM,
      h: m.h * MM,
      pad: { ...NO_PAD },
      pins: m.pins.map(([id, label, x, y, dir]) => ({
        id: id ?? undefined,
        label,
        x: x * MM,
        y: y * MM,
        dir,
      })),
    };
  } else if (def.category === "service" && def.pins.length === 0) {
    art = { kind: "service", draw: def.id, ...SERVICE, pins: [], pad: { ...NO_PAD } };
  } else {
    art = genericArt(def);
  }
  // Every pin of the part must be drawn somewhere; a mismatch falls back to the plain module.
  if (art.kind !== "service" && def.pins.some((p) => !art.pins.some((a) => a.id === p.id))) {
    art = genericArt(def);
  }
  cache.set(def, art);
  return art;
}

// ---------------------------------------------------------------- Turning
const CW: Record<Dir, Dir> = { u: "r", r: "d", d: "l", l: "u" };

/** A quarter turn clockwise. */
function quarter(a: Art): Art {
  const pad = { ...NO_PAD };
  for (const d of Object.keys(a.pad) as Dir[]) pad[CW[d]] = a.pad[d];
  return {
    ...a,
    w: a.h,
    h: a.w,
    pad,
    rot: ((a.rot ?? 0) + 90) % 360,
    pins: a.pins.map((p) => ({
      ...p,
      x: a.h - p.y,
      y: p.x,
      dir: CW[p.dir],
      jog: p.jog && { x: -p.jog.y, y: p.jog.x },
      tag: p.tag && CW[p.tag],
    })),
  };
}

const turnedCache = new WeakMap<Art, Map<number, Art>>();

/** The drawing turned clockwise by `rot` degrees (0, 90, 180, 270). */
export function turned(art: Art, rot: number | undefined): Art {
  const r = ((Math.round((rot ?? 0) / 90) % 4) + 4) % 4;
  if (r === 0 || art.kind === "service") return art;
  let m = turnedCache.get(art);
  if (!m) turnedCache.set(art, (m = new Map()));
  let hit = m.get(r);
  if (!hit) {
    hit = art;
    for (let i = 0; i < r; i++) hit = quarter(hit);
    m.set(r, hit);
  }
  return hit;
}

/** How a node looks: its part's drawing, turned as the node is. */
export const nodeArt = (node: { rot?: number }, def: PartDef | undefined) =>
  turned(partArt(def), node.rot);
