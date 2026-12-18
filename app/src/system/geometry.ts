import type { End, PartDef, PinDef, SysNode, System, Wire } from "./api";

/** Two views of one system: the real wiring, or just the blocks and what joins them. */
export type ViewMode = "layout" | "blocks";

export const ROW = 18;
export const HEAD = 38;
const PAD = 10;

export interface Box {
  w: number;
  h: number;
}

const sides = (def: PartDef | undefined) => {
  const l = def?.pins.filter((p) => p.side !== "r") ?? [];
  const r = def?.pins.filter((p) => p.side === "r") ?? [];
  return { l, r };
};

export function nodeBox(def: PartDef | undefined, mode: ViewMode): Box {
  if (mode === "blocks") return { w: 170, h: 58 };
  const { l, r } = sides(def);
  const rows = Math.max(l.length, r.length, 1);
  const wide = def?.category === "board" || def?.category === "mcu";
  return { w: wide ? 200 : 150, h: HEAD + rows * ROW + PAD };
}

export interface PinPos {
  pin: PinDef;
  x: number;
  y: number;
  side: "l" | "r";
}

/** Where each pin of a node is, in canvas units. */
export function pinPositions(node: SysNode, def: PartDef | undefined, mode: ViewMode): PinPos[] {
  if (mode === "blocks" || !def) return [];
  const { w } = nodeBox(def, mode);
  const { l, r } = sides(def);
  const at = (pins: PinDef[], side: "l" | "r") =>
    pins.map((pin, i) => ({
      pin,
      side,
      x: node.x + (side === "l" ? 0 : w),
      y: node.y + HEAD + i * ROW + ROW / 2,
    }));
  return [...at(l, "l"), ...at(r, "r")];
}

export function pinPos(
  sys: System,
  defs: Map<string, PartDef>,
  e: End,
  mode: ViewMode,
): PinPos | null {
  const n = sys.nodes.find((x) => x.id === e.node);
  if (!n) return null;
  return pinPositions(n, defs.get(n.part), mode).find((p) => p.pin.id === e.pin) ?? null;
}

export function center(node: SysNode, def: PartDef | undefined, mode: ViewMode) {
  const b = nodeBox(def, mode);
  return { x: node.x + b.w / 2, y: node.y + b.h / 2 };
}

/** A smooth wire leaving each pin outward, then meeting in the middle. */
export function wirePath(a: PinPos, b: PinPos): string {
  const out = (p: PinPos) => (p.side === "l" ? -1 : 1);
  const d = Math.max(40, Math.abs(a.x - b.x) / 2);
  return `M${a.x},${a.y} C${a.x + out(a) * d},${a.y} ${b.x + out(b) * d},${b.y} ${b.x},${b.y}`;
}

/** Wire colour from what it carries: supply by voltage, ground, or signal. */
export function wireColor(w: Wire, sys: System, defs: Map<string, PartDef>): string {
  if (w.color) return w.color;
  const pins = [w.a, w.b].map((e) => {
    const n = sys.nodes.find((x) => x.id === e.node);
    return n ? defs.get(n.part)?.pins.find((p) => p.id === e.pin) : undefined;
  });
  if (pins.some((p) => p?.kind === "ground")) return "var(--wire-ground)";
  const pw =
    pins.find((p) => p?.kind === "power" && p.source) ?? pins.find((p) => p?.kind === "power");
  if (pw) return pw.v >= 4.5 ? "var(--wire-5v)" : "var(--wire-3v3)";
  if (pins.some((p) => p?.funcs?.some((f) => f === "SDA" || f === "SCL"))) return "var(--wire-i2c)";
  return "var(--wire-signal)";
}

/** Pairs of nodes joined by wires, for the block view (one line per pair). */
export function wiredPairs(sys: System): { a: string; b: string; count: number }[] {
  const m = new Map<string, { a: string; b: string; count: number }>();
  for (const w of sys.wires) {
    if (w.a.node === w.b.node) continue;
    const [a, b] = [w.a.node, w.b.node].sort();
    const k = `${a}|${b}`;
    const e = m.get(k) ?? { a, b, count: 0 };
    e.count++;
    m.set(k, e);
  }
  return [...m.values()];
}

/** The smallest box that holds every node (for export and "fit"). */
export function bounds(sys: System, defs: Map<string, PartDef>, mode: ViewMode) {
  if (!sys.nodes.length) return { x: 0, y: 0, w: 800, h: 500 };
  let x0 = Infinity,
    y0 = Infinity,
    x1 = -Infinity,
    y1 = -Infinity;
  for (const n of sys.nodes) {
    const b = nodeBox(defs.get(n.part), mode);
    x0 = Math.min(x0, n.x - 60);
    y0 = Math.min(y0, n.y - 30);
    x1 = Math.max(x1, n.x + b.w + 60);
    y1 = Math.max(y1, n.y + b.h + 30);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

export const nextId = (items: { id: string }[], prefix: string) => {
  let n = 1;
  const used = new Set(items.map((i) => i.id));
  while (used.has(`${prefix}${n}`)) n++;
  return `${prefix}${n}`;
};

/** Everything that hangs on a node goes with it. */
export function removeNode(sys: System, id: string): System {
  return {
    ...sys,
    nodes: sys.nodes.filter((n) => n.id !== id),
    wires: sys.wires.filter((w) => w.a.node !== id && w.b.node !== id),
    links: sys.links.filter((l) => l.a !== id && l.b !== id),
    rules: sys.rules.filter((r) => r.node !== id),
  };
}
