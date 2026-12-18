import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from "react";
import type { End, Finding, LinkKind, PartDef, Snapshot, System } from "./api";
import {
  bounds,
  center,
  nodeBox,
  pinPositions,
  pinPos,
  wireColor,
  wiredPairs,
  wirePath,
  type PinPos,
  type ViewMode,
} from "./geometry";

export type Selection = { type: "node" | "wire" | "link"; id: string } | null;

/** What a real board bound to a node reports. */
export interface Live {
  online: boolean;
  title?: string;
  temp?: number | null;
  /** Pin id → 0/1, from the board's GPIO. */
  levels?: Record<string, number>;
  /** An I2C part on the canvas that the board's scan did not find. */
  missing?: boolean;
}

export interface CanvasHandle {
  svg: () => SVGSVGElement | null;
  fit: () => void;
  focus: (node: string) => void;
}

interface Props {
  sys: System;
  defs: Map<string, PartDef>;
  mode: ViewMode;
  findings: Finding[];
  selection: Selection;
  snapshot: Snapshot | null;
  live: Map<string, Live>;
  editable: boolean;
  tool: "select" | "link";
  linkKind: LinkKind;
  russian: boolean;
  labels: { on: string; missing: string; offline: string; linkHint: string };
  onSelect: (s: Selection) => void;
  onMoveStart: () => void;
  onMove: (id: string, x: number, y: number) => void;
  onWire: (a: End, b: End) => void;
  onLink: (a: string, b: string) => void;
  onSimInput: (node: string, input: string, value: number) => void;
  onDropPart: (part: string, x: number, y: number) => void;
  onOpenNode: (id: string) => void;
}

type Drag =
  | { kind: "pan"; sx: number; sy: number; vx: number; vy: number }
  | { kind: "node"; id: string; dx: number; dy: number; started: boolean; sx: number; sy: number }
  | { kind: "wire"; from: End; pos: PinPos };

const LEVEL_RANK = { error: 0, warning: 1, info: 2 } as const;

export const Canvas = forwardRef<CanvasHandle, Props>(function Canvas(p, ref) {
  const svgRef = useRef<SVGSVGElement>(null);
  const [view, setView] = useState({ x: 40, y: 40, k: 1 });
  const viewRef = useRef(view);
  const drag = useRef<Drag | null>(null);
  const [rubber, setRubber] = useState<{ from: PinPos; x: number; y: number } | null>(null);
  const [linkFrom, setLinkFrom] = useState<string | null>(null);
  const [hoverPin, setHoverPin] = useState<string | null>(null);
  const pressed = useRef<string | null>(null);
  const downOn = useRef<string | null>(null);

  useEffect(() => {
    viewRef.current = view;
  }, [view]);

  const toCanvas = (cx: number, cy: number) => {
    const r = svgRef.current!.getBoundingClientRect();
    const v = viewRef.current;
    return { x: (cx - r.left - v.x) / v.k, y: (cy - r.top - v.y) / v.k };
  };

  const fit = () => {
    const el = svgRef.current;
    if (!el) return;
    const b = bounds(p.sys, p.defs, p.mode);
    const r = el.getBoundingClientRect();
    const k = Math.min(1.4, Math.max(0.2, Math.min(r.width / b.w, r.height / b.h)));
    setView({ k, x: (r.width - b.w * k) / 2 - b.x * k, y: (r.height - b.h * k) / 2 - b.y * k });
  };

  useImperativeHandle(ref, () => ({
    svg: () => svgRef.current,
    fit,
    focus: (id: string) => {
      const n = p.sys.nodes.find((x) => x.id === id);
      const el = svgRef.current;
      if (!n || !el) return;
      const c = center(n, p.defs.get(n.part), p.mode);
      const r = el.getBoundingClientRect();
      setView((v) => ({ ...v, x: r.width / 2 - c.x * v.k, y: r.height / 2 - c.y * v.k }));
    },
  }));

  // Wheel zoom around the cursor (a native listener: React's is passive).
  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const mx = e.clientX - r.left;
      const my = e.clientY - r.top;
      setView((v) => {
        const k = Math.min(3, Math.max(0.15, v.k * Math.exp(-e.deltaY * 0.0015)));
        return { k, x: mx - ((mx - v.x) / v.k) * k, y: my - ((my - v.y) / v.k) * k };
      });
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, []);

  useEffect(() => {
    const move = (e: MouseEvent) => {
      const d = drag.current;
      if (!d) return;
      if (d.kind === "pan") {
        setView((v) => ({ ...v, x: d.vx + e.clientX - d.sx, y: d.vy + e.clientY - d.sy }));
      } else if (d.kind === "node") {
        if (!d.started) {
          if (Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 3) return;
          d.started = true;
          p.onMoveStart();
        }
        const c = toCanvas(e.clientX, e.clientY);
        p.onMove(d.id, Math.round((c.x - d.dx) / 10) * 10, Math.round((c.y - d.dy) / 10) * 10);
      } else {
        const c = toCanvas(e.clientX, e.clientY);
        setRubber({ from: d.pos, x: c.x, y: c.y });
      }
    };
    const up = () => {
      drag.current = null;
      setRubber(null);
      if (pressed.current) {
        p.onSimInput(pressed.current, "release", 0);
        pressed.current = null;
      }
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    return () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
  });

  const nodeLevel = new Map<string, Finding["level"]>();
  for (const f of p.findings) {
    for (const n of f.nodes) {
      const cur = nodeLevel.get(n);
      if (!cur || LEVEL_RANK[f.level] < LEVEL_RANK[cur]) nodeLevel.set(n, f.level);
    }
  }
  const badPins = new Set(
    p.findings
      .filter((f) => f.level === "error")
      .flatMap((f) => f.pins.map((e) => `${e.node}/${e.pin}`)),
  );

  const startBg = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    drag.current = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y };
    p.onSelect(null);
    setLinkFrom(null);
  };

  // A click with no mouse press before it (keyboard, screen readers, automation) presses the
  // button briefly or flips a motion sensor, like a real press would.
  const tapNode = (id: string) => {
    if (!p.snapshot) return;
    const def = p.defs.get(p.sys.nodes.find((x) => x.id === id)?.part ?? "");
    if (def?.sim === "button") {
      p.onSimInput(id, "press", 1);
      window.setTimeout(() => p.onSimInput(id, "release", 0), 150);
    } else if (def?.sim === "pir") {
      const m = Number(p.snapshot.nodes[id]?.motion ?? 0);
      p.onSimInput(id, "motion", m > 0.5 ? 0 : 1);
    }
  };

  const startNode = (e: React.MouseEvent, id: string) => {
    e.stopPropagation();
    if (e.button !== 0) return;
    downOn.current = id;
    const n = p.sys.nodes.find((x) => x.id === id)!;
    const def = p.defs.get(n.part);
    if (p.snapshot) {
      if (def?.sim === "button") {
        pressed.current = id;
        p.onSimInput(id, "press", 1);
      } else if (def?.sim === "pir") {
        const m = Number(p.snapshot.nodes[id]?.motion ?? 0);
        p.onSimInput(id, "motion", m > 0.5 ? 0 : 1);
      }
    }
    if (p.tool === "link" && p.editable) {
      if (linkFrom && linkFrom !== id) {
        p.onLink(linkFrom, id);
        setLinkFrom(null);
      } else setLinkFrom(id);
      return;
    }
    p.onSelect({ type: "node", id });
    const c = toCanvas(e.clientX, e.clientY);
    drag.current = {
      kind: "node",
      id,
      dx: c.x - n.x,
      dy: c.y - n.y,
      started: false,
      sx: e.clientX,
      sy: e.clientY,
    };
  };

  const startPin = (e: React.MouseEvent, pos: PinPos, node: string) => {
    e.stopPropagation();
    if (!p.editable || p.tool !== "select" || e.button !== 0) return;
    drag.current = { kind: "wire", from: { node, pin: pos.pin.id }, pos };
    setRubber({ from: pos, x: pos.x, y: pos.y });
  };

  const endPin = (e: React.MouseEvent, node: string, pin: string) => {
    const d = drag.current;
    if (d?.kind === "wire") {
      e.stopPropagation();
      drag.current = null;
      setRubber(null);
      if (d.from.node !== node || d.from.pin !== pin) p.onWire(d.from, { node, pin });
    }
  };

  const onDrop = (e: React.DragEvent) => {
    const part = e.dataTransfer.getData("application/x-boardit-part");
    if (!part) return;
    e.preventDefault();
    const c = toCanvas(e.clientX, e.clientY);
    p.onDropPart(part, Math.round(c.x / 10) * 10, Math.round(c.y / 10) * 10);
  };

  const snap = p.snapshot;
  const sel = p.selection;

  return (
    <svg
      ref={svgRef}
      className={`sys-canvas ${p.tool === "link" ? "linking" : ""}`}
      onMouseDown={startBg}
      onDragOver={(e) => e.preventDefault()}
      onDrop={onDrop}
    >
      <defs data-export="skip">
        <pattern id="sys-grid" width="20" height="20" patternUnits="userSpaceOnUse">
          <circle cx="1" cy="1" r="1" className="sys-grid-dot" />
        </pattern>
      </defs>
      <rect
        data-export="skip"
        width="100%"
        height="100%"
        fill="url(#sys-grid)"
        transform={`translate(${view.x % (20 * view.k)},${view.y % (20 * view.k)}) scale(${view.k})`}
      />
      <g data-export="view" transform={`translate(${view.x},${view.y}) scale(${view.k})`}>
        {/* Links: dashed, between node centres */}
        {p.sys.links.map((l) => {
          const a = p.sys.nodes.find((n) => n.id === l.a);
          const b = p.sys.nodes.find((n) => n.id === l.b);
          if (!a || !b) return null;
          const ca = center(a, p.defs.get(a.part), p.mode);
          const cb = center(b, p.defs.get(b.part), p.mode);
          const on = sel?.type === "link" && sel.id === l.id;
          return (
            <g
              key={l.id}
              className={`sys-link link-${l.kind} ${on ? "selected" : ""}`}
              onMouseDown={(e) => {
                e.stopPropagation();
                p.onSelect({ type: "link", id: l.id });
              }}
            >
              <line x1={ca.x} y1={ca.y} x2={cb.x} y2={cb.y} className="sys-link-hit" />
              <line x1={ca.x} y1={ca.y} x2={cb.x} y2={cb.y} className="sys-link-line" />
              <text x={(ca.x + cb.x) / 2} y={(ca.y + cb.y) / 2 - 6} className="sys-link-label">
                {l.kind.toUpperCase()}
                {l.note ? ` · ${l.note}` : ""}
              </text>
            </g>
          );
        })}

        {/* Wires */}
        {p.mode === "layout"
          ? p.sys.wires.map((w) => {
              const a = pinPos(p.sys, p.defs, w.a, p.mode);
              const b = pinPos(p.sys, p.defs, w.b, p.mode);
              if (!a || !b) return null;
              const lvl = snap?.wires[w.id];
              const on = sel?.type === "wire" && sel.id === w.id;
              const d = wirePath(a, b);
              return (
                <g
                  key={w.id}
                  className={`sys-wire ${lvl ? `lvl-${lvl}` : ""} ${on ? "selected" : ""}`}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    p.onSelect({ type: "wire", id: w.id });
                  }}
                >
                  <path d={d} className="sys-wire-hit" />
                  <path d={d} className="sys-wire-line" stroke={wireColor(w, p.sys, p.defs)} />
                </g>
              );
            })
          : wiredPairs(p.sys).map((pr) => {
              const a = p.sys.nodes.find((n) => n.id === pr.a)!;
              const b = p.sys.nodes.find((n) => n.id === pr.b)!;
              const ca = center(a, p.defs.get(a.part), p.mode);
              const cb = center(b, p.defs.get(b.part), p.mode);
              return (
                <g key={`${pr.a}-${pr.b}`} className="sys-pair">
                  <line x1={ca.x} y1={ca.y} x2={cb.x} y2={cb.y} />
                  <text x={(ca.x + cb.x) / 2} y={(ca.y + cb.y) / 2 + 14}>
                    {pr.count} ⏤
                  </text>
                </g>
              );
            })}

        {/* Nodes */}
        {p.sys.nodes.map((n) => {
          const def = p.defs.get(n.part);
          const box = nodeBox(def, p.mode);
          const st = snap?.nodes[n.id];
          const on = st?.on === true;
          const lv = p.live.get(n.id);
          const level = nodeLevel.get(n.id);
          const selected = sel?.type === "node" && sel.id === n.id;
          const tags: string[] = [];
          if (st) {
            for (const q of def?.quantities ?? []) {
              if (q.id === "motion") continue;
              const v = Number(st[q.id]);
              if (Number.isFinite(v))
                tags.push(`${Math.round(v * 10) / 10}${q.unit ? " " + q.unit : ""}`);
            }
            if (def?.sim === "pir" && Number(st.motion) > 0.5) tags.push("〰");
            if (st.shown !== undefined) tags.push(String(st.shown));
          }
          if (lv?.temp != null) tags.push(`${lv.temp.toFixed(0)} °C`);
          const name = def ? (p.russian ? def.nameRu : def.name) : n.part;
          return (
            <g
              key={n.id}
              transform={`translate(${n.x},${n.y})`}
              className={[
                "sys-node",
                `cat-${def?.category ?? "unknown"}`,
                selected ? "selected" : "",
                on ? "on" : "",
                level ? `has-${level}` : "",
                linkFrom === n.id ? "link-from" : "",
                lv?.missing ? "missing" : "",
                snap && (def?.sim === "button" || def?.sim === "pir") ? "pressable" : "",
              ].join(" ")}
              onMouseDown={(e) => startNode(e, n.id)}
              onClick={() => {
                if (downOn.current !== n.id) tapNode(n.id);
                downOn.current = null;
              }}
              {...(snap && (def?.sim === "button" || def?.sim === "pir")
                ? {
                    role: "button",
                    tabIndex: 0,
                    "aria-label": n.label,
                    onKeyDown: (e: React.KeyboardEvent) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        tapNode(n.id);
                      }
                    },
                  }
                : {})}
              onDoubleClick={() => p.onOpenNode(n.id)}
            >
              <rect className="sys-node-box" width={box.w} height={box.h} rx={8} />
              <rect className="sys-node-head" width={box.w} height={30} rx={8} />
              <text x={10} y={14} className="sys-node-label">
                {n.label}
              </text>
              <text x={10} y={27} className="sys-node-part">
                {name}
              </text>
              {on && (
                <text x={box.w - 8} y={14} className="sys-node-on" textAnchor="end">
                  ● {p.labels.on}
                </text>
              )}
              {level && (
                <g transform={`translate(${box.w - 4},-4)`} className={`sys-badge ${level}`}>
                  <circle r={8} />
                  <text textAnchor="middle" y={4}>
                    {level === "info" ? "i" : "!"}
                  </text>
                </g>
              )}
              {n.binding && (
                <g
                  transform="translate(-4,-4)"
                  className={`sys-live ${lv?.online ? "online" : "offline"}`}
                >
                  <circle r={6} />
                  <title>{lv?.online ? (lv.title ?? "") : p.labels.offline}</title>
                </g>
              )}
              {lv?.missing && (
                <text x={box.w / 2} y={box.h + 14} textAnchor="middle" className="sys-missing">
                  {p.labels.missing}
                </text>
              )}
              {tags.length > 0 && (
                <g className="sys-tag" transform="translate(0,-10)">
                  <text x={0} y={0}>
                    {tags.join(" · ")}
                  </text>
                </g>
              )}
              {pinPositions({ ...n, x: 0, y: 0 }, def, p.mode).map((pp) => {
                const key = `${n.id}/${pp.pin.id}`;
                const simLvl = snap?.pins[key];
                const liveLvl = lv?.levels?.[pp.pin.id];
                const cls = [
                  "sys-pin",
                  `pin-${pp.pin.kind}`,
                  pp.pin.role ? `role-${pp.pin.role}` : "",
                  simLvl
                    ? `lvl-${simLvl}`
                    : liveLvl === 1
                      ? "lvl-high"
                      : liveLvl === 0
                        ? "lvl-low"
                        : "",
                  badPins.has(key) ? "bad" : "",
                  hoverPin === key ? "hover" : "",
                ].join(" ");
                const left = pp.side === "l";
                return (
                  <g
                    key={pp.pin.id}
                    className={cls}
                    onMouseDown={(e) => startPin(e, { ...pp, x: pp.x + n.x, y: pp.y + n.y }, n.id)}
                    onMouseUp={(e) => endPin(e, n.id, pp.pin.id)}
                    onMouseEnter={() => setHoverPin(key)}
                    onMouseLeave={() => setHoverPin(null)}
                  >
                    <circle cx={pp.x} cy={pp.y} r={9} className="sys-pin-hit" />
                    <circle cx={pp.x} cy={pp.y} r={4} className="sys-pin-dot" />
                    <text
                      x={pp.x + (left ? 8 : -8)}
                      y={pp.y + 3.5}
                      textAnchor={left ? "start" : "end"}
                      className="sys-pin-label"
                    >
                      {pp.pin.label}
                    </text>
                    <title>
                      {pp.pin.label}
                      {pp.pin.kind !== "ground" && pp.pin.v ? ` · ${pp.pin.v} V` : ""}
                      {pp.pin.funcs?.length ? ` · ${pp.pin.funcs.join(", ")}` : ""}
                      {pp.pin.role ? ` · ${pp.pin.role}` : ""}
                    </title>
                  </g>
                );
              })}
            </g>
          );
        })}

        {rubber && (
          <path
            data-export="skip"
            className="sys-rubber"
            d={`M${rubber.from.x},${rubber.from.y} L${rubber.x},${rubber.y}`}
          />
        )}
      </g>
      {p.tool === "link" && (
        <text data-export="skip" x={12} y={22} className="sys-hint">
          {p.labels.linkHint}
        </text>
      )}
    </svg>
  );
});
