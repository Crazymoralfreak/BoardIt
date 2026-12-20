import { useState, type ReactNode } from "react";
import { useT } from "../i18n";
import type {
  Action,
  Binding,
  Cond,
  Edge,
  LinkKind,
  PartDef,
  Quantity,
  Rule,
  Scenario,
  SimSetup,
  Snapshot,
  System,
  Trigger,
} from "./api";
import type { SavedEsp } from "../esp/api";
import type { Located } from "../esp/saved";
import { LINK_KINDS } from "./api";
import { nextId, removeNode, turnNode } from "./geometry";
import {
  alignNodes,
  copyNodes,
  netMembers,
  netsOf,
  pasteClip,
  removeNodes,
  type Align,
} from "./edit";
import type { Selection } from "./Canvas";

export interface I2cHit {
  addr: number;
  parts: string[];
  /** Already on the canvas, wired to this board. */
  present: boolean;
}

interface Props {
  sys: System;
  defs: Map<string, PartDef>;
  selection: Selection;
  editable: boolean;
  snapshot: Snapshot | null;
  profiles: { id: string; name: string }[];
  espPorts: string[];
  /** The user's own ESP boards and where they are now. */
  savedEsp: SavedEsp[];
  located: Located;
  canScan: boolean;
  scan: I2cHit[] | null;
  scanning: boolean;
  onChange: (next: System) => void;
  onSelect: (s: Selection) => void;
  onSimInput: (node: string, input: string, value: number) => void;
  onScan: (node: string) => void;
  onAddFound: (board: string, part: string, addr: number) => void;
  onOpenBoard: (node: string) => void;
  /** The node's deployed program (status, stop, compare), under its binding. */
  program?: ReactNode;
}

const WIRE_COLORS = ["", "#e5484d", "#f59e0b", "#3b82f6", "#10b981", "#8b5cf6", "#6b7280"];

export function Inspector(p: Props) {
  const { t, td, language } = useT();
  const ru = language === "ru";
  const sel = p.selection;
  const name = (d?: PartDef) => (d ? (ru ? d.nameRu : d.name) : "?");
  const label = (id: string) => p.sys.nodes.find((n) => n.id === id)?.label ?? id;

  if (!sel) {
    return (
      <div className="sys-inspector muted small" data-tour="inspector">
        <p>{t("system.inspector.empty")}</p>
        <p>{t("system.inspector.howWire")}</p>
        <p>{t("system.inspector.howLink")}</p>
        <p>{t("system.inspector.howSelect")}</p>
      </div>
    );
  }

  if (sel.type === "nodes") {
    const ids = sel.ids;
    const align = (how: Align) => p.onChange(alignNodes(p.sys, p.defs, ids, how));
    const ALIGNS: [Align, string][] = [
      ["left", "⇤"],
      ["hcenter", "↔"],
      ["right", "⇥"],
      ["top", "⤒"],
      ["vcenter", "↕"],
      ["bottom", "⤓"],
    ];
    return (
      <div className="sys-inspector" data-tour="inspector">
        <h3>{t("system.multi.title", { n: ids.length })}</h3>
        <p className="small">{ids.map(label).join(", ")}</p>
        <h4>{t("system.multi.align")}</h4>
        <div className="row wrap sys-align">
          {ALIGNS.map(([how, icon]) => (
            <button
              key={how}
              disabled={!p.editable}
              title={t(`system.multi.${how}`)}
              aria-label={t(`system.multi.${how}`)}
              onClick={() => align(how)}
            >
              {icon}
            </button>
          ))}
        </div>
        <div className="row wrap">
          <button
            onClick={() =>
              void navigator.clipboard.writeText(JSON.stringify(copyNodes(p.sys, ids)))
            }
          >
            {t("system.multi.copy")}
          </button>
          <button
            disabled={!p.editable}
            onClick={() => {
              const r = pasteClip(p.sys, copyNodes(p.sys, ids), 40, 40, p.defs);
              p.onChange(r.sys);
              p.onSelect({ type: "nodes", ids: r.ids });
            }}
          >
            {t("system.multi.duplicate")}
          </button>
          <button
            className="danger"
            disabled={!p.editable}
            onClick={() => {
              p.onChange(removeNodes(p.sys, ids));
              p.onSelect(null);
            }}
          >
            {t("system.inspector.delete")}
          </button>
        </div>
        <p className="muted small">{t("system.multi.keys")}</p>
      </div>
    );
  }

  if (sel.type === "wire") {
    const w = p.sys.wires.find((x) => x.id === sel.id);
    if (!w) return null;
    return (
      <div className="sys-inspector" data-tour="inspector">
        <h3>{t("system.inspector.wire")}</h3>
        <p>
          {label(w.a.node)}.{w.a.pin} ⟷ {label(w.b.node)}.{w.b.pin}
        </p>
        <NetList sys={p.sys} defs={p.defs} wire={w.id} label={label} />
        <div className="row wrap">
          {WIRE_COLORS.map((c) => (
            <button
              key={c || "auto"}
              className={`sys-swatch ${(w.color ?? "") === c ? "on" : ""}`}
              style={c ? { background: c } : undefined}
              disabled={!p.editable}
              title={c ? c : t("system.inspector.autoColor")}
              onClick={() =>
                p.onChange({
                  ...p.sys,
                  wires: p.sys.wires.map((x) =>
                    x.id === w.id ? { ...x, color: c || undefined } : x,
                  ),
                })
              }
            >
              {c ? "" : "A"}
            </button>
          ))}
        </div>
        <p className="muted small">{t("system.bend.howto")}</p>
        <div className="row wrap">
          {!!w.points?.length && (
            <button
              disabled={!p.editable}
              onClick={() =>
                p.onChange({
                  ...p.sys,
                  wires: p.sys.wires.map((x) => (x.id === w.id ? { ...x, points: undefined } : x)),
                })
              }
            >
              {t("system.bend.clear", { n: w.points.length })}
            </button>
          )}
          <button
            className="danger"
            disabled={!p.editable}
            onClick={() => {
              p.onChange({ ...p.sys, wires: p.sys.wires.filter((x) => x.id !== w.id) });
              p.onSelect(null);
            }}
          >
            {t("system.inspector.delete")}
          </button>
        </div>
      </div>
    );
  }

  if (sel.type === "link") {
    const l = p.sys.links.find((x) => x.id === sel.id);
    if (!l) return null;
    const set = (patch: Partial<typeof l>) =>
      p.onChange({
        ...p.sys,
        links: p.sys.links.map((x) => (x.id === l.id ? { ...x, ...patch } : x)),
      });
    return (
      <div className="sys-inspector" data-tour="inspector">
        <h3>{t("system.inspector.link")}</h3>
        <p>
          {label(l.a)} ⟷ {label(l.b)}
        </p>
        <label className="field">
          {t("system.inspector.kind")}
          <select
            value={l.kind}
            disabled={!p.editable}
            onChange={(e) => set({ kind: e.target.value as LinkKind })}
          >
            {LINK_KINDS.map((k) => (
              <option key={k} value={k}>
                {td(`system.link.${k}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          {t("system.inspector.note")}
          <input
            value={l.note ?? ""}
            disabled={!p.editable}
            onChange={(e) => set({ note: e.target.value })}
          />
        </label>
        <button
          className="danger"
          disabled={!p.editable}
          onClick={() => {
            p.onChange({ ...p.sys, links: p.sys.links.filter((x) => x.id !== l.id) });
            p.onSelect(null);
          }}
        >
          {t("system.inspector.delete")}
        </button>
      </div>
    );
  }

  const n = p.sys.nodes.find((x) => x.id === sel.id);
  if (!n) return null;
  const def = p.defs.get(n.part);
  const setNode = (patch: Partial<typeof n>) =>
    p.onChange({
      ...p.sys,
      nodes: p.sys.nodes.map((x) => (x.id === n.id ? { ...x, ...patch } : x)),
    });
  const setProp = (k: string, v: unknown) => setNode({ props: { ...(n.props ?? {}), [k]: v } });
  const st = p.snapshot?.nodes[n.id];
  const isEsp = !!def?.controller?.espChip;
  const usb = def?.category === "mcu";
  const bindable = def?.category === "board" || usb;
  const bindValue =
    n.binding?.kind === "profile"
      ? `p:${n.binding.id}`
      : n.binding?.kind === "espPort"
        ? n.binding.board
          ? `s:${n.binding.board}`
          : `e:${n.binding.port}`
        : n.binding?.kind === "espNet"
          ? "n:"
          : "";

  return (
    <div className="sys-inspector" data-tour="inspector">
      <h3>{name(def)}</h3>
      <label className="field">
        {t("system.inspector.label")}
        <input
          value={n.label}
          disabled={!p.editable}
          onChange={(e) => setNode({ label: e.target.value })}
        />
      </label>
      {def?.bomNote && (
        <p className="muted small">
          {language === "ru" && def.bomNoteRu ? def.bomNoteRu : def.bomNote}
        </p>
      )}

      {/* Part settings */}
      {def?.sim === "relay" && (
        <label className="check">
          <input
            type="checkbox"
            disabled={!p.editable}
            checked={n.props?.activeLow === true}
            onChange={(e) => setProp("activeLow", e.target.checked)}
          />
          {t("system.inspector.activeLow")}
        </label>
      )}
      {(def?.i2c?.length ?? 0) > 1 && (
        <label className="field">
          {t("system.inspector.address")}
          <select
            disabled={!p.editable}
            value={String(n.props?.address ?? def!.i2c![0])}
            onChange={(e) => setProp("address", Number(e.target.value))}
          >
            {def!.i2c!.map((a) => (
              <option key={a} value={a}>
                0x{a.toString(16)}
              </option>
            ))}
          </select>
        </label>
      )}
      {def?.sim === "threshold" && (
        <label className="field">
          {t("system.inspector.threshold")}
          <input
            type="number"
            disabled={!p.editable}
            value={Number(n.props?.threshold ?? 35)}
            onChange={(e) => setProp("threshold", Number(e.target.value))}
          />
        </label>
      )}
      {def?.sim === "broker" && (
        <label className="field">
          {t("system.inspector.host")}
          <input
            disabled={!p.editable}
            value={String(n.props?.host ?? "mqtt.local")}
            onChange={(e) => setProp("host", e.target.value)}
          />
        </label>
      )}

      {/* Sensor values: start value while editing, live slider while emulating */}
      {(def?.quantities ?? [])
        .filter((q) => q.id !== "motion")
        .map((q) => {
          const v = st ? Number(st[q.id]) : Number(n.props?.[q.id] ?? q.default);
          return (
            <label key={q.id} className="field">
              {td(`system.quantity.${q.id}`)} ({v.toFixed(1)} {q.unit})
              <input
                type="range"
                min={q.min}
                max={q.max}
                step={(q.max - q.min) / 200}
                value={v}
                disabled={!st && !p.editable}
                onChange={(e) =>
                  st
                    ? p.onSimInput(n.id, q.id, Number(e.target.value))
                    : setProp(q.id, Number(e.target.value))
                }
              />
              <ScenarioEdit
                q={q}
                value={p.sys.sim?.scenarios?.[n.id]?.[q.id]}
                disabled={!p.editable}
                running={!!st}
                onChange={(sc) => p.onChange(setScenario(p.sys, n.id, q.id, sc))}
              />
            </label>
          );
        })}
      {def?.sim === "pir" && st && (
        <button onClick={() => p.onSimInput(n.id, "motion", Number(st.motion) > 0.5 ? 0 : 1)}>
          {Number(st.motion) > 0.5 ? t("system.sim.still") : t("system.sim.motion")}
        </button>
      )}
      {def?.sim === "switch" && st && (
        <button onClick={() => p.onSimInput(n.id, "toggle", 0)}>
          {st.on ? t("system.sim.open") : t("system.sim.close")}
        </button>
      )}
      {def?.sim === "rfid" && st && (
        <div className="row wrap">
          {[
            ...new Set(
              p.sys.rules.flatMap((r) =>
                r.when.kind === "card" && r.when.sensor === n.id ? (r.when.cards ?? []) : [],
              ),
            ),
          ].map((uid) => (
            <button key={uid} onClick={() => p.onSimInput(n.id, `card:${uid}`, 1)}>
              {t("system.sim.card", { uid })}
            </button>
          ))}
          <button onClick={() => p.onSimInput(n.id, "card:0BADC0DE", 1)}>
            {t("system.sim.strangerCard")}
          </button>
        </div>
      )}
      {def?.sim === "button" && st && (
        <button
          onMouseDown={() => p.onSimInput(n.id, "press", 1)}
          onMouseUp={() => p.onSimInput(n.id, "release", 0)}
          onMouseLeave={() => st.on && p.onSimInput(n.id, "release", 0)}
        >
          {t("system.sim.press")}
        </button>
      )}

      {/* A real board behind the node */}
      {bindable && (
        <>
          <h4>{t("system.inspector.real")}</h4>
          <select
            value={bindValue}
            disabled={!p.editable}
            onChange={(e) => {
              const v = e.target.value;
              const mine = v.startsWith("s:") ? p.savedEsp.find((b) => b.id === v.slice(2)) : null;
              const b: Binding | undefined = v.startsWith("p:")
                ? { kind: "profile", id: v.slice(2) }
                : mine
                  ? {
                      kind: "espPort",
                      board: mine.id,
                      port: p.located.byBoard.get(mine.id)?.port.name ?? mine.ports[0] ?? "",
                    }
                  : v.startsWith("e:")
                    ? { kind: "espPort", port: v.slice(2) }
                    : v === "n:"
                      ? { kind: "espNet", host: n.binding?.kind === "espNet" ? n.binding.host : "" }
                      : undefined;
              setNode({ binding: b });
            }}
          >
            <option value="">{t("system.inspector.notBound")}</option>
            {!usb &&
              p.profiles.map((pr) => (
                <option key={pr.id} value={`p:${pr.id}`}>
                  {pr.name}
                </option>
              ))}
            {usb &&
              isEsp &&
              p.savedEsp.map((b) => {
                const at = p.located.byBoard.get(b.id);
                return (
                  <option key={b.id} value={`s:${b.id}`}>
                    {b.name} ({at ? at.port.name : t("espBoards.disconnected")})
                  </option>
                );
              })}
            {usb &&
              [
                ...new Set([
                  ...p.espPorts.filter((x) => !(isEsp && p.located.byPort.has(x))),
                  ...(n.binding?.kind === "espPort" && !n.binding.board ? [n.binding.port] : []),
                ]),
              ].map((port) => (
                <option key={port} value={`e:${port}`}>
                  {port}
                </option>
              ))}
            {isEsp && def?.controller?.lang === "micropython" && (
              <option value="n:">{t("system.inspector.bindNet")}</option>
            )}
          </select>
          {n.binding?.kind === "espNet" && (
            <div className="row wrap">
              <label className="field">
                {t("system.inspector.netHost")}
                <input
                  value={n.binding.host}
                  placeholder="esp32.local"
                  disabled={!p.editable}
                  onChange={(e) =>
                    setNode({
                      binding: {
                        kind: "espNet",
                        host: e.target.value.trim(),
                        port: n.binding?.kind === "espNet" ? n.binding.port : undefined,
                      },
                    })
                  }
                />
              </label>
              <label className="field narrow">
                {t("system.inspector.netPort")}
                <input
                  type="number"
                  min={1}
                  max={65535}
                  placeholder="8266"
                  value={n.binding.port ?? ""}
                  disabled={!p.editable}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    setNode({
                      binding: {
                        kind: "espNet",
                        host: n.binding?.kind === "espNet" ? n.binding.host : "",
                        port: v > 0 && v < 65536 ? v : undefined,
                      },
                    });
                  }}
                />
              </label>
            </div>
          )}
          <p className="muted small">
            {t(
              isEsp
                ? "system.inspector.bindEsp"
                : usb
                  ? "system.inspector.bindMcu"
                  : "system.inspector.bindBoard",
            )}
          </p>
          {n.binding?.kind === "profile" && (
            <div className="row wrap">
              <button onClick={() => p.onOpenBoard(n.id)}>{t("system.inspector.openBoard")}</button>
              <button disabled={!p.canScan || p.scanning} onClick={() => p.onScan(n.id)}>
                {p.scanning ? t("common.loading") : t("system.inspector.scanI2c")}
              </button>
            </div>
          )}
          {p.scan && (
            <ul className="sys-scan">
              {p.scan.length === 0 && <li className="muted">{t("system.inspector.scanNone")}</li>}
              {p.scan.map((h) => (
                <li key={h.addr}>
                  <code>0x{h.addr.toString(16)}</code>{" "}
                  {h.present ? (
                    <span className="ok-text">{t("system.inspector.scanPresent")}</span>
                  ) : h.parts.length ? (
                    h.parts.map((part) => (
                      <button
                        key={part}
                        disabled={!p.editable}
                        onClick={() => p.onAddFound(n.id, part, h.addr)}
                      >
                        + {name(p.defs.get(part))}
                      </button>
                    ))
                  ) : (
                    <span className="muted">{t("system.inspector.scanUnknown")}</span>
                  )}
                </li>
              ))}
            </ul>
          )}
          {p.program}
        </>
      )}

      {def?.controller && <Rules {...p} node={n.id} />}

      {def?.category !== "service" && (
        <button
          disabled={!p.editable}
          title={t("system.inspector.turnHint")}
          onClick={() => p.onChange(turnNode(p.sys, n.id, p.defs))}
        >
          {"↻ " + t("system.inspector.turn")}
        </button>
      )}
      <button
        className="danger"
        disabled={!p.editable}
        onClick={() => {
          p.onChange(removeNode(p.sys, n.id));
          p.onSelect(null);
        }}
      >
        {t("system.inspector.deleteNode")}
      </button>
    </div>
  );
}

/** A rule in words, for the list. */
export function describeRule(
  r: Rule,
  label: (id: string) => string,
  t: (k: string, p?: Record<string, string | number>) => string,
) {
  const w = r.when;
  const when =
    w.kind === "start"
      ? t("system.rule.w.start")
      : w.kind === "pin"
        ? t("system.rule.w.pin", { pin: w.pin, edge: t(`system.rule.edge.${w.edge}`) })
        : w.kind === "every"
          ? t("system.rule.w.every", { s: w.ms / 1000 })
          : w.kind === "mqtt"
            ? t("system.rule.w.mqtt", { topic: w.topic })
            : w.kind === "sensor"
              ? t("system.rule.w.sensor", {
                  sensor: label(w.sensor),
                  q: t(`system.quantity.${w.quantity}`),
                  cond: [
                    w.above != null ? `> ${w.above}` : "",
                    w.below != null ? `< ${w.below}` : "",
                  ]
                    .filter(Boolean)
                    .join(" & "),
                })
              : w.kind === "card"
                ? t(w.other ? "system.rule.w.cardOther" : "system.rule.w.card", {
                    sensor: label(w.sensor),
                    cards: (w.cards ?? []).join(", ") || "*",
                  })
                : t("system.rule.w.message");
  const cond = (r.if ?? [])
    .map((c) =>
      c.kind === "sensor"
        ? `${label(c.sensor)} ${t(`system.quantity.${c.quantity}`)} ${[
            c.above != null ? `> ${c.above}` : "",
            c.below != null ? `< ${c.below}` : "",
          ]
            .filter(Boolean)
            .join(" & ")}`
        : c.kind === "pin"
          ? `${c.pin} = ${c.level ? 1 : 0}`
          : t("system.rule.c.hoursText", { from: c.from, to: c.to }),
    )
    .join(", ");
  const then = r.then
    .map((a) => {
      const after =
        "afterMs" in a && a.afterMs ? t("system.rule.after", { s: a.afterMs / 1000 }) + " " : "";
      switch (a.kind) {
        case "set":
          return after + t("system.rule.a.set", { pin: a.pin, level: a.level ? "1" : "0" });
        case "toggle":
          return after + t("system.rule.a.toggle", { pin: a.pin });
        case "publish":
          return after + t("system.rule.a.publish", { topic: a.topic, payload: a.payload });
        case "send":
          return after + t("system.rule.a.send", { to: label(a.to), payload: a.payload });
        case "value":
          return (
            after + t("system.rule.a.value", { target: label(a.target), value: String(a.value) })
          );
        case "log":
          return t("system.rule.a.log", { text: a.text });
        case "pwm":
          return after + t("system.rule.a.pwm", { pin: a.pin, duty: String(a.duty) });
        case "pixels":
          return after + t("system.rule.a.pixels", { target: label(a.target), color: a.color });
        case "step":
          return after + t("system.rule.a.step", { target: label(a.target), steps: a.steps });
      }
      return "";
    })
    .join("; ");
  return cond ? `${when} ${t("system.rule.ifWord")} ${cond} → ${then}` : `${when} → ${then}`;
}

function Rules(p: Props & { node: string }) {
  const { t, td } = useT();
  const [editing, setEditing] = useState<Rule | null>(null);
  const rules = p.sys.rules.filter((r) => r.node === p.node);
  const label = (id: string) => p.sys.nodes.find((n) => n.id === id)?.label ?? id;
  const editor = editing && (
    <RuleEditor
      key={editing.id}
      sys={p.sys}
      defs={p.defs}
      rule={editing}
      onCancel={() => setEditing(null)}
      onSave={(r) => {
        const exists = p.sys.rules.some((x) => x.id === r.id);
        p.onChange({
          ...p.sys,
          rules: exists ? p.sys.rules.map((x) => (x.id === r.id ? r : x)) : [...p.sys.rules, r],
        });
        setEditing(null);
      }}
    />
  );
  return (
    <>
      <h4>{t("system.rule.title")}</h4>
      <p className="muted small">{t("system.rule.hint")}</p>
      <ul className="sys-rules">
        {rules.map((r) =>
          editing?.id === r.id ? (
            <li key={r.id} className="editing">
              {editor}
            </li>
          ) : (
            <li key={r.id}>
              <b>{r.name || r.id}</b>
              <div className="small">{describeRule(r, label, td)}</div>
              {p.editable && (
                <div className="row">
                  <button onClick={() => setEditing(r)}>{t("system.rule.edit")}</button>
                  <button
                    className="danger"
                    onClick={() =>
                      p.onChange({ ...p.sys, rules: p.sys.rules.filter((x) => x.id !== r.id) })
                    }
                  >
                    {t("system.inspector.delete")}
                  </button>
                </div>
              )}
            </li>
          ),
        )}
      </ul>
      {p.editable && !editing && (
        <button
          onClick={() =>
            setEditing({
              id: nextId(p.sys.rules, "r"),
              node: p.node,
              name: "",
              when: { kind: "start" },
              then: [],
            })
          }
        >
          + {t("system.rule.add")}
        </button>
      )}
      {editing && !rules.some((r) => r.id === editing.id) && editor}
    </>
  );
}

const TRIGGERS: Trigger["kind"][] = ["start", "pin", "every", "mqtt", "sensor", "message", "card"];
const ACTIONS: Action["kind"][] = [
  "set",
  "toggle",
  "pwm",
  "publish",
  "send",
  "value",
  "pixels",
  "step",
  "log",
];
const CONDS: Cond["kind"][] = ["sensor", "pin", "hours"];
const EDGES: Edge[] = ["falling", "rising", "change"];

function blankTrigger(
  kind: Trigger["kind"],
  pin: string,
  sensor: string,
  q: string,
  reader = "",
): Trigger {
  switch (kind) {
    case "pin":
      return { kind, pin, edge: "falling" };
    case "every":
      return { kind, ms: 1000 };
    case "mqtt":
      return { kind, topic: "home/topic", payload: "" };
    case "sensor":
      return { kind, sensor, quantity: q, above: 30, below: null };
    case "message":
      return { kind, payload: "" };
    case "card":
      return { kind, sensor: reader, cards: [], other: false };
    default:
      return { kind: "start" };
  }
}

function blankCond(kind: Cond["kind"], pin: string, sensor: string, q: string): Cond {
  switch (kind) {
    case "pin":
      return { kind, pin, level: true };
    case "hours":
      return { kind, from: 8, to: 20 };
    default:
      return { kind: "sensor", sensor, quantity: q, above: null, below: 30 };
  }
}

function blankAction(
  kind: Action["kind"],
  pin: string,
  other: string,
  strip = "",
  stepper = "",
): Action {
  switch (kind) {
    case "set":
      return { kind, pin, level: true, afterMs: 0 };
    case "toggle":
      return { kind, pin, afterMs: 0 };
    case "publish":
      return { kind, topic: "home/topic", payload: "on", afterMs: 0 };
    case "send":
      return { kind, to: other, payload: "on", afterMs: 0 };
    case "value":
      return { kind, target: other, value: "", afterMs: 0 };
    case "pwm":
      return { kind, pin, duty: 50, afterMs: 0 };
    case "pixels":
      return { kind, target: strip || other, color: "#ff8800", afterMs: 0 };
    case "step":
      return { kind, target: stepper || other, steps: 512, afterMs: 0 };
    default:
      return { kind: "log", text: "" };
  }
}

function RuleEditor({
  sys,
  defs,
  rule,
  onSave,
  onCancel,
}: {
  sys: System;
  defs: Map<string, PartDef>;
  rule: Rule;
  onSave: (r: Rule) => void;
  onCancel: () => void;
}) {
  const { t, td } = useT();
  const [r, setR] = useState<Rule>(rule);
  const ctrl = sys.nodes.find((n) => n.id === r.node);
  const pins = (defs.get(ctrl?.part ?? "")?.pins ?? []).filter(
    (x) => x.kind === "io" && x.role !== "flash",
  );
  const sensors = sys.nodes.filter((n) =>
    (defs.get(n.part)?.quantities ?? []).some((q) => q.id !== "motion"),
  );
  const others = sys.nodes.filter((n) => n.id !== r.node);
  const bySim = (sim: string) => sys.nodes.filter((n) => defs.get(n.part)?.sim === sim);
  const readers = bySim("rfid");
  const strips = bySim("pixels");
  const steppers = bySim("stepper").concat(bySim("driver"));
  const firstPin = pins[0]?.id ?? "";
  const firstSensor = sensors[0]?.id ?? "";
  const qOf = (id: string) =>
    (defs.get(sys.nodes.find((n) => n.id === id)?.part ?? "")?.quantities ?? []).filter(
      (q) => q.id !== "motion",
    );
  const pinSelect = (value: string, on: (v: string) => void) => (
    <select value={value} onChange={(e) => on(e.target.value)}>
      {pins.map((x) => (
        <option key={x.id} value={x.id}>
          {x.label}
        </option>
      ))}
    </select>
  );
  const nodeSelect = (value: string, list: typeof others, on: (v: string) => void) => (
    <select value={value} onChange={(e) => on(e.target.value)}>
      {list.map((x) => (
        <option key={x.id} value={x.id}>
          {x.label}
        </option>
      ))}
    </select>
  );
  const w = r.when;
  const setWhen = (when: Trigger) => setR({ ...r, when });
  const setAction = (i: number, a: Action) =>
    setR({ ...r, then: r.then.map((x, j) => (j === i ? a : x)) });
  const setCond = (i: number, c: Cond) =>
    setR({ ...r, if: (r.if ?? []).map((x, j) => (j === i ? c : x)) });
  const newAction = (k: Action["kind"]) =>
    blankAction(k, firstPin, others[0]?.id ?? "", strips[0]?.id, steppers[0]?.id);
  const after = (a: Action, i: number) =>
    a.kind !== "log" && (
      <label className="inline">
        {t("system.rule.afterMs")}
        <input
          type="number"
          min={0}
          step={100}
          value={a.afterMs ?? 0}
          onChange={(e) => setAction(i, { ...a, afterMs: Number(e.target.value) })}
        />
      </label>
    );

  return (
    <div className="sys-rule-editor">
      <label className="field">
        {t("system.rule.name")}
        <input value={r.name} onChange={(e) => setR({ ...r, name: e.target.value })} />
      </label>
      <div className="sys-rule-card">
        <b>{t("system.rule.when")}</b>
        <div className="row wrap">
          <select
            value={w.kind}
            onChange={(e) =>
              setWhen(
                blankTrigger(
                  e.target.value as Trigger["kind"],
                  firstPin,
                  firstSensor,
                  qOf(firstSensor)[0]?.id ?? "",
                  readers[0]?.id ?? "",
                ),
              )
            }
          >
            {TRIGGERS.filter((k) => k !== "card" || readers.length || w.kind === "card").map(
              (k) => (
                <option key={k} value={k}>
                  {td(`system.rule.trigger.${k}`)}
                </option>
              ),
            )}
          </select>
          {w.kind === "pin" && (
            <>
              {pinSelect(w.pin, (pin) => setWhen({ ...w, pin }))}
              <select
                value={w.edge}
                onChange={(e) => setWhen({ ...w, edge: e.target.value as Edge })}
              >
                {EDGES.map((x) => (
                  <option key={x} value={x}>
                    {td(`system.rule.edge.${x}`)}
                  </option>
                ))}
              </select>
            </>
          )}
          {w.kind === "every" && (
            <input
              type="number"
              min={10}
              step={100}
              value={w.ms}
              onChange={(e) => setWhen({ ...w, ms: Number(e.target.value) })}
            />
          )}
          {w.kind === "mqtt" && (
            <>
              <input
                placeholder="topic"
                value={w.topic}
                onChange={(e) => setWhen({ ...w, topic: e.target.value })}
              />
              <input
                placeholder="payload"
                value={w.payload}
                onChange={(e) => setWhen({ ...w, payload: e.target.value })}
              />
            </>
          )}
          {w.kind === "message" && (
            <input
              placeholder="payload"
              value={w.payload}
              onChange={(e) => setWhen({ ...w, payload: e.target.value })}
            />
          )}
          {w.kind === "sensor" && (
            <>
              {nodeSelect(w.sensor, sensors, (sensor) =>
                setWhen({ ...w, sensor, quantity: qOf(sensor)[0]?.id ?? "" }),
              )}
              <select
                value={w.quantity}
                onChange={(e) => setWhen({ ...w, quantity: e.target.value })}
              >
                {qOf(w.sensor).map((q) => (
                  <option key={q.id} value={q.id}>
                    {td(`system.quantity.${q.id}`)}
                  </option>
                ))}
              </select>
              <input
                type="number"
                placeholder=">"
                value={w.above ?? ""}
                onChange={(e) =>
                  setWhen({ ...w, above: e.target.value === "" ? null : Number(e.target.value) })
                }
              />
              <input
                type="number"
                placeholder="<"
                value={w.below ?? ""}
                onChange={(e) =>
                  setWhen({ ...w, below: e.target.value === "" ? null : Number(e.target.value) })
                }
              />
            </>
          )}
          {w.kind === "card" && (
            <>
              {nodeSelect(w.sensor, readers, (sensor) => setWhen({ ...w, sensor }))}
              <input
                placeholder="UID, UID"
                value={(w.cards ?? []).join(", ")}
                onChange={(e) =>
                  setWhen({
                    ...w,
                    cards: e.target.value
                      .split(",")
                      .map((x) => x.trim().toUpperCase())
                      .filter(Boolean),
                  })
                }
              />
              <select
                value={w.other ? "1" : "0"}
                onChange={(e) => setWhen({ ...w, other: e.target.value === "1" })}
              >
                <option value="0">{t("system.rule.cardKnown")}</option>
                <option value="1">{t("system.rule.cardOther")}</option>
              </select>
            </>
          )}
        </div>
      </div>
      <div className="sys-rule-card">
        <b>{t("system.rule.if")}</b>
        <span className="muted small">{t("system.rule.ifHint")}</span>
        {(r.if ?? []).map((c, i) => (
          <div key={i} className="row wrap sys-action">
            <select
              value={c.kind}
              onChange={(e) =>
                setCond(
                  i,
                  blankCond(
                    e.target.value as Cond["kind"],
                    firstPin,
                    firstSensor,
                    qOf(firstSensor)[0]?.id ?? "",
                  ),
                )
              }
            >
              {CONDS.map((k) => (
                <option key={k} value={k}>
                  {td(`system.rule.c.${k}`)}
                </option>
              ))}
            </select>
            {c.kind === "sensor" && (
              <>
                {nodeSelect(c.sensor, sensors, (sensor) =>
                  setCond(i, { ...c, sensor, quantity: qOf(sensor)[0]?.id ?? "" }),
                )}
                <select
                  value={c.quantity}
                  onChange={(e) => setCond(i, { ...c, quantity: e.target.value })}
                >
                  {qOf(c.sensor).map((q) => (
                    <option key={q.id} value={q.id}>
                      {td(`system.quantity.${q.id}`)}
                    </option>
                  ))}
                </select>
                <input
                  type="number"
                  placeholder=">"
                  value={c.above ?? ""}
                  onChange={(e) =>
                    setCond(i, {
                      ...c,
                      above: e.target.value === "" ? null : Number(e.target.value),
                    })
                  }
                />
                <input
                  type="number"
                  placeholder="<"
                  value={c.below ?? ""}
                  onChange={(e) =>
                    setCond(i, {
                      ...c,
                      below: e.target.value === "" ? null : Number(e.target.value),
                    })
                  }
                />
              </>
            )}
            {c.kind === "pin" && (
              <>
                {pinSelect(c.pin, (pin) => setCond(i, { ...c, pin }))}
                <select
                  value={c.level ? "1" : "0"}
                  onChange={(e) => setCond(i, { ...c, level: e.target.value === "1" })}
                >
                  <option value="1">1</option>
                  <option value="0">0</option>
                </select>
              </>
            )}
            {c.kind === "hours" && (
              <>
                <label className="inline">
                  {t("system.scenario.from")}
                  <input
                    type="number"
                    min={0}
                    max={23}
                    value={c.from}
                    onChange={(e) => setCond(i, { ...c, from: Number(e.target.value) })}
                  />
                </label>
                <label className="inline">
                  {t("system.scenario.to")}
                  <input
                    type="number"
                    min={0}
                    max={24}
                    value={c.to}
                    onChange={(e) => setCond(i, { ...c, to: Number(e.target.value) })}
                  />
                </label>
              </>
            )}
            <button
              className="link"
              aria-label={t("common.delete")}
              onClick={() => setR({ ...r, if: (r.if ?? []).filter((_, j) => j !== i) })}
            >
              ✕
            </button>
          </div>
        ))}
        <button
          onClick={() =>
            setR({
              ...r,
              if: [
                ...(r.if ?? []),
                blankCond("sensor", firstPin, firstSensor, qOf(firstSensor)[0]?.id ?? ""),
              ],
            })
          }
        >
          + {t("system.rule.addCond")}
        </button>
      </div>
      <div className="sys-rule-card">
        <b>{t("system.rule.then")}</b>
        {r.then.map((a, i) => (
          <div key={i} className="row wrap sys-action">
            <select
              value={a.kind}
              onChange={(e) => setAction(i, newAction(e.target.value as Action["kind"]))}
            >
              {ACTIONS.map((k) => (
                <option key={k} value={k}>
                  {td(`system.rule.action.${k}`)}
                </option>
              ))}
            </select>
            {(a.kind === "set" || a.kind === "toggle") &&
              pinSelect(a.pin, (pin) => setAction(i, { ...a, pin }))}
            {a.kind === "set" && (
              <select
                value={a.level ? "1" : "0"}
                onChange={(e) => setAction(i, { ...a, level: e.target.value === "1" })}
              >
                <option value="1">1</option>
                <option value="0">0</option>
              </select>
            )}
            {a.kind === "publish" && (
              <>
                <input
                  placeholder="topic"
                  value={a.topic}
                  onChange={(e) => setAction(i, { ...a, topic: e.target.value })}
                />
                <input
                  placeholder="payload"
                  value={a.payload}
                  onChange={(e) => setAction(i, { ...a, payload: e.target.value })}
                />
              </>
            )}
            {a.kind === "send" && (
              <>
                {nodeSelect(a.to, others, (to) => setAction(i, { ...a, to }))}
                <input
                  placeholder="payload"
                  value={a.payload}
                  onChange={(e) => setAction(i, { ...a, payload: e.target.value })}
                />
              </>
            )}
            {a.kind === "value" && (
              <>
                {nodeSelect(a.target, others, (target) => setAction(i, { ...a, target }))}
                <input
                  placeholder="{temperature} °C"
                  value={String(a.value ?? "")}
                  onChange={(e) => setAction(i, { ...a, value: e.target.value })}
                />
              </>
            )}
            {a.kind === "log" && (
              <input
                value={a.text}
                onChange={(e) => setAction(i, { ...a, text: e.target.value })}
              />
            )}
            {a.kind === "pwm" && (
              <>
                {pinSelect(a.pin, (pin) => setAction(i, { ...a, pin }))}
                <label className="inline">
                  %
                  <input
                    placeholder="50 / {value}"
                    value={String(a.duty)}
                    onChange={(e) => {
                      const v = e.target.value;
                      setAction(i, { ...a, duty: /^\d+(\.\d+)?$/.test(v) ? Number(v) : v });
                    }}
                  />
                </label>
              </>
            )}
            {a.kind === "pixels" && (
              <>
                {nodeSelect(a.target, strips.length ? strips : others, (target) =>
                  setAction(i, { ...a, target }),
                )}
                <input
                  type="color"
                  value={/^#[0-9a-f]{6}$/i.test(a.color) ? a.color : "#000000"}
                  onChange={(e) => setAction(i, { ...a, color: e.target.value })}
                />
              </>
            )}
            {a.kind === "step" && (
              <>
                {nodeSelect(a.target, steppers.length ? steppers : others, (target) =>
                  setAction(i, { ...a, target }),
                )}
                <input
                  type="number"
                  step={64}
                  value={a.steps}
                  onChange={(e) => setAction(i, { ...a, steps: Number(e.target.value) })}
                />
              </>
            )}
            {after(a, i)}
            <button
              className="link"
              aria-label={t("common.delete")}
              onClick={() => setR({ ...r, then: r.then.filter((_, j) => j !== i) })}
            >
              ✕
            </button>
          </div>
        ))}
        <button onClick={() => setR({ ...r, then: [...r.then, newAction("set")] })}>
          + {t("system.rule.addAction")}
        </button>
      </div>
      <div className="row">
        <button className="primary" disabled={!r.then.length} onClick={() => onSave(r)}>
          {t("common.save")}
        </button>
        <button onClick={onCancel}>{t("common.cancel")}</button>
      </div>
      <p className="muted small">{t("system.rule.placeholders")}</p>
    </div>
  );
}

/** What else is on the net of a wire: each part's pins, breadboard holes counted. */
function NetList({
  sys,
  defs,
  wire,
  label,
}: {
  sys: System;
  defs: Map<string, PartDef>;
  wire: string;
  label: (id: string) => string;
}) {
  const { t } = useT();
  const w = sys.wires.find((x) => x.id === wire);
  if (!w) return null;
  const nets = netsOf(sys, defs);
  const net = nets.get(`${w.a.node}/${w.a.pin}`);
  if (net === undefined) return null;
  const { pins } = netMembers(sys, nets, net);
  const byNode = new Map<string, string[]>();
  let holes = 0;
  for (const k of pins) {
    const [node, pin] = k.split("/");
    const n = sys.nodes.find((x) => x.id === node);
    const def = n ? defs.get(n.part) : undefined;
    const pd = def?.pins.find((x) => x.id === pin);
    if (pd?.funcs?.includes("HOLE")) {
      holes++;
      continue;
    }
    // Only pins something is wired to, and the part's own joined pins count once.
    const wired = sys.wires.some(
      (x) => (x.a.node === node && x.a.pin === pin) || (x.b.node === node && x.b.pin === pin),
    );
    if (!wired) continue;
    byNode.set(node, [...(byNode.get(node) ?? []), pd?.label ?? pin]);
  }
  return (
    <div className="sys-netlist">
      <h4>{t("system.net.title")}</h4>
      <ul>
        {[...byNode].map(([node, list]) => (
          <li key={node}>
            <b>{label(node)}</b> · {list.join(", ")}
          </li>
        ))}
      </ul>
      {holes > 0 && <p className="muted small">{t("system.net.holes", { n: holes })}</p>}
    </div>
  );
}

/** A system with one sensor quantity following `sc`, or back to the slider when `sc` is null. */
function setScenario(sys: System, node: string, q: string, sc: Scenario | null): System {
  const all = { ...(sys.sim?.scenarios ?? {}) };
  const mine = { ...(all[node] ?? {}) };
  if (sc) mine[q] = sc;
  else delete mine[q];
  if (Object.keys(mine).length) all[node] = mine;
  else delete all[node];
  const sim: SimSetup = { ...(sys.sim ?? {}), scenarios: all };
  if (!Object.keys(all).length) sim.scenarios = undefined;
  return { ...sys, sim };
}

const SCENARIO_KINDS = ["line", "day", "steps", "noise"] as const;
type ScenarioKind = (typeof SCENARIO_KINDS)[number];

/** How a sensor reading changes on its own while emulating: by hand, or one of the shapes. */
function ScenarioEdit({
  q,
  value,
  disabled,
  running,
  onChange,
}: {
  q: Quantity;
  value: Scenario | undefined;
  disabled: boolean;
  running: boolean;
  onChange: (sc: Scenario | null) => void;
}) {
  const { t } = useT();
  // Changed while the emulation runs: it takes the scenario at its start.
  const [touched, setTouched] = useState(false);
  const set = (sc: Scenario | null) => {
    if (running) setTouched(true);
    onChange(sc);
  };
  const kind = value && value.kind !== "points" ? value.kind : "";
  const from = value && "from" in value ? value.from : q.min;
  const to = value && "to" in value ? value.to : q.max;
  const ms = value && "ms" in value ? (value.ms ?? 86_400_000) : 3_600_000;
  const make = (k: ScenarioKind, f: number, tt: number, m: number): Scenario =>
    k === "noise"
      ? { kind: k, from: f, to: tt, ms: m }
      : { kind: k, from: f, to: tt, ms: k === "day" ? Math.max(m, 60_000) : m };
  const first = (k: ScenarioKind): Scenario =>
    k === "noise"
      ? make(k, (q.min + q.max) / 2, (q.max - q.min) / 20, 60_000)
      : k === "day"
        ? make(k, q.min + (q.max - q.min) * 0.3, q.min + (q.max - q.min) * 0.7, 86_400_000)
        : make(k, from, to, k === "steps" ? 600_000 : 3_600_000);
  return (
    <div className="sys-scenario">
      <select
        disabled={disabled}
        value={kind}
        onChange={(e) => set(e.target.value ? first(e.target.value as ScenarioKind) : null)}
      >
        <option value="">{t("system.scenario.manual")}</option>
        {SCENARIO_KINDS.map((k) => (
          <option key={k} value={k}>
            {t(`system.scenario.${k}`)}
          </option>
        ))}
      </select>
      {kind && (
        <div className="row wrap">
          <label>
            {t(kind === "noise" ? "system.scenario.around" : "system.scenario.from")}
            <input
              type="number"
              disabled={disabled}
              value={from}
              onChange={(e) => set(make(kind, Number(e.target.value), to, ms))}
            />
          </label>
          <label>
            {t(kind === "noise" ? "system.scenario.spread" : "system.scenario.to")}
            <input
              type="number"
              disabled={disabled}
              value={to}
              onChange={(e) => set(make(kind, from, Number(e.target.value), ms))}
            />
          </label>
          <label>
            {t(
              kind === "line"
                ? "system.scenario.over"
                : kind === "day"
                  ? "system.scenario.period"
                  : "system.scenario.every",
            )}
            <input
              type="number"
              min={1}
              disabled={disabled}
              value={+(ms / 60_000).toFixed(2)}
              onChange={(e) =>
                set(make(kind, from, to, Math.max(1, Number(e.target.value)) * 60_000))
              }
            />
          </label>
        </div>
      )}
      {kind && running && touched && <p className="muted small">{t("system.scenario.restart")}</p>}
    </div>
  );
}
