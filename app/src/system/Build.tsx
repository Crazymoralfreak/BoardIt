// Assembly mode: the wiring one step at a time, ticks kept in the system, and a printout.

import { useEffect, useState } from "react";
import { useT } from "../i18n";
import type { Finding, PartDef, System, Wire } from "./api";
import { checklist, hasErrors } from "./checklist";
import { assemblySteps, type Step } from "./edit";
import { powerKind } from "./geometry";

interface Props {
  sys: System;
  defs: Map<string, PartDef>;
  editable: boolean;
  step: number;
  onStep: (i: number) => void;
  /** Saves the ticks (one undo step each). */
  onChange: (s: System) => void;
  /** The layout drawing for the printout. */
  drawing: () => string | null;
  /** A live board's I2C scan, to confirm a sensor is wired right. */
  liveI2c: (node: string) => Promise<number[] | null>;
  canLiveI2c: (node: string) => boolean;
  findings: Finding[];
}

/** The last step: what to look at before the power goes on. */
export function Checklist(p: {
  sys: System;
  defs: Map<string, PartDef>;
  findings: Finding[];
  editable: boolean;
  onChange: (s: System) => void;
}) {
  const { t, td } = useT();
  const items = checklist(p.sys, p.defs);
  const done = new Set(p.sys.checked ?? []);
  const left = items.filter((i) => !done.has(i.id)).length;
  const set = (id: string, on: boolean) => {
    const next = new Set(done);
    if (on) next.add(id);
    else next.delete(id);
    // Only ids of this circuit's items are kept.
    const ids = new Set(items.map((i) => i.id));
    p.onChange({ ...p.sys, checked: [...next].filter((x) => ids.has(x)).sort() });
  };
  return (
    <section className="sys-checklist">
      <div className="row">
        <h4>⚡ {t("system.checklist.title")}</h4>
        <span className={left ? "muted small" : "ok-text small"}>
          {left ? t("system.checklist.left", { n: left }) : t("system.checklist.allDone")}
        </span>
      </div>
      <p className="muted small">{t("system.checklist.hint")}</p>
      {hasErrors(p.findings) && (
        <p className="notice error small">{t("system.checklist.errors")}</p>
      )}
      <ul>
        {items.map((i) => (
          <li key={i.id}>
            <label className="check">
              <input
                type="checkbox"
                checked={done.has(i.id)}
                disabled={!p.editable}
                onChange={(e) => set(i.id, e.target.checked)}
              />
              {td(`system.checklist.${i.key}`, i.params)}
            </label>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** A step that wires an I2C part to a board: the board, and the address to look for. */
function i2cCheck(s: Step, sys: System, defs: Map<string, PartDef>) {
  for (const id of s.wires) {
    const w = sys.wires.find((x) => x.id === id);
    if (!w) continue;
    for (const [part, board] of [
      [w.a, w.b],
      [w.b, w.a],
    ]) {
      const n = sys.nodes.find((x) => x.id === part.node);
      const d = n ? defs.get(n.part) : undefined;
      const pin = d?.pins.find((p) => p.id === part.pin);
      if (!n || !d?.i2c?.length || !pin?.funcs?.some((f) => f === "SDA" || f === "SCL")) continue;
      return { board: board.node, addr: Number(n.props?.address ?? d.i2c[0]) };
    }
  }
  return null;
}

type Colour = "red" | "orange" | "black" | "green" | "blue" | "custom";

/** What colour of jumper to take: the canvas colours, named. */
function colour(w: Wire, sys: System, defs: Map<string, PartDef>): Colour {
  if (w.color) return "custom";
  const k = powerKind(w, sys, defs);
  if (k === "gnd") return "black";
  if (typeof k === "number") return k >= 4.5 ? "red" : "orange";
  const sda = [w.a, w.b].some((e) => {
    const n = sys.nodes.find((x) => x.id === e.node);
    const pin = n ? defs.get(n.part)?.pins.find((p) => p.id === e.pin) : undefined;
    return pin?.funcs?.some((f) => f === "SDA" || f === "SCL");
  });
  return sda ? "green" : "blue";
}

export function useStepText(sys: System, defs: Map<string, PartDef>) {
  const { t, td } = useT();
  const label = (id: string) => sys.nodes.find((n) => n.id === id)?.label ?? id;
  const pin = (node: string, id: string) => {
    const n = sys.nodes.find((x) => x.id === node);
    return n ? (defs.get(n.part)?.pins.find((p) => p.id === id)?.label ?? id) : id;
  };
  return (s: Step): string => {
    const ws = s.wires
      .map((id) => sys.wires.find((w) => w.id === id))
      .filter((w): w is Wire => !!w);
    if (s.kind === "plug") {
      const legs = ws
        .map((w) => {
          const [part, hole] = w.a.node === s.node ? [w.a, w.b] : [w.b, w.a];
          return `${pin(part.node, part.pin)} → ${hole.pin}`;
        })
        .join(", ");
      return t("system.build.plug", { part: label(s.node), legs });
    }
    const w = ws[0];
    if (!w) return "";
    const c = colour(w, sys, defs);
    return t("system.build.wire", {
      colour: td(`system.build.colour.${c}`),
      a: `${label(w.a.node)} · ${pin(w.a.node, w.a.pin)}`,
      b: `${label(w.b.node)} · ${pin(w.b.node, w.b.pin)}`,
    }).replace(/^./, (x) => x.toUpperCase());
  };
}

export function Build(p: Props) {
  const { t, td } = useT();
  const steps = assemblySteps(p.sys, p.defs);
  const text = useStepText(p.sys, p.defs);
  const built = new Set(p.sys.built ?? []);
  const done = (s: Step) => s.wires.every((w) => built.has(w));
  const doneCount = steps.filter(done).length;
  const i = Math.min(p.step, Math.max(0, steps.length - 1));
  const cur = steps[i];
  const [print, setPrint] = useState<string | null>(null);
  const [probe, setProbe] = useState<{ step: number; text: string; ok: boolean } | null>(null);
  const probeFor = cur ? i2cCheck(cur, p.sys, p.defs) : null;
  const runProbe = async () => {
    if (!probeFor) return;
    const hex = `0x${probeFor.addr.toString(16)}`;
    const found = await p.liveI2c(probeFor.board).catch(() => null);
    if (found === null) setProbe({ step: i, ok: false, text: t("system.build.probeFailed") });
    else if (found.includes(probeFor.addr))
      setProbe({ step: i, ok: true, text: t("system.build.probeOk", { addr: hex }) });
    else setProbe({ step: i, ok: false, text: t("system.build.probeMissing", { addr: hex }) });
  };

  useEffect(() => {
    if (print === null) return;
    const timer = window.setTimeout(() => {
      window.print();
      setPrint(null);
    }, 100);
    return () => window.clearTimeout(timer);
  }, [print]);

  const tick = (s: Step, on: boolean) => {
    const next = new Set(built);
    for (const w of s.wires) {
      if (on) next.add(w);
      else next.delete(w);
    }
    // Ticks of wires that are gone are dropped.
    const ids = new Set(p.sys.wires.map((w) => w.id));
    p.onChange({ ...p.sys, built: [...next].filter((w) => ids.has(w)).sort() });
  };

  if (!steps.length) return <p className="muted">{t("system.build.empty")}</p>;

  return (
    <div className="sys-build">
      <div className="sys-build-now">
        <div className="row">
          <b>{t("system.build.step", { n: i + 1, of: steps.length })}</b>
          <span className="muted small">
            {t("system.build.progress", { n: doneCount, of: steps.length })}
          </span>
          <span className="grow" />
          <button disabled={i === 0} onClick={() => p.onStep(i - 1)}>
            ← {t("system.build.prev")}
          </button>
          <button
            className="primary"
            disabled={!p.editable}
            onClick={() => {
              tick(cur, true);
              if (i + 1 < steps.length) p.onStep(i + 1);
            }}
          >
            {t("system.build.done")}
          </button>
          <button disabled={i + 1 >= steps.length} onClick={() => p.onStep(i + 1)}>
            {t("system.build.next")} →
          </button>
          <button onClick={() => setPrint(p.drawing() ?? "")}>{t("system.build.print")}</button>
        </div>
        <p className="sys-build-text">{text(cur)}</p>
        {probeFor && p.canLiveI2c(probeFor.board) && (
          <p className="row">
            <button onClick={() => void runProbe()}>{t("system.build.probe")}</button>
            {probe?.step === i && (
              <span className={probe.ok ? "ok-text" : "error-text"}>{probe.text}</span>
            )}
          </p>
        )}
        {cur.kind === "power" && i === steps.findIndex((s) => s.kind === "power") && (
          <p className="muted small">{t("system.build.powerFirst")}</p>
        )}
      </div>
      <ol className="sys-build-list">
        {steps.map((s, k) => (
          <li key={s.wires.join(",")} className={k === i ? "current" : done(s) ? "done" : ""}>
            <input
              type="checkbox"
              aria-label={t("system.build.tick", { n: k + 1 })}
              checked={done(s)}
              disabled={!p.editable}
              onChange={(e) => tick(s, e.target.checked)}
            />
            <button className="link" onClick={() => p.onStep(k)}>
              {text(s)}
            </button>
          </li>
        ))}
      </ol>
      <Checklist
        sys={p.sys}
        defs={p.defs}
        findings={p.findings}
        editable={p.editable}
        onChange={p.onChange}
      />
      {print !== null && (
        <article className="passport-page print-only sys-build-print">
          <h2>{t("system.build.printTitle", { name: p.sys.name })}</h2>
          {print && (
            <img alt="" src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(print)}`} />
          )}
          <ol>
            {steps.map((s) => (
              <li key={s.wires.join(",")}>☐ {text(s)}</li>
            ))}
          </ol>
          <h3>{t("system.checklist.title")}</h3>
          <ul>
            {checklist(p.sys, p.defs).map((c) => (
              <li key={c.id}>☐ {td(`system.checklist.${c.key}`, c.params)}</li>
            ))}
          </ul>
        </article>
      )}
    </div>
  );
}
