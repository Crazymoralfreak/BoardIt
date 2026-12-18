import { describe, expect, it } from "vitest";
import type { PartDef, System } from "./api";
import { arrange } from "./arrange";
import { partArt } from "./art/geom";
import { footprint, linkJobs, obstacles, pinPos, routeWires, wireJobs } from "./geometry";
import { routeAll, type Pt, type Rect } from "./route";
import fixture from "./fixtures/library.json";

const parts = fixture.parts as unknown as PartDef[];
const templates = fixture.templates as unknown as System[];
const defs = new Map(parts.map((p) => [p.id, p]));

/** Does the stretch a→b pass through the inside of `r`? */
function crosses(a: Pt, b: Pt, r: Rect): boolean {
  const e = 0.5;
  if (Math.abs(a.y - b.y) < 0.01) {
    const lo = Math.min(a.x, b.x);
    const hi = Math.max(a.x, b.x);
    return a.y > r.y + e && a.y < r.y + r.h - e && hi > r.x + e && lo < r.x + r.w - e;
  }
  const lo = Math.min(a.y, b.y);
  const hi = Math.max(a.y, b.y);
  return a.x > r.x + e && a.x < r.x + r.w - e && hi > r.y + e && lo < r.y + r.h - e;
}

/** Stretches of a wire outside its two stubs (a stub crosses its own part by design). */
const middle = (pts: Pt[], jobs: ReturnType<typeof wireJobs>, id: string) => {
  const j = jobs.find((x) => x.id === id)!;
  const skipA = j.a.jog ? 2 : 1;
  const skipB = j.b.jog ? 2 : 1;
  return pts.slice(skipA, pts.length - skipB);
};

const variants = templates.flatMap((t) => [
  { name: `${t.name} (as saved)`, sys: t },
  { name: `${t.name} (arranged)`, sys: arrange(t, defs) },
]);

describe("parts on the layout view", () => {
  it("every built-in part has a drawing with all its pins", () => {
    for (const p of parts) {
      const a = partArt(p);
      expect(a.w, p.id).toBeGreaterThan(20);
      for (const pin of p.pins)
        expect(
          a.pins.some((x) => x.id === pin.id),
          `${p.id}/${pin.id}`,
        ).toBe(true);
      // Real drawings, not the plain fallback, for everything we ship.
      expect(a.draw.startsWith("generic"), p.id).toBe(false);
    }
  });
  it("draws boards at their real size, pins on a 2.54 mm grid", () => {
    const pi = partArt(defs.get("rpi5"));
    expect(pi.w / pi.h).toBeCloseTo(56 / 85, 2);
    const g17 = pi.pins.find((p) => p.id === "GPIO17")!;
    const g27 = pi.pins.find((p) => p.id === "GPIO27")!;
    expect(g27.y - g17.y).toBeCloseTo(2.54 * 7, 5);
    // Pin 11 is in the inner row; its wire steps down between the rows' pins.
    expect(g17.jog?.y).toBeGreaterThan(0);
    const esp = partArt(defs.get("esp32-devkitc"));
    expect(esp.pins.find((p) => p.label === "EN")?.id).toBeUndefined();
    expect(esp.pins.find((p) => p.id === "GPIO36")?.dir).toBe("l");
    expect(esp.pins.find((p) => p.id === "GPIO23")?.dir).toBe("r");
  });
});

describe("wires on the layout view", () => {
  for (const v of variants) {
    it(`${v.name}: ends sit on their pins and no wire goes under a part`, () => {
      const jobs = wireJobs(v.sys, defs);
      const routes = routeWires(v.sys, defs);
      expect(routes.size).toBe(v.sys.wires.length);
      const parts = v.sys.nodes.map((n) => footprint(n, defs.get(n.part)));
      for (const w of v.sys.wires) {
        const pts = routes.get(w.id)!;
        const a = pinPos(v.sys, defs, w.a, "layout")!;
        const b = pinPos(v.sys, defs, w.b, "layout")!;
        expect(pts[0]).toEqual({ x: a.x, y: a.y });
        expect(pts[pts.length - 1]).toEqual({ x: b.x, y: b.y });
        // Only horizontal and vertical stretches.
        for (let i = 1; i < pts.length; i++)
          expect(pts[i].x === pts[i - 1].x || pts[i].y === pts[i - 1].y, w.id).toBe(true);
        const mid = middle(pts, jobs, w.id);
        for (let i = 1; i < mid.length; i++)
          parts.forEach((r, k) =>
            expect(
              crosses(mid[i - 1], mid[i], r),
              `${w.id} crosses ${v.sys.nodes[k].id}: ${JSON.stringify(pts)}`,
            ).toBe(false),
          );
      }
    });
  }

  it("templates ship arranged (templates.rs holds what «Arrange» gives)", () => {
    for (const t of templates) {
      const s = arrange(t, defs);
      const at = (n: System["nodes"][number]) => `${n.id}=${n.x},${n.y}${n.rot ? `@${n.rot}` : ""}`;
      expect(s.nodes.map(at).join(" "), t.name).toBe(t.nodes.map(at).join(" "));
    }
  });

  it("arranged templates do not overlap", () => {
    for (const t of templates) {
      const s = arrange(t, defs);
      const f = s.nodes.map((n) => footprint(n, defs.get(n.part)));
      for (let i = 0; i < f.length; i++)
        for (let j = i + 1; j < f.length; j++) {
          const a = f[i];
          const b = f[j];
          const apart =
            a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
          expect(apart, `${t.name}: ${s.nodes[i].id} and ${s.nodes[j].id}`).toBe(true);
        }
    }
  });

  it("keeps wires apart: no two share a stretch", () => {
    for (const t of templates) {
      const s = arrange(t, defs);
      const r = routeWires(s, defs);
      const routes = s.wires.map((w) => r.get(w.id)!);
      const key = (e: { node: string; pin: string }) => `${e.node}/${e.pin}`;
      // Wires to one pin share its stub.
      const sharePin = (i: number, j: number) => {
        const a = [key(s.wires[i].a), key(s.wires[i].b)];
        return a.includes(key(s.wires[j].a)) || a.includes(key(s.wires[j].b));
      };
      const segs = routes.map((pts) => pts.slice(1).map((p, i) => [pts[i], p] as const));
      for (let i = 0; i < segs.length; i++)
        for (let j = i + 1; j < segs.length; j++)
          if (!sharePin(i, j))
            for (const [a, b] of segs[i])
              for (const [c, d] of segs[j]) {
                const h = a.y === b.y && c.y === d.y && a.y === c.y;
                const v = a.x === b.x && c.x === d.x && a.x === c.x;
                const lo = (p: number, q: number) => Math.min(p, q);
                const hi = (p: number, q: number) => Math.max(p, q);
                const shared = h
                  ? Math.min(hi(a.x, b.x), hi(c.x, d.x)) - Math.max(lo(a.x, b.x), lo(c.x, d.x))
                  : v
                    ? Math.min(hi(a.y, b.y), hi(c.y, d.y)) - Math.max(lo(a.y, b.y), lo(c.y, d.y))
                    : 0;
                expect(
                  shared,
                  `${t.name}: wires ${i} and ${j} overlap at ${JSON.stringify([a, b])}`,
                ).toBeLessThanOrEqual(1);
              }
    }
  });

  it("routes links around the parts too", () => {
    for (const t of templates.filter((x) => x.links.length)) {
      const s = arrange(t, defs);
      const routes = routeAll(linkJobs(s, defs), obstacles(s, defs));
      expect(routes.size).toBe(s.links.length);
    }
  });
});
