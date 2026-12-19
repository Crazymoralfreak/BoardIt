/** Bend points the user pins a wire to: where a new one goes in the list. */
import type { Pt } from "./route";

/** Where along the path (distance from its start) the point nearest to `q` is, and how far off. */
export function along(path: Pt[], q: Pt): { at: number; off: number } {
  let best = { at: 0, off: Infinity };
  let walked = 0;
  for (let i = 1; i < path.length; i++) {
    const a = path[i - 1];
    const b = path[i];
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    const t =
      len > 0
        ? Math.max(
            0,
            Math.min(1, ((q.x - a.x) * (b.x - a.x) + (q.y - a.y) * (b.y - a.y)) / len ** 2),
          )
        : 0;
    const off = Math.hypot(a.x + t * (b.x - a.x) - q.x, a.y + t * (b.y - a.y) - q.y);
    if (off < best.off) best = { at: walked + t * len, off };
    walked += len;
  }
  return best;
}

/**
 * The bend points with `q` added in its place: the wire runs through its points in order,
 * so the new one goes after those that come before it along the drawn path.
 */
export function insertBend(
  path: Pt[],
  points: [number, number][],
  q: [number, number],
): [number, number][] {
  const at = along(path, { x: q[0], y: q[1] }).at;
  const before = points.filter(([x, y]) => along(path, { x, y }).at < at).length;
  return [...points.slice(0, before), q, ...points.slice(before)];
}
