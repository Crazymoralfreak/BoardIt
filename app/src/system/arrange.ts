/**
 * "Arrange": boards in a row; each part goes on the side of the board its wires leave from,
 * in the order of those pins; power below, services above, a part wired only to another part
 * further out beside it.
 */
import type { PartDef, SysNode, System } from "./api";
import { nodeArt, type Dir } from "./art/geom";
import { footprint } from "./geometry";
import type { Rect } from "./route";

const GAP = 44;
const PER_WIRE = 14;
const BASE = 70;
/** A part's name above it. */
const CAPTION = 26;

/** Turns tried for a part, and what each costs: sideways or upside-down lettering. */
const TURNS = [0, 90, 270, 180];
const TURN_COST: Record<number, number> = { 0: 0, 90: 40, 270: 40, 180: 60 };
const OPP: Record<Dir, Dir> = { l: "r", r: "l", u: "d", d: "u" };
/** How far a wire leaving a pin that faces `dir` goes round a part to head `want`. */
function around(dir: Dir, want: Dir, r: Rect): number {
  if (dir === want) return 0;
  const across = want === "l" || want === "r" ? r.w : r.h;
  return dir === OPP[want] ? across + 60 : across / 2 + 30;
}

interface Item {
  node: SysNode;
  foot: Rect;
  /** Where the wires to its board come out of the board, along the side. */
  key: number;
  sats: Item[];
}

export function arrange(sys: System, defs: Map<string, PartDef>): System {
  const def = (n: SysNode) => defs.get(n.part);
  const byId = new Map(sys.nodes.map((n) => [n.id, n]));
  const isCtl = (n: SysNode) => !!def(n)?.controller;
  const isSvc = (n: SysNode) => def(n)?.category === "service";
  const isPow = (n: SysNode) => def(n)?.category === "power";
  const foot0 = (n: SysNode, r?: number) => footprint({ ...turnedNode(n, r), x: 0, y: 0 }, def(n));

  /** The wires between two nodes, as (pin on a, pin on b). */
  const between = (a: string, b: string) =>
    sys.wires.flatMap((w) =>
      w.a.node === a && w.b.node === b
        ? [[w.a.pin, w.b.pin]]
        : w.b.node === a && w.a.node === b
          ? [[w.b.pin, w.a.pin]]
          : [],
    );
  // Boards keep their turn; each part gets the one that points its pins at its board.
  const rot = new Map(sys.nodes.map((n) => [n.id, n.rot ?? 0]));
  const turnedNode = (n: SysNode, r = rot.get(n.id) ?? 0) => ({ ...n, rot: r });
  const pinArt = (n: SysNode, pin: string, r?: number) =>
    nodeArt(turnedNode(n, r), def(n)).pins.find((p) => p.id === pin);

  const ctls = sys.nodes.filter(isCtl);
  const owner = new Map<string, string>();
  for (const n of sys.nodes) {
    if (isCtl(n) || isSvc(n)) continue;
    let best: string | null = null;
    let most = 0;
    for (const c of ctls) {
      const k = between(c.id, n.id).length;
      if (k > most) {
        most = k;
        best = c.id;
      }
    }
    if (best) owner.set(n.id, best);
  }

  // Sides of each board.
  const groups = new Map<string, Record<Dir, Item[]>>();
  for (const c of ctls) groups.set(c.id, { l: [], r: [], u: [], d: [] });
  const items = new Map<string, Item>();
  for (const [id, cid] of owner) {
    const n = byId.get(id)!;
    const c = byId.get(cid)!;
    const pins = between(cid, id)
      .map(([cp]) => pinArt(c, cp))
      .filter((p) => !!p);
    const count: Record<Dir, number> = { l: 0, r: 0, u: 0, d: 0 };
    for (const p of pins) count[p.dir]++;
    // The side and turn where the wires need the least going round: the board's pins and the
    // part's both facing the gap between them. Turning costs a little: lettering goes sideways.
    const fc = foot0(c);
    let best = { side: "d" as Dir, r: 0, cost: Infinity };
    for (const r of TURNS) {
      const fn = foot0(n, r);
      const pairs = between(cid, id).map(([cp, np]) => [pinArt(c, cp), pinArt(n, np, r)] as const);
      for (const sd of (isPow(n) ? ["d"] : ["l", "r", "u", "d"]) as Dir[]) {
        const cost =
          pairs.reduce(
            (sum, [bp, np]) =>
              sum + (bp ? around(bp.dir, sd, fc) : 0) + (np ? around(np.dir, OPP[sd], fn) : 0),
            0,
          ) +
          TURN_COST[r] -
          count[sd] * 0.01;
        if (cost < best.cost) best = { side: sd, r, cost };
      }
    }
    rot.set(id, best.r);
    let side = best.side;
    if (isPow(n)) side = "d";
    const along = pins.map((p) =>
      side === "l" || side === "r" ? p.y + (p.jog?.y ?? 0) : p.x + (p.jog?.x ?? 0),
    );
    const key = along.length ? along.reduce((s, v) => s + v, 0) / along.length : 0;
    const it: Item = { node: n, foot: foot0(n), key, sats: [] };
    items.set(id, it);
    groups.get(cid)![side].push(it);
  }

  // Parts wired only to other parts sit beside them.
  const rest = sys.nodes.filter((n) => !isCtl(n) && !isSvc(n) && !owner.has(n.id));
  const orphans: SysNode[] = [];
  for (const n of rest) {
    let host: Item | undefined;
    for (const [id, it] of items) if (between(id, n.id).length) host = host ?? it;
    if (host) host.sats.push({ node: n, foot: foot0(n), key: 0, sats: [] });
    else orphans.push(n);
  }

  const pos = new Map<string, { x: number; y: number }>();
  const wiresOn = (c: SysNode, side: Dir) =>
    sys.wires.filter((w) => {
      const e = w.a.node === c.id ? w.a : w.b.node === c.id ? w.b : null;
      return e && pinArt(c, e.pin)?.dir === side;
    }).length;

  /** Wires leaving a part from one side: the room it needs there. */
  const room = (n: SysNode, side: Dir) =>
    PER_WIRE *
    sys.wires.filter((w) => {
      const e = w.a.node === n.id ? w.a : w.b.node === n.id ? w.b : null;
      return e && pinArt(n, e.pin)?.dir === side;
    }).length;

  let cursor = 0;
  let top = 0;
  let bottom = 0;
  for (const c of ctls) {
    const g = groups.get(c.id)!;
    const F = foot0(c);
    // Lay the cluster out around a board at (0,0), then shift it right of the last one.
    const local = new Map<string, Rect>();
    const put = (it: Item, x: number, y: number) =>
      local.set(it.node.id, { x, y, w: it.foot.w, h: it.foot.h });
    local.set(c.id, F);

    const column = (list: Item[], side: "l" | "r") => {
      const gap = BASE + PER_WIRE * wiresOn(c, side);
      const edge = side === "r" ? F.x + F.w + gap : F.x - gap;
      list.sort((a, b) => a.key - b.key);
      let y = -Infinity;
      let prev: SysNode | null = null;
      for (const it of list) {
        const want = it.key - it.foot.h / 2;
        const space = GAP + CAPTION + (prev ? room(prev, "d") : 0) + room(it.node, "u");
        const yy = Math.max(want, y + space);
        prev = it.node;
        const x = side === "r" ? edge : edge - it.foot.w;
        put(it, x, yy);
        y = yy + it.foot.h;
        let sx = side === "r" ? x + it.foot.w : x;
        for (const s of it.sats) {
          const sgap = BASE + PER_WIRE * between(it.node.id, s.node.id).length;
          sx = side === "r" ? sx + sgap : sx - sgap - s.foot.w;
          put(s, sx, yy + (it.foot.h - s.foot.h) / 2);
          y = Math.max(y, yy + (it.foot.h + s.foot.h) / 2);
          if (side === "r") sx += s.foot.w;
        }
      }
    };
    const rowOf = (list: Item[], side: "u" | "d", start: number) => {
      const gap = BASE + PER_WIRE * wiresOn(c, side);
      list.sort((a, b) => a.key - b.key);
      let x = -Infinity;
      let far = start;
      let prev: SysNode | null = null;
      for (const it of list) {
        const want = it.key - it.foot.w / 2;
        const space = GAP + (prev ? room(prev, "r") : 0) + room(it.node, "l");
        const xx = Math.max(want, x + space);
        prev = it.node;
        const y = side === "d" ? start + gap : start - gap - it.foot.h;
        put(it, xx, y);
        x = xx + it.foot.w;
        far = side === "d" ? Math.max(far, y + it.foot.h) : Math.min(far, y);
        let sy = side === "d" ? y + it.foot.h : y;
        for (const s of it.sats) {
          const sgap = BASE + PER_WIRE * between(it.node.id, s.node.id).length;
          sy = side === "d" ? sy + sgap : sy - sgap - s.foot.h;
          put(s, xx + (it.foot.w - s.foot.w) / 2, sy);
          far = side === "d" ? Math.max(far, sy + s.foot.h) : Math.min(far, sy);
          if (side === "d") sy += s.foot.h;
        }
      }
      return far;
    };
    column(g.l, "l");
    column(g.r, "r");
    const above = g.u.filter((i) => !isPow(i.node));
    rowOf(above, "u", F.y);
    // Parts below the board, then its power below those.
    const lowParts = g.d.filter((i) => !isPow(i.node));
    const power = g.d.filter((i) => isPow(i.node));
    const sides = [...local.values()];
    let low = Math.max(F.y + F.h, ...sides.map((r) => r.y + r.h));
    if (lowParts.length) low = rowOf(lowParts, "d", F.y + F.h);
    if (power.length) {
      for (const p of power) p.key = p.key || F.x + F.w / 2;
      rowOf(power, "d", Math.max(low, F.y + F.h) - (lowParts.length ? 0 : 0));
    }

    const all = [...local.values()];
    const minX = Math.min(...all.map((r) => r.x));
    const maxX = Math.max(...all.map((r) => r.x + r.w));
    const dx = cursor - minX;
    for (const [id, r] of local) {
      const n = byId.get(id)!;
      const f = id === c.id ? F : (items.get(id)?.foot ?? foot0(n));
      pos.set(id, { x: r.x + dx - f.x, y: r.y - f.y });
      top = Math.min(top, r.y);
      bottom = Math.max(bottom, r.y + r.h);
    }
    cursor = maxX + dx + 160;
  }

  // Parts with no board: a row below.
  let ox = 0;
  for (const n of orphans) {
    const f = foot0(n);
    pos.set(n.id, { x: ox - f.x, y: bottom + 120 - f.y });
    ox += f.w + GAP;
  }

  // Services above, over the board they link to.
  const svcs = sys.nodes.filter(isSvc);
  const want = (s: SysNode) => {
    const xs = sys.links
      .filter((l) => l.a === s.id || l.b === s.id)
      .map((l) => (l.a === s.id ? l.b : l.a))
      .map((id) => {
        const p = pos.get(id);
        const n = byId.get(id);
        return p && n ? p.x + nodeArt(turnedNode(n), def(n)).w / 2 : null;
      })
      .filter((v): v is number => v !== null);
    return xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : 0;
  };
  let sx = -Infinity;
  for (const s of [...svcs].sort((a, b) => want(a) - want(b))) {
    const f = foot0(s);
    const x = Math.max(want(s) - f.w / 2, sx + GAP);
    pos.set(s.id, { x: x - f.x, y: top - 140 - f.h - f.y });
    sx = x + f.w;
  }

  const snap = (v: number) => Math.round(v / 10) * 10;
  return {
    ...sys,
    nodes: sys.nodes.map((n) => {
      const p = pos.get(n.id);
      if (!p) return n;
      const out: SysNode = { ...n, x: snap(p.x), y: snap(p.y) };
      const r = rot.get(n.id) ?? 0;
      if (r) out.rot = r;
      else delete out.rot;
      return out;
    }),
  };
}
