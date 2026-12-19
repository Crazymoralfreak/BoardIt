import type { End, PartDef, PinDef, SysNode, System, Wire } from "./api";
import { nodeArt, type Dir } from "./art/geom";
import { CLEAR, exitPoint, routeAll, type Job, type Pt, type Rect, type Term } from "./route";

/** Two views of one system: the real wiring, or just the blocks and what joins them. */
export type ViewMode = "layout" | "blocks";

export interface Box {
  w: number;
  h: number;
}

export function nodeBox(def: PartDef | undefined, mode: ViewMode, node?: SysNode): Box {
  if (mode === "blocks") return { w: 190, h: 64 };
  const a = nodeArt(node ?? {}, def);
  return { w: a.w, h: a.h };
}

export interface PinPos {
  pin: PinDef;
  x: number;
  y: number;
  dir: Dir;
  jog?: Pt;
}

/** Where each wireable pin of a node is, in canvas units. */
export function pinPositions(node: SysNode, def: PartDef | undefined, mode: ViewMode): PinPos[] {
  if (mode === "blocks" || !def) return [];
  const out: PinPos[] = [];
  for (const a of nodeArt(node, def).pins) {
    const pin = a.id ? def.pins.find((p) => p.id === a.id) : undefined;
    if (pin) out.push({ pin, x: node.x + a.x, y: node.y + a.y, dir: a.dir, jog: a.jog });
  }
  return out;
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

/** A node with what it takes on the canvas: the part and its name tags. */
export function footprint(node: SysNode, def: PartDef | undefined): Rect {
  const a = nodeArt(node, def);
  return {
    x: node.x - a.pad.l,
    y: node.y - a.pad.u,
    w: a.w + a.pad.l + a.pad.r,
    h: a.h + a.pad.u + a.pad.d,
  };
}

/** Where a part's name goes: above it, or below when wires leave its top under the name. */
export function captionAt(
  node: SysNode,
  def: PartDef | undefined,
): { x: number; y: number; box: Rect } {
  const a = nodeArt(node, def);
  const fx = -a.pad.l;
  const fy = -a.pad.u;
  const fh = a.h + a.pad.u + a.pad.d;
  const lead = node.binding ? 16 : 0;
  const w = lead + Math.ceil(node.label.length * 8.8) + 6;
  // A breadboard's holes sit inside it: no wire leaves past its name.
  const holes = def?.sim === "breadboard";
  const under = (dir: Dir) =>
    !holes && a.pins.some((p) => p.dir === dir && p.x >= fx - 10 && p.x <= fx + w + 10);
  const up = under("u");
  const down = under("d");
  if (up && down) {
    // Wires leave both above and below: the name stays above, moved clear of the pins going up.
    const x = Math.max(...a.pins.filter((p) => p.dir === "u").map((p) => p.x)) + 12;
    const y = fy - 12;
    return { x: x + lead, y, box: { x: node.x + x, y: node.y + y - 16, w, h: 21 } };
  }
  const below = up && !down;
  const y = below ? fy + fh + 24 : fy - 12;
  return { x: fx + lead, y, box: { x: node.x + fx, y: node.y + y - 16, w, h: 21 } };
}

export function center(node: SysNode, def: PartDef | undefined, mode: ViewMode) {
  const b = nodeBox(def, mode, node);
  return { x: node.x + b.w / 2, y: node.y + b.h / 2 };
}

/** How a wire leaves a pin and where it comes clear of the part. */
export function term(node: SysNode, def: PartDef | undefined, pp: PinPos): Term {
  const pin = { x: pp.x, y: pp.y };
  return {
    pin,
    dir: pp.dir,
    jog: pp.jog,
    exit: exitPoint(pin, pp.dir, pp.jog, footprint(node, def)),
  };
}

/** Parts, grown by the clearance wires keep from them. */
export function obstacles(sys: System, defs: Map<string, PartDef>): Rect[] {
  return sys.nodes.flatMap((n) => {
    const f = footprint(n, defs.get(n.part));
    const c = captionAt(n, defs.get(n.part)).box;
    return [
      { x: f.x - CLEAR, y: f.y - CLEAR, w: f.w + 2 * CLEAR, h: f.h + 2 * CLEAR },
      { x: c.x - 4, y: c.y - 4, w: c.w + 8, h: c.h + 8 },
    ];
  });
}

/** The wires to lay on the layout view, skipping those `skip` says are drawn otherwise. */
export function wireJobs(
  sys: System,
  defs: Map<string, PartDef>,
  skip: (w: Wire) => boolean = () => false,
): Job[] {
  const jobs: Job[] = [];
  for (const w of sys.wires) {
    if (skip(w)) continue;
    const na = sys.nodes.find((n) => n.id === w.a.node);
    const nb = sys.nodes.find((n) => n.id === w.b.node);
    if (!na || !nb) continue;
    const pa = pinPos(sys, defs, w.a, "layout");
    const pb = pinPos(sys, defs, w.b, "layout");
    if (!pa || !pb) continue;
    jobs.push({
      id: w.id,
      a: term(na, defs.get(na.part), pa),
      b: term(nb, defs.get(nb.part), pb),
      via: w.points?.length ? w.points.map(([x, y]) => ({ x, y })) : undefined,
    });
  }
  return jobs;
}

/** Every wire's path on the layout view. */
export function routeWires(
  sys: System,
  defs: Map<string, PartDef>,
  skip?: (w: Wire) => boolean,
): Map<string, Pt[]> {
  return routeAll(wireJobs(sys, defs, skip), obstacles(sys, defs));
}

/** Links (MQTT, Wi-Fi…) as dashed routes between the facing sides of two parts. */
export function linkJobs(sys: System, defs: Map<string, PartDef>): Job[] {
  const foot = (id: string) => {
    const n = sys.nodes.find((x) => x.id === id);
    return n ? footprint(n, defs.get(n.part)) : null;
  };
  const sides: { link: string; node: string; dir: Dir }[] = [];
  const pairs: { id: string; fa: Rect; fb: Rect; da: Dir; db: Dir; a: string; b: string }[] = [];
  for (const l of sys.links) {
    const fa = foot(l.a);
    const fb = foot(l.b);
    if (!fa || !fb) continue;
    const dx = fb.x + fb.w / 2 - (fa.x + fa.w / 2);
    const dy = fb.y + fb.h / 2 - (fa.y + fa.h / 2);
    // Above or below one another: join top to bottom, so a link never lands among the pins
    // down a board's side; side by side: join the facing sides.
    const apartV = fa.y + fa.h <= fb.y || fb.y + fb.h <= fa.y;
    const apartH = fa.x + fa.w <= fb.x || fb.x + fb.w <= fa.x;
    const flat = apartV ? false : apartH ? true : Math.abs(dx) * 0.6 > Math.abs(dy);
    const da: Dir = flat ? (dx > 0 ? "r" : "l") : dy > 0 ? "d" : "u";
    const db: Dir = flat ? (dx > 0 ? "l" : "r") : dy > 0 ? "u" : "d";
    sides.push({ link: l.id, node: l.a, dir: da }, { link: l.id, node: l.b, dir: db });
    pairs.push({ id: l.id, fa, fb, da, db, a: l.a, b: l.b });
  }
  const anchor = (f: Rect, d: Dir, node: string, link: string): Term => {
    const same = sides.filter((s) => s.node === node && s.dir === d);
    const i = same.findIndex((s) => s.link === link);
    const off = (i - (same.length - 1) / 2) * 22;
    const pin =
      d === "l" || d === "r"
        ? { x: d === "l" ? f.x : f.x + f.w, y: f.y + f.h / 2 + off }
        : { x: f.x + f.w / 2 + off, y: d === "u" ? f.y : f.y + f.h };
    return { pin, dir: d, exit: exitPoint(pin, d, undefined, f) };
  };
  return pairs.map((p) => ({
    id: p.id,
    a: anchor(p.fa, p.da, p.a, p.id),
    b: anchor(p.fb, p.db, p.b, p.id),
  }));
}

/** Power and ground wires, which can be drawn as labels at their pins instead. */
export function powerKind(w: Wire, sys: System, defs: Map<string, PartDef>): "gnd" | number | null {
  const pins = [w.a, w.b].map((e) => {
    const n = sys.nodes.find((x) => x.id === e.node);
    return n ? defs.get(n.part)?.pins.find((p) => p.id === e.pin) : undefined;
  });
  if (pins.some((p) => p?.kind === "ground")) return "gnd";
  const pw =
    pins.find((p) => p?.kind === "power" && p.source) ?? pins.find((p) => p?.kind === "power");
  return pw ? pw.v : null;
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
    const b =
      mode === "layout"
        ? footprint(n, defs.get(n.part))
        : { x: n.x, y: n.y, ...nodeBox(defs.get(n.part), mode, n) };
    x0 = Math.min(x0, b.x - 60);
    y0 = Math.min(y0, b.y - 40);
    x1 = Math.max(x1, b.x + b.w + 60);
    y1 = Math.max(y1, b.y + b.h + 40);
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
/** Turns a part a quarter turn clockwise about its middle. */
export function turnNode(sys: System, id: string, defs: Map<string, PartDef>): System {
  return {
    ...sys,
    nodes: sys.nodes.map((n) => {
      if (n.id !== id) return n;
      const def = defs.get(n.part);
      const before = nodeArt(n, def);
      const rot = ((n.rot ?? 0) + 90) % 360;
      const after = nodeArt({ rot }, def);
      if (after === before) return n;
      const out: SysNode = {
        ...n,
        x: Math.round(n.x + (before.w - after.w) / 2),
        y: Math.round(n.y + (before.h - after.h) / 2),
      };
      if (rot) out.rot = rot;
      else delete out.rot;
      return out;
    }),
  };
}

export function removeNode(sys: System, id: string): System {
  return {
    ...sys,
    nodes: sys.nodes.filter((n) => n.id !== id),
    wires: sys.wires.filter((w) => w.a.node !== id && w.b.node !== id),
    links: sys.links.filter((l) => l.a !== id && l.b !== id),
    rules: sys.rules.filter((r) => r.node !== id),
  };
}
