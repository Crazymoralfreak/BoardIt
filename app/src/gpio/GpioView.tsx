import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { api, errorOf } from "../api";
import type { Session } from "../session";
import { ScenariosTab, VirtualParts } from "./Scenarios";
import { PinMapEditor } from "./PinMap";
import { isPi5Family } from "../boardProfile";
import { useT, type TKey } from "../i18n";
import {
  gpioApi,
  PART_KINDS,
  wiringDoc,
  type Advice,
  type BoardGpio,
  type Capture,
  type GpioRequest,
  type HeaderPin,
  type Part,
  type PartKind,
  type PinState,
  type Pull,
} from "./api";

type Tab = "pins" | "analyzer" | "buses" | "wiring" | "scen" | "map";
const TABS: Tab[] = ["pins", "analyzer", "buses", "wiring", "scen"];
type Call = (r: GpioRequest) => Promise<{ ok: boolean; [k: string]: unknown } | null>;
type TFn = (key: TKey, params?: Record<string, string | number>) => string;

function lockedText(code: string, t: TFn) {
  if (code === "eeprom") return t("gpio.lockedEeprom");
  if (code.startsWith("used:")) return t("gpio.lockedUsed", { who: code.slice(5) });
  if (code.startsWith("func:")) return t("gpio.lockedFunc", { name: code.slice(5) });
  return code;
}

/** GPIO of a connected board: live header, control, logic capture, buses, wiring. */
export function GpioView({ session, active }: { session: Session; active: boolean }) {
  const { t, td } = useT();
  const id = session.info.id;
  const [tab, setTab] = useState<Tab>("pins");
  const [header, setHeader] = useState<HeaderPin[]>([]);
  const [board, setBoard] = useState<BoardGpio | null>(null);
  const [unlocked, setUnlocked] = useState(false);
  const [error, setError] = useState<{ kind: string; message: string } | null>(null);
  const [reload, setReload] = useState(0);
  const layout = session.board?.capabilities.gpio ?? null;
  const mapped = layout === "piCompatible";
  const [notice, setNotice] = useState<string | null>(null);
  const [gone, setGone] = useState(false);
  const [askUnlock, setAskUnlock] = useState(false);
  const [uart, setUart] = useState("");
  const [parts, setParts] = useState<Part[]>([]);
  const levelListeners = useRef(new Set<(v: Record<string, number>) => void>());
  const levels = useCallback((fn: (v: Record<string, number>) => void) => {
    levelListeners.current.add(fn);
    return () => void levelListeners.current.delete(fn);
  }, []);

  const explain = useCallback(
    (code: string | undefined) => {
      if (!code) return t("gpio.err.failed");
      if (code.startsWith("locked:"))
        return t("gpio.err.locked", { why: lockedText(code.slice(7), t) });
      return td(`gpio.err.${code}`, undefined, code);
    },
    [t, td],
  );

  const refresh = useCallback(async () => {
    const r = await gpioApi.call<{ state: BoardGpio }>(id, { op: "state" });
    if (r.ok) setBoard(r.state);
  }, [id]);

  useEffect(() => {
    gpioApi.header(layout).then(setHeader, () => {});
    api.docGet<Part[]>(wiringDoc(session.info.profileId)).then(
      (p) => setParts(Array.isArray(p) ? p : []),
      () => {},
    );
  }, [session.info.profileId, layout]);

  // The helper holds every free line while it runs: stop it, and so give the lines
  // back with their original pulls, as soon as no GPIO view of this board is open.
  useEffect(() => () => void gpioApi.close(id).catch(() => {}), [id]);

  useEffect(() => {
    if (!active || session.state !== "open") return;
    let stop = false;
    gpioApi
      .open(id, (e) => {
        if (stop) return;
        if (e.t === "levels") {
          for (const fn of levelListeners.current) fn(e.v);
          setBoard((b) =>
            b
              ? {
                  ...b,
                  pins: b.pins.map((p) =>
                    e.v[String(p.pin)] !== undefined ? { ...p, level: e.v[String(p.pin)] } : p,
                  ),
                }
              : b,
          );
        } else if (e.t === "expired") {
          setNotice(t("gpio.expired", { pin: e.pin }));
          void refresh().catch(() => {});
        } else if (e.t === "watchdog") {
          setNotice(t("gpio.watchdog"));
          void refresh().catch(() => {});
        } else if (e.t === "uart") {
          const bytes = Uint8Array.from(atob(e.data), (c) => c.charCodeAt(0));
          const text = new TextDecoder().decode(bytes);
          setUart((u) => (u + text).slice(-20000));
        } else if (e.t === "gone") {
          setGone(true);
        }
      })
      .then(
        (r) => {
          if (stop) return;
          setBoard(r.state);
          setUnlocked(r.unlocked);
          setGone(false);
          setError(null);
        },
        (e) => {
          if (!stop) setError(errorOf(e));
        },
      );
    const timer = setInterval(() => void refresh().catch(() => {}), 4000);
    return () => {
      stop = true;
      clearInterval(timer);
    };
  }, [id, active, session.state, refresh, t, reload]);

  const call: Call = useCallback(
    async (req) => {
      setNotice(null);
      try {
        const r = await gpioApi.call(id, req);
        if (!r.ok) setNotice(explain(r.error));
        await refresh();
        return r;
      } catch (e) {
        setNotice(errorOf(e).message);
        return null;
      }
    },
    [id, explain, refresh],
  );

  const setLock = async (on: boolean) => {
    try {
      await gpioApi.unlock(id, on);
      setUnlocked(on);
      await refresh();
    } catch (e) {
      setNotice(errorOf(e).message);
    }
    setAskUnlock(false);
  };

  const saveParts = (next: Part[]) => {
    setParts(next);
    void api.docSet(wiringDoc(session.info.profileId), next);
  };

  const mapSaved = () => {
    setError(null);
    setTab("pins");
    setReload((n) => n + 1);
  };

  if (error?.kind === "gpio_map_needed")
    return (
      <div className="gpio">
        <PinMapEditor session={session} header={header} onSaved={mapSaved} />
      </div>
    );
  if (error)
    return (
      <div className="gpio">
        <div className="notice error">{error.message}</div>
      </div>
    );

  return (
    <div className="gpio">
      <div className="gpio-bar">
        <div className="seg">
          {(mapped ? [...TABS, "map" as Tab] : TABS).map((x) => (
            <button key={x} className={tab === x ? "on" : ""} onClick={() => setTab(x)}>
              {t(`gpio.tab.${x}` as TKey)}
            </button>
          ))}
        </div>
        <span className="muted small">{board ? board.chip : t("gpio.starting")}</span>
        <div className="spacer" />
        {unlocked ? (
          <>
            <button onClick={() => void call({ op: "release_all" })}>{t("gpio.releaseAll")}</button>
            <button className="primary" onClick={() => void setLock(false)}>
              🔓 {t("gpio.lock")}
            </button>
          </>
        ) : (
          <button onClick={() => setAskUnlock(true)}>🔒 {t("gpio.unlock")}</button>
        )}
      </div>
      {gone && <div className="notice warn">{t("gpio.gone")}</div>}
      {board && !board.lgpio && <div className="notice warn">{t("gpio.err.no_lgpio")}</div>}
      {notice && <div className="notice warn">{notice}</div>}
      {askUnlock && (
        <UnlockDialog onOk={() => void setLock(true)} onCancel={() => setAskUnlock(false)} />
      )}
      {session.isVirtual && (
        <div className="notice">
          {t("virtual.banner")}
          <VirtualParts parts={parts} />
        </div>
      )}
      <div className="gpio-body">
        {tab === "pins" && (
          <PinsTab header={header} board={board} unlocked={unlocked} parts={parts} call={call} />
        )}
        {tab === "analyzer" && <AnalyzerTab id={id} board={board} />}
        {tab === "map" && <PinMapEditor session={session} header={header} onSaved={mapSaved} />}
        {tab === "buses" && (
          <BusesTab
            id={id}
            call={call}
            uart={uart}
            clearUart={() => setUart("")}
            pi5={!session.board || isPi5Family(session.board)}
          />
        )}
        {tab === "wiring" && <WiringTab parts={parts} onChange={saveParts} board={board} />}
        {tab === "scen" && (
          <ScenariosTab
            session={session}
            board={board}
            unlocked={unlocked}
            call={call}
            levels={levels}
          />
        )}
      </div>
    </div>
  );
}

function UnlockDialog({ onOk, onCancel }: { onOk: () => void; onCancel: () => void }) {
  const { t } = useT();
  const [sure, setSure] = useState(false);
  return (
    <div className="modal-backdrop" onClick={onCancel}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>{t("gpio.unlockTitle")}</h2>
        <ul className="gpio-rules">
          <li>{t("gpio.rule.volts")}</li>
          <li>{t("gpio.rule.current")}</li>
          <li>{t("gpio.rule.loads")}</li>
          <li>{t("gpio.rule.probe")}</li>
          <li>{t("gpio.rule.timeout")}</li>
        </ul>
        <label className="check">
          <input type="checkbox" checked={sure} onChange={(e) => setSure(e.target.checked)} />
          {t("gpio.unlockSure")}
        </label>
        <div className="row end">
          <button onClick={onCancel}>{t("gpio.cancel")}</button>
          <button className="primary" disabled={!sure} onClick={onOk}>
            {t("gpio.unlock")}
          </button>
        </div>
      </div>
    </div>
  );
}

// ---------- pins ----------

function pinLabel(h: HeaderPin): string {
  switch (h.kind) {
    case "power3v3":
      return "3V3";
    case "power5v":
      return "5V";
    case "ground":
      return "GND";
    default:
      return `GPIO${h.bcm}`;
  }
}

function PinsTab({
  header,
  board,
  unlocked,
  parts,
  call,
}: {
  header: HeaderPin[];
  board: BoardGpio | null;
  unlocked: boolean;
  parts: Part[];
  call: Call;
}) {
  const { t } = useT();
  const [sel, setSel] = useState<number | null>(17);
  const byBcm = useMemo(() => new Map((board?.pins ?? []).map((p) => [p.pin, p])), [board]);
  const rows = useMemo(() => {
    const r: [HeaderPin, HeaderPin][] = [];
    for (let i = 0; i + 1 < header.length; i += 2) r.push([header[i], header[i + 1]]);
    return r;
  }, [header]);

  const cell = (h: HeaderPin, side: "l" | "r") => {
    const st = h.kind === "gpio" ? byBcm.get(h.bcm) : undefined;
    const part = h.kind === "gpio" ? parts.find((p) => p.pin === h.bcm) : undefined;
    const cls = [
      "gpio-pin",
      side,
      h.kind,
      st?.locked ? "locked" : "",
      st?.mode ?? "",
      h.kind === "gpio" && sel === h.bcm ? "sel" : "",
    ].join(" ");
    const extra = part
      ? part.name || t(`gpio.part.${part.kind}` as TKey)
      : st?.mode
        ? st.mode.toUpperCase()
        : "";
    return (
      <button
        className={cls}
        disabled={h.kind !== "gpio"}
        onClick={() => h.kind === "gpio" && setSel(h.bcm)}
        title={h.functions.join(", ")}
      >
        <span className="gpio-num">{h.physical}</span>
        <span className={`gpio-dot lvl${st?.level ?? "x"}`} />
        <span className="gpio-name">{pinLabel(h)}</span>
        <span className="gpio-extra">
          {extra}
          {st?.locked ? " 🔒" : ""}
        </span>
      </button>
    );
  };

  const st = sel !== null ? byBcm.get(sel) : undefined;
  const hp = sel !== null ? header.find((h) => h.kind === "gpio" && h.bcm === sel) : undefined;
  return (
    <div className="gpio-pins">
      <div className="gpio-header">
        {rows.map(([a, b]) => (
          <div className="gpio-row" key={a.physical}>
            {cell(a, "l")}
            {cell(b, "r")}
          </div>
        ))}
      </div>
      <div className="gpio-side">
        {st && hp ? (
          <PinPanel key={st.pin} st={st} hp={hp} unlocked={unlocked} call={call} />
        ) : (
          <p className="muted">{t("gpio.pickPin")}</p>
        )}
        <div className="gpio-legend muted small">
          <span>
            <span className="gpio-dot lvl1" /> HIGH
          </span>
          <span>
            <span className="gpio-dot lvl0" /> LOW
          </span>
          <span>🔒 {t("gpio.legendLocked")}</span>
        </div>
      </div>
    </div>
  );
}

function PinPanel({
  st,
  hp,
  unlocked,
  call,
}: {
  st: PinState;
  hp: HeaderPin;
  unlocked: boolean;
  call: Call;
}) {
  const { t } = useT();
  const [timeout, setTimeoutS] = useState(300);
  const [freq, setFreq] = useState(st.freq ?? 1000);
  const [duty, setDuty] = useState(st.duty ?? 50);
  const pin = st.pin;
  const isOut = st.mode === "out" || st.mode === "pwm";
  const pulls: Record<string, string> = {
    pu: t("gpio.pull.up"),
    pd: t("gpio.pull.down"),
    pn: t("gpio.pull.none"),
  };
  const canDrive = unlocked && !st.locked;
  const pwm = () => {
    if (canDrive) void call({ op: "pwm", pin, freq, duty });
  };
  return (
    <div className="gpio-panel">
      <h3>
        GPIO{pin} <span className="muted small">· {t("gpio.physical", { n: hp.physical })}</span>
      </h3>
      <dl className="kv">
        <dt>{t("gpio.level")}</dt>
        <dd>
          <span className={`gpio-dot lvl${st.level ?? "x"}`} />{" "}
          {st.level === null ? "—" : st.level ? "HIGH" : "LOW"}
        </dd>
        <dt>{t("gpio.modeLabel")}</dt>
        <dd>{st.mode ? t(`gpio.mode.${st.mode}` as TKey) : t("gpio.mode.watch")}</dd>
        <dt>{t("gpio.pullLabel")}</dt>
        <dd>{pulls[st.pull] ?? st.pull}</dd>
        <dt>{t("gpio.func")}</dt>
        <dd>{st.desc || st.func}</dd>
        {hp.functions.length > 0 && (
          <>
            <dt>{t("gpio.alt")}</dt>
            <dd>{hp.functions.join(", ")}</dd>
          </>
        )}
        {st.deadline !== null && (
          <>
            <dt>{t("gpio.autoOff")}</dt>
            <dd>
              {t("gpio.inSeconds", { n: Math.max(0, Math.round(st.deadline)) })}{" "}
              <button className="link" onClick={() => void call({ op: "extend", pin, timeout })}>
                {t("gpio.extend")}
              </button>
            </dd>
          </>
        )}
      </dl>
      {st.locked && <div className="notice warn">{lockedText(st.locked, t)}</div>}
      {!st.locked && (
        <>
          <div className="gpio-group">
            <span className="muted small">{t("gpio.asInput")}</span>
            <div className="seg">
              {(["up", "down", "none"] as Pull[]).map((p) => (
                <button key={p} onClick={() => void call({ op: "input", pin, pull: p })}>
                  {t(`gpio.pull.${p}` as TKey)}
                </button>
              ))}
            </div>
          </div>
          <div className={`gpio-group ${canDrive ? "" : "disabled"}`}>
            <span className="muted small">
              {t("gpio.asOutput")} {!unlocked && `· ${t("gpio.needUnlock")}`}
            </span>
            {!isOut ? (
              <div className="row">
                <button
                  disabled={!canDrive}
                  onClick={() => void call({ op: "output", pin, value: 0, timeout })}
                >
                  {t("gpio.outLow")}
                </button>
                <button
                  disabled={!canDrive}
                  onClick={() => void call({ op: "output", pin, value: 1, timeout })}
                >
                  {t("gpio.outHigh")}
                </button>
                <label className="small">
                  {t("gpio.timeout")}{" "}
                  <select value={timeout} onChange={(e) => setTimeoutS(Number(e.target.value))}>
                    {[30, 300, 900, 3600].map((s) => (
                      <option key={s} value={s}>
                        {s < 60 ? `${s} s` : `${s / 60} min`}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            ) : (
              <>
                <div className="row">
                  <button
                    className={st.level === 0 && st.mode === "out" ? "primary" : ""}
                    disabled={!canDrive}
                    onClick={() => void call({ op: "write", pin, value: 0 })}
                  >
                    LOW
                  </button>
                  <button
                    className={st.level === 1 && st.mode === "out" ? "primary" : ""}
                    disabled={!canDrive}
                    onClick={() => void call({ op: "write", pin, value: 1 })}
                  >
                    HIGH
                  </button>
                  <button onClick={() => void call({ op: "release", pin })}>
                    {t("gpio.release")}
                  </button>
                </div>
                <div className="gpio-pwm">
                  <label className="small">
                    {t("gpio.pwmFreq")}
                    <input
                      type="number"
                      min={1}
                      max={10000}
                      value={freq}
                      onChange={(e) => setFreq(Number(e.target.value))}
                    />
                  </label>
                  <label className="small grow">
                    {t("gpio.pwmDuty", { n: duty })}
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={duty}
                      onChange={(e) => setDuty(Number(e.target.value))}
                      onPointerUp={pwm}
                      onKeyUp={pwm}
                    />
                  </label>
                  <button disabled={!canDrive} onClick={pwm}>
                    {t("gpio.pwmStart")}
                  </button>
                </div>
                {st.mode === "pwm" && (
                  <p className="muted small">
                    {t("gpio.pwmNow", { f: st.freq ?? 0, d: st.duty ?? 0 })}
                  </p>
                )}
              </>
            )}
          </div>
          <ProbeButton pin={pin} call={call} />
        </>
      )}
    </div>
  );
}

function ProbeButton({ pin, call }: { pin: number; call: Call }) {
  const { t } = useT();
  const [res, setRes] = useState<string | null>(null);
  return (
    <div className="small">
      <button
        className="link"
        onClick={() =>
          void call({ op: "probe", pin }).then((r) => {
            if (r?.ok) setRes(r.external ? t("gpio.probeDriven") : t("gpio.probeFree"));
          })
        }
      >
        {t("gpio.probe")}
      </button>{" "}
      {res && <span className="muted">{res}</span>}
    </div>
  );
}

// ---------- logic analyzer ----------

function measure(edges: [number, number][]): { f: number; d: number } | null {
  const rises = edges.filter((e) => e[1] === 1).map((e) => e[0]);
  if (rises.length < 3) return null;
  const period = (rises[rises.length - 1] - rises[0]) / (rises.length - 1);
  if (period <= 0) return null;
  let high = 0;
  let n = 0;
  for (let i = 0; i + 1 < edges.length; i++)
    if (edges[i][1] === 1 && edges[i + 1][1] === 0) {
      high += edges[i + 1][0] - edges[i][0];
      n++;
    }
  return { f: 1e9 / period, d: n ? (high / n / period) * 100 : 0 };
}

function fmtTime(s: number): string {
  if (s >= 1) return `${s.toFixed(3)} s`;
  if (s >= 1e-3) return `${(s * 1e3).toFixed(3)} ms`;
  return `${(s * 1e6).toFixed(1)} µs`;
}

function AnalyzerTab({ id, board }: { id: number; board: BoardGpio | null }) {
  const { t } = useT();
  const free = (board?.pins ?? []).filter((p) => !p.locked && p.mode !== "out" && p.mode !== "pwm");
  const [wanted, setPins] = useState<number[]>([17, 27, 22]);
  // Own outputs are not recorded (the helper does not watch them): only free inputs go.
  const pins = wanted.filter((p) => free.some((f) => f.pin === p));
  const ownOutputs = (board?.pins ?? []).some((p) => p.mode === "out" || p.mode === "pwm");
  const [ms, setMs] = useState(1000);
  const [cap, setCap] = useState<Capture | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [zoom, setZoom] = useState(1);
  const [cursor, setCursor] = useState<number | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(900);
  // The traces fill the pane at zoom 1, however wide the pane is.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setRoom(Math.max(300, el.clientWidth - 2)));
    ro.observe(el);
    return () => ro.disconnect();
  }, [cap]);

  const run = async () => {
    setBusy(true);
    setErr(null);
    try {
      const r = await gpioApi.call<Capture>(id, { op: "capture", pins, ms });
      if (r.ok) {
        setCap(r);
        setZoom(1);
      } else setErr(r.error ?? "failed");
    } catch (e) {
      setErr(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  const exportVcd = async () => {
    if (!cap) return;
    const path = await save({
      defaultPath: "capture.vcd",
      filters: [{ name: "VCD", extensions: ["vcd"] }],
    });
    if (!path) return;
    await api.saveText(path, await gpioApi.vcd(cap));
  };

  const t0 = cap?.events[0]?.[0] ?? 0;
  const spanNs = (cap?.ms ?? 1) * 1e6;
  const W = room * zoom;
  const traces = cap
    ? Object.keys(cap.initial)
        .map(Number)
        .sort((a, b) => a - b)
        .map((pin) => {
          const edges: [number, number][] = cap.events
            .filter((e) => e[1] === pin)
            .map((e) => [e[0] - t0, e[2]]);
          const level = cap.initial[String(pin)];
          let d = `M0 ${level ? 4 : 26}`;
          for (const [tn, l] of edges) d += ` H${((tn / spanNs) * W).toFixed(1)} V${l ? 4 : 26}`;
          d += ` H${W}`;
          return { pin, d, count: edges.length, m: measure(edges) };
        })
    : [];

  return (
    <div className="gpio-analyzer">
      <div className="row wrap">
        <span className="muted small">{t("gpio.an.pins")}</span>
        {free.map((p) => (
          <label key={p.pin} className="check small">
            <input
              type="checkbox"
              checked={pins.includes(p.pin)}
              onChange={(e) =>
                setPins((ps) => (e.target.checked ? [...ps, p.pin] : ps.filter((x) => x !== p.pin)))
              }
            />
            {p.pin}
          </label>
        ))}
      </div>
      {ownOutputs && <div className="muted small">{t("gpio.an.ownHint")}</div>}
      <div className="row">
        <label className="small">
          {t("gpio.an.duration")}{" "}
          <select value={ms} onChange={(e) => setMs(Number(e.target.value))}>
            {[100, 500, 1000, 3000, 10000].map((v) => (
              <option key={v} value={v}>
                {v < 1000 ? `${v} ms` : `${v / 1000} s`}
              </option>
            ))}
          </select>
        </label>
        <button className="primary" disabled={busy || pins.length === 0} onClick={() => void run()}>
          {busy ? t("gpio.an.running") : t("gpio.an.capture")}
        </button>
        {cap && (
          <>
            <button onClick={() => setZoom((z) => Math.min(64, z * 2))}>＋</button>
            <button onClick={() => setZoom((z) => Math.max(1, z / 2))}>－</button>
            <button onClick={() => void exportVcd()}>{t("gpio.an.vcd")}</button>
            <span className="muted small">
              {t("gpio.an.events", { n: cap.events.length })}
              {cap.truncated ? ` · ${t("gpio.an.truncated")}` : ""}
            </span>
          </>
        )}
      </div>
      {err && <div className="notice warn">{err}</div>}
      {cap && (
        <div className="gpio-traces">
          <div className="gpio-trace-names">
            {traces.map((tr) => (
              <div key={tr.pin} className="gpio-trace-name">
                GPIO{tr.pin}
                <span className="muted small">
                  {tr.m
                    ? `${tr.m.f.toFixed(tr.m.f < 10 ? 2 : 0)} Hz · ${tr.m.d.toFixed(0)}%`
                    : `${tr.count}↕`}
                </span>
              </div>
            ))}
          </div>
          <div className="gpio-trace-scroll" ref={scrollRef}>
            <svg
              ref={svgRef}
              width={W}
              height={traces.length * 34 + 18}
              onMouseMove={(e) => {
                const r = svgRef.current?.getBoundingClientRect();
                if (r) setCursor(e.clientX - r.left);
              }}
              onMouseLeave={() => setCursor(null)}
            >
              {traces.map((tr, i) => (
                <path
                  key={tr.pin}
                  d={tr.d}
                  transform={`translate(0 ${i * 34})`}
                  className="gpio-wave"
                />
              ))}
              {cursor !== null && (
                <>
                  <line
                    x1={cursor}
                    x2={cursor}
                    y1={0}
                    y2={traces.length * 34}
                    className="gpio-cursor"
                  />
                  <text x={cursor + 4} y={traces.length * 34 + 14} className="gpio-cursor-text">
                    {fmtTime(((cursor / W) * spanNs) / 1e9)}
                  </text>
                </>
              )}
            </svg>
          </div>
        </div>
      )}
      {!cap && <p className="muted">{t("gpio.an.hint")}</p>}
    </div>
  );
}

// ---------- buses ----------

interface Buses {
  i2c: string[];
  spi: string[];
  serial: string[];
  w1: string[];
}

function BusesTab({
  id,
  call,
  uart,
  clearUart,
  pi5,
}: {
  id: number;
  call: Call;
  uart: string;
  clearUart: () => void;
  /** Pi 5, 500 or CM5 (or not known yet): their internal I2C buses 13/14 need a word. */
  pi5: boolean;
}) {
  const { t } = useT();
  const [buses, setBuses] = useState<Buses | null>(null);
  const [scan, setScan] = useState<Record<string, { addr: number; names: string[] }[]>>({});
  const [dev, setDev] = useState("serial0");
  const [baud, setBaud] = useState(115200);
  const [uartOn, setUartOn] = useState(false);

  useEffect(() => {
    gpioApi.call<Buses>(id, { op: "buses" }).then(
      (r) => {
        if (r.ok) setBuses(r);
      },
      () => {},
    );
  }, [id]);

  const scanBus = async (name: string) => {
    const bus = Number(name.replace("i2c-", ""));
    const r = await call({ op: "i2c_scan", bus });
    const found = r?.ok ? (r.found as number[]) : null;
    if (!found) return;
    const names = await gpioApi.i2cNames(found);
    setScan((s) => ({
      ...s,
      [name]: found.map((a) => ({ addr: a, names: names[String(a)] ?? [] })),
    }));
  };

  const toggleUart = async () => {
    if (uartOn) {
      await call({ op: "uart_close" });
      setUartOn(false);
    } else {
      const r = await call({ op: "uart_open", dev, baud });
      setUartOn(!!r?.ok);
    }
  };

  if (!buses) return <p className="muted">{t("gpio.starting")}</p>;
  return (
    <div className="gpio-buses">
      <section>
        <h4>I2C</h4>
        {buses.i2c.length === 0 && <p className="muted small">{t("gpio.bus.i2cOff")}</p>}
        {buses.i2c.map((b) => (
          <div key={b} className="gpio-bus">
            <div className="row">
              <b>/dev/{b}</b>
              <button onClick={() => void scanBus(b)}>{t("gpio.bus.scan")}</button>
            </div>
            {scan[b] && scan[b].length === 0 && <p className="muted small">{t("gpio.bus.none")}</p>}
            {scan[b]?.map((d) => (
              <div key={d.addr} className="small">
                <code>0x{d.addr.toString(16).padStart(2, "0")}</code>{" "}
                <span className="muted">{d.names.join(" / ") || t("gpio.bus.unknown")}</span>
              </div>
            ))}
          </div>
        ))}
        {pi5 && <p className="muted small">{t("gpio.bus.i2cNote")}</p>}
      </section>
      <section>
        <h4>SPI</h4>
        <p className="small">
          {buses.spi.length ? buses.spi.map((s) => `/dev/${s}`).join(", ") : t("gpio.bus.spiOff")}
        </p>
        <h4>1-Wire</h4>
        <p className="small">{buses.w1.length ? buses.w1.join(", ") : t("gpio.bus.w1Off")}</p>
        <p className="muted small">{t("gpio.bus.enableHint")}</p>
      </section>
      <section className="grow">
        <h4>UART</h4>
        <div className="row">
          <select value={dev} onChange={(e) => setDev(e.target.value)} disabled={uartOn}>
            {(buses.serial.length ? buses.serial : ["serial0"]).map((s) => (
              <option key={s}>{s}</option>
            ))}
          </select>
          <select value={baud} onChange={(e) => setBaud(Number(e.target.value))} disabled={uartOn}>
            {[9600, 19200, 38400, 57600, 115200].map((b) => (
              <option key={b}>{b}</option>
            ))}
          </select>
          <button className={uartOn ? "primary" : ""} onClick={() => void toggleUart()}>
            {uartOn ? t("gpio.bus.uartStop") : t("gpio.bus.uartStart")}
          </button>
          <button onClick={clearUart}>{t("gpio.bus.clear")}</button>
        </div>
        <pre className="gpio-uart">{uart || t("gpio.bus.uartEmpty")}</pre>
      </section>
    </div>
  );
}

// ---------- wiring ----------

const ADVICE_ICON = { info: "ℹ️", warn: "⚠️", danger: "⛔" } as const;

function WiringTab({
  parts,
  onChange,
  board,
}: {
  parts: Part[];
  onChange: (p: Part[]) => void;
  board: BoardGpio | null;
}) {
  const { t, td } = useT();
  const [report, setReport] = useState<{ advice: Advice[]; code: string } | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    gpioApi.wiring(parts).then(setReport, () => {});
  }, [parts]);

  const add = () => {
    const used = new Set(parts.map((p) => p.pin));
    const pin = [17, 27, 22, 23, 24, 25, 5, 6, 12, 13, 16, 26].find((p) => !used.has(p)) ?? 17;
    onChange([...parts, { id: `part${Date.now().toString(36)}`, kind: "led", pin, name: "" }]);
  };
  const update = (i: number, patch: Partial<Part>) =>
    onChange(parts.map((p, j) => (j === i ? { ...p, ...patch } : p)));
  const pins = board?.pins.length
    ? board.pins.map((p) => p.pin)
    : Array.from({ length: 28 }, (_, k) => k);
  const adviceFor = (id: string) => report?.advice.filter((a) => a.part === id) ?? [];

  return (
    <div className="gpio-wiring">
      <div className="gpio-parts">
        {parts.length === 0 && <p className="muted">{t("gpio.wire.empty")}</p>}
        {parts.map((p, i) => (
          <div key={p.id} className="gpio-part">
            <div className="row">
              <select
                value={p.kind}
                onChange={(e) => update(i, { kind: e.target.value as PartKind })}
              >
                {PART_KINDS.map((k) => (
                  <option key={k} value={k}>
                    {t(`gpio.part.${k}` as TKey)}
                  </option>
                ))}
              </select>
              <select value={p.pin} onChange={(e) => update(i, { pin: Number(e.target.value) })}>
                {pins.map((n) => (
                  <option key={n} value={n}>
                    GPIO{n}
                  </option>
                ))}
              </select>
              <input
                placeholder={t("gpio.wire.name")}
                value={p.name}
                onChange={(e) => update(i, { name: e.target.value })}
              />
              {p.kind === "led" && (
                <>
                  <label className="small">
                    Vf{" "}
                    <input
                      className="num"
                      type="number"
                      step="0.1"
                      value={p.forwardV ?? 2}
                      onChange={(e) => update(i, { forwardV: Number(e.target.value) })}
                    />
                  </label>
                  <label className="small">
                    mA{" "}
                    <input
                      className="num"
                      type="number"
                      value={p.currentMa ?? 8}
                      onChange={(e) => update(i, { currentMa: Number(e.target.value) })}
                    />
                  </label>
                </>
              )}
              <button className="icon" onClick={() => onChange(parts.filter((_, j) => j !== i))}>
                ✕
              </button>
            </div>
            {adviceFor(p.id).map((a, k) => (
              <div key={k} className={`gpio-advice ${a.level}`}>
                {ADVICE_ICON[a.level]} {td(`wiring.${a.key}`, a.params, a.text)}
              </div>
            ))}
          </div>
        ))}
        <button onClick={add}>＋ {t("gpio.wire.add")}</button>
        {report?.advice
          .filter((a) => !a.part)
          .map((a, k) => (
            <div key={k} className={`gpio-advice ${a.level}`}>
              {ADVICE_ICON[a.level]} {td(`wiring.${a.key}`, a.params, a.text)}
            </div>
          ))}
      </div>
      <div className="gpio-code">
        <div className="row">
          <h4>{t("gpio.wire.code")}</h4>
          <button
            onClick={() => {
              if (!report) return;
              void writeText(report.code).then(() => {
                setCopied(true);
                setTimeout(() => setCopied(false), 1500);
              });
            }}
          >
            {copied ? t("gpio.wire.copied") : t("gpio.wire.copy")}
          </button>
        </div>
        {parts.length > 0 && <pre>{report?.code}</pre>}
      </div>
    </div>
  );
}
