import { describe, expect, it } from "vitest";
import { along, insertBend } from "./bends";
import { routeAll, type Job } from "./route";

const path = [
  { x: 0, y: 0 },
  { x: 100, y: 0 },
  { x: 100, y: 100 },
];

describe("bend points", () => {
  it("measures a point's place along the path", () => {
    expect(along(path, { x: 50, y: 4 })).toEqual({ at: 50, off: 4 });
    expect(along(path, { x: 104, y: 60 }).at).toBe(160);
  });

  it("puts a new point between the ones around it", () => {
    const pts: [number, number][] = [
      [20, 0],
      [100, 80],
    ];
    expect(insertBend(path, pts, [100, 30])).toEqual([
      [20, 0],
      [100, 30],
      [100, 80],
    ]);
    expect(insertBend(path, pts, [5, 0])[0]).toEqual([5, 0]);
    expect(insertBend(path, pts, [100, 100])[2]).toEqual([100, 100]);
  });

  it("routes a wire through its points, square", () => {
    const term = (x: number, y: number, dir: "l" | "r") => ({
      pin: { x, y },
      dir,
      exit: { x: dir === "r" ? x + 14 : x - 14, y },
    });
    const job: Job = {
      id: "w1",
      a: term(0, 0, "r"),
      b: term(400, 0, "l"),
      via: [
        { x: 150, y: 120 },
        { x: 260, y: -90 },
      ],
    };
    const pts = routeAll([job], []).get("w1")!;
    for (const v of job.via!) expect(along(pts, v).off).toBeLessThan(0.01);
    for (let i = 1; i < pts.length; i++)
      expect(pts[i].x === pts[i - 1].x || pts[i].y === pts[i - 1].y).toBe(true);
    expect(pts[0]).toEqual({ x: 0, y: 0 });
    expect(pts[pts.length - 1]).toEqual({ x: 400, y: 0 });
  });
});
