import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import type { End, Finding, LinkKind, PartDef, Snapshot, SysNode, System, Wire } from "./api";
import { PartArt, Turn } from "./art/Art";
import { nodeArt, partArt, tagWidth, TAG_H, type Art, type ArtPin, type Dir } from "./art/geom";
import {
  bounds,
  captionAt,
  center,
  footprint,
  linkJobs,
  nodeBox,
  obstacles,
  pinPositions,
  powerKind,
  term,
  wireColor,
  wiredPairs,
  wireJobs,
  type PinPos,
  type ViewMode,
} from "./geometry";
import { quickPath, roundedPath, routeAll, stub, type Pt, type Rect, type Term } from "./route";
import { insertBend } from "./bends";
import { mounted, netMembers, netsOf, nodesIn } from "./edit";

export type Selection =
  { type: "node" | "wire" | "link"; id: string } | { type: "nodes"; ids: string[] } | null;

/** Is the node selected, alone or with others? */
export const isSelected = (sel: Selection, id: string) =>
  (sel?.type === "node" && sel.id === id) || (sel?.type === "nodes" && sel.ids.includes(id));

/** The selected nodes, one or several. */
export const selectedNodes = (sel: Selection): string[] =>
  sel?.type === "node" ? [sel.id] : sel?.type === "nodes" ? sel.ids : [];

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
  /** The part of the drawing on screen, in drawing units. */
  visible: () => { x: number; y: number; w: number; h: number } | null;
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
  /** Power and ground as labels at the pins instead of wires. */
  powerLabels: boolean;
  /** Names of every pin of the boards, not only the wired ones. */
  allLabels: boolean;
  labels: { on: string; missing: string; offline: string; linkHint: string; bendHint: string };
  onSelect: (s: Selection) => void;
  onMoveStart: () => void;
  onMove: (id: string, x: number, y: number) => void;
  /** Several parts dragged together. */
  onMoveMany: (moves: { id: string; x: number; y: number }[]) => void;
  /** A drag of these parts ended (they may now sit in a breadboard). */
  onMoveEnd: (ids: string[]) => void;
  /** Wires of the current assembly step: the rest of the drawing fades. */
  focusWires?: Set<string>;
  onWire: (a: End, b: End) => void;
  onLink: (a: string, b: string) => void;
  onSimInput: (node: string, input: string, value: number) => void;
  onDropPart: (part: string, x: number, y: number) => void;
  onOpenNode: (id: string) => void;
  /** Before a bend point is added, moved or removed (one undo step). */
  onBendStart: () => void;
  /** A wire's bend points changed. */
  onBend: (wire: string, points: [number, number][]) => void;
}

type Drag =
  | { kind: "pan"; sx: number; sy: number; vx: number; vy: number }
  | { kind: "node"; id: string; dx: number; dy: number; started: boolean; sx: number; sy: number }
  | {
      kind: "group";
      start: { id: string; x: number; y: number }[];
      cx: number;
      cy: number;
      started: boolean;
      sx: number;
      sy: number;
    }
  | { kind: "frame"; x: number; y: number; add: string[] }
  | { kind: "wire"; from: End; pos: PinPos }
  | { kind: "bend"; wire: string; index: number; started: boolean; sx: number; sy: number };

const LEVEL_RANK = { error: 0, warning: 1, info: 2 } as const;
const snap10 = (v: number) => Math.round(v / 10) * 10;

export const Canvas = forwardRef<CanvasHandle, Props>(function Canvas(p, ref) {
  const svgRef = useRef<SVGSVGElement>(null);
  const [view, setView] = useState({ x: 40, y: 40, k: 1 });
  const viewRef = useRef(view);
  const drag = useRef<Drag | null>(null);
  const [hoverWire, setHoverWire] = useState<string | null>(null);
  const [rubber, setRubber] = useState<{ from: PinPos; x: number; y: number } | null>(null);
  const [linkFrom, setLinkFrom] = useState<string | null>(null);
  const [hoverPin, setHoverPin] = useState<string | null>(null);
  /** The node being dragged: its wires are drawn simply until it is dropped. */
  const [dragging, setDragging] = useState<string | null>(null);
  const [frame, setFrame] = useState<Rect | null>(null);
  const [hoverNet, setHoverNet] = useState<{ pin?: string; wire?: string } | null>(null);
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

  const blockBox = (n: SysNode) => ({ x: n.x, y: n.y, ...nodeBox(p.defs.get(n.part), p.mode, n) });

  // A fit asked for while the canvas had no size (the panel over it) waits until it has one.
  const fitLater = useRef(false);
  const fit = () => {
    const el = svgRef.current;
    if (!el) return;
    // What is drawn, wires and captions included; the parts alone if the drawing has no box yet.
    let b = bounds(p.sys, p.defs, p.mode);
    const world = el.querySelector<SVGGElement>('g[data-export="view"]');
    try {
      const d = world?.getBBox();
      if (d && d.width > 0 && d.height > 0) {
        b = { x: d.x - 24, y: d.y - 24, w: d.width + 48, h: d.height + 48 };
      }
    } catch {
      // Not rendered yet: keep the parts' box.
    }
    const r = el.getBoundingClientRect();
    if (r.width < 40 || r.height < 40) {
      fitLater.current = true;
      return;
    }
    fitLater.current = false;
    const k = Math.min(1.4, Math.max(0.2, Math.min(r.width / b.w, r.height / b.h)));
    setView({ k, x: (r.width - b.w * k) / 2 - b.x * k, y: (r.height - b.h * k) / 2 - b.y * k });
  };

  const fitRef = useRef(fit);
  useEffect(() => {
    fitRef.current = fit;
  });
  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      if (fitLater.current) fitRef.current();
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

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
    visible: () => {
      const el = svgRef.current;
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return {
        x: -view.x / view.k,
        y: -view.y / view.k,
        w: r.width / view.k,
        h: r.height / view.k,
      };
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
          setDragging(d.id);
          p.onMoveStart();
        }
        const c = toCanvas(e.clientX, e.clientY);
        p.onMove(d.id, Math.round((c.x - d.dx) / 10) * 10, Math.round((c.y - d.dy) / 10) * 10);
      } else if (d.kind === "group") {
        if (!d.started) {
          if (Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 3) return;
          d.started = true;
          p.onMoveStart();
        }
        const c = toCanvas(e.clientX, e.clientY);
        const dx = Math.round((c.x - d.cx) / 10) * 10;
        const dy = Math.round((c.y - d.cy) / 10) * 10;
        p.onMoveMany(d.start.map((n) => ({ id: n.id, x: n.x + dx, y: n.y + dy })));
      } else if (d.kind === "frame") {
        const c = toCanvas(e.clientX, e.clientY);
        setFrame({
          x: Math.min(d.x, c.x),
          y: Math.min(d.y, c.y),
          w: Math.abs(c.x - d.x),
          h: Math.abs(c.y - d.y),
        });
      } else if (d.kind === "bend") {
        if (!d.started) {
          if (Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 3) return;
          d.started = true;
          p.onBendStart();
        }
        const w = p.sys.wires.find((x) => x.id === d.wire);
        if (!w?.points) return;
        const c = toCanvas(e.clientX, e.clientY);
        const pts = w.points.map((q, i): [number, number] =>
          i === d.index ? [snap10(c.x), snap10(c.y)] : q,
        );
        p.onBend(d.wire, pts);
      } else {
        const c = toCanvas(e.clientX, e.clientY);
        setRubber({ from: d.pos, x: c.x, y: c.y });
      }
    };
    const up = () => {
      const d = drag.current;
      if (d?.kind === "node" && d.started) p.onMoveEnd([d.id]);
      if (d?.kind === "group" && d.started) p.onMoveEnd(d.start.map((n) => n.id));
      if (d?.kind === "frame") {
        setFrame((f) => {
          if (f && (f.w > 4 || f.h > 4)) {
            const ids = [...new Set([...d.add, ...nodesIn(p.sys, p.defs, f, p.mode, blockBox)])];
            p.onSelect(
              ids.length > 1
                ? { type: "nodes", ids }
                : ids.length
                  ? { type: "node", id: ids[0] }
                  : null,
            );
          }
          return null;
        });
      }
      drag.current = null;
      setRubber(null);
      setDragging(null);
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
    setLinkFrom(null);
    // Shift+drag on the empty canvas: a frame that selects the parts it touches.
    if (e.shiftKey && p.tool === "select") {
      const c = toCanvas(e.clientX, e.clientY);
      drag.current = { kind: "frame", x: c.x, y: c.y, add: selectedNodes(p.selection) };
      setFrame({ x: c.x, y: c.y, w: 0, h: 0 });
      return;
    }
    drag.current = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y };
    p.onSelect(null);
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
    } else if (def?.sim === "switch") {
      p.onSimInput(id, "toggle", 0);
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
      } else if (def?.sim === "switch") {
        p.onSimInput(id, "toggle", 0);
      }
    }
    if (p.tool === "link" && p.editable) {
      if (linkFrom && linkFrom !== id) {
        p.onLink(linkFrom, id);
        setLinkFrom(null);
      } else setLinkFrom(id);
      return;
    }
    const c = toCanvas(e.clientX, e.clientY);
    const chosen = selectedNodes(p.selection);
    if (e.shiftKey) {
      // Shift+click adds the part to the selection or takes it out.
      const ids = chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id];
      p.onSelect(
        ids.length > 1 ? { type: "nodes", ids } : ids.length ? { type: "node", id: ids[0] } : null,
      );
      return;
    }
    // A part on a breadboard moves on its own; the breadboard takes its parts along.
    const group = chosen.length > 1 && chosen.includes(id) ? chosen : [id];
    if (group.length > 1 || mounted(p.sys, id).length) {
      if (group.length === 1) p.onSelect({ type: "node", id });
      const all = new Set(group);
      for (const g of group) for (const m of mounted(p.sys, g)) all.add(m);
      drag.current = {
        kind: "group",
        start: p.sys.nodes.filter((x) => all.has(x.id)).map((x) => ({ id: x.id, x: x.x, y: x.y })),
        cx: c.x,
        cy: c.y,
        started: false,
        sx: e.clientX,
        sy: e.clientY,
      };
      return;
    }
    p.onSelect({ type: "node", id });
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
  const isBoardNode = (n: SysNode) => p.defs.get(n.part)?.sim === "breadboard";
  const layout = p.mode === "layout";

  // ---------- Routing (layout view) ----------
  const asLabel = (w: Wire) => p.powerLabels && powerKind(w, p.sys, p.defs) !== null;
  // While a part is dragged, the routes of everything else stay put (the key leaves its
  // position out) and its own wires go the short way until it is dropped.
  const moving = (w: { a: string; b: string }) =>
    !!dragging && (w.a === dragging || w.b === dragging);
  const routeKey = layout
    ? JSON.stringify([
        p.sys.nodes
          .filter((n) => n.id !== dragging)
          .map((n) => [n.id, n.part, n.x, n.y, n.rot ?? 0, n.label]),
        p.sys.wires.map((w) => [w.id, w.a, w.b, w.points ?? null, !!w.plug]),
        p.sys.links.map((l) => [l.id, l.a, l.b]),
        p.powerLabels,
        dragging,
      ])
    : "";
  const routed = useMemo(() => {
    if (!layout) return { wires: new Map<string, Pt[]>(), links: new Map<string, Pt[]>() };
    const rest = { ...p.sys, nodes: p.sys.nodes.filter((n) => n.id !== dragging) };
    const obs = obstacles(rest, p.defs);
    // Power and ground symbols stand where their wires would be: others go round them.
    if (p.powerLabels)
      for (const j of wireJobs(p.sys, p.defs)) {
        const w = p.sys.wires.find((x) => x.id === j.id)!;
        if (!asLabel(w)) continue;
        const kind = powerKind(w, p.sys, p.defs)!;
        obs.push(flagBox(j.a, flagText(kind)), flagBox(j.b, flagText(kind)));
      }
    const wires = wireJobs(p.sys, p.defs, (w) => !!w.plug || asLabel(w)).filter((j) => {
      const w = p.sys.wires.find((x) => x.id === j.id)!;
      return !moving({ a: w.a.node, b: w.b.node });
    });
    const links = linkJobs(p.sys, p.defs).filter(
      (j) => !moving(p.sys.links.find((x) => x.id === j.id)!),
    );
    return { wires: routeAll(wires, obs), links: routeAll(links, obs) };
    // `routeKey` holds everything the routes depend on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [routeKey, p.defs]);
  const wirePaths = new Map(routed.wires);
  const linkPaths = new Map(routed.links);
  if (layout && dragging) {
    for (const j of wireJobs(p.sys, p.defs, (w) => !!w.plug || asLabel(w)))
      if (!wirePaths.has(j.id)) wirePaths.set(j.id, quickPath(j.a, j.b));
    for (const j of linkJobs(p.sys, p.defs))
      if (!linkPaths.has(j.id)) linkPaths.set(j.id, quickPath(j.a, j.b));
  }

  const usedPins = new Set(
    p.sys.wires.flatMap((w) => [`${w.a.node}/${w.a.pin}`, `${w.b.node}/${w.b.pin}`]),
  );
  const wiring = rubber !== null;

  // The net under the pointer, or of the selected wire: lit up, the rest faded.
  const nets = useMemo(() => netsOf(p.sys, p.defs), [p.sys, p.defs]);
  const netFocus = (() => {
    if (wiring || dragging) return null;
    const w = hoverNet?.wire ?? (sel?.type === "wire" ? sel.id : undefined);
    const wire = w ? p.sys.wires.find((x) => x.id === w) : undefined;
    const k = hoverNet?.pin ?? (wire ? `${wire.a.node}/${wire.a.pin}` : undefined);
    const net = k !== undefined ? nets.get(k) : undefined;
    if (net === undefined) return null;
    const m = netMembers(p.sys, nets, net);
    // A lone pin with nothing on it is not worth fading the drawing for.
    return m.wires.size ? m : null;
  })();
  const focus = p.focusWires?.size ? p.focusWires : null;
  const focusPins = new Set(
    focus
      ? p.sys.wires
          .filter((w) => focus.has(w.id))
          .flatMap((w) => [`${w.a.node}/${w.a.pin}`, `${w.b.node}/${w.b.pin}`])
      : [],
  );
  const focusNodes = new Set([...focusPins].map((k) => k.split("/")[0]));

  /** Ground and supply symbols where power wires are shown as labels. */
  const flags: { key: string; t: Term; kind: "gnd" | number; color: string }[] = [];
  if (layout && p.powerLabels) {
    for (const w of p.sys.wires) {
      const k = powerKind(w, p.sys, p.defs);
      if (k === null) continue;
      for (const e of [w.a, w.b]) {
        const n = p.sys.nodes.find((x) => x.id === e.node);
        const pp =
          n && pinPositions(n, p.defs.get(n.part), "layout").find((x) => x.pin.id === e.pin);
        if (!n || !pp) continue;
        flags.push({
          key: `${w.id}/${e.node}/${e.pin}`,
          t: term(n, p.defs.get(n.part), pp),
          kind: k,
          color: wireColor(w, p.sys, p.defs),
        });
      }
    }
  }

  const caption = (id: string) => {
    const n = p.sys.nodes.find((x) => x.id === id)!;
    const def = p.defs.get(n.part);
    const st = snap?.nodes[n.id];
    const lv = p.live.get(n.id);
    const tags: string[] = [];
    if (st) {
      for (const q of def?.quantities ?? []) {
        if (q.id === "motion" || q.id === "angle") continue;
        const v = Number(st[q.id]);
        if (Number.isFinite(v))
          tags.push(`${Math.round(v * 10) / 10}${q.unit ? " " + q.unit : ""}`);
      }
      if (def?.sim === "pir" && Number(st.motion) > 0.5) tags.push("〰");
    }
    if (lv?.temp != null) tags.push(`${lv.temp.toFixed(0)} °C`);
    return tags;
  };

  return (
    <svg
      ref={svgRef}
      className={[
        "sys-canvas",
        p.tool === "link" ? "linking" : "",
        layout ? "real" : "blocks",
        netFocus ? "net-focus" : "",
        focus ? "step-focus" : "",
      ].join(" ")}
      onMouseDown={startBg}
      onDragOver={(e) => e.preventDefault()}
      onDrop={onDrop}
    >
      <defs data-export="skip">
        {/* The dots move and scale with the view; the rect they fill always covers the canvas. */}
        <pattern
          id="sys-grid"
          width="20"
          height="20"
          patternUnits="userSpaceOnUse"
          patternTransform={`translate(${view.x},${view.y}) scale(${view.k})`}
        >
          <circle cx="1" cy="1" r={1 / Math.max(view.k, 0.5)} className="sys-grid-dot" />
        </pattern>
      </defs>
      <rect data-export="skip" width="100%" height="100%" fill="url(#sys-grid)" />
      <g data-export="view" transform={`translate(${view.x},${view.y}) scale(${view.k})`}>
        {!layout && (
          <>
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
                  <text x={(ca.x + cb.x) / 2} y={(ca.y + cb.y) / 2 - 8} className="sys-link-label">
                    {l.kind.toUpperCase()}
                    {l.note ? ` · ${l.note}` : ""}
                  </text>
                </g>
              );
            })}
            {wiredPairs(p.sys).map((pr) => {
              const a = p.sys.nodes.find((n) => n.id === pr.a)!;
              const b = p.sys.nodes.find((n) => n.id === pr.b)!;
              const ca = center(a, p.defs.get(a.part), p.mode);
              const cb = center(b, p.defs.get(b.part), p.mode);
              return (
                <g key={`${pr.a}-${pr.b}`} className="sys-pair">
                  <line x1={ca.x} y1={ca.y} x2={cb.x} y2={cb.y} />
                  <text x={(ca.x + cb.x) / 2} y={(ca.y + cb.y) / 2 + 16}>
                    {wiresLabel(pr.count, p.russian)}
                  </text>
                </g>
              );
            })}
          </>
        )}

        {/* Parts: breadboards under what is plugged into them */}
        {[...p.sys.nodes]
          .sort((a, b) => Number(isBoardNode(b)) - Number(isBoardNode(a)))
          .map((n) => {
            const def = p.defs.get(n.part);
            const st = snap?.nodes[n.id];
            const lv = p.live.get(n.id);
            const level = nodeLevel.get(n.id);
            const selected = isSelected(sel, n.id);
            const pressable =
              !!snap && (def?.sim === "button" || def?.sim === "pir" || def?.sim === "switch");
            const cls = [
              "sys-node",
              `cat-${def?.category ?? "unknown"}`,
              selected ? "selected" : "",
              st?.on === true ? "on" : "",
              level ? `has-${level}` : "",
              linkFrom === n.id ? "link-from" : "",
              lv?.missing ? "missing" : "",
              pressable ? "pressable" : "",
              focus && focusNodes.has(n.id) ? "step-on" : "",
            ].join(" ");
            const handlers = {
              onMouseDown: (e: React.MouseEvent) => startNode(e, n.id),
              onClick: () => {
                if (downOn.current !== n.id) tapNode(n.id);
                downOn.current = null;
              },
              onDoubleClick: () => p.onOpenNode(n.id),
              ...(pressable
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
                : {}),
            };
            if (!layout) {
              const box = nodeBox(def, p.mode);
              const name = def ? (p.russian ? def.nameRu : def.name) : n.part;
              const tags = caption(n.id);
              return (
                <g key={n.id} transform={`translate(${n.x},${n.y})`} className={cls} {...handlers}>
                  <rect className="sys-node-box" width={box.w} height={box.h} rx={10} />
                  <rect className="sys-node-head" width={6} height={box.h} rx={3} />
                  <text x={18} y={26} className="sys-node-label">
                    {n.label}
                  </text>
                  <text x={18} y={46} className="sys-node-part">
                    {name}
                  </text>
                  {st?.on === true && (
                    <text x={box.w - 10} y={26} className="sys-node-on" textAnchor="end">
                      ● {p.labels.on}
                    </text>
                  )}
                  {tags.length > 0 && (
                    <text x={0} y={-10} className="sys-tag">
                      {tags.join(" · ")}
                    </text>
                  )}
                  {level && (
                    <g transform={`translate(${box.w - 4},-4)`} className={`sys-badge ${level}`}>
                      <circle r={9} />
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
                </g>
              );
            }
            const base = partArt(def);
            const art = nodeArt(n, def);
            return (
              <g key={n.id} transform={`translate(${n.x},${n.y})`} className={cls} {...handlers}>
                <rect className="sys-part-hit" width={art.w} height={art.h} />
                <g transform={turnTransform(base, art.rot)}>
                  <Turn.Provider value={art.rot ?? 0}>
                    <PartArt def={def} node={n} art={base} st={st} russian={p.russian} />
                  </Turn.Provider>
                </g>
              </g>
            );
          })}

        {layout && (
          <>
            {/* Links: dashed, around the parts */}
            {p.sys.links.map((l) => {
              const pts = linkPaths.get(l.id);
              if (!pts) return null;
              const d = roundedPath(pts, 10);
              const on = sel?.type === "link" && sel.id === l.id;
              const mid = pts[Math.floor(pts.length / 2)];
              const prev = pts[Math.floor(pts.length / 2) - 1] ?? mid;
              return (
                <g
                  key={l.id}
                  className={`sys-link link-${l.kind} ${on ? "selected" : ""}`}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    p.onSelect({ type: "link", id: l.id });
                  }}
                >
                  <path d={d} className="sys-link-hit" />
                  <path d={d} className="sys-link-line" />
                  <text
                    x={(mid.x + prev.x) / 2}
                    y={(mid.y + prev.y) / 2 - 8}
                    className="sys-link-label"
                  >
                    {l.kind.toUpperCase()}
                    {l.note ? ` · ${l.note}` : ""}
                  </text>
                </g>
              );
            })}

            {/* Wires: jumpers from pin to pin */}
            {p.sys.wires.map((w) => {
              const pts = wirePaths.get(w.id);
              if (!pts) return null;
              const lvl = snap?.wires[w.id];
              const on = sel?.type === "wire" && sel.id === w.id;
              const d = roundedPath(pts);
              const color = wireColor(w, p.sys, p.defs);
              const ends = [pts[0], pts[pts.length - 1]];
              const lit = netFocus?.wires.has(w.id) || focus?.has(w.id);
              return (
                <g
                  key={w.id}
                  data-wire={w.id}
                  onMouseEnter={() => {
                    setHoverWire(w.id);
                    setHoverNet({ wire: w.id });
                  }}
                  onMouseLeave={() => {
                    setHoverWire((h) => (h === w.id ? null : h));
                    setHoverNet((h) => (h?.wire === w.id ? null : h));
                  }}
                  className={`sys-wire ${lvl ? `lvl-${lvl}` : ""} ${on ? "selected" : ""} ${lit ? "net-on" : ""}`}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    p.onSelect({ type: "wire", id: w.id });
                  }}
                  onDoubleClick={(e) => {
                    e.stopPropagation();
                    if (!p.editable) return;
                    const c = toCanvas(e.clientX, e.clientY);
                    const q: [number, number] = [snap10(c.x), snap10(c.y)];
                    p.onBendStart();
                    p.onBend(w.id, insertBend(pts, w.points ?? [], q));
                  }}
                >
                  <path d={d} className="sys-wire-hit" />
                  <path d={d} className="sys-wire-edge" />
                  <path d={d} className="sys-wire-line" stroke={color} />
                  {ends.map((e, i) => (
                    <circle
                      key={i}
                      cx={e.x}
                      cy={e.y}
                      r={3.6}
                      className="sys-wire-end"
                      fill={color}
                    />
                  ))}
                  {(on || hoverWire === w.id) &&
                    (w.points ?? []).map(([x, y], i) => (
                      <circle
                        key={`b${i}`}
                        cx={x}
                        cy={y}
                        r={5.5}
                        className="sys-bend"
                        stroke={color}
                        onMouseDown={(e) => {
                          e.stopPropagation();
                          if (e.button !== 0) return;
                          p.onSelect({ type: "wire", id: w.id });
                          if (!p.editable) return;
                          drag.current = {
                            kind: "bend",
                            wire: w.id,
                            index: i,
                            started: false,
                            sx: e.clientX,
                            sy: e.clientY,
                          };
                        }}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          if (!p.editable) return;
                          p.onBendStart();
                          p.onBend(
                            w.id,
                            (w.points ?? []).filter((_, k) => k !== i),
                          );
                        }}
                      >
                        <title>{p.labels.bendHint}</title>
                      </circle>
                    ))}
                </g>
              );
            })}

            {/* Power as labels */}
            {flags.map((f) => (
              <PowerFlag key={f.key} t={f.t} kind={f.kind} color={f.color} />
            ))}
          </>
        )}

        {/* Pins, names and marks over the parts */}
        {layout &&
          p.sys.nodes.map((n) => {
            const def = p.defs.get(n.part);
            const art = nodeArt(n, def);
            const f = footprint({ ...n, x: 0, y: 0 }, def);
            const lv = p.live.get(n.id);
            const level = nodeLevel.get(n.id);
            const selected = isSelected(sel, n.id);
            const tags = caption(n.id);
            const named = (a: ArtPin) => {
              const key = `${n.id}/${a.id ?? ""}`;
              return (
                art.kind === "board" &&
                a.tag &&
                (p.allLabels ||
                  wiring ||
                  hoverPin === key ||
                  (a.id !== undefined && usedPins.has(key)))
              );
            };
            const cap = captionAt({ ...n, x: 0, y: 0 }, def);
            return (
              <g key={n.id} transform={`translate(${n.x},${n.y})`} className="sys-over">
                {selected && (
                  <rect
                    className="sys-select"
                    x={f.x - 8}
                    y={f.y - 8}
                    width={f.w + 16}
                    height={f.h + 16}
                    rx={10}
                  />
                )}
                <text
                  x={cap.x}
                  y={cap.y}
                  className="sys-caption"
                  onMouseDown={(e) => startNode(e, n.id)}
                  onDoubleClick={() => p.onOpenNode(n.id)}
                >
                  {n.label}
                  {tags.length > 0 && (
                    <tspan className="sys-caption-val">{"  " + tags.join(" · ")}</tspan>
                  )}
                  {snap?.nodes[n.id]?.on === true && art.kind !== "wokwi" && (
                    <tspan className="sys-caption-on">{"  ● " + p.labels.on}</tspan>
                  )}
                </text>
                {n.binding && (
                  <g
                    transform={`translate(${cap.x - 11},${cap.y - 5})`}
                    className={`sys-live ${lv?.online ? "online" : "offline"}`}
                  >
                    <circle r={6} />
                    <title>{lv?.online ? (lv.title ?? "") : p.labels.offline}</title>
                  </g>
                )}
                {level && (
                  <g transform={`translate(${f.x + f.w},${f.y})`} className={`sys-badge ${level}`}>
                    <circle r={9} />
                    <text textAnchor="middle" y={4}>
                      {level === "info" ? "i" : "!"}
                    </text>
                  </g>
                )}
                {lv?.missing && (
                  <text
                    x={art.w / 2}
                    y={f.y + f.h + 18}
                    textAnchor="middle"
                    className="sys-missing"
                  >
                    {p.labels.missing}
                  </text>
                )}
                {art.pins.filter(named).map((a, i) => (
                  <PinTag
                    key={`t${i}`}
                    a={a}
                    art={art}
                    used={!!a.id && usedPins.has(`${n.id}/${a.id}`)}
                    kind={def?.pins.find((x) => x.id === a.id)?.kind}
                  />
                ))}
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
                    wiring ? "target" : "",
                    pp.pin.funcs?.includes("HOLE") ? "pin-hole" : "",
                    usedPins.has(key) ? "used" : "",
                    netFocus?.pins.has(key) || focusPins.has(key) ? "net-on" : "",
                  ].join(" ");
                  return (
                    <g
                      key={pp.pin.id}
                      className={cls}
                      onMouseDown={(e) =>
                        startPin(e, { ...pp, x: pp.x + n.x, y: pp.y + n.y }, n.id)
                      }
                      onMouseUp={(e) => endPin(e, n.id, pp.pin.id)}
                      onMouseEnter={() => {
                        setHoverPin(key);
                        setHoverNet({ pin: key });
                      }}
                      onMouseLeave={() => {
                        setHoverPin(null);
                        setHoverNet((h) => (h?.pin === key ? null : h));
                      }}
                    >
                      <circle cx={pp.x} cy={pp.y} r={8} className="sys-pin-hit" />
                      <circle cx={pp.x} cy={pp.y} r={4.5} className="sys-pin-dot" />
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

        {frame && (
          <rect
            data-export="skip"
            className="sys-frame"
            x={frame.x}
            y={frame.y}
            width={frame.w}
            height={frame.h}
          />
        )}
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

/** The name of a board pin, in a tag beside it. */
function PinTag({
  a,
  art,
  used,
  kind,
}: {
  a: ArtPin;
  art: { w: number; h: number };
  used: boolean;
  kind?: string;
}) {
  const w = tagWidth(a.label);
  const cls = `sys-pintag ${used ? "used" : "idle"} tag-${kind ?? "none"}`;
  if (a.tag === "u" || a.tag === "d") {
    // Pins along the top or bottom: the tag stands upright, read from below.
    const y = a.tag === "d" ? (a.tagIn ? a.y + 7 : art.h + 4) : a.tagIn ? a.y - 7 - w : -4 - w;
    return (
      <g className={cls}>
        <rect x={a.x - TAG_H / 2} y={y} width={TAG_H} height={w} rx={3} />
        <text
          x={a.x}
          y={y + w / 2 + 4}
          textAnchor="middle"
          transform={`rotate(-90 ${a.x} ${y + w / 2})`}
        >
          {a.label}
        </text>
      </g>
    );
  }
  const x = a.tag === "r" ? (a.tagIn ? a.x + 7 : art.w + 4) : a.tagIn ? a.x - 7 - w : -4 - w;
  return (
    <g className={cls}>
      <rect x={x} y={a.y - TAG_H / 2} width={w} height={TAG_H} rx={3} />
      <text x={x + w / 2} y={a.y + 4} textAnchor="middle">
        {a.label}
      </text>
    </g>
  );
}

/** Draws a part's own drawing turned as its node is. */
function turnTransform(base: Art, rot: number | undefined): string | undefined {
  switch (rot) {
    case 90:
      return `translate(${base.h},0) rotate(90)`;
    case 180:
      return `translate(${base.w},${base.h}) rotate(180)`;
    case 270:
      return `translate(0,${base.w}) rotate(270)`;
    default:
      return undefined;
  }
}

/** A power or ground wire drawn as a short lead and a symbol at the pin. */
/** "3 провода", "1 wire". */
function wiresLabel(n: number, russian: boolean): string {
  if (!russian) return `${n} ${n === 1 ? "wire" : "wires"}`;
  const t = n % 10;
  const h = n % 100;
  const word =
    t === 1 && h !== 11
      ? "провод"
      : t >= 2 && t <= 4 && (h < 12 || h > 14)
        ? "провода"
        : "проводов";
  return `${n} ${word}`;
}

const flagText = (kind: "gnd" | number) =>
  kind === "gnd"
    ? "GND"
    : Number.isInteger(kind)
      ? `+${kind}V`
      : `+${String(Math.round(kind * 10) / 10).replace(".", "V")}`;

/** The room a power symbol and its name take beyond the pin's exit point. */
function flagBox(t: Term, text: string): Rect {
  const reach = (t.jog ? 40 : 4) + 14 + text.length * 8;
  const across = Math.max(10, (text.length * 8) / 2 + 2);
  const { x, y } = t.exit;
  switch (t.dir) {
    case "r":
      return { x: x - 2, y: y - 10, w: reach + 2, h: 20 };
    case "l":
      return { x: x - reach, y: y - 10, w: reach + 2, h: 20 };
    case "d":
      return { x: x - across, y: y - 2, w: 2 * across, h: reach - text.length * 8 + 16 };
    case "u":
      return {
        x: x - across,
        y: y - (reach - text.length * 8 + 16),
        w: 2 * across,
        h: reach - text.length * 8 + 18,
      };
  }
}

function PowerFlag({ t, kind, color }: { t: Term; kind: "gnd" | number; color: string }) {
  const v: Record<Dir, [number, number]> = { l: [-1, 0], r: [1, 0], u: [0, -1], d: [0, 1] };
  const [dx, dy] = v[t.dir];
  const reach = t.jog ? 40 : 4;
  const s = stub(t);
  const end = { x: t.exit.x + dx * reach, y: t.exit.y + dy * reach };
  const pts = [...s, end];
  // Perpendicular bars.
  const px = -dy;
  const py = dx;
  const bar = (at: number, half: number) => {
    const cx = end.x + dx * at;
    const cy = end.y + dy * at;
    return `M${cx - px * half},${cy - py * half} L${cx + px * half},${cy + py * half}`;
  };
  const d = kind === "gnd" ? `${bar(0, 7)} ${bar(3.5, 4.5)} ${bar(7, 2)}` : bar(0, 7);
  const text = flagText(kind);
  const tx = end.x + dx * 12;
  const ty = end.y + dy * 12;
  const anchor = dx > 0 ? "start" : dx < 0 ? "end" : "middle";
  return (
    <g className={`sys-flag ${kind === "gnd" ? "gnd" : "pwr"}`}>
      <path d={roundedPath(pts)} className="sys-wire-line" stroke={color} fill="none" />
      <path d={d} className="sys-flag-sym" stroke={color} />
      <circle cx={s[0].x} cy={s[0].y} r={3.6} className="sys-wire-end" fill={color} />
      <text
        x={tx}
        y={ty + (dy > 0 ? 6 : dy < 0 ? -2 : 4)}
        textAnchor={anchor}
        className="sys-flag-text"
      >
        {text}
      </text>
    </g>
  );
}
