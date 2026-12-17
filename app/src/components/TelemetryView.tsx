import { useEffect, useState } from "react";
import { api, errorOf, type Telemetry } from "../api";
import type { Session } from "../session";

const kbToGb = (kb: number) => (kb / 1048576).toFixed(1);

function Meter({
  value,
  max,
  warn,
  bad,
}: {
  value: number;
  max: number;
  warn: number;
  bad: number;
}) {
  const pct = Math.max(0, Math.min(100, (value / max) * 100));
  const level = value >= bad ? "bad" : value >= warn ? "warn" : "ok";
  return (
    <div className="meter">
      <div className={`meter-fill ${level}`} style={{ width: `${pct}%` }} />
    </div>
  );
}

function powerProblems(t: Telemetry): { now: string[]; past: string[] } {
  const th = t.throttled;
  const now: string[] = [];
  const past: string[] = [];
  if (!th) return { now, past };
  if (th.under_voltage_now) now.push("недостаточное питание");
  if (th.throttled_now) now.push("троттлинг");
  if (th.freq_capped_now) now.push("частота ограничена");
  if (th.soft_temp_limit_now) now.push("мягкий температурный лимит");
  if (th.under_voltage_occurred && !th.under_voltage_now) past.push("недостаточное питание");
  if (th.throttled_occurred && !th.throttled_now) past.push("троттлинг");
  if (th.freq_capped_occurred && !th.freq_capped_now) past.push("ограничение частоты");
  return { now, past };
}

/** Board health, refreshed every 5 s while visible (FR: live telemetry). */
export function TelemetryView({ session, active }: { session: Session; active: boolean }) {
  const [t, setT] = useState<Telemetry | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [updated, setUpdated] = useState<Date | null>(null);

  useEffect(() => {
    if (!active) return;
    let stop = false;
    const tick = async () => {
      if (session.state !== "open") return;
      try {
        const v = await api.telemetry(session.info.id);
        if (!stop) {
          setT(v);
          setUpdated(new Date());
          setError(null);
        }
      } catch (e) {
        if (!stop) setError(errorOf(e).message);
      }
    };
    void tick();
    const timer = setInterval(tick, 5000);
    return () => {
      stop = true;
      clearInterval(timer);
    };
  }, [session, active]);

  if (!t)
    return (
      <div className="telemetry">
        {error ? <p className="error">{error}</p> : <p className="empty">Сбор данных…</p>}
      </div>
    );

  const power = powerProblems(t);
  const memUsed =
    t.mem_total_kb && t.mem_available_kb != null ? t.mem_total_kb - t.mem_available_kb : null;

  return (
    <div className="telemetry">
      <div className="tele-head">
        <div>
          <div className="tele-model">{t.model ?? "Неизвестная плата"}</div>
          <div className="muted">
            {t.os} · {t.kernel} · {t.arch}
          </div>
        </div>
        <div className="muted">{updated && `обновлено ${updated.toLocaleTimeString()}`}</div>
      </div>

      {power.now.length > 0 && (
        <div className="notice error">
          Сейчас: {power.now.join(", ")}. Проверьте блок питания (для Pi 5 нужен 5 В / 5 А) и
          охлаждение.
        </div>
      )}
      {power.now.length === 0 && power.past.length > 0 && (
        <div className="notice warn">С момента загрузки было: {power.past.join(", ")}.</div>
      )}

      <div className="tiles">
        <div className="tile">
          <div className="tile-label">Температура CPU</div>
          <div className="tile-value">{t.temp_c != null ? `${t.temp_c.toFixed(1)} °C` : "—"}</div>
          {t.temp_c != null && <Meter value={t.temp_c} max={90} warn={70} bad={80} />}
        </div>
        <div className="tile">
          <div className="tile-label">Загрузка CPU</div>
          <div className="tile-value">
            {t.cpu_usage_pct != null ? `${Math.round(t.cpu_usage_pct)}%` : "—"}
          </div>
          {t.cpu_usage_pct != null && (
            <Meter value={t.cpu_usage_pct} max={100} warn={70} bad={90} />
          )}
          <div className="muted">
            {t.cpu_count} ядра · {t.cpu_freq_mhz} МГц
            {t.load && ` · LA ${t.load.map((l) => l.toFixed(2)).join(" ")}`}
          </div>
        </div>
        <div className="tile">
          <div className="tile-label">Память</div>
          <div className="tile-value">
            {memUsed != null && t.mem_total_kb
              ? `${kbToGb(memUsed)} / ${kbToGb(t.mem_total_kb)} ГБ`
              : "—"}
          </div>
          {memUsed != null && t.mem_total_kb && (
            <Meter
              value={memUsed}
              max={t.mem_total_kb}
              warn={t.mem_total_kb * 0.8}
              bad={t.mem_total_kb * 0.92}
            />
          )}
        </div>
        <div className="tile">
          <div className="tile-label">Диск /</div>
          <div className="tile-value">
            {t.disk_used_kb != null && t.disk_total_kb
              ? `${kbToGb(t.disk_used_kb)} / ${kbToGb(t.disk_total_kb)} ГБ`
              : "—"}
          </div>
          {t.disk_used_kb != null && t.disk_total_kb && (
            <Meter
              value={t.disk_used_kb}
              max={t.disk_total_kb}
              warn={t.disk_total_kb * 0.8}
              bad={t.disk_total_kb * 0.95}
            />
          )}
        </div>
        <div className="tile">
          <div className="tile-label">Wi-Fi</div>
          <div className="tile-value">
            {t.wifi_signal_dbm != null ? `${t.wifi_signal_dbm} дБм` : "нет"}
          </div>
          {t.wifi_signal_dbm != null && (
            <Meter value={-t.wifi_signal_dbm} max={90} warn={67} bad={75} />
          )}
          <div className="muted">{t.wifi_connection}</div>
        </div>
        <div className="tile">
          <div className="tile-label">Вентилятор · аптайм</div>
          <div className="tile-value">{t.fan_rpm != null ? `${t.fan_rpm} об/мин` : "—"}</div>
          <div className="muted">
            {t.uptime_s != null && `работает ${(t.uptime_s / 3600).toFixed(1)} ч`}
          </div>
        </div>
      </div>
      <div className="muted">Адреса: {t.ip_addresses.join(", ")}</div>
      {error && <p className="error">{error}</p>}
    </div>
  );
}
