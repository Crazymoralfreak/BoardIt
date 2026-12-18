import { useState } from "react";
import { useT } from "../i18n";
import type {
  Action,
  Binding,
  Edge,
  LinkKind,
  PartDef,
  Rule,
  Snapshot,
  System,
  Trigger,
} from "./api";
import { LINK_KINDS } from "./api";
import { nextId, removeNode, turnNode } from "./geometry";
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
  canScan: boolean;
  scan: I2cHit[] | null;
  scanning: boolean;
  onChange: (next: System) => void;
  onSelect: (s: Selection) => void;
  onSimInput: (node: string, input: string, value: number) => void;
  onScan: (node: string) => void;
  onAddFound: (board: string, part: string, addr: number) => void;
  onOpenBoard: (node: string) => void;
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
      <div className="sys-inspector muted small">
        <p>{t("system.inspector.empty")}</p>
        <p>{t("system.inspector.howWire")}</p>
        <p>{t("system.inspector.howLink")}</p>
      </div>
    );
  }

  if (sel.type === "wire") {
    const w = p.sys.wires.find((x) => x.id === sel.id);
    if (!w) return null;
    return (
      <div className="sys-inspector">
        <h3>{t("system.inspector.wire")}</h3>
        <p>
          {label(w.a.node)}.{w.a.pin} ⟷ {label(w.b.node)}.{w.b.pin}
        </p>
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
      <div className="sys-inspector">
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
  const bindable = def?.category === "board" || def?.category === "mcu";
  const bindValue =
    n.binding?.kind === "profile"
      ? `p:${n.binding.id}`
      : n.binding?.kind === "espPort"
        ? `e:${n.binding.port}`
        : "";

  return (
    <div className="sys-inspector">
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
            </label>
          );
        })}
      {def?.sim === "pir" && st && (
        <button onClick={() => p.onSimInput(n.id, "motion", Number(st.motion) > 0.5 ? 0 : 1)}>
          {Number(st.motion) > 0.5 ? t("system.sim.still") : t("system.sim.motion")}
        </button>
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
              const b: Binding | undefined = v.startsWith("p:")
                ? { kind: "profile", id: v.slice(2) }
                : v.startsWith("e:")
                  ? { kind: "espPort", port: v.slice(2) }
                  : undefined;
              setNode({ binding: b });
            }}
          >
            <option value="">{t("system.inspector.notBound")}</option>
            {!isEsp &&
              p.profiles.map((pr) => (
                <option key={pr.id} value={`p:${pr.id}`}>
                  {pr.name}
                </option>
              ))}
            {isEsp &&
              [
                ...new Set([
                  ...p.espPorts,
                  ...(n.binding?.kind === "espPort" ? [n.binding.port] : []),
                ]),
              ].map((port) => (
                <option key={port} value={`e:${port}`}>
                  {port}
                </option>
              ))}
          </select>
          <p className="muted small">
            {t(isEsp ? "system.inspector.bindEsp" : "system.inspector.bindBoard")}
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
              : t("system.rule.w.message");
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
      }
      return "";
    })
    .join("; ");
  return `${when} → ${then}`;
}

function Rules(p: Props & { node: string }) {
  const { t, td } = useT();
  const [editing, setEditing] = useState<Rule | null>(null);
  const rules = p.sys.rules.filter((r) => r.node === p.node);
  const label = (id: string) => p.sys.nodes.find((n) => n.id === id)?.label ?? id;
  return (
    <>
      <h4>{t("system.rule.title")}</h4>
      <p className="muted small">{t("system.rule.hint")}</p>
      <ul className="sys-rules">
        {rules.map((r) => (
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
        ))}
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
      {editing && (
        <RuleEditor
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
      )}
    </>
  );
}

const TRIGGERS: Trigger["kind"][] = ["start", "pin", "every", "mqtt", "sensor", "message"];
const ACTIONS: Action["kind"][] = ["set", "toggle", "publish", "send", "value", "log"];
const EDGES: Edge[] = ["falling", "rising", "change"];

function blankTrigger(kind: Trigger["kind"], pin: string, sensor: string, q: string): Trigger {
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
    default:
      return { kind: "start" };
  }
}

function blankAction(kind: Action["kind"], pin: string, other: string): Action {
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
      <div className="field">
        {t("system.rule.when")}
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
                ),
              )
            }
          >
            {TRIGGERS.map((k) => (
              <option key={k} value={k}>
                {td(`system.rule.trigger.${k}`)}
              </option>
            ))}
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
        </div>
      </div>
      <div className="field">
        {t("system.rule.then")}
        {r.then.map((a, i) => (
          <div key={i} className="row wrap sys-action">
            <select
              value={a.kind}
              onChange={(e) =>
                setAction(
                  i,
                  blankAction(e.target.value as Action["kind"], firstPin, others[0]?.id ?? ""),
                )
              }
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
            {after(a, i)}
            <button
              className="link"
              onClick={() => setR({ ...r, then: r.then.filter((_, j) => j !== i) })}
            >
              ✕
            </button>
          </div>
        ))}
        <button
          onClick={() =>
            setR({ ...r, then: [...r.then, blankAction("set", firstPin, others[0]?.id ?? "")] })
          }
        >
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
