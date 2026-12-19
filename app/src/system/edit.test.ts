import { describe, expect, it } from "vitest";
import type { PartDef, System } from "./api";
import fixture from "./fixtures/library.json";
import {
  alignNodes,
  assemblySteps,
  copyNodes,
  freeSpot,
  mounted,
  netsOf,
  parseClip,
  pasteClip,
  replug,
  snapToHoles,
} from "./edit";
import { footprint, pinPositions } from "./geometry";

const parts = fixture.parts as unknown as PartDef[];
const templates = fixture.templates as unknown as System[];
const defs = new Map(parts.map((p) => [p.id, p]));
const tpl = (name: string) => structuredClone(templates.find((t) => t.name === name)!);

const empty = (): System => ({
  format: 3,
  name: "t",
  note: "",
  nodes: [],
  wires: [],
  links: [],
  rules: [],
});

describe("copy and paste", () => {
  it("gives fresh ids, keeps the wires between the parts and renames rule targets", () => {
    const s = tpl("Робот-тележка");
    const ids = s.nodes.map((n) => n.id);
    const clip = parseClip(JSON.stringify(copyNodes(s, ids)))!;
    expect(clip.nodes).toHaveLength(ids.length);
    const r = pasteClip(s, clip, 40, 40, defs);
    expect(r.ids).toHaveLength(ids.length);
    expect(new Set([...ids, ...r.ids]).size).toBe(ids.length * 2);
    expect(r.sys.wires.length).toBe(s.wires.length * 2);
    // Every pasted wire joins pasted parts.
    const fresh = new Set(r.ids);
    for (const w of r.sys.wires.slice(s.wires.length))
      expect(fresh.has(w.a.node) && fresh.has(w.b.node)).toBe(true);
    // Rules come along, run by the new controller and naming the new sensor.
    const added = r.sys.rules.slice(s.rules.length);
    expect(added.length).toBe(s.rules.length);
    for (const rule of added) {
      expect(fresh.has(rule.node)).toBe(true);
      const json = JSON.stringify(rule);
      for (const m of json.matchAll(/"(?:sensor|target)":"(n\d+)"/g))
        expect(fresh.has(m[1])).toBe(true);
    }
    // Moved by the offset.
    const first = r.sys.nodes.find((n) => n.id === r.ids[0])!;
    expect(first.x).toBe(s.nodes[0].x + 40);
  });

  it("leaves out wires to parts that were not copied", () => {
    const s = tpl("Ночник");
    const clip = copyNodes(s, [s.nodes[1].id]);
    expect(clip.wires).toHaveLength(0);
    expect(parseClip("not json")).toBeNull();
    expect(parseClip(JSON.stringify({ hello: 1 }))).toBeNull();
  });
});

describe("align", () => {
  it("lines up left edges and vertical centres", () => {
    const s = tpl("Ночник");
    const ids = s.nodes.map((n) => n.id);
    const left = alignNodes(s, defs, ids, "left");
    const xs = left.nodes.map((n) => footprint(n, defs.get(n.part)).x);
    expect(Math.max(...xs) - Math.min(...xs)).toBeLessThanOrEqual(10);
    const mid = alignNodes(s, defs, ids, "vcenter");
    const cs = mid.nodes.map((n) => {
      const f = footprint(n, defs.get(n.part));
      return f.y + f.h / 2;
    });
    expect(Math.max(...cs) - Math.min(...cs)).toBeLessThanOrEqual(10);
  });
});

describe("nets", () => {
  it("joins a board's ground pins and what wires join", () => {
    const s = tpl("Ночник");
    const nets = netsOf(s, defs);
    for (const w of s.wires)
      expect(nets.get(`${w.a.node}/${w.a.pin}`)).toBe(nets.get(`${w.b.node}/${w.b.pin}`));
  });
});

describe("breadboard", () => {
  const withBoard = () => {
    const s = empty();
    s.nodes.push({ id: "n1", part: "breadboard", label: "BB", x: 0, y: 0 });
    return s;
  };

  it("snaps a part dropped over it into the holes and plugs every leg in", () => {
    const s = withBoard();
    const hole = pinPositions(s.nodes[0], defs.get("breadboard"), "layout").find(
      (h) => h.pin.id === "c10",
    )!;
    // Drop a button a few pixels off, its first pin near c10.
    const button = { id: "n2", part: "button", label: "B", x: 0, y: 0 };
    const p0 = pinPositions(button, defs.get("button"), "layout")[0];
    button.x = hole.x - p0.x + 4;
    button.y = hole.y - p0.y - 3;
    s.nodes.push(button);
    const shift = snapToHoles(s, defs, button);
    expect(shift).not.toBeNull();
    button.x += shift!.dx;
    button.y += shift!.dy;
    const plugged = replug(s, defs, "n2");
    const plugs = plugged.wires.filter((w) => w.plug);
    expect(plugs.length).toBeGreaterThan(0);
    expect(plugs.some((w) => w.b.pin === "c10")).toBe(true);
    expect(mounted(plugged, "n1")).toEqual(["n2"]);
    // Off the board: unplugged.
    plugged.nodes[1] = { ...plugged.nodes[1], x: 2000 };
    expect(replug(plugged, defs, "n2").wires.filter((w) => w.plug)).toHaveLength(0);
  });

  it("joins a column of five, not across the channel or the next column", () => {
    const s = withBoard();
    const nets = netsOf(s, defs);
    const n = (pin: string) => nets.get(`n1/${pin}`);
    expect(n("a3")).toBe(n("e3"));
    expect(n("a3")).not.toBe(n("f3"));
    expect(n("a3")).not.toBe(n("a4"));
    expect(n("tp1")).toBe(n("tp25"));
    expect(n("tp1")).not.toBe(n("tn1"));
  });

  it("every hole of its drawing is a pin of the part, inside the outline", () => {
    const b = withBoard().nodes[0];
    const holes = pinPositions(b, defs.get("breadboard"), "layout");
    expect(holes).toHaveLength(400);
    const f = footprint(b, defs.get("breadboard"));
    for (const h of holes) {
      expect(h.x).toBeGreaterThan(f.x);
      expect(h.y).toBeGreaterThan(f.y);
      expect(h.x).toBeLessThan(f.x + f.w);
      expect(h.y).toBeLessThan(f.y + f.h);
    }
  });
});

describe("assembly", () => {
  it("lays every wire once, supply and ground before signals", () => {
    for (const t of templates) {
      const steps = assemblySteps(t, defs);
      const all = steps.flatMap((s) => s.wires);
      expect(new Set(all).size).toBe(t.wires.length);
      const firstSignal = steps.findIndex((s) => s.kind === "signal");
      const lastPower = steps.map((s) => s.kind).lastIndexOf("power");
      if (firstSignal >= 0 && lastPower >= 0) expect(lastPower).toBeLessThan(firstSignal);
    }
  });
  it("puts motor wires with the signals, not with the supply", () => {
    const cart = templates.find((t) => t.nodes.some((n) => n.part === "l298n"))!;
    const steps = assemblySteps(cart, defs);
    const motor = new Set(cart.nodes.filter((n) => n.part === "dc-motor").map((n) => n.id));
    for (const s of steps) {
      const w = cart.wires.find((x) => x.id === s.wires[0])!;
      if (motor.has(w.a.node) || motor.has(w.b.node)) expect(s.kind).toBe("signal");
    }
  });
});

describe("free spot", () => {
  it("puts a new part where it overlaps nothing", () => {
    for (const t of templates) {
      for (const part of ["breadboard", "led", "l298n"]) {
        const at = freeSpot(t, defs, part);
        const r = footprint({ id: "_", part, label: "", ...at }, defs.get(part));
        for (const n of t.nodes) {
          const b = footprint(n, defs.get(n.part));
          const apart =
            r.x >= b.x + b.w || b.x >= r.x + r.w || r.y >= b.y + b.h || b.y >= r.y + r.h;
          expect(apart).toBe(true);
        }
      }
    }
  });
});
