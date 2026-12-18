import type { GpioLayout } from "../boardProfile";
import { Channel, invoke } from "@tauri-apps/api/core";

export interface PinState {
  pin: number;
  func: string;
  desc: string;
  pull: "pu" | "pd" | "pn" | string;
  level: number | null;
  mode: "in" | "out" | "pwm" | null;
  deadline: number | null;
  duty: number | null;
  freq: number | null;
  locked: string | null;
}

export interface BoardGpio {
  chip: string;
  lgpio: boolean;
  pins: PinState[];
}

export type HeaderPin = {
  physical: number;
  functions: string[];
} & (
  { kind: "power3v3" } | { kind: "power5v" } | { kind: "ground" } | { kind: "gpio"; bcm: number }
);

export type Pull = "up" | "down" | "none";

export type GpioRequest =
  | { op: "state" }
  | { op: "probe"; pin: number }
  | { op: "output"; pin: number; value: number | null; timeout: number }
  | { op: "write"; pin: number; value: number }
  | { op: "pwm"; pin: number; freq: number; duty: number }
  | { op: "input"; pin: number; pull: Pull | null }
  | { op: "release"; pin: number }
  | { op: "release_all" }
  | { op: "extend"; pin: number; timeout: number }
  | { op: "capture"; pins: number[]; ms: number }
  | { op: "i2c_scan"; bus: number }
  | { op: "buses" }
  | { op: "uart_open"; dev: string; baud: number }
  | { op: "uart_close" };

export type GpioReply = { ok: boolean; error?: string; [k: string]: unknown };

export type GpioEvent =
  | { t: "levels"; v: Record<string, number> }
  | { t: "expired"; pin: number }
  | { t: "watchdog" }
  | { t: "uart"; data: string }
  | { t: "gone" };

export interface Capture {
  ok: boolean;
  start: number;
  ms: number;
  initial: Record<string, number>;
  events: [number, number, number][];
  truncated: boolean;
}

export type PartKind =
  | "led"
  | "button"
  | "buzzer"
  | "relayModule"
  | "relayCoil"
  | "motor"
  | "servo"
  | "pir"
  | "dht"
  | "ds18b20"
  | "other";

export const PART_KINDS: PartKind[] = [
  "led",
  "button",
  "buzzer",
  "relayModule",
  "servo",
  "pir",
  "dht",
  "ds18b20",
  "relayCoil",
  "motor",
  "other",
];

export interface Part {
  id: string;
  kind: PartKind;
  pin: number;
  name: string;
  forwardV?: number | null;
  currentMa?: number | null;
  supplyV?: number | null;
}

export interface Advice {
  part: string;
  level: "info" | "warn" | "danger";
  key: string;
  text: string;
  params: Record<string, string>;
}

export const gpioApi = {
  open: (id: number, on: (e: GpioEvent) => void) => {
    const ch = new Channel<GpioEvent>();
    ch.onmessage = on;
    return invoke<{ hello: unknown; state: BoardGpio; unlocked: boolean }>("gpio_open", {
      id,
      onEvent: ch,
    });
  },
  call: <T = GpioReply>(id: number, request: GpioRequest) =>
    invoke<T & GpioReply>("gpio_call", { id, request }),
  unlock: (id: number, on: boolean) => invoke<void>("gpio_unlock", { id, on }),
  close: (id: number) => invoke<void>("gpio_close", { id }),
  vcd: (capture: Capture) => invoke<string>("gpio_vcd", { capture }),
  header: (layout?: GpioLayout | null) =>
    invoke<HeaderPin[]>("gpio_header", { layout: layout ?? null }),
  i2cNames: (addrs: number[]) => invoke<Record<string, string[]>>("gpio_i2c_names", { addrs }),
  wiring: (parts: Part[]) => invoke<{ advice: Advice[]; code: string }>("gpio_wiring", { parts }),
  virtualParts: (parts: Part[]) => invoke<void>("vgpio_parts", { parts }),
  virtualPress: (part: string, down: boolean) =>
    invoke<Record<string, number>>("vgpio_press", { part, down }),
  virtualOutputs: () => invoke<Record<string, number>>("vgpio_outputs"),
  notify: (title: string, body: string) => invoke<void>("notify_text", { title, body }),
  exec: (id: number, command: string) =>
    invoke<{ code: number | null; stdout: string; stderr: string }>("board_exec", {
      id,
      command,
    }),
};

/** Name of the per-board wiring document in the shared docs store. */
export const wiringDoc = (profileId: string) =>
  "wiring-" +
  profileId
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, "-")
    .slice(0, 56);
