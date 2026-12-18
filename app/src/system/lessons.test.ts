import { describe, expect, it } from "vitest";
import type { PartDef, System } from "./api";
import { LESSONS } from "./lessons";

const pin = (id: string, kind: "io" | "power" | "ground" = "io", funcs: string[] = []) => ({
  id,
  label: id,
  kind,
  v: 3.3,
  source: kind === "power",
  output: false,
  pullup: false,
  side: "l",
  funcs,
});
const defs = new Map<string, PartDef>([
  [
    "pi",
    {
      id: "pi",
      name: "Pi",
      nameRu: "Pi",
      category: "board",
      sim: "controller",
      pins: [pin("GPIO17"), pin("GND-6", "ground")],
      controller: { lang: "python", ioV: 3.3, network: true },
      supplyMa: 0,
      custom: false,
    },
  ],
  [
    "led",
    {
      id: "led",
      name: "LED",
      nameRu: "Светодиод",
      category: "output",
      sim: "led",
      pins: [pin("SIG"), pin("GND", "ground")],
      supplyMa: 0,
      custom: false,
    },
  ],
]);

describe("lessons", () => {
  it("follows the LED lesson step by step", () => {
    const led = LESSONS.find((l) => l.id === "led")!;
    const s: System = {
      format: 1,
      name: "t",
      note: "",
      nodes: [],
      wires: [],
      links: [],
      rules: [],
    };
    const done = () => led.steps.map((st) => st.done(s, defs, []));
    expect(done().every((d) => !d)).toBe(false); // "no errors" holds on an empty canvas
    s.nodes.push({ id: "n1", part: "pi", label: "Pi", x: 0, y: 0 });
    s.nodes.push({ id: "n2", part: "led", label: "LED", x: 0, y: 0 });
    expect(done().slice(0, 4)).toEqual([true, true, false, false]);
    s.wires.push({ id: "w1", a: { node: "n2", pin: "SIG" }, b: { node: "n1", pin: "GPIO17" } });
    s.wires.push({ id: "w2", a: { node: "n1", pin: "GND-6" }, b: { node: "n2", pin: "GND" } });
    s.rules.push({
      id: "r1",
      node: "n1",
      name: "on",
      when: { kind: "start" },
      then: [{ kind: "set", pin: "GPIO17", level: true }],
    });
    expect(done().every(Boolean)).toBe(true);
    expect(
      led.steps[led.steps.length - 1].done(s, defs, [
        { level: "error", code: "short", nodes: [], pins: [], en: "", ru: "" },
      ]),
    ).toBe(false);
  });
});
