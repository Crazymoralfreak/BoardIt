import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n";
import type { Lvl, PartDef, Snapshot, System } from "./api";

/** One moment of the emulation, as the graphs keep it. */
export interface Sample {
  t: number;
  pins: Record<string, Lvl>;
  values: Record<string, number>;
}

/** How much the graphs keep: at 10 frames a second, about two minutes of real time. */
export const KEEP = 1200;

/** Add a frame to the history; a frame from an earlier time (a restart) starts it over. */
export function addSample(
  history: Sample[],
  snap: Snapshot,
  sys: System,
  defs: Map<string, PartDef>,
): Sample[] {
  const values: Record<string, number> = {};
  for (const n of sys.nodes) {
    const qs = defs.get(n.part)?.quantities ?? [];
    const st = snap.nodes[n.id];
    if (!st) continue;
    for (const q of qs) {
      const v = Number(st[q.id]);
      if (Number.isFinite(v)) values[`${n.id}/${q.id}`] = v;
    }
  }
  const s: Sample = { t: snap.t, pins: { ...snap.pins }, values };
  const last = history[history.length - 1];
  if (last && s.t < last.t) return [s];
  if (last && s.t === last.t) return [...history.slice(0, -1), s];
  return [...history, s].slice(-KEEP);
}

/** Pins that are worth a lane: those that changed, or all of them when nothing did yet. */
export function busyPins(history: Sample[], max = 12): string[] {
  const keys = new Set(history.flatMap((s) => Object.keys(s.pins)));
  const changed = [...keys].filter((k) => new Set(history.map((s) => s.pins[k])).size > 1);
  return (changed.length ? changed : [...keys]).sort().slice(0, max);
}

const fmtTime = (ms: number) => {
  const s = ms / 1000;
  if (s < 120) return `${s.toFixed(1)} s`;
  if (s < 7200) return `${(s / 60).toFixed(1)} min`;
  return `${(s / 3600).toFixed(2)} h`;
};

const LANE = 18;
const CHART = 70;
const LEFT = 150;

/** Pin levels as lanes, like a logic analyser, and sensor readings as one chart each. */
export function Graphs({
  history,
  sys,
  defs,
}: {
  history: Sample[];
  sys: System;
  defs: Map<string, PartDef>;
}) {
  const { t, td } = useT();
  const [hover, setHover] = useState<number | null>(null);
  const svg = useRef<SVGSVGElement>(null);
  const box = useRef<HTMLDivElement>(null);
  // Drawn at the panel's own width, so text keeps its size however wide the panel is.
  const [W, setW] = useState(640);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setW(Math.max(320, Math.floor(el.clientWidth))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  if (history.length < 2)
    return (
      <div ref={box} className="sys-graphs">
        <p className="muted small">{t("system.graphs.empty")}</p>
      </div>
    );
  const t0 = history[0].t;
  const t1 = history[history.length - 1].t;
  const span = Math.max(1, t1 - t0);
  const x = (tt: number) => LEFT + ((tt - t0) / span) * (W - LEFT - 8);
  const label = (key: string) => {
    const [node, pin] = key.split("/");
    return `${sys.nodes.find((n) => n.id === node)?.label ?? node} · ${pin}`;
  };
  const pins = busyPins(history);
  const series = Object.keys(history[history.length - 1].values).sort();
  const height = pins.length * LANE + series.length * (CHART + 14) + 30;

  // The sample under the pointer, for the crosshair and its readout.
  const at = hover === null ? null : history[hover];
  const move = (e: React.MouseEvent) => {
    const r = svg.current?.getBoundingClientRect();
    if (!r) return;
    const px = ((e.clientX - r.left) / r.width) * W;
    if (px < LEFT) return setHover(null);
    const tt = t0 + ((px - LEFT) / (W - LEFT - 8)) * span;
    let best = 0;
    for (let i = 0; i < history.length; i++)
      if (Math.abs(history[i].t - tt) < Math.abs(history[best].t - tt)) best = i;
    setHover(best);
  };

  return (
    <div ref={box} className="sys-graphs">
      <svg
        ref={svg}
        viewBox={`0 0 ${W} ${height}`}
        width={W}
        height={height}
        role="img"
        aria-label={t("system.graphs.title")}
        onMouseMove={move}
        onMouseLeave={() => setHover(null)}
      >
        {pins.map((k, i) => {
          const top = 4 + i * LANE;
          const hi = top + 3;
          const lo = top + LANE - 4;
          let d = "";
          history.forEach((s, i) => {
            const lv = s.pins[k] ?? "float";
            const yy = lv === "high" ? hi : lv === "low" ? lo : (hi + lo) / 2;
            d += i === 0 ? `M${x(s.t)},${yy}` : `H${x(s.t)}V${yy}`;
          });
          return (
            <g key={k} className="sys-lane">
              <text x={LEFT - 6} y={top + LANE / 2 + 4} textAnchor="end">
                {label(k)}
              </text>
              <line x1={LEFT} x2={W - 8} y1={lo} y2={lo} className="sys-graph-base" />
              <path d={d} className="sys-graph-line" />
            </g>
          );
        })}
        {series.map((k, j) => {
          const top = 4 + pins.length * LANE + j * (CHART + 14) + 10;
          const vs = history.map((s) => s.values[k]).filter((v) => v !== undefined);
          const [node, q] = k.split("/");
          const unit =
            defs
              .get(sys.nodes.find((n) => n.id === node)?.part ?? "")
              ?.quantities?.find((x) => x.id === q)?.unit ?? "";
          let lo = Math.min(...vs);
          let hi = Math.max(...vs);
          if (hi - lo < 1e-9) {
            lo -= 1;
            hi += 1;
          }
          const yv = (v: number) => top + CHART - 4 - ((v - lo) / (hi - lo)) * (CHART - 8);
          const d = history
            .filter((s) => s.values[k] !== undefined)
            .map((s, i) => `${i ? "L" : "M"}${x(s.t)},${yv(s.values[k])}`)
            .join("");
          return (
            <g key={k} className="sys-chart">
              <text x={LEFT - 8} y={top + 9} textAnchor="end" className="sys-chart-axis">
                {+hi.toFixed(2)}
              </text>
              <text x={LEFT - 8} y={top + 30} textAnchor="end" className="sys-chart-name">
                {sys.nodes.find((n) => n.id === node)?.label ?? node}
              </text>
              <text x={LEFT - 8} y={top + 43} textAnchor="end">
                {td(`system.quantity.${q}`)}, {unit}
              </text>
              <text x={LEFT - 8} y={top + CHART - 2} textAnchor="end" className="sys-chart-axis">
                {+lo.toFixed(2)}
              </text>
              <line
                x1={LEFT}
                x2={W - 8}
                y1={top + CHART - 4}
                y2={top + CHART - 4}
                className="sys-graph-base"
              />
              <path d={d} className="sys-graph-line" />
              {at && at.values[k] !== undefined && (
                <circle cx={x(at.t)} cy={yv(at.values[k])} r={4} className="sys-graph-dot" />
              )}
            </g>
          );
        })}
        <text x={LEFT} y={height - 4} className="sys-chart-axis">
          {fmtTime(t0)}
        </text>
        <text x={W - 8} y={height - 4} textAnchor="end" className="sys-chart-axis">
          {fmtTime(t1)}
        </text>
        {at && (
          <line x1={x(at.t)} x2={x(at.t)} y1={0} y2={height - 14} className="sys-graph-cursor" />
        )}
      </svg>
      {at && (
        <div className="sys-graph-tip">
          <b>{fmtTime(at.t)}</b>
          {pins.map((k) => (
            <span key={k}>
              {label(k)}: {at.pins[k] === "high" ? "1" : at.pins[k] === "low" ? "0" : "—"}
            </span>
          ))}
          {series.map((k) =>
            at.values[k] === undefined ? null : (
              <span key={k}>
                {label(k)}: {+at.values[k].toFixed(2)}
              </span>
            ),
          )}
        </div>
      )}
    </div>
  );
}
