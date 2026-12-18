import { NotHere } from "../ui/NotHere";
import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT, type TKey } from "../i18n";
import type { ViewProps } from "../views";
import { KioskCard } from "./KioskCard";
import { useBoardActions } from "./actions";

interface Ifaces {
  ssh: boolean | null;
  i2c: boolean | null;
  spi: boolean | null;
  serial: boolean | null;
  onewire: boolean | null;
  vnc: boolean | null;
  config: string;
  bootOrder: string;
  eepromUpdate: boolean;
  eepromCurrent: string;
}
interface ConfigTxt {
  path: string;
  text: string;
  backups: string[];
}
interface Wifi {
  networks: { ssid: string; signal: number; security: string; channel: string; inUse: boolean }[];
  saved: { name: string; priority: number; active: boolean; device: string }[];
  sshDevice: string | null;
  sshConnection: string | null;
}
interface Power {
  totalW: number | null;
  inputV: number | null;
  rails: { name: string; v: number; a: number; w: number }[];
}
interface Health {
  drives: {
    name: string;
    bytes: number;
    kind: string;
    model?: string;
    maker?: string;
    date?: string;
    smart?: Record<string, unknown>;
  }[];
  ioErrors: number;
  lastErrors: string[];
  root: { total: number; free: number };
}
interface StressPoint {
  t: number;
  phase: "idle" | "load" | "cool";
  temp: number;
  mhz: number;
  throttled: string;
}

const IFACES: { key: keyof Ifaces; id: string }[] = [
  { key: "ssh", id: "ssh" },
  { key: "i2c", id: "i2c" },
  { key: "spi", id: "spi" },
  { key: "serial", id: "serial_hw" },
  { key: "onewire", id: "onewire" },
  { key: "vnc", id: "vnc" },
];

const gb = (b: number) => (b / 1e9).toFixed(1);

/** Replace (or append) one `key=value` line of config.txt in the [all] part. */
export function setConfigLine(text: string, key: string, value: string | null): string {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const re = new RegExp(`^\\s*${key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*=`);
  const idx = lines.findIndex((l) => re.test(l));
  if (value === null) {
    if (idx >= 0) lines.splice(idx, 1);
  } else if (idx >= 0) {
    lines[idx] = `${key}=${value}`;
  } else {
    const all = lines.findIndex((l) => l.trim() === "[all]");
    if (all >= 0) lines.splice(all + 1, 0, `${key}=${value}`);
    else {
      while (lines.length && lines[lines.length - 1] === "") lines.pop();
      lines.push("", "[all]", `${key}=${value}`, "");
    }
  }
  return lines.join("\n");
}

/** A tiny one-series line for the stress test (one measure per chart, no second axis). */
function Spark({
  pts,
  max,
  label,
  unit,
}: {
  pts: number[];
  max: number;
  label: string;
  unit: string;
}) {
  const w = 280;
  const h = 60;
  const d = pts
    .map(
      (v, i) =>
        `${i ? "L" : "M"}${((i / Math.max(1, pts.length - 1)) * w).toFixed(1)},${(h - (Math.min(v, max) / max) * h).toFixed(1)}`,
    )
    .join("");
  return (
    <figure className="spark">
      <figcaption>
        {label}: <b>{pts.length ? `${pts[pts.length - 1]} ${unit}` : "—"}</b>
      </figcaption>
      <svg width={w} height={h} role="img" aria-label={label}>
        <path className="hist-line" d={d} />
      </svg>
    </figure>
  );
}

export function ConfigView({ session, active }: ViewProps) {
  const { t } = useT();
  const caps = session.board?.capabilities ?? null;
  const { run, stream, dialogs } = useBoardActions(session);
  const [ifaces, setIfaces] = useState<Ifaces | null>(null);
  const [cfg, setCfg] = useState<ConfigTxt | null>(null);
  const [draft, setDraft] = useState("");
  const [wifi, setWifi] = useState<Wifi | null>(null);
  const [power, setPower] = useState<Power | null>(null);
  const [health, setHealth] = useState<Health | null>(null);
  const [speed, setSpeed] = useState<{ writeMBs: number | null; readMBs: number | null } | null>(
    null,
  );
  const [stress, setStress] = useState<StressPoint[]>([]);
  const [stressSecs, setStressSecs] = useState(60);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [addSsid, setAddSsid] = useState("");
  const [addPsk, setAddPsk] = useState("");

  const fail = (e: unknown) => setError(errorOf(e).message);

  const loadAll = useCallback(
    () =>
      Promise.all([
        run<Ifaces>("config.interfaces").then((v) => v && setIfaces(v)),
        run<ConfigTxt>("config.txt_read").then((v) => {
          if (v) {
            setCfg(v);
            setDraft(v.text);
          }
        }),
        run<Wifi>("wifi.list").then((v) => v && setWifi(v)),
        run<Health>("storage.health").then((v) => v && setHealth(v)),
      ]).catch(fail),
    [run],
  );

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    if (!active) return;
    const tick = () =>
      run<Power>("power.read").then(
        (v) => v && setPower(v),
        () => {},
      );
    void tick();
    const timer = setInterval(tick, 3000);
    return () => clearInterval(timer);
  }, [active, run]);

  const act = async (label: string, fn: () => Promise<unknown>) => {
    setBusy(label);
    setError(null);
    setNotice(null);
    try {
      await fn();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  const toggle = (id: string, on: boolean) =>
    act(id, async () => {
      const r = await run<{ reboot: boolean }>(
        "config.interface_set",
        { iface: id, on: on ? "yes" : "no" },
        {
          title: t(on ? "cfg.enableTitle" : "cfg.disableTitle", {
            name: t(`cfg.iface.${id}` as TKey),
          }),
        },
      );
      if (r?.reboot) setNotice(t("cfg.rebootNeeded"));
      await run<Ifaces>("config.interfaces").then((v) => v && setIfaces(v));
    });

  const saveCfg = () =>
    act("cfg", async () => {
      const text = draft.endsWith("\n") ? draft : draft + "\n";
      const r = await run<{ backup: string }>(
        "config.txt_write",
        { text },
        { title: t("cfg.saveTitle"), text: t("cfg.saveText") },
      );
      if (r) {
        setNotice(t("cfg.saved", { backup: r.backup }));
        await run<ConfigTxt>("config.txt_read").then((v) => {
          if (v) {
            setCfg(v);
            setDraft(v.text);
          }
        });
      }
    });

  const restore = (name: string) =>
    act("cfg", async () => {
      const r = await run(
        "config.txt_restore",
        { name },
        { title: t("cfg.restoreTitle", { name }) },
      );
      if (r) {
        setNotice(t("cfg.restored"));
        await run<ConfigTxt>("config.txt_read").then((v) => {
          if (v) {
            setCfg(v);
            setDraft(v.text);
          }
        });
      }
    });

  const fanCurve = () => {
    // Pi 5 fan: four steps of temperature (m°C) and speed (0–255).
    let text = draft;
    const steps = [
      [50000, 75],
      [60000, 125],
      [67500, 175],
      [75000, 250],
    ];
    steps.forEach(([temp, speed], i) => {
      text = setConfigLine(text, `dtparam=fan_temp${i}`, String(temp));
      text = setConfigLine(text, `dtparam=fan_temp${i}_speed`, String(speed));
    });
    setDraft(text);
  };

  const sshVia = wifi?.sshConnection;
  const changed = cfg != null && draft !== cfg.text;
  const pcie = /^\s*dtparam=pciex1_gen\s*=\s*3/m.test(draft);
  const load = stress.filter((p) => p.phase !== "idle");
  const peak = load.length ? Math.max(...load.map((p) => p.temp)) : null;
  const throttledDuring = load.some((p) => p.throttled !== "0x0");

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {error && <div className="banner error">{error}</div>}
      {notice && <div className="banner warn">{notice}</div>}

      {caps && !caps.raspiConfig ? (
        <NotHere title={t("cfg.interfaces")} reason={t("caps.needRaspiConfig")} />
      ) : (
        <section className="sys-card">
          <h3>{t("cfg.interfaces")}</h3>
          {!ifaces ? (
            <p className="muted">{t("common.loading")}</p>
          ) : (
            <div className="cfg-ifaces">
              {IFACES.map(({ key, id }) => (
                <label key={id} className="check">
                  <input
                    type="checkbox"
                    checked={ifaces[key] === true}
                    disabled={
                      ifaces[key] === null || busy != null || (id === "ssh" && ifaces.ssh === true)
                    }
                    onChange={(e) => void toggle(id, e.target.checked)}
                  />
                  {t(`cfg.iface.${id}` as TKey)}
                </label>
              ))}
            </div>
          )}
          <p className="muted small">{t("cfg.sshLocked")}</p>
        </section>
      )}

      {caps && !caps.rpiEeprom ? (
        <NotHere title={t("cfg.boot")} reason={t("caps.noEeprom")} />
      ) : (
        <section className="sys-card">
          <h3>{t("cfg.boot")}</h3>
          {ifaces && (
            <>
              <p>
                {t("cfg.eeprom", { date: ifaces.eepromCurrent || "?" })}{" "}
                {ifaces.eepromUpdate && <span className="badge warn">{t("cfg.eepromUpdate")}</span>}
              </p>
              <p className="muted small">
                {t("cfg.bootOrder", { order: ifaces.bootOrder || "?" })}
              </p>
              <div className="row">
                {(["B1", "B2", "B3"] as const).map((o) => (
                  <button
                    key={o}
                    disabled={busy != null}
                    onClick={() =>
                      void act("boot", async () => {
                        const r = await run(
                          "eeprom.boot_order",
                          { order: o },
                          { title: t("cfg.bootTitle"), text: t(`cfg.bootOrder${o}` as TKey) },
                        );
                        if (r) {
                          setNotice(t("cfg.rebootNeeded"));
                          await run<Ifaces>("config.interfaces").then((v) => v && setIfaces(v));
                        }
                      })
                    }
                  >
                    {t(`cfg.bootOrder${o}` as TKey)}
                  </button>
                ))}
                {ifaces.eepromUpdate && (
                  <button
                    disabled={busy != null}
                    onClick={() =>
                      void act("eeprom", async () => {
                        let out = "";
                        await stream(
                          "eeprom.update",
                          {},
                          (m) => {
                            if (m.type === "text") out += m.data + "\n";
                            if (m.type === "end")
                              setNotice(out.trim().split("\n").slice(-3).join(" "));
                          },
                          { title: t("cfg.eepromTitle"), text: t("cfg.eepromText") },
                        );
                      })
                    }
                  >
                    {t("cfg.eepromInstall")}
                  </button>
                )}
              </div>
            </>
          )}
        </section>
      )}

      <section className="sys-card">
        <h3>{t("cfg.configTxt", { path: cfg?.path ?? "config.txt" })}</h3>
        <p className="muted small">{t("cfg.configHint")}</p>
        <div className="row">
          <button
            onClick={fanCurve}
            disabled={!!caps && !caps.pi5Fan}
            title={caps && !caps.pi5Fan ? t("caps.onlyPi5Fan") : undefined}
          >
            {t("cfg.fanCurve")}
          </button>
          <label className="check">
            <input
              type="checkbox"
              checked={pcie}
              onChange={(e) =>
                setDraft(setConfigLine(draft, "dtparam=pciex1_gen", e.target.checked ? "3" : null))
              }
            />
            {t("cfg.pcie3")}
          </label>
        </div>
        <textarea
          className="cfg-text"
          spellCheck={false}
          rows={16}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
        />
        <div className="row">
          <button
            className="primary"
            disabled={!changed || busy != null}
            onClick={() => void saveCfg()}
          >
            {t("cfg.save")}
          </button>
          <button disabled={!changed} onClick={() => cfg && setDraft(cfg.text)}>
            {t("cfg.revert")}
          </button>
          {cfg && cfg.backups.length > 0 && (
            <select
              value=""
              aria-label={t("cfg.backups")}
              onChange={(e) => e.target.value && void restore(e.target.value)}
            >
              <option value="">{t("cfg.backups")}</option>
              {cfg.backups.map((b) => (
                <option key={b} value={b}>
                  {b.replace("config.txt.boardit-", "")}
                </option>
              ))}
            </select>
          )}
        </div>
      </section>

      <section className="sys-card">
        <h3>{t("cfg.wifi")}</h3>
        {!wifi ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <>
            {sshVia && <p className="muted small">{t("cfg.wifiVia", { name: sshVia })}</p>}
            <table className="board-table">
              <thead>
                <tr>
                  <th>{t("cfg.wifiSaved")}</th>
                  <th>{t("cfg.wifiPriority")}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {wifi.saved.map((s) => (
                  <tr key={s.name}>
                    <td>
                      {s.active ? "● " : "○ "}
                      {s.name}
                    </td>
                    <td>
                      <input
                        type="number"
                        className="cfg-prio"
                        defaultValue={s.priority}
                        aria-label={t("cfg.wifiPriority")}
                        onBlur={(e) => {
                          const v = Number(e.target.value);
                          if (v !== s.priority)
                            void act("wifi", async () => {
                              await run("wifi.priority", { name: s.name, priority: v });
                              await run<Wifi>("wifi.list").then((x) => x && setWifi(x));
                            });
                        }}
                      />
                    </td>
                    <td>
                      <button
                        className="ghost"
                        disabled={s.name === sshVia || busy != null}
                        title={s.name === sshVia ? t("cfg.wifiCantForget") : undefined}
                        onClick={() =>
                          void act("wifi", async () => {
                            const r = await run(
                              "wifi.forget",
                              { name: s.name },
                              { title: t("cfg.wifiForget", { name: s.name }) },
                            );
                            if (r) await run<Wifi>("wifi.list").then((x) => x && setWifi(x));
                          })
                        }
                      >
                        {t("cfg.forget")}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            <h4>{t("cfg.wifiVisible")}</h4>
            <ul className="cfg-nets">
              {wifi.networks.map((n) => (
                <li key={n.ssid}>
                  <span
                    className="cfg-signal"
                    style={{ width: `${Math.round(n.signal * 0.6)}px` }}
                    aria-hidden
                  />
                  {n.inUse ? "● " : ""}
                  {n.ssid}{" "}
                  <span className="muted small">
                    · {n.signal}% · {n.security || t("cfg.open")}
                  </span>
                  <button className="ghost" onClick={() => setAddSsid(n.ssid)}>
                    {t("cfg.add")}
                  </button>
                </li>
              ))}
            </ul>
            <button
              disabled={busy != null}
              onClick={() =>
                void act("wifi", () =>
                  run<Wifi>("wifi.list", { rescan: "yes" }).then((x) => x && setWifi(x)),
                )
              }
            >
              {busy === "wifi" ? t("common.loading") : t("cfg.rescan")}
            </button>
            <form
              className="row"
              onSubmit={(e) => {
                e.preventDefault();
                void act("wifi", async () => {
                  const r = await run(
                    "wifi.add",
                    { ssid: addSsid, psk: addPsk },
                    { title: t("cfg.wifiAddTitle", { name: addSsid }) },
                  );
                  if (r) {
                    setAddPsk("");
                    await run<Wifi>("wifi.list").then((x) => x && setWifi(x));
                  }
                });
              }}
            >
              <input
                value={addSsid}
                placeholder={t("cfg.ssid")}
                onChange={(e) => setAddSsid(e.target.value)}
              />
              <input
                type="password"
                value={addPsk}
                autoComplete="off"
                placeholder={t("cfg.psk")}
                onChange={(e) => setAddPsk(e.target.value)}
              />
              <button type="submit" disabled={!addSsid || busy != null}>
                {t("cfg.wifiSave")}
              </button>
            </form>
            <p className="muted small">{t("cfg.wifiHint")}</p>
          </>
        )}
      </section>

      <section className="sys-card">
        <h3>{t("cfg.power")}</h3>
        {power?.totalW != null ? (
          <p>
            <b className="cfg-watts">{power.totalW.toFixed(2)} W</b>{" "}
            <span className="muted">
              {power.inputV != null && t("cfg.inputV", { v: power.inputV.toFixed(2) })}
            </span>
          </p>
        ) : (
          <p className="muted">
            {caps && !caps.pmicPower
              ? t("caps.onlyPi5Power")
              : power
                ? t("cfg.noPmic")
                : t("common.loading")}
          </p>
        )}
        {power && power.rails.length > 0 && (
          <details>
            <summary>{t("cfg.rails")}</summary>
            <table className="board-table">
              <tbody>
                {power.rails.map((r) => (
                  <tr key={r.name}>
                    <td>{r.name}</td>
                    <td>{r.v.toFixed(3)} V</td>
                    <td>{r.a.toFixed(3)} A</td>
                    <td>{r.w.toFixed(3)} W</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </details>
        )}
        <h4>{t("cfg.stress")}</h4>
        <p className="muted small">{t("cfg.stressHint")}</p>
        <div className="row">
          <select
            value={stressSecs}
            onChange={(e) => setStressSecs(Number(e.target.value))}
            disabled={busy != null}
          >
            {[30, 60, 180, 300].map((s) => (
              <option key={s} value={s}>
                {t("cfg.seconds", { s })}
              </option>
            ))}
          </select>
          <button
            disabled={busy != null}
            onClick={() =>
              void act("stress", async () => {
                setStress([]);
                await new Promise<void>((resolve) => {
                  void stream(
                    "stress.run",
                    { seconds: stressSecs },
                    (m) => {
                      if (m.type === "text") {
                        try {
                          const p = JSON.parse(m.data) as StressPoint;
                          setStress((s) => [...s, p]);
                        } catch {
                          /* not a sample line */
                        }
                      } else if (m.type === "end") resolve();
                    },
                    { title: t("cfg.stressTitle"), text: t("cfg.stressText", { s: stressSecs }) },
                  ).then(
                    (tk) => tk == null && resolve(),
                    () => resolve(),
                  );
                });
              })
            }
          >
            {busy === "stress" ? t("cfg.stressRunning") : t("cfg.stressStart")}
          </button>
        </div>
        {stress.length > 0 && (
          <>
            <div className="row">
              <Spark pts={stress.map((p) => p.temp)} max={90} label={t("cfg.temp")} unit="°C" />
              <Spark pts={stress.map((p) => p.mhz)} max={3000} label={t("cfg.freq")} unit="MHz" />
            </div>
            {busy !== "stress" && peak != null && (
              <p className={throttledDuring || peak >= 80 ? "notice warn" : "notice"}>
                {throttledDuring
                  ? t("cfg.verdictThrottled", { peak })
                  : peak >= 80
                    ? t("cfg.verdictHot", { peak })
                    : t("cfg.verdictOk", { peak })}
              </p>
            )}
          </>
        )}
      </section>

      <section className="sys-card">
        <h3>{t("cfg.storage")}</h3>
        {!health ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <>
            {health.drives.map((d) => (
              <p key={d.name}>
                <b>
                  {d.kind} · {[d.maker, d.model].filter(Boolean).join(" ")}
                </b>{" "}
                <span className="muted">
                  · {gb(d.bytes)} GB{d.date ? ` · ${t("cfg.made", { date: d.date })}` : ""}
                </span>
                {d.smart && "usedPct" in d.smart && (
                  <span className="muted">
                    {" "}
                    · {t("cfg.wear", { pct: String(d.smart.usedPct) })}
                  </span>
                )}
              </p>
            ))}
            <p className={health.ioErrors ? "notice warn" : "muted small"}>
              {health.ioErrors ? t("cfg.ioErrors", { n: health.ioErrors }) : t("cfg.noIoErrors")}
            </p>
            <p className="muted small">
              {t("cfg.free", { free: gb(health.root.free), total: gb(health.root.total) })}
            </p>
            <div className="row">
              <button
                disabled={busy != null}
                onClick={() =>
                  void act("speed", async () => {
                    const r = await run<{ writeMBs: number | null; readMBs: number | null }>(
                      "storage.speed",
                      {},
                      { title: t("cfg.speedTitle"), text: t("cfg.speedText") },
                    );
                    if (r) setSpeed(r);
                  })
                }
              >
                {busy === "speed" ? t("common.loading") : t("cfg.speed")}
              </button>
              {speed && (
                <span>
                  {t("cfg.speedResult", { w: speed.writeMBs ?? "?", r: speed.readMBs ?? "?" })}
                </span>
              )}
            </div>
          </>
        )}
      </section>
      <KioskCard session={session} />
    </div>
  );
}
