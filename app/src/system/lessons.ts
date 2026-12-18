import type { End, Finding, PartDef, System } from "./api";

/** A lesson on the canvas: steps the user builds, each checked against the system. */
export interface Lesson {
  id: "led" | "button" | "i2c";
  steps: { key: string; done: (s: System, defs: Map<string, PartDef>, f: Finding[]) => boolean }[];
}

const defOf = (s: System, defs: Map<string, PartDef>, node: string) =>
  defs.get(s.nodes.find((n) => n.id === node)?.part ?? "");

const isController = (s: System, defs: Map<string, PartDef>, node: string) =>
  !!defOf(s, defs, node)?.controller;

/** Pins wired straight to this pin (one wire away). */
const peers = (s: System, e: End): End[] =>
  s.wires.flatMap((w) =>
    w.a.node === e.node && w.a.pin === e.pin
      ? [w.b]
      : w.b.node === e.node && w.b.pin === e.pin
        ? [w.a]
        : [],
  );

const pinKind = (s: System, defs: Map<string, PartDef>, e: End) =>
  defOf(s, defs, e.node)?.pins.find((p) => p.id === e.pin);

/** Some node of this simulation kind has `pin` wired to a controller pin matching `ok`. */
const wiredTo = (
  s: System,
  defs: Map<string, PartDef>,
  sim: string,
  pin: string,
  ok: (e: End) => boolean,
) =>
  s.nodes
    .filter((n) => defs.get(n.part)?.sim === sim || defs.get(n.part)?.id === sim)
    .some((n) => peers(s, { node: n.id, pin }).some((e) => isController(s, defs, e.node) && ok(e)));

const gpio = (s: System, defs: Map<string, PartDef>) => (e: End) =>
  pinKind(s, defs, e)?.kind === "io";
const ground = (s: System, defs: Map<string, PartDef>) => (e: End) =>
  pinKind(s, defs, e)?.kind === "ground";
const func = (s: System, defs: Map<string, PartDef>, f: string) => (e: End) =>
  !!pinKind(s, defs, e)?.funcs?.includes(f) || !!defOf(s, defs, e.node)?.controller?.espChip;
const noErrors = (_s: System, _d: Map<string, PartDef>, f: Finding[]) =>
  !f.some((x) => x.level === "error");
const hasController = (s: System, defs: Map<string, PartDef>) =>
  s.nodes.some((n) => !!defs.get(n.part)?.controller);

export const LESSONS: Lesson[] = [
  {
    id: "led",
    steps: [
      { key: "board", done: hasController },
      { key: "addLed", done: (s, d) => s.nodes.some((n) => d.get(n.part)?.sim === "led") },
      { key: "ledSig", done: (s, d) => wiredTo(s, d, "led", "SIG", gpio(s, d)) },
      { key: "ledGnd", done: (s, d) => wiredTo(s, d, "led", "GND", ground(s, d)) },
      {
        key: "ledRule",
        done: (s) =>
          s.rules.some((r) => r.then.some((a) => a.kind === "set" || a.kind === "toggle")),
      },
      { key: "clean", done: noErrors },
    ],
  },
  {
    id: "button",
    steps: [
      { key: "board", done: hasController },
      { key: "addButton", done: (s, d) => s.nodes.some((n) => d.get(n.part)?.sim === "button") },
      { key: "buttonSig", done: (s, d) => wiredTo(s, d, "button", "SIG", gpio(s, d)) },
      { key: "buttonGnd", done: (s, d) => wiredTo(s, d, "button", "GND", ground(s, d)) },
      {
        key: "buttonRule",
        done: (s) => s.rules.some((r) => r.when.kind === "pin" && r.when.edge !== "rising"),
      },
      { key: "clean", done: noErrors },
    ],
  },
  {
    id: "i2c",
    steps: [
      { key: "board", done: hasController },
      {
        key: "addSensor",
        done: (s, d) => s.nodes.some((n) => (d.get(n.part)?.i2c ?? []).length > 0),
      },
      {
        key: "sda",
        done: (s, d) =>
          s.nodes
            .filter((n) => (d.get(n.part)?.i2c ?? []).length > 0)
            .some((n) =>
              peers(s, { node: n.id, pin: "SDA" }).some(
                (e) => isController(s, d, e.node) && func(s, d, "SDA")(e),
              ),
            ),
      },
      {
        key: "scl",
        done: (s, d) =>
          s.nodes
            .filter((n) => (d.get(n.part)?.i2c ?? []).length > 0)
            .some((n) =>
              peers(s, { node: n.id, pin: "SCL" }).some(
                (e) => isController(s, d, e.node) && func(s, d, "SCL")(e),
              ),
            ),
      },
      {
        key: "power",
        done: (s, d, f) =>
          s.nodes.some((n) => (d.get(n.part)?.i2c ?? []).length > 0) &&
          !f.some((x) => ["no_power", "no_ground", "overvoltage_supply"].includes(x.code)),
      },
      { key: "clean", done: noErrors },
    ],
  },
];
