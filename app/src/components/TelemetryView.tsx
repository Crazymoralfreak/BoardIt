import { boardIcon } from "../boardProfile";
import { useEffect, useState } from "react";
import { api, errorOf, type Telemetry } from "../api";
import type { Session } from "../session";
import { HistoryCharts } from "./HistoryCharts";
import { useT, type TKey } from "../i18n";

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

function powerProblems(
  tel: Telemetry,
  t: (key: TKey) => string,
): { now: string[]; past: string[] } {
  const th = tel.throttled;
  const now: string[] = [];
  const past: string[] = [];
  if (!th) return { now, past };
  if (th.under_voltage_now) now.push(t("tele.underVoltage"));
  if (th.throttled_now) now.push(t("tele.throttled"));
  if (th.freq_capped_now) now.push(t("tele.freqCapped"));
  if (th.soft_temp_limit_now) now.push(t("tele.softTemp"));
  if (th.under_voltage_occurred && !th.under_voltage_now) past.push(t("tele.underVoltage"));
  if (th.throttled_occurred && !th.throttled_now) past.push(t("tele.throttled"));
  if (th.freq_capped_occurred && !th.freq_capped_now) past.push(t("tele.freqCappedPast"));
  return { now, past };
}

/** Board health, refreshed every 5 s while visible (FR: live telemetry). */
export function TelemetryView({ session, active }: { session: Session; active: boolean }) {
  const { t } = useT();
  const [tel, setTel] = useState<Telemetry | null>(null);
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
          setTel(v);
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

  if (!tel)
    return (
      <div className="telemetry">
        {error ? <p className="error">{error}</p> : <p className="empty">{t("tele.collecting")}</p>}
      </div>
    );

  const power = powerProblems(tel, t);
  const board = tel.board ?? session.board;
  const pi = board?.family.kind === "raspberryPi" ? board.family.model : null;
  const supply =
    pi === "pi5" || pi === "pi500" || pi === "cm5"
      ? t("tele.supplyPi5")
      : pi === "pi4" || pi === "pi400" || pi === "cm4"
        ? t("tele.supplyPi4")
        : pi
          ? t("tele.supplySmall")
          : t("tele.supplyOther");
  const memUsed =
    tel.mem_total_kb && tel.mem_available_kb != null
      ? tel.mem_total_kb - tel.mem_available_kb
      : null;

  return (
    <div className="telemetry">
      <div className="tele-head">
        <div>
          <div className="tele-model">
            {board && <span className="board-icon">{boardIcon(board)}</span>}
            {tel.model || board?.label || t("tele.unknownBoard")}
          </div>
          <div className="muted">
            {tel.os} · {tel.kernel} · {tel.arch}
          </div>
        </div>
        <div className="muted">
          {updated && t("tele.updated", { time: updated.toLocaleTimeString() })}
        </div>
      </div>

      {power.now.length > 0 && (
        <div className="notice error">{t("tele.now", { list: power.now.join(", "), supply })}</div>
      )}
      {power.now.length === 0 && power.past.length > 0 && (
        <div className="notice warn">{t("tele.past", { list: power.past.join(", ") })}</div>
      )}

      <div className="tiles">
        <div className="tile">
          <div className="tile-label">{t("tele.temp")}</div>
          <div className="tile-value">
            {tel.temp_c != null ? `${tel.temp_c.toFixed(1)} °C` : "—"}
          </div>
          {tel.temp_c != null && <Meter value={tel.temp_c} max={90} warn={70} bad={80} />}
        </div>
        <div className="tile">
          <div className="tile-label">{t("tele.cpu")}</div>
          <div className="tile-value">
            {tel.cpu_usage_pct != null ? `${Math.round(tel.cpu_usage_pct)}%` : "—"}
          </div>
          {tel.cpu_usage_pct != null && (
            <Meter value={tel.cpu_usage_pct} max={100} warn={70} bad={90} />
          )}
          <div className="muted">
            {t("tele.cores", { count: tel.cpu_count ?? "?", mhz: tel.cpu_freq_mhz ?? "?" })}
            {tel.load && ` · LA ${tel.load.map((l) => l.toFixed(2)).join(" ")}`}
          </div>
        </div>
        <div className="tile">
          <div className="tile-label">{t("tele.memory")}</div>
          <div className="tile-value">
            {memUsed != null && tel.mem_total_kb
              ? t("tele.gb", { used: kbToGb(memUsed), total: kbToGb(tel.mem_total_kb) })
              : "—"}
          </div>
          {memUsed != null && tel.mem_total_kb && (
            <Meter
              value={memUsed}
              max={tel.mem_total_kb}
              warn={tel.mem_total_kb * 0.8}
              bad={tel.mem_total_kb * 0.92}
            />
          )}
        </div>
        <div className="tile">
          <div className="tile-label">{t("tele.disk")}</div>
          <div className="tile-value">
            {tel.disk_used_kb != null && tel.disk_total_kb
              ? t("tele.gb", { used: kbToGb(tel.disk_used_kb), total: kbToGb(tel.disk_total_kb) })
              : "—"}
          </div>
          {tel.disk_used_kb != null && tel.disk_total_kb && (
            <Meter
              value={tel.disk_used_kb}
              max={tel.disk_total_kb}
              warn={tel.disk_total_kb * 0.8}
              bad={tel.disk_total_kb * 0.95}
            />
          )}
        </div>
        <div className="tile">
          <div className="tile-label">{t("tele.wifi")}</div>
          <div className="tile-value">
            {tel.wifi_signal_dbm != null
              ? t("tele.dbm", { value: tel.wifi_signal_dbm })
              : t("tele.none")}
          </div>
          {tel.wifi_signal_dbm != null && (
            <Meter value={-tel.wifi_signal_dbm} max={90} warn={67} bad={75} />
          )}
          <div className="muted">{tel.wifi_connection}</div>
        </div>
        <div className="tile">
          <div className="tile-label">{t("tele.fanUptime")}</div>
          <div className="tile-value">
            {tel.fan_rpm != null ? t("tele.rpm", { value: tel.fan_rpm }) : "—"}
          </div>
          <div className="muted">
            {tel.uptime_s != null && t("tele.uptime", { hours: (tel.uptime_s / 3600).toFixed(1) })}
          </div>
        </div>
        {(tel.gpu_pct != null || tel.power_mw != null) && (
          <div className="tile">
            <div className="tile-label">{t("tele.gpuPower")}</div>
            <div className="tile-value">{tel.gpu_pct != null ? `GPU ${tel.gpu_pct}%` : "—"}</div>
            {tel.gpu_pct != null && <Meter value={tel.gpu_pct} max={100} warn={80} bad={95} />}
            <div className="muted">
              {tel.power_mw != null && t("tele.watts", { w: (tel.power_mw / 1000).toFixed(1) })}
              {tel.power_mode && ` · ${t("tele.powerMode", { mode: tel.power_mode })}`}
            </div>
          </div>
        )}
      </div>
      {tel.thermal.length > 1 && (
        <div className="muted small">
          {t("tele.zones")}{" "}
          {tel.thermal.map(([name, c]) => `${name} ${c.toFixed(1)} °C`).join(" · ")}
        </div>
      )}
      <div className="muted">{t("tele.addresses", { list: tel.ip_addresses.join(", ") })}</div>
      {error && <p className="error">{error}</p>}
      <HistoryCharts profileId={session.info.profileId} />
    </div>
  );
}
