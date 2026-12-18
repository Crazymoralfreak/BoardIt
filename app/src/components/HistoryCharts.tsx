import { useEffect, useRef, useState } from "react";
import { api, type Sample } from "../api";
import { useT } from "../i18n";

type Range = 3600 | 21600 | 86400;
type Measure = "temp" | "cpu" | "mem";

const MEASURES: { key: Measure; unit: string; max: number }[] = [
  { key: "temp", unit: "°C", max: 90 },
  { key: "cpu", unit: "%", max: 100 },
  { key: "mem", unit: "%", max: 100 },
];

const H = 96;
const PAD = { l: 34, r: 8, t: 8, b: 18 };

function clock(t: number, withDate: boolean) {
  const d = new Date(t * 1000);
  return withDate
    ? d.toLocaleString([], { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" })
    : d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

/** One measure over time: a single 2px line, recessive grid, crosshair + tooltip. */
function Chart({
  samples,
  measure,
  from,
  to,
  width,
  hover,
  onHover,
  limit,
  title,
}: {
  samples: Sample[];
  measure: (typeof MEASURES)[number];
  from: number;
  to: number;
  width: number;
  hover: number | null;
  onHover: (t: number | null) => void;
  limit?: number;
  title: string;
}) {
  const w = Math.max(width, 200);
  const x = (t: number) => PAD.l + ((t - from) / Math.max(1, to - from)) * (w - PAD.l - PAD.r);
  const y = (v: number) =>
    PAD.t + (1 - Math.min(v, measure.max) / measure.max) * (H - PAD.t - PAD.b);
  const pts = samples.filter((s) => s[measure.key] != null);
  // Break the line where samples are missing for more than a minute.
  let d = "";
  let prev = 0;
  for (const s of pts) {
    const cmd = !d || s.t - prev > 60 ? "M" : "L";
    d += `${cmd}${x(s.t).toFixed(1)},${y(s[measure.key] as number).toFixed(1)}`;
    prev = s.t;
  }
  const near =
    hover == null
      ? null
      : pts.reduce<Sample | null>(
          (best, s) => (!best || Math.abs(s.t - hover) < Math.abs(best.t - hover) ? s : best),
          null,
        );
  const ticks = [0, measure.max / 2, measure.max];
  const flags = samples.filter((s) => s.uv || s.thr);
  return (
    <figure className="hist-chart">
      <figcaption>
        <span>{title}</span>
        {near && (
          <span className="hist-read">
            {clock(near.t, to - from > 6 * 3600)} ·{" "}
            <b>
              {(near[measure.key] as number).toFixed(measure.key === "temp" ? 1 : 0)} {measure.unit}
            </b>
          </span>
        )}
      </figcaption>
      <svg
        width="100%"
        height={H}
        viewBox={`0 0 ${w} ${H}`}
        role="img"
        aria-label={title}
        onPointerMove={(e) => {
          const r = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
          const px = ((e.clientX - r.left) / r.width) * w;
          const t = from + ((px - PAD.l) / (w - PAD.l - PAD.r)) * (to - from);
          onHover(t >= from && t <= to ? t : null);
        }}
        onPointerLeave={() => onHover(null)}
      >
        {ticks.map((v) => (
          <g key={v}>
            <line className="hist-grid" x1={PAD.l} x2={w - PAD.r} y1={y(v)} y2={y(v)} />
            <text className="hist-axis" x={PAD.l - 4} y={y(v) + 3} textAnchor="end">
              {v}
            </text>
          </g>
        ))}
        <text className="hist-axis" x={PAD.l} y={H - 4}>
          {clock(from, to - from > 6 * 3600)}
        </text>
        <text className="hist-axis" x={w - PAD.r} y={H - 4} textAnchor="end">
          {clock(to, to - from > 6 * 3600)}
        </text>
        {limit != null && (
          <line className="hist-limit" x1={PAD.l} x2={w - PAD.r} y1={y(limit)} y2={y(limit)} />
        )}
        {flags.map((s) => (
          <line
            key={s.t}
            className="hist-flag"
            x1={x(s.t)}
            x2={x(s.t)}
            y1={H - PAD.b}
            y2={H - PAD.b + 5}
          />
        ))}
        <path className="hist-line" d={d} />
        {near && (
          <>
            <line className="hist-cross" x1={x(near.t)} x2={x(near.t)} y1={PAD.t} y2={H - PAD.b} />
            <circle className="hist-dot" cx={x(near.t)} cy={y(near[measure.key] as number)} r={4} />
          </>
        )}
      </svg>
    </figure>
  );
}

/** Temperature, CPU and memory of a saved board over the last hour, 6 or 24 hours. */
export function HistoryCharts({ profileId }: { profileId: string }) {
  const { t } = useT();
  const [alertTemp, setAlertTemp] = useState<number | undefined>();
  useEffect(() => {
    api
      .settingsGet()
      .then((s) => setAlertTemp(s.alerts.enabled ? s.alerts.tempC : undefined))
      .catch(() => {});
  }, []);
  const [range, setRange] = useState<Range>(3600);
  const [samples, setSamples] = useState<Sample[]>([]);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  const [hover, setHover] = useState<number | null>(null);
  const [table, setTable] = useState(false);
  const [width, setWidth] = useState(600);
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let stop = false;
    const load = () =>
      api
        .history(profileId, range, 400)
        .then((s) => {
          if (stop) return;
          setSamples(s);
          setNow(Math.floor(Date.now() / 1000));
        })
        .catch(() => {});
    void load();
    const timer = setInterval(load, 10_000);
    return () => {
      stop = true;
      clearInterval(timer);
    };
  }, [profileId, range]);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  if (!profileId) return null;
  const from = now - range;
  const flagged = samples.some((s) => s.uv || s.thr);
  return (
    <section className="hist" ref={host}>
      <div className="hist-head">
        <h3>{t("hist.title")}</h3>
        <div className="seg">
          {([3600, 21600, 86400] as Range[]).map((r) => (
            <button key={r} className={r === range ? "on" : ""} onClick={() => setRange(r)}>
              {t(r === 3600 ? "hist.h1" : r === 6 * 3600 ? "hist.h6" : "hist.h24")}
            </button>
          ))}
        </div>
        <label className="check">
          <input type="checkbox" checked={table} onChange={(e) => setTable(e.target.checked)} />
          {t("hist.table")}
        </label>
      </div>
      {samples.length < 2 ? (
        <p className="muted">{t("hist.empty")}</p>
      ) : table ? (
        <div className="hist-table">
          <table className="board-table">
            <thead>
              <tr>
                <th>{t("hist.time")}</th>
                <th>{t("hist.temp")}</th>
                <th>{t("hist.cpu")}</th>
                <th>{t("hist.mem")}</th>
                <th>{t("hist.power")}</th>
              </tr>
            </thead>
            <tbody>
              {[...samples].reverse().map((s) => (
                <tr key={s.t}>
                  <td>{clock(s.t, range > 6 * 3600)}</td>
                  <td>{s.temp?.toFixed(1) ?? "—"}</td>
                  <td>{s.cpu?.toFixed(0) ?? "—"}</td>
                  <td>{s.mem?.toFixed(0) ?? "—"}</td>
                  <td>{s.uv ? t("hist.uv") : s.thr ? t("hist.thr") : ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <div className="hist-grid-charts">
          {MEASURES.map((m) => (
            <Chart
              key={m.key}
              samples={samples}
              measure={m}
              from={from}
              to={now}
              width={width}
              hover={hover}
              onHover={setHover}
              limit={m.key === "temp" ? alertTemp : undefined}
              title={t(m.key === "temp" ? "hist.temp" : m.key === "cpu" ? "hist.cpu" : "hist.mem")}
            />
          ))}
        </div>
      )}
      {flagged && !table && <p className="muted hist-note">▲ {t("hist.flagNote")}</p>}
    </section>
  );
}
