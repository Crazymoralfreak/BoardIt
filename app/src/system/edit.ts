// Editing several parts at once, nets, and the assembly order: pure functions over a System.

import type { End, PartDef, Rule, SysNode, System, Wire } from "./api";
import { footprint, nextId, pinPositions } from "./geometry";
import type { Rect } from "./route";

const key = (e: End) => `${e.node}/${e.pin}`;

/** Every pin's net: wires, a part's own ground and supply pins, and breadboard rows. */
export function netsOf(sys: System, defs: Map<string, PartDef>): Map<string, number> {
  const parent = new Map<string, string>();
  const find = (k: string): string => {
    let r = k;
    while (parent.has(r) && parent.get(r) !== r) r = parent.get(r)!;
    let x = k;
    while (parent.has(x) && parent.get(x) !== r) {
      const n = parent.get(x)!;
      parent.set(x, r);
      x = n;
    }
    return r;
  };
  const join = (a: string, b: string) => {
    if (!parent.has(a)) parent.set(a, a);
    if (!parent.has(b)) parent.set(b, b);
    const ra = find(a);
    const rb = find(b);
    if (ra !== rb) parent.set(ra, rb);
  };
  for (const n of sys.nodes) {
    const def = defs.get(n.part);
    if (!def) continue;
    const first = new Map<string, string>();
    for (const p of def.pins) {
      const k = `${n.id}/${p.id}`;
      if (!parent.has(k)) parent.set(k, k);
      const g =
        p.kind === "ground"
          ? "gnd"
          : p.kind === "power" && p.source
            ? `v${Math.round(p.v * 10)}`
            : null;
      if (!g) continue;
      const f = first.get(g);
      if (f) join(f, k);
      else first.set(g, k);
    }
    for (const group of def.bus ?? [])
      for (let i = 1; i < group.length; i++) join(`${n.id}/${group[0]}`, `${n.id}/${group[i]}`);
  }
  for (const w of sys.wires) join(key(w.a), key(w.b));
  const ids = new Map<string, number>();
  const out = new Map<string, number>();
  for (const k of parent.keys()) {
    const r = find(k);
    if (!ids.has(r)) ids.set(r, ids.size);
    out.set(k, ids.get(r)!);
  }
  return out;
}

/** The pins and wires on one net. */
export function netMembers(sys: System, nets: Map<string, number>, net: number) {
  const pins = new Set<string>();
  for (const [k, v] of nets) if (v === net) pins.add(k);
  const wires = new Set(sys.wires.filter((w) => nets.get(key(w.a)) === net).map((w) => w.id));
  return { pins, wires };
}

// ---------- Copy and paste ----------

export interface Clip {
  boardit: "nodes";
  nodes: SysNode[];
  wires: Wire[];
  rules: Rule[];
}

/** The parts, the wires between them, and the rules their controllers run. */
export function copyNodes(sys: System, ids: string[]): Clip {
  const set = new Set(ids);
  return {
    boardit: "nodes",
    nodes: sys.nodes.filter((n) => set.has(n.id)),
    wires: sys.wires.filter((w) => set.has(w.a.node) && set.has(w.b.node)),
    rules: sys.rules.filter((r) => set.has(r.node)),
  };
}

export function parseClip(text: string): Clip | null {
  try {
    const v = JSON.parse(text) as Partial<Clip>;
    if (v?.boardit !== "nodes" || !Array.isArray(v.nodes) || !Array.isArray(v.wires)) return null;
    return { boardit: "nodes", nodes: v.nodes, wires: v.wires, rules: v.rules ?? [] };
  } catch {
    return null;
  }
}

/** Renames node ids wherever a rule names them (sensor, target, to). */
function renameIn<T>(v: T, map: Map<string, string>): T {
  if (Array.isArray(v)) return v.map((x) => renameIn(x, map)) as T;
  if (v && typeof v === "object") {
    const out: Record<string, unknown> = {};
    for (const [k, x] of Object.entries(v as Record<string, unknown>))
      out[k] =
        typeof x === "string" && (k === "sensor" || k === "target" || k === "to" || k === "node")
          ? (map.get(x) ?? x)
          : renameIn(x, map);
    return out as T;
  }
  return v;
}

/** Adds a copy of the clip, moved by (dx, dy), with fresh ids. Returns the new node ids. */
export function pasteClip(
  sys: System,
  clip: Clip,
  dx: number,
  dy: number,
  defs: Map<string, PartDef>,
): { sys: System; ids: string[] } {
  const nodes = [...sys.nodes];
  const map = new Map<string, string>();
  for (const n of clip.nodes) {
    if (!defs.has(n.part)) continue;
    const id = nextId(nodes, "n");
    map.set(n.id, id);
    // A board bound to real hardware stays bound only once.
    const { binding: _binding, ...rest } = n;
    void _binding;
    nodes.push({ ...rest, id, x: n.x + dx, y: n.y + dy });
  }
  const wires = [...sys.wires];
  for (const w of clip.wires) {
    const a = map.get(w.a.node);
    const b = map.get(w.b.node);
    if (!a || !b) continue;
    wires.push({
      ...w,
      id: nextId(wires, "w"),
      a: { ...w.a, node: a },
      b: { ...w.b, node: b },
      ...(w.points ? { points: w.points.map(([x, y]): [number, number] => [x + dx, y + dy]) } : {}),
    });
  }
  const rules = [...sys.rules];
  for (const r of clip.rules) {
    if (!map.has(r.node)) continue;
    rules.push({ ...renameIn(r, map), id: nextId(rules, "r") });
  }
  return { sys: { ...sys, nodes, wires, rules }, ids: [...map.values()] };
}

export function removeNodes(sys: System, ids: string[]): System {
  const set = new Set(ids);
  return {
    ...sys,
    nodes: sys.nodes.filter((n) => !set.has(n.id)),
    wires: sys.wires.filter((w) => !set.has(w.a.node) && !set.has(w.b.node)),
    links: sys.links.filter((l) => !set.has(l.a) && !set.has(l.b)),
    rules: sys.rules.filter((r) => !set.has(r.node)),
  };
}

// ---------- Align ----------

export type Align = "left" | "hcenter" | "right" | "top" | "vcenter" | "bottom";

/** Lines the parts' outlines up on one edge or middle (layout view). */
export function alignNodes(
  sys: System,
  defs: Map<string, PartDef>,
  ids: string[],
  how: Align,
): System {
  const set = new Set(ids);
  const boxes = new Map<string, Rect>();
  for (const n of sys.nodes) if (set.has(n.id)) boxes.set(n.id, footprint(n, defs.get(n.part)));
  if (boxes.size < 2) return sys;
  const all = [...boxes.values()];
  const x0 = Math.min(...all.map((b) => b.x));
  const x1 = Math.max(...all.map((b) => b.x + b.w));
  const y0 = Math.min(...all.map((b) => b.y));
  const y1 = Math.max(...all.map((b) => b.y + b.h));
  const snap = (v: number) => Math.round(v / 10) * 10;
  return {
    ...sys,
    nodes: sys.nodes.map((n) => {
      const b = boxes.get(n.id);
      if (!b) return n;
      let dx = 0;
      let dy = 0;
      if (how === "left") dx = x0 - b.x;
      if (how === "right") dx = x1 - (b.x + b.w);
      if (how === "hcenter") dx = (x0 + x1) / 2 - (b.x + b.w / 2);
      if (how === "top") dy = y0 - b.y;
      if (how === "bottom") dy = y1 - (b.y + b.h);
      if (how === "vcenter") dy = (y0 + y1) / 2 - (b.y + b.h / 2);
      return { ...n, x: snap(n.x + dx), y: snap(n.y + dy) };
    }),
  };
}

/** Nodes whose outline meets the box (rubber-band selection). */
export function nodesIn(
  sys: System,
  defs: Map<string, PartDef>,
  r: Rect,
  mode: "layout" | "blocks",
  box: (n: SysNode) => Rect,
): string[] {
  return sys.nodes
    .filter((n) => {
      const b = mode === "layout" ? footprint(n, defs.get(n.part)) : box(n);
      return b.x < r.x + r.w && b.x + b.w > r.x && b.y < r.y + r.h && b.y + b.h > r.y;
    })
    .map((n) => n.id);
}

// ---------- Breadboard ----------

/** Within this distance a part's pin goes into a hole. */
const SNAP = 6;

const isBoard = (n: SysNode | undefined, defs: Map<string, PartDef>) =>
  !!n && defs.get(n.part)?.sim === "breadboard";

/** The breadboard a node is plugged into, if any. */
export function mountOf(sys: System, id: string): string | null {
  const w = sys.wires.find((x) => x.plug && (x.a.node === id || x.b.node === id));
  if (!w) return null;
  return w.a.node === id ? w.b.node : w.a.node;
}

/** Nodes plugged into a breadboard. */
export function mounted(sys: System, board: string): string[] {
  const out = new Set<string>();
  for (const w of sys.wires) {
    if (!w.plug) continue;
    if (w.a.node === board) out.add(w.b.node);
    if (w.b.node === board) out.add(w.a.node);
  }
  return [...out];
}

/**
 * Where a part dropped near a breadboard snaps so its pins sit in holes: the shift to apply,
 * or null when it is not over one.
 */
export function snapToHoles(
  sys: System,
  defs: Map<string, PartDef>,
  node: SysNode,
): { dx: number; dy: number } | null {
  if (isBoard(node, defs)) return null;
  const pins = pinPositions(node, defs.get(node.part), "layout");
  if (!pins.length) return null;
  for (const b of sys.nodes) {
    if (b.id === node.id || !isBoard(b, defs)) continue;
    const f = footprint(b, defs.get(b.part));
    const inside = pins.filter((p) => p.x > f.x && p.x < f.x + f.w && p.y > f.y && p.y < f.y + f.h);
    if (inside.length < pins.length) continue;
    const holes = pinPositions(b, defs.get(b.part), "layout");
    let best: { dx: number; dy: number; d: number } | null = null;
    const p0 = pins[0];
    for (const h of holes) {
      const d = Math.hypot(h.x - p0.x, h.y - p0.y);
      if (d < 30 && (!best || d < best.d)) best = { dx: h.x - p0.x, dy: h.y - p0.y, d };
    }
    if (best) return { dx: best.dx, dy: best.dy };
  }
  return null;
}

/** Replaces a node's plug wires with those its pins now sit on. */
export function replug(sys: System, defs: Map<string, PartDef>, id: string): System {
  const node = sys.nodes.find((n) => n.id === id);
  let wires = sys.wires.filter((w) => !(w.plug && (w.a.node === id || w.b.node === id)));
  if (!node || isBoard(node, defs)) return { ...sys, wires };
  const pins = pinPositions(node, defs.get(node.part), "layout");
  for (const b of sys.nodes) {
    if (b.id === id || !isBoard(b, defs)) continue;
    const holes = pinPositions(b, defs.get(b.part), "layout");
    for (const p of pins) {
      const h = holes.find((x) => Math.hypot(x.x - p.x, x.y - p.y) <= SNAP);
      if (!h) continue;
      wires = [
        ...wires,
        {
          id: nextId(wires, "w"),
          a: { node: id, pin: p.pin.id },
          b: { node: b.id, pin: h.pin.id },
          plug: true,
        },
      ];
    }
  }
  return { ...sys, wires };
}

// ---------- Assembly ----------

export interface Step {
  /** The wires this step lays (one, or a part's legs into a breadboard). */
  wires: string[];
  kind: "power" | "plug" | "signal";
  /** Node the step is about (the part plugged, or the far end of a signal wire). */
  node: string;
}

/**
 * The order to build it in: parts into the breadboard, then supply and ground wires, then
 * signals part by part, each wire once.
 */
/** Supply or ground for assembly: a wire to a source or to ground. Motor and load wires are not. */
function supplyKind(w: Wire, sys: System, defs: Map<string, PartDef>): "gnd" | "supply" | null {
  const pins = [w.a, w.b].map((e) => {
    const n = sys.nodes.find((x) => x.id === e.node);
    return n ? defs.get(n.part)?.pins.find((p) => p.id === e.pin) : undefined;
  });
  if (pins.some((p) => p?.kind === "ground")) return "gnd";
  return pins.some((p) => p?.kind === "power" && p.source) ? "supply" : null;
}

export function assemblySteps(sys: System, defs: Map<string, PartDef>): Step[] {
  const steps: Step[] = [];
  const plugs = new Map<string, string[]>();
  for (const w of sys.wires) {
    if (!w.plug) continue;
    const n = isBoard(
      sys.nodes.find((x) => x.id === w.a.node),
      defs,
    )
      ? w.b.node
      : w.a.node;
    plugs.set(n, [...(plugs.get(n) ?? []), w.id]);
  }
  for (const n of sys.nodes) {
    const ws = plugs.get(n.id);
    if (ws) steps.push({ wires: ws, kind: "plug", node: n.id });
  }
  const loose = sys.wires.filter((w) => !w.plug);
  const power = loose.filter((w) => supplyKind(w, sys, defs) !== null);
  // Supply before ground on each part reads better: sort by node order, then supply first.
  const order = new Map(sys.nodes.map((n, i) => [n.id, i]));
  const far = (w: Wire) => {
    const a = order.get(w.a.node) ?? 0;
    const b = order.get(w.b.node) ?? 0;
    return a >= b ? w.a.node : w.b.node;
  };
  const byNode = (a: Wire, b: Wire) => (order.get(far(a)) ?? 0) - (order.get(far(b)) ?? 0);
  power.sort((a, b) => {
    const ga = supplyKind(a, sys, defs) === "gnd" ? 1 : 0;
    const gb = supplyKind(b, sys, defs) === "gnd" ? 1 : 0;
    return byNode(a, b) || ga - gb;
  });
  for (const w of power) steps.push({ wires: [w.id], kind: "power", node: far(w) });
  const signal = loose.filter((w) => supplyKind(w, sys, defs) === null).sort(byNode);
  for (const w of signal) steps.push({ wires: [w.id], kind: "signal", node: far(w) });
  return steps;
}

/** A free place for a new part: the first spot near the others where it overlaps none of them. */
export function freeSpot(
  sys: System,
  defs: Map<string, PartDef>,
  part: string,
  within?: Rect,
  gap = 40,
): { x: number; y: number } {
  const def = defs.get(part);
  const probe = (x: number, y: number) => footprint({ id: "_", part, label: "", x, y }, def);
  const boxes = sys.nodes.map((n) => footprint(n, defs.get(n.part)));
  if (!boxes.length) return within ? { x: within.x + 80, y: within.y + 60 } : { x: 80, y: 60 };
  const x0 = Math.min(...boxes.map((b) => b.x));
  const y0 = Math.min(...boxes.map((b) => b.y));
  const x1 = Math.max(...boxes.map((b) => b.x + b.w));
  const y1 = Math.max(...boxes.map((b) => b.y + b.h));
  const hits = (r: Rect) =>
    boxes.some(
      (b) =>
        r.x < b.x + b.w + gap &&
        b.x < r.x + r.w + gap &&
        r.y < b.y + b.h + gap &&
        b.y < r.y + r.h + gap,
    );
  const own = probe(0, 0);
  const step = 20;
  // On screen first, when the caller says where that is.
  if (within)
    for (let y = within.y + gap; y + own.h <= within.y + within.h - gap; y += step)
      for (let x = within.x + gap; x + own.w <= within.x + within.w - gap; x += step) {
        const r = probe(x - own.x, y - own.y);
        if (!hits(r)) return { x: x - own.x, y: y - own.y };
      }
  // Inside the drawing first, row by row, then in a band to its right, then below it.
  for (let y = y0; y <= y1; y += step)
    for (let x = x0; x <= x1 + own.w; x += step) {
      const r = probe(x - own.x, y - own.y);
      if (!hits(r)) return { x: x - own.x, y: y - own.y };
    }
  return { x: x0 - own.x, y: y1 + gap - own.y };
}
