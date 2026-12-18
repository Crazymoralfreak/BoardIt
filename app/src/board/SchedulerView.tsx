import { useCallback, useEffect, useRef, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { useBoardActions } from "./actions";
import { boardApi } from "./api";
import { describe, toCron, validCron, type Every } from "./schedule";

interface Job {
  id?: string;
  title?: string;
  schedule: string;
  command: string;
  enabled: boolean;
  lastRun?: string | null;
  lastCode?: number | null;
}
interface Timer {
  unit: string;
  activates: string;
  next: number | null;
  last: number | null;
}
interface Sched {
  jobs: Job[];
  timers: Timer[];
}

const when = (us: number | null) => (us ? new Date(us / 1000).toLocaleString() : "—");

/** Scheduled jobs: the crontab in plain words, with run history; systemd timers below. */
export function SchedulerView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const { run, stream, dialogs } = useBoardActions(session);
  const days = t("sched.dayNames").split(",");
  const [data, setData] = useState<Sched | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [title, setTitle] = useState("");
  const [command, setCommand] = useState("");
  const [every, setEvery] = useState<Every>({ kind: "daily", hour: 7, minute: 0 });
  const [log, setLog] = useState<{ id: string; text: string } | null>(null);
  const [task, setTask] = useState<number | null>(null);
  const logRef = useRef<HTMLPreElement>(null);

  const refresh = useCallback(
    () =>
      run<Sched>("sched.list").then(
        (d) => d && setData(d),
        (e) => setError(errorOf(e).message),
      ),
    [run],
  );
  useEffect(() => {
    if (active && !data) void refresh();
  }, [active, data, refresh]);
  useEffect(() => {
    logRef.current?.scrollTo(0, logRef.current.scrollHeight);
  }, [log]);

  const cron = toCron(every);
  const ok = title.trim() !== "" && command.trim() !== "" && validCron(cron);
  const say = (c: string) => {
    const d = describe(c, days);
    return t(d.key, d.params);
  };

  const add = async () => {
    setError(null);
    try {
      const r = await run<{ ok: boolean }>(
        "sched.add",
        { title: title.trim(), schedule: cron, command: command.trim() },
        { title: t("sched.addConfirm"), text: `${say(cron)}\n\n${command.trim()}` },
      );
      if (r) {
        setAdding(false);
        setTitle("");
        setCommand("");
        void refresh();
      }
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const change = async (j: Job, action: "remove" | "enable" | "disable") => {
    if (!j.id) return;
    try {
      const r = await run(
        "sched.change",
        { id: j.id, action },
        { title: t(`sched.${action}Confirm`, { title: j.title ?? "" }) },
      );
      if (r) void refresh();
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const runNow = async (j: Job) => {
    if (!j.id) return;
    const jid = j.id;
    setLog({ id: jid, text: "" });
    const tk = await stream(
      "sched.run",
      { id: jid },
      (m) => {
        if (m.type === "text")
          setLog((l) => (l && l.id === jid ? { ...l, text: l.text + m.data + "\n" } : l));
        if (m.type === "end") {
          setTask(null);
          void refresh();
        }
      },
      { title: t("sched.runConfirm", { title: j.title ?? "" }) },
    ).catch((e) => {
      setError(errorOf(e).message);
      return null;
    });
    setTask(tk);
  };

  const showLog = async (j: Job) => {
    if (!j.id) return;
    const text = await run<string>("sched.log", { id: j.id }).catch(() => "");
    setLog({ id: j.id, text: typeof text === "string" ? text : String(text ?? "") });
  };

  const hm = (h: number, m: number, set: (h: number, m: number) => void) => (
    <input
      type="time"
      value={`${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`}
      onChange={(e) => {
        const [a, b] = e.target.value.split(":").map(Number);
        if (!Number.isNaN(a) && !Number.isNaN(b)) set(a, b);
      }}
    />
  );

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {error && <div className="banner error">{error}</div>}
      <section className="sys-card">
        <div className="row">
          <h3 className="grow">{t("sched.jobs")}</h3>
          <button className="ghost" onClick={() => void refresh()}>
            {t("common.refresh")}
          </button>
          <button className="primary" onClick={() => setAdding((a) => !a)}>
            {t("sched.add")}
          </button>
        </div>
        {adding && (
          <div className="sched-form">
            <label>
              {t("sched.title")}
              <input
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                placeholder={t("sched.titleHint")}
              />
            </label>
            <label>
              {t("sched.when")}
              <select
                value={every.kind}
                onChange={(e) => {
                  const k = e.target.value as Every["kind"];
                  setEvery(
                    k === "daily"
                      ? { kind: k, hour: 7, minute: 0 }
                      : k === "weekly"
                        ? { kind: k, days: [1], hour: 7, minute: 0 }
                        : k === "hourly"
                          ? { kind: k, minute: 0 }
                          : k === "minutes"
                            ? { kind: k, n: 15 }
                            : k === "reboot"
                              ? { kind: k }
                              : { kind: "custom", cron },
                  );
                }}
              >
                {(["daily", "weekly", "hourly", "minutes", "reboot", "custom"] as const).map(
                  (k) => (
                    <option key={k} value={k}>
                      {t(`sched.kind.${k}`)}
                    </option>
                  ),
                )}
              </select>
              {every.kind === "daily" &&
                hm(every.hour, every.minute, (h, m) => setEvery({ ...every, hour: h, minute: m }))}
              {every.kind === "weekly" && (
                <>
                  <span className="days">
                    {[1, 2, 3, 4, 5, 6, 0].map((d) => (
                      <label key={d} className="check">
                        <input
                          type="checkbox"
                          checked={every.days.includes(d)}
                          onChange={(e) =>
                            setEvery({
                              ...every,
                              days: e.target.checked
                                ? [...every.days, d]
                                : every.days.filter((x) => x !== d),
                            })
                          }
                        />
                        {days[d]}
                      </label>
                    ))}
                  </span>
                  {hm(every.hour, every.minute, (h, m) =>
                    setEvery({ ...every, hour: h, minute: m }),
                  )}
                </>
              )}
              {every.kind === "hourly" && (
                <input
                  type="number"
                  min={0}
                  max={59}
                  className="narrow"
                  value={every.minute}
                  onChange={(e) =>
                    setEvery({
                      kind: "hourly",
                      minute: Math.max(0, Math.min(59, Number(e.target.value))),
                    })
                  }
                  aria-label={t("sched.minute")}
                />
              )}
              {every.kind === "minutes" && (
                <select
                  value={every.n}
                  onChange={(e) => setEvery({ kind: "minutes", n: Number(e.target.value) })}
                >
                  {[1, 2, 5, 10, 15, 20, 30].map((n) => (
                    <option key={n} value={n}>
                      {t("sched.everyN", { n })}
                    </option>
                  ))}
                </select>
              )}
              {every.kind === "custom" && (
                <input
                  value={every.cron}
                  onChange={(e) => setEvery({ kind: "custom", cron: e.target.value })}
                  placeholder="0 7 * * 1-5"
                />
              )}
            </label>
            <p className="muted small">
              {validCron(cron) ? `${say(cron)} · ${cron}` : t("sched.badCron")}
            </p>
            <label>
              {t("sched.command")}
              <textarea
                rows={3}
                value={command}
                onChange={(e) => setCommand(e.target.value)}
                placeholder="python3 ~/backup.py"
              />
            </label>
            <div className="row end">
              <button onClick={() => setAdding(false)}>{t("common.cancel")}</button>
              <button className="primary" disabled={!ok} onClick={() => void add()}>
                {t("common.save")}
              </button>
            </div>
          </div>
        )}
        {!data ? (
          <p className="muted">{t("common.loading")}</p>
        ) : data.jobs.length === 0 ? (
          <p className="muted">{t("sched.none")}</p>
        ) : (
          <table className="board-table">
            <tbody>
              {data.jobs.map((j, i) => (
                <tr key={j.id ?? i} className={j.enabled ? "" : "off"}>
                  <td>
                    <b>{j.title || t("sched.untitled")}</b>
                    <div className="muted small">
                      {say(j.schedule)}
                      {!j.enabled && ` · ${t("sched.paused")}`}
                    </div>
                    <code className="small">{j.command}</code>
                  </td>
                  <td className="small">
                    {j.lastRun ? (
                      <>
                        {j.lastRun} {j.lastCode === 0 ? "✓" : `✗ ${j.lastCode ?? ""}`}
                      </>
                    ) : j.id ? (
                      <span className="muted">{t("sched.notYet")}</span>
                    ) : (
                      <span className="muted">{t("sched.foreign")}</span>
                    )}
                  </td>
                  <td className="actions">
                    {j.id && (
                      <>
                        <button disabled={task != null} onClick={() => void runNow(j)}>
                          {t("sched.runNow")}
                        </button>
                        <button className="ghost" onClick={() => void showLog(j)}>
                          {t("sched.log")}
                        </button>
                        <button
                          className="ghost"
                          onClick={() => void change(j, j.enabled ? "disable" : "enable")}
                        >
                          {j.enabled ? t("sched.pause") : t("sched.resume")}
                        </button>
                        <button className="ghost danger" onClick={() => void change(j, "remove")}>
                          {t("common.delete")}
                        </button>
                      </>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {log && (
          <div>
            <div className="row">
              <span className="grow muted small">{t("sched.logOf", { id: log.id })}</span>
              {task != null && (
                <button onClick={() => void boardApi.stop(id, task)}>{t("common.stop")}</button>
              )}
              <button className="ghost" onClick={() => setLog(null)}>
                {t("common.close")}
              </button>
            </div>
            <pre ref={logRef} className="log-box">
              {log.text || t("sched.emptyLog")}
            </pre>
          </div>
        )}
      </section>

      <section className="sys-card">
        <h3>{t("sched.timers")}</h3>
        <p className="muted small">{t("sched.timersHint")}</p>
        {data && (
          <table className="board-table">
            <tbody>
              {data.timers.map((x) => (
                <tr key={x.unit}>
                  <td>
                    <b>{x.unit.replace(/\.timer$/, "")}</b>
                    <div className="muted small">{x.activates}</div>
                  </td>
                  <td className="small">
                    {t("sched.next")}: {when(x.next)}
                    <br />
                    <span className="muted">
                      {t("sched.last")}: {when(x.last)}
                    </span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
