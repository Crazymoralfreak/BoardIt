import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { gpioApi, type BoardGpio, type GpioReply, type GpioRequest, type Part } from "./api";

type Call = (req: GpioRequest) => Promise<GpioReply | null>;

/** "When pin X goes high/low, do something", run by BoardIt while this view is open. */
export interface Rule {
  id: string;
  pin: number;
  edge: "rising" | "falling" | "both";
  action: "notify" | "command" | "toggle";
  /** Message, command, or the output pin (as text) to toggle. */
  arg: string;
  enabled: boolean;
}

const doc = (profileId: string) =>
  "scenarios-" +
  profileId
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, "-")
    .slice(0, 50);

/** The output a "toggle" rule drives; the list shows GPIO17 until another pin is picked. */
export const togglePin = (r: Rule) => Number(r.arg) || 17;

/** Matches level changes against the rules. Pure, so it can be tested. */
export function firedRules(
  rules: Rule[],
  before: Record<number, number>,
  changes: Record<string, number>,
) {
  const out: { rule: Rule; level: number }[] = [];
  for (const [k, level] of Object.entries(changes)) {
    const pin = Number(k);
    if (before[pin] === level) continue;
    for (const r of rules) {
      if (!r.enabled || r.pin !== pin) continue;
      if (r.edge === "both" || (r.edge === "rising") === (level === 1))
        out.push({ rule: r, level });
    }
  }
  return out;
}

export function ScenariosTab({
  session,
  board,
  unlocked,
  call,
  levels,
}: {
  session: Session;
  board: BoardGpio | null;
  unlocked: boolean;
  call: Call;
  /** Subscribe to level changes; returns an unsubscribe function. */
  levels: (fn: (changes: Record<string, number>) => void) => () => void;
}) {
  const { t } = useT();
  const [rules, setRules] = useState<Rule[]>([]);
  const [log, setLog] = useState<string[]>([]);
  const [blinkPin, setBlinkPin] = useState(17);
  const [blinking, setBlinking] = useState(false);
  const [servoPin, setServoPin] = useState(18);
  const [servoUs, setServoUs] = useState(1500);
  const [servoOn, setServoOn] = useState(false);
  const last = useRef<Record<number, number>>({});
  const name = doc(session.info.profileId);

  useEffect(() => {
    api.docGet<Rule[]>(name).then(
      (r) => setRules(Array.isArray(r) ? r : []),
      () => {},
    );
  }, [name]);

  useEffect(() => {
    if (board) for (const p of board.pins) if (p.level != null) last.current[p.pin] ??= p.level;
  }, [board]);

  const note = (s: string) =>
    setLog((l) => [...l.slice(-100), `${new Date().toLocaleTimeString()}  ${s}`]);

  useEffect(
    () =>
      levels((changes) => {
        const fired = firedRules(rules, last.current, changes);
        for (const [k, v] of Object.entries(changes)) last.current[Number(k)] = v;
        for (const { rule, level } of fired) {
          const what = `GPIO${rule.pin} → ${level}`;
          if (rule.action === "notify") {
            void gpioApi.notify(session.info.title, rule.arg || what);
            note(`🔔 ${what}: ${rule.arg}`);
          } else if (rule.action === "command") {
            note(`$ ${rule.arg}`);
            gpioApi.exec(session.info.id, rule.arg).then(
              (r) => note(`→ ${r.code ?? "?"} ${(r.stdout + r.stderr).trim().slice(0, 300)}`),
              (e) => note(`⚠ ${String(e)}`),
            );
          } else {
            const pin = togglePin(rule);
            const cur = board?.pins.find((p) => p.pin === pin);
            if (!unlocked || cur?.mode !== "out") {
              note(t("scen.toggleSkipped", { pin }));
            } else {
              void call({ op: "write", pin, value: cur.level ? 0 : 1 });
              note(t("scen.toggled", { pin }));
            }
          }
        }
      }),
    [levels, rules, board, unlocked, call, session.info.id, session.info.title, t],
  );

  const save = (next: Rule[]) => {
    setRules(next);
    void api.docSet(name, next);
  };
  const upd = (i: number, patch: Partial<Rule>) =>
    save(rules.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  const pins = board?.pins.filter((p) => !p.locked).map((p) => p.pin) ?? [];

  const blink = async () => {
    setBlinking(true);
    const r = await call({ op: "output", pin: blinkPin, value: 0, timeout: 30 });
    if (r?.ok) {
      for (let i = 0; i < 10; i++) {
        await call({ op: "write", pin: blinkPin, value: i % 2 === 0 ? 1 : 0 });
        await new Promise((res) => setTimeout(res, 250));
      }
      await call({ op: "release", pin: blinkPin });
    }
    setBlinking(false);
  };

  // A hobby servo wants 50 Hz with a 1–2 ms pulse: duty = µs / 20000.
  const servo = async (us: number, on = servoOn) => {
    setServoUs(us);
    if (!on) return;
    await call({ op: "pwm", pin: servoPin, freq: 50, duty: (us / 20000) * 100 });
  };
  const servoStart = async () => {
    const r = await call({ op: "output", pin: servoPin, value: 0, timeout: 300 });
    if (!r?.ok) return;
    setServoOn(true);
    await servo(servoUs, true);
  };
  const servoStop = async () => {
    await call({ op: "release", pin: servoPin });
    setServoOn(false);
  };

  const pinSelect = (value: number, onChange: (n: number) => void, disabled = false) => (
    <select value={value} disabled={disabled} onChange={(e) => onChange(Number(e.target.value))}>
      {pins.map((n) => (
        <option key={n} value={n}>
          GPIO{n}
        </option>
      ))}
    </select>
  );

  return (
    <div className="gpio-scen">
      <section className="sys-card">
        <h3>{t("scen.rules")}</h3>
        <p className="muted">{t("scen.rulesHint")}</p>
        {rules.map((r, i) => (
          <div key={r.id} className="row scen-rule">
            <input
              type="checkbox"
              checked={r.enabled}
              aria-label={t("scen.enabled")}
              onChange={(e) => upd(i, { enabled: e.target.checked })}
            />
            {t("scen.when")}
            {pinSelect(r.pin, (pin) => upd(i, { pin }))}
            <select
              value={r.edge}
              onChange={(e) => upd(i, { edge: e.target.value as Rule["edge"] })}
            >
              <option value="rising">{t("scen.rising")}</option>
              <option value="falling">{t("scen.falling")}</option>
              <option value="both">{t("scen.both")}</option>
            </select>
            <select
              value={r.action}
              onChange={(e) => {
                const action = e.target.value as Rule["action"];
                // A message is not a pin number, and a pin number is not a message.
                const arg =
                  action === "toggle" ? String(togglePin(r)) : r.action === "toggle" ? "" : r.arg;
                upd(i, { action, arg });
              }}
            >
              <option value="notify">{t("scen.notify")}</option>
              <option value="command">{t("scen.command")}</option>
              <option value="toggle">{t("scen.toggle")}</option>
            </select>
            {r.action === "toggle" ? (
              pinSelect(togglePin(r), (pin) => upd(i, { arg: String(pin) }))
            ) : (
              <input
                value={r.arg}
                placeholder={r.action === "notify" ? t("scen.message") : "echo hi >> /tmp/log"}
                onChange={(e) => upd(i, { arg: e.target.value })}
              />
            )}
            <button
              className="ghost"
              aria-label={t("common.delete")}
              onClick={() => save(rules.filter((_, j) => j !== i))}
            >
              ✕
            </button>
          </div>
        ))}
        <button
          onClick={() =>
            save([
              ...rules,
              {
                id: crypto.randomUUID(),
                pin: pins[0] ?? 17,
                edge: "falling",
                action: "notify",
                arg: "",
                enabled: true,
              },
            ])
          }
        >
          + {t("scen.add")}
        </button>
      </section>

      <section className="sys-card">
        <h3>{t("scen.blink")}</h3>
        <p className="muted">{t("scen.blinkHint")}</p>
        <div className="row">
          {pinSelect(blinkPin, setBlinkPin, blinking)}
          <button disabled={!unlocked || blinking} onClick={() => void blink()}>
            {blinking ? t("scen.blinking") : t("scen.blinkStart")}
          </button>
          {!unlocked && <span className="muted">{t("scen.needUnlock")}</span>}
        </div>
      </section>

      <section className="sys-card">
        <h3>{t("scen.servo")}</h3>
        <p className="muted">{t("scen.servoHint")}</p>
        <div className="row">
          {pinSelect(servoPin, setServoPin, servoOn)}
          {servoOn ? (
            <button onClick={() => void servoStop()}>{t("scen.servoStop")}</button>
          ) : (
            <button disabled={!unlocked} onClick={() => void servoStart()}>
              {t("scen.servoStart")}
            </button>
          )}
        </div>
        <div className="row">
          <input
            type="range"
            min={500}
            max={2500}
            step={10}
            value={servoUs}
            aria-label={t("scen.pulse")}
            onChange={(e) => void servo(Number(e.target.value))}
          />
          <span>
            {t("scen.pulseValue", { us: servoUs, deg: Math.round(((servoUs - 500) / 2000) * 180) })}
          </span>
        </div>
        <div className="row">
          {[1000, 1500, 2000].map((us) => (
            <button key={us} onClick={() => void servo(us)}>
              {us} µs
            </button>
          ))}
        </div>
      </section>
      {log.length > 0 && <pre className="board-log">{log.join("\n")}</pre>}
    </div>
  );
}

/** Buttons you can press and LEDs that light, for the board without hardware. */
/** Servo angle for a 50 Hz duty (0..1): 1 ms (5 %) is 0°, 2 ms (10 %) is 180°. */
export const servoAngle = (duty: number) =>
  Math.round(Math.min(180, Math.max(0, ((duty * 100 - 5) / 5) * 180)));

export function VirtualParts({
  parts,
  onPress,
}: {
  parts: Part[];
  /** Runs once a press has reached the board; the release waits for it. */
  onPress?: (part: Part) => void | Promise<void>;
}) {
  const { t } = useT();
  const [out, setOut] = useState<Record<string, number>>({});
  // A quick click must not release before the press lands: releases wait for it.
  const pressing = useRef<Promise<void>>(Promise.resolve());
  useEffect(() => {
    void gpioApi.virtualParts(parts);
  }, [parts]);
  useEffect(() => {
    const timer = setInterval(() => gpioApi.virtualOutputs().then(setOut, () => {}), 150);
    return () => clearInterval(timer);
  }, []);
  const press = (p: Part, down: boolean) => {
    pressing.current = pressing.current.then(async () => {
      try {
        setOut(await gpioApi.virtualPress(p.id, down));
        if (down) await onPress?.(p);
      } catch {
        /* the board went away */
      }
    });
  };
  if (parts.length === 0) return <div className="notice">{t("virtual.noParts")}</div>;
  return (
    <div className="virtual-parts">
      {parts.map((p) =>
        p.kind === "button" || p.kind === "pir" ? (
          <button
            key={p.id}
            className="virtual-button"
            onPointerDown={() => press(p, true)}
            onPointerUp={() => press(p, false)}
            onPointerLeave={(e) => e.buttons && press(p, false)}
          >
            ⏺ {p.name || t(`gpio.part.${p.kind}`)} · GPIO{p.pin}
          </button>
        ) : (
          <span key={p.id} className="virtual-out">
            {p.kind === "servo" ? (
              <span className="virtual-servo" aria-hidden>
                ⟲
              </span>
            ) : (
              <span
                className="virtual-led"
                style={{ opacity: 0.15 + 0.85 * (out[p.id] ?? 0) }}
                aria-hidden
              />
            )}
            {p.name || t(`gpio.part.${p.kind}`)} · GPIO{p.pin} ·{" "}
            {p.kind === "servo"
              ? (out[p.id] ?? 0) > 0
                ? t("virtual.servoAt", { deg: servoAngle(out[p.id] ?? 0) })
                : t("virtual.noSignal")
              : (out[p.id] ?? 0) > 0
                ? t("virtual.on", { pct: Math.round((out[p.id] ?? 0) * 100) })
                : t("virtual.off")}
          </span>
        ),
      )}
    </div>
  );
}
