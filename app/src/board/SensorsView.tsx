import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { useBoardActions } from "./actions";

interface Hat {
  present: boolean;
  hat: Record<string, string | null> | null;
  overlays: string[];
}
interface Sensors {
  onewire: { id: string; temp_c?: number | null; error?: string }[];
  hwmon: { name: string; values: Record<string, number> }[];
  i2c: { addr: number; chip: string; [k: string]: number | string | null }[];
  i2c_bus: number | null;
}

const UNITS: [RegExp, string][] = [
  [/^temp/, "°C"],
  [/^in/, "V"],
  [/^curr/, "A"],
  [/^power/, "W"],
  [/^fan/, "rpm"],
];
const unit = (k: string) => UNITS.find(([re]) => re.test(k))?.[1] ?? "";

/** The HAT on the header and live readings of sensors the board can see. */
export function SensorsView({ session, active }: ViewProps) {
  const { t } = useT();
  const { run, dialogs } = useBoardActions(session);
  const [hat, setHat] = useState<Hat | null>(null);
  const [s, setS] = useState<Sensors | null>(null);
  const [activeProbe, setActiveProbe] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const read = useCallback(
    () =>
      run<Sensors>("sensors.read", { active: activeProbe ? "yes" : "no" }).then(
        (v) => {
          if (v) setS(v);
          setError(null);
        },
        (e) => setError(errorOf(e).message),
      ),
    [run, activeProbe],
  );

  useEffect(() => {
    run<Hat>("hat.info").then(
      (h) => h && setHat(h),
      () => {},
    );
  }, [run]);

  useEffect(() => {
    if (!active) return;
    void read();
    const timer = setInterval(() => void read(), 5000);
    return () => clearInterval(timer);
  }, [active, read]);

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {error && <div className="banner error">{error}</div>}
      <section className="sys-card">
        <h3>{t("hw.hat")}</h3>
        {!hat ? (
          <p className="muted">{t("common.loading")}</p>
        ) : hat.present && hat.hat ? (
          <p>
            <b>{hat.hat.product}</b> · {hat.hat.vendor}
            <span className="muted small">
              {" "}
              · {t("hw.hatVersion", { v: hat.hat.product_ver ?? "?" })}
            </span>
          </p>
        ) : (
          <p className="muted">{t("hw.noHat")}</p>
        )}
        {hat && hat.overlays.length > 0 && (
          <p className="muted small">{t("hw.overlays", { list: hat.overlays.join(", ") })}</p>
        )}
        <p className="muted small">{t("hw.hatPins")}</p>
      </section>

      <section className="sys-card">
        <h3>{t("hw.sensors")}</h3>
        <label className="check">
          <input
            type="checkbox"
            checked={activeProbe}
            onChange={(e) => setActiveProbe(e.target.checked)}
          />
          {t("hw.active")}
        </label>
        {!s ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <table className="board-table">
            <thead>
              <tr>
                <th>{t("hw.source")}</th>
                <th>{t("hw.reading")}</th>
              </tr>
            </thead>
            <tbody>
              {s.onewire.map((w) => (
                <tr key={w.id}>
                  <td>1-Wire DS18B20 · {w.id}</td>
                  <td>{w.temp_c != null ? `${w.temp_c.toFixed(2)} °C` : (w.error ?? "—")}</td>
                </tr>
              ))}
              {s.i2c.map((c) => (
                <tr key={c.addr}>
                  <td>
                    I2C-{s.i2c_bus} · {c.chip} · 0x{c.addr.toString(16)}
                  </td>
                  <td>
                    {[
                      c.temp_c != null && `${c.temp_c} °C`,
                      c.humidity_pct != null && `${c.humidity_pct} %`,
                      c.pressure_hpa != null && `${c.pressure_hpa} hPa`,
                      c.lux != null && `${c.lux} lx`,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </td>
                </tr>
              ))}
              {s.hwmon.map((h) => (
                <tr key={h.name}>
                  <td>{h.name}</td>
                  <td>
                    {Object.entries(h.values)
                      .map(([k, v]) => `${k} ${Number(v.toFixed(3))} ${unit(k)}`)
                      .join(" · ")}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {s && s.i2c_bus == null && <p className="muted small">{t("hw.i2cOff")}</p>}
        {s && s.onewire.length === 0 && <p className="muted small">{t("hw.no1wire")}</p>}
      </section>
    </div>
  );
}
