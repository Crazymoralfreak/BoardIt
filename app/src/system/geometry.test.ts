import { describe, expect, it } from "vitest";
import type { PartDef, System } from "./api";
import {
  bounds,
  nextId,
  nodeBox,
  pinPositions,
  removeNode,
  wireColor,
  wiredPairs,
} from "./geometry";

const pin = (id: string, side: string, kind: "io" | "power" | "ground" = "io", v = 3.3) => ({
  id,
  label: id,
  kind,
  v,
  source: kind === "power",
  output: false,
  pullup: false,
  side,
});
const led: PartDef = {
  id: "led",
  name: "LED",
  nameRu: "Светодиод",
  category: "output",
  sim: "led",
  pins: [pin("SIG", "l"), pin("GND", "l", "ground")],
  supplyMa: 0,
  custom: false,
};
const board: PartDef = {
  ...led,
  id: "b",
  category: "board",
  pins: [pin("5V", "l", "power", 5), pin("GPIO17", "r"), pin("GND", "r", "ground")],
};
const sys: System = {
  format: 1,
  name: "t",
  note: "",
  nodes: [
    { id: "n1", part: "b", label: "Pi", x: 0, y: 0 },
    { id: "n2", part: "led", label: "LED", x: 400, y: 0 },
  ],
  wires: [
    { id: "w1", a: { node: "n2", pin: "SIG" }, b: { node: "n1", pin: "GPIO17" } },
    { id: "w2", a: { node: "n2", pin: "GND" }, b: { node: "n1", pin: "GND" } },
    { id: "w3", a: { node: "n2", pin: "SIG" }, b: { node: "n1", pin: "5V" } },
  ],
  links: [{ id: "l1", kind: "wifi", a: "n1", b: "n2" }],
  rules: [{ id: "r1", node: "n1", name: "x", when: { kind: "start" }, then: [] }],
};
const defs = new Map([
  ["led", led],
  ["b", board],
]);

describe("system geometry", () => {
  it("places pins on their sides", () => {
    const p = pinPositions(sys.nodes[0], board, "layout");
    const g17 = p.find((x) => x.pin.id === "GPIO17")!;
    expect(g17.dir).toBe("r");
    expect(g17.x).toBeGreaterThan(nodeBox(board, "layout").w - 20);
    expect(p.find((x) => x.pin.id === "5V")!.dir).toBe("l");
    expect(p.find((x) => x.pin.id === "5V")!.x).toBeLessThan(20);
    expect(pinPositions(sys.nodes[0], board, "blocks")).toEqual([]);
  });
  it("colours wires by what they carry", () => {
    expect(wireColor(sys.wires[0], sys, defs)).toBe("var(--wire-signal)");
    expect(wireColor(sys.wires[1], sys, defs)).toBe("var(--wire-ground)");
    expect(wireColor(sys.wires[2], sys, defs)).toBe("var(--wire-5v)");
  });
  it("groups wires per pair of nodes and frees ids", () => {
    expect(wiredPairs(sys)).toEqual([{ a: "n1", b: "n2", count: 3 }]);
    expect(nextId(sys.wires, "w")).toBe("w4");
    const r = removeNode(sys, "n1");
    expect(r.wires).toEqual([]);
    expect(r.links).toEqual([]);
    expect(r.rules).toEqual([]);
    expect(bounds(sys, defs, "layout").w).toBeGreaterThan(400);
  });
});
