import { describe, expect, it } from "vitest";
import type { PartDef, Snapshot, System } from "./api";
import fixture from "./fixtures/library.json";
import { addSample, busyPins, KEEP } from "./Graphs";

const lib = fixture as unknown as { parts: PartDef[]; templates: System[] };
const defs = new Map(lib.parts.map((p) => [p.id, p]));
const greenhouse = lib.templates.find((t) => t.nodes.some((n) => n.part === "dht22"))!;
const dht = greenhouse.nodes.find((n) => n.part === "dht22")!;

const snap = (t: number, temp: number, pin: "high" | "low"): Snapshot => ({
  t,
  wires: {},
  pins: { "n1/GPIO4": pin, "n1/GPIO5": "low" },
  nodes: { [dht.id]: { temperature: temp, humidity: 50 } },
});

describe("graph history", () => {
  it("keeps sensor readings by node and quantity", () => {
    const h = addSample([], snap(0, 21, "low"), greenhouse, defs);
    expect(h[0].values[`${dht.id}/temperature`]).toBe(21);
    expect(h[0].values[`${dht.id}/humidity`]).toBe(50);
  });
  it("starts over when time goes back, and keeps a bounded tail", () => {
    let h = addSample([], snap(5000, 21, "low"), greenhouse, defs);
    h = addSample(h, snap(100, 22, "low"), greenhouse, defs);
    expect(h).toHaveLength(1);
    for (let i = 1; i <= KEEP + 50; i++)
      h = addSample(h, snap(100 + i * 100, 22, "low"), greenhouse, defs);
    expect(h).toHaveLength(KEEP);
    expect(h[h.length - 1].t).toBe(100 + (KEEP + 50) * 100);
  });
  it("gives lanes to the pins that changed", () => {
    let h = addSample([], snap(0, 21, "low"), greenhouse, defs);
    h = addSample(h, snap(100, 21, "high"), greenhouse, defs);
    expect(busyPins(h)).toEqual(["n1/GPIO4"]);
    expect(busyPins(h.slice(0, 1))).toEqual(["n1/GPIO4", "n1/GPIO5"]);
  });
});
