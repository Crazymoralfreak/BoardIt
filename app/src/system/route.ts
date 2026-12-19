/**
 * Wires as jumpers: each leaves its pin straight, then runs in horizontal and vertical
 * stretches around the parts (never under one), keeping clear of the wires already laid.
 */
import type { Dir } from "./art/geom";

export interface Pt {
  x: number;
  y: number;
}
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** One end of a wire: the pin, how the wire leaves it, and where it is clear of the part. */
export interface Term {
  pin: Pt;
  dir: Dir;
  /** A first step off the pin, across the way it leaves (the inner row of a header). */
  jog?: Pt;
  /** First point outside the part (and its name tags), on the line the wire leaves along. */
  exit: Pt;
}

export interface Job {
  id: string;
  a: Term;
  b: Term;
  /** Points the user pinned the wire to, in order from `a`. */
  via?: Pt[];
}

/** Clearance kept around parts, px. */
export const CLEAR = 14;
/** Wires of different nets keep at least this far apart where they run side by side, px. */
export const SPACING = 7;
/** Spacing of the free lines wires may run along, px. */
const STEP = 14;
const BEND = 36;
const ALONG = 30;
const NEAR = 2.5;
/** Running closer than SPACING to a laid wire costs this much per px. */
const TIGHT = 24;
const CROSS = 10;

const DX: Record<Dir, number> = { l: -1, r: 1, u: 0, d: 0 };
const DY: Record<Dir, number> = { l: 0, r: 0, u: -1, d: 1 };

/** Where a wire from `pin` comes clear of `foot` (the part with its tags), leaving along `dir`. */
export function exitPoint(pin: Pt, dir: Dir, jog: Pt | undefined, foot: Rect): Pt {
  const x = pin.x + (jog?.x ?? 0);
  const y = pin.y + (jog?.y ?? 0);
  switch (dir) {
    case "l":
      return { x: foot.x - CLEAR, y };
    case "r":
      return { x: foot.x + foot.w + CLEAR, y };
    case "u":
      return { x, y: foot.y - CLEAR };
    case "d":
      return { x, y: foot.y + foot.h + CLEAR };
  }
}

/** The stretch from the pin to its exit point. */
export function stub(t: Term): Pt[] {
  const pts: Pt[] = [t.pin];
  if (t.jog) pts.push({ x: t.pin.x + t.jog.x, y: t.pin.y + t.jog.y });
  pts.push(t.exit);
  return pts;
}

const inside = (r: Rect, x: number, y: number) =>
  x > r.x + 0.5 && x < r.x + r.w - 0.5 && y > r.y + 0.5 && y < r.y + r.h - 0.5;

/** Laid wires, as horizontal and vertical stretches keyed by their line. */
class Used {
  h = new Map<number, [number, number][]>();
  v = new Map<number, [number, number][]>();
  hKeys: number[] = [];
  vKeys: number[] = [];
  add(pts: Pt[]) {
    for (let i = 1; i < pts.length; i++) {
      const a = pts[i - 1];
      const b = pts[i];
      if (Math.abs(a.y - b.y) < 0.01) this.put(this.h, this.hKeys, a.y, a.x, b.x);
      else if (Math.abs(a.x - b.x) < 0.01) this.put(this.v, this.vKeys, a.x, a.y, b.y);
    }
  }
  private put(m: Map<number, [number, number][]>, keys: number[], k: number, a: number, b: number) {
    const key = Math.round(k * 2) / 2;
    if (!m.has(key)) {
      m.set(key, []);
      keys.push(key);
      keys.sort((x, y) => x - y);
    }
    m.get(key)!.push([Math.min(a, b), Math.max(a, b)]);
  }
}

const overlap = (iv: [number, number][] | undefined, a: number, b: number) => {
  if (!iv) return 0;
  const lo = Math.min(a, b);
  const hi = Math.max(a, b);
  let s = 0;
  for (const [x, y] of iv) s += Math.max(0, Math.min(hi, y) - Math.max(lo, x));
  return s;
};
const covers = (iv: [number, number][] | undefined, c: number) =>
  !!iv && iv.some(([x, y]) => c > x + 0.5 && c < y - 0.5);

/** Grid lines: the ends, the edges of every obstacle, and free lines between. */
function lines(ends: number[], edges: number[], lo: number, hi: number): number[] {
  const v = [...ends, ...edges];
  for (let x = Math.ceil(lo / STEP) * STEP; x <= hi; x += STEP) v.push(x);
  v.sort((a, b) => a - b);
  const out: number[] = [];
  for (const x of v) if (!out.length || x - out[out.length - 1] > 0.75) out.push(x);
  // The ends must be on the grid exactly, whatever edge lies a hair away.
  for (const m of ends) {
    if (out.includes(m)) continue;
    const i = out.findIndex((x) => Math.abs(x - m) <= 0.75 && !ends.includes(x));
    if (i >= 0) out[i] = m;
    else out.push(m);
  }
  return out.sort((a, b) => a - b);
}

class Heap {
  k: number[] = [];
  v: number[] = [];
  push(key: number, val: number) {
    const k = this.k;
    const v = this.v;
    k.push(key);
    v.push(val);
    let i = k.length - 1;
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (k[p] <= k[i]) break;
      [k[p], k[i]] = [k[i], k[p]];
      [v[p], v[i]] = [v[i], v[p]];
      i = p;
    }
  }
  pop(): number {
    const k = this.k;
    const v = this.v;
    const top = v[0];
    const lk = k.pop()!;
    const lv = v.pop()!;
    if (k.length) {
      k[0] = lk;
      v[0] = lv;
      let i = 0;
      for (;;) {
        const l = 2 * i + 1;
        const r = l + 1;
        let m = i;
        if (l < k.length && k[l] < k[m]) m = l;
        if (r < k.length && k[r] < k[m]) m = r;
        if (m === i) break;
        [k[m], k[i]] = [k[i], k[m]];
        [v[m], v[i]] = [v[i], v[m]];
        i = m;
      }
    }
    return top;
  }
  get size() {
    return this.k.length;
  }
}

/** The cheapest path from `s` to `t` on the grid, or null. */
function search(
  s: Pt,
  t: Pt,
  sDir: Dir,
  obstacles: Rect[],
  used: Used,
  margin: number,
  forbid: Pt[],
): Pt[] | null {
  let x0 = Math.min(s.x, t.x) - margin;
  let x1 = Math.max(s.x, t.x) + margin;
  let y0 = Math.min(s.y, t.y) - margin;
  let y1 = Math.max(s.y, t.y) + margin;
  const obs = obstacles.filter((r) => r.x < x1 && r.x + r.w > x0 && r.y < y1 && r.y + r.h > y0);
  // Room to go round whatever the window cuts through, with lanes to spare beside it.
  for (const r of obs) {
    x0 = Math.min(x0, r.x - 3 * SPACING);
    x1 = Math.max(x1, r.x + r.w + 3 * SPACING);
    y0 = Math.min(y0, r.y - 3 * SPACING);
    y1 = Math.max(y1, r.y + r.h + 3 * SPACING);
  }
  // Lanes beside the wires already laid, so a wire can pass them at the right spacing.
  const lanes = (keys: number[], lo: number, hi: number) =>
    keys
      .filter((k) => k > lo - 2 * SPACING && k < hi + 2 * SPACING)
      .flatMap((k) => [k - 2 * SPACING, k - SPACING, k + SPACING, k + 2 * SPACING])
      .filter((k) => k > lo && k < hi);
  const xs = lines(
    [s.x, t.x],
    [
      ...obs.flatMap((r) => [r.x, r.x + r.w, r.x - SPACING, r.x - 2 * SPACING]),
      ...obs.flatMap((r) => [r.x + r.w + SPACING, r.x + r.w + 2 * SPACING]),
      ...lanes(used.vKeys, x0, x1),
    ],
    x0,
    x1,
  );
  const ys = lines(
    [s.y, t.y],
    [
      ...obs.flatMap((r) => [r.y, r.y + r.h, r.y - SPACING, r.y - 2 * SPACING]),
      ...obs.flatMap((r) => [r.y + r.h + SPACING, r.y + r.h + 2 * SPACING]),
      ...lanes(used.hKeys, y0, y1),
    ],
    y0,
    y1,
  );
  const W = xs.length;
  const H = ys.length;
  const si = xs.indexOf(s.x);
  const sj = ys.indexOf(s.y);
  const ti = xs.indexOf(t.x);
  const tj = ys.indexOf(t.y);
  if (si < 0 || sj < 0 || ti < 0 || tj < 0) return null;

  const blocked = new Uint8Array(W * H);
  for (let j = 0; j < H; j++)
    for (let i = 0; i < W; i++)
      if (obs.some((r) => inside(r, xs[i], ys[j]))) blocked[j * W + i] = 1;
  // An edge is blocked if its middle is inside an obstacle (both ends may sit on its edges).
  // ...and if it runs over the end of another pin's stub: wires would seem joined there.
  const stops = forbid.filter((p) => p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1);
  const edgeOk = (i: number, j: number, i2: number, j2: number) => {
    const mx = (xs[i] + xs[i2]) / 2;
    const my = (ys[j] + ys[j2]) / 2;
    if (obs.some((r) => inside(r, mx, my))) return false;
    const lx = Math.min(xs[i], xs[i2]) - 0.25;
    const hx = Math.max(xs[i], xs[i2]) + 0.25;
    const ly = Math.min(ys[j], ys[j2]) - 0.25;
    const hy = Math.max(ys[j], ys[j2]) + 0.25;
    return !stops.some((p) => p.x >= lx && p.x <= hx && p.y >= ly && p.y <= hy);
  };
  // Laid wires near each line.
  const near = (keys: number[], vals: number[]) =>
    vals.map((c) => keys.filter((k) => Math.abs(k - c) < 10 && Math.abs(k - c) > 0.25));
  const nearCost = (k: number, c: number) => (Math.abs(k - c) < SPACING ? TIGHT : NEAR);
  const nearH = near(used.hKeys, ys);
  const nearV = near(used.vKeys, xs);

  const DIRS: Dir[] = ["l", "r", "u", "d"];
  const di = (d: Dir) => DIRS.indexOf(d);
  const N = W * H * 4;
  const g = new Float64Array(N).fill(Infinity);
  const from = new Int32Array(N).fill(-1);
  const heap = new Heap();
  const h = (i: number, j: number) => Math.abs(xs[i] - t.x) + Math.abs(ys[j] - t.y);
  const start = (sj * W + si) * 4 + di(sDir);
  g[start] = 0;
  heap.push(h(si, sj), start);
  let goal = -1;
  while (heap.size) {
    const cur = heap.pop();
    const d = cur & 3;
    const cell = cur >> 2;
    const i = cell % W;
    const j = (cell - i) / W;
    if (i === ti && j === tj) {
      goal = cur;
      break;
    }
    const gc = g[cur];
    for (let nd = 0; nd < 4; nd++) {
      // No turning back.
      if (
        (d === 0 && nd === 1) ||
        (d === 1 && nd === 0) ||
        (d === 2 && nd === 3) ||
        (d === 3 && nd === 2)
      )
        continue;
      const dir = DIRS[nd];
      const i2 = i + DX[dir];
      const j2 = j + DY[dir];
      if (i2 < 0 || j2 < 0 || i2 >= W || j2 >= H) continue;
      const c2 = j2 * W + i2;
      if (blocked[c2] && !(i2 === ti && j2 === tj)) continue;
      if (!edgeOk(i, j, i2, j2)) continue;
      let cost = Math.abs(xs[i2] - xs[i]) + Math.abs(ys[j2] - ys[j]);
      if (nd !== d) cost += BEND;
      if (DY[dir] === 0) {
        const y = Math.round(ys[j] * 2) / 2;
        cost += ALONG * overlap(used.h.get(y), xs[i], xs[i2]);
        for (const k of nearH[j])
          cost += nearCost(k, ys[j]) * overlap(used.h.get(k), xs[i], xs[i2]);
        if (covers(used.v.get(Math.round(xs[i2] * 2) / 2), ys[j])) cost += CROSS;
      } else {
        const x = Math.round(xs[i] * 2) / 2;
        cost += ALONG * overlap(used.v.get(x), ys[j], ys[j2]);
        for (const k of nearV[i])
          cost += nearCost(k, xs[i]) * overlap(used.v.get(k), ys[j], ys[j2]);
        if (covers(used.h.get(Math.round(ys[j2] * 2) / 2), xs[i])) cost += CROSS;
      }
      const ns = c2 * 4 + nd;
      const ng = gc + cost;
      if (ng < g[ns]) {
        g[ns] = ng;
        from[ns] = cur;
        heap.push(ng + h(i2, j2), ns);
      }
    }
  }
  if (goal < 0) return null;
  const pts: Pt[] = [];
  for (let c = goal; c >= 0; c = from[c]) {
    const cell = c >> 2;
    const i = cell % W;
    pts.push({ x: xs[i], y: ys[(cell - i) / W] });
  }
  return pts.reverse();
}

/** Drops points in the middle of straight stretches. */
export function simplify(pts: Pt[]): Pt[] {
  const out: Pt[] = [];
  for (const p of pts) {
    if (
      out.length &&
      Math.abs(out[out.length - 1].x - p.x) < 0.01 &&
      Math.abs(out[out.length - 1].y - p.y) < 0.01
    )
      continue;
    if (out.length >= 2) {
      const a = out[out.length - 2];
      const b = out[out.length - 1];
      const straight =
        (Math.abs(a.x - b.x) < 0.01 && Math.abs(b.x - p.x) < 0.01) ||
        (Math.abs(a.y - b.y) < 0.01 && Math.abs(b.y - p.y) < 0.01);
      if (straight) out.pop();
    }
    out.push(p);
  }
  return out;
}

/** A quick path with no search: out of both pins and across in one or two turns. */
export function quickPath(a: Term, b: Term): Pt[] {
  const p = a.exit;
  const q = b.exit;
  const horizontal = a.dir === "l" || a.dir === "r";
  const mid = horizontal
    ? [
        { x: (p.x + q.x) / 2, y: p.y },
        { x: (p.x + q.x) / 2, y: q.y },
      ]
    : [
        { x: p.x, y: (p.y + q.y) / 2 },
        { x: q.x, y: (p.y + q.y) / 2 },
      ];
  return simplify([...stub(a), ...mid, ...stub(b).reverse()]);
}

const length = (pts: Pt[]) =>
  pts.slice(1).reduce((s, p, i) => s + Math.abs(p.x - pts[i].x) + Math.abs(p.y - pts[i].y), 0);

/** The way a path last ran, at its end. */
function lastDir(pts: Pt[], fallback: Dir): Dir {
  for (let i = pts.length - 1; i > 0; i--) {
    const a = pts[i - 1];
    const b = pts[i];
    if (Math.abs(a.x - b.x) > 0.01) return b.x > a.x ? "r" : "l";
    if (Math.abs(a.y - b.y) > 0.01) return b.y > a.y ? "d" : "u";
  }
  return fallback;
}

/** From one exit to the other through the user's points, a search for each stretch. */
function viaSearch(j: Job, obstacles: Rect[], used: Used, forbid: Pt[]): Pt[] | null {
  const stops = [j.a.exit, ...(j.via ?? []), j.b.exit];
  let dir = j.a.dir;
  const out: Pt[] = [];
  for (let k = 1; k < stops.length; k++) {
    const s = stops[k - 1];
    const t = stops[k];
    const leg = search(s, t, dir, obstacles, used, 160, forbid) ??
      search(s, t, dir, obstacles, used, 600, forbid) ??
        // Nothing round: straight across in two stretches (the user put the point there).
        [s, { x: t.x, y: s.y }, t];
    out.push(...(out.length ? leg.slice(1) : leg));
    dir = lastDir(leg, dir);
  }
  return out;
}

/** Routes every wire; shorter wires first, each keeping clear of those before it. */
export function routeAll(jobs: Job[], obstacles: Rect[]): Map<string, Pt[]> {
  const out = new Map<string, Pt[]>();
  const used = new Used();
  for (const j of jobs) {
    used.add(stub(j.a));
    used.add(stub(j.b));
  }
  const order = [...jobs].sort(
    (x, y) =>
      Math.abs(x.a.exit.x - x.b.exit.x) +
      Math.abs(x.a.exit.y - x.b.exit.y) -
      (Math.abs(y.a.exit.x - y.b.exit.x) + Math.abs(y.a.exit.y - y.b.exit.y)),
  );
  const same = (p: Pt, q: Pt) => Math.abs(p.x - q.x) < 0.01 && Math.abs(p.y - q.y) < 0.01;
  const terms = jobs.flatMap((j) => [j.a, j.b]);
  for (const j of order) {
    // Other pins' stub ends are off limits; a pin of this wire's own may be shared.
    const forbid = terms
      .filter((t) => !same(t.pin, j.a.pin) && !same(t.pin, j.b.pin))
      .map((t) => t.exit);
    const mid = viaSearch(j, obstacles, used, forbid);
    const pts = mid
      ? simplify([...stub(j.a), ...mid, ...stub(j.b).reverse()])
      : quickPath(j.a, j.b);
    used.add(mid ?? pts);
    out.set(j.id, pts);
  }
  return out;
}

/** SVG path through the points with rounded corners. */
export function roundedPath(pts: Pt[], r = 7): string {
  if (pts.length < 2) return "";
  let d = `M${pts[0].x},${pts[0].y}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const a = pts[i - 1];
    const b = pts[i];
    const c = pts[i + 1];
    const l1 = Math.hypot(b.x - a.x, b.y - a.y);
    const l2 = Math.hypot(c.x - b.x, c.y - b.y);
    const rr = Math.min(r, l1 / 2, l2 / 2);
    const p1 = { x: b.x - ((b.x - a.x) / l1) * rr, y: b.y - ((b.y - a.y) / l1) * rr };
    const p2 = { x: b.x + ((c.x - b.x) / l2) * rr, y: b.y + ((c.y - b.y) / l2) * rr };
    d += ` L${p1.x},${p1.y} Q${b.x},${b.y} ${p2.x},${p2.y}`;
  }
  const z = pts[pts.length - 1];
  return `${d} L${z.x},${z.y}`;
}

export { length as pathLength };
