import { useCallback, useEffect, useRef, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { boardApi, type Proc, type Service } from "./api";
import { useBoardActions } from "./actions";

type Tab = "services" | "journal" | "processes";
type Enabled = "enabled" | "disabled" | "static" | "masked";
const ENABLED: Enabled[] = ["enabled", "disabled", "static", "masked"];

/** Services, the system journal and processes of the board. */
export function ServicesView({ session, active }: ViewProps) {
  const { t } = useT();
  const [tab, setTab] = useState<Tab>("services");
  const [unit, setUnit] = useState("");
  const actions = useBoardActions(session);
  return (
    <div className="board-view">
      <div className="seg board-tabs">
        {(["services", "journal", "processes"] as Tab[]).map((k) => (
          <button key={k} className={tab === k ? "on" : ""} onClick={() => setTab(k)}>
            {t(`svc.tab.${k}`)}
          </button>
        ))}
      </div>
      {tab === "services" && (
        <Services
          {...{ session, active }}
          run={actions.run}
          onJournal={(u) => {
            setUnit(u);
            setTab("journal");
          }}
        />
      )}
      {tab === "journal" && <Journal session={session} unit={unit} setUnit={setUnit} />}
      {tab === "processes" && <Processes {...{ session, active }} run={actions.run} />}
      {actions.dialogs}
    </div>
  );
}

type Run = ReturnType<typeof useBoardActions>["run"];

function Services({
  session,
  active,
  run,
  onJournal,
}: ViewProps & { run: Run; onJournal: (unit: string) => void }) {
  const { t } = useT();
  const [list, setList] = useState<Service[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [running, setRunning] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await boardApi.run<Service[]>(session.info.id, "services.list"));
      setError(null);
    } catch (e) {
      setError(errorOf(e).message);
    }
  }, [session]);

  useEffect(() => {
    if (!active || list !== null) return;
    boardApi
      .run<Service[]>(session.info.id, "services.list")
      .then(setList)
      .catch((e) => setError(errorOf(e).message));
  }, [active, list, session]);

  const act = async (s: Service, action: "start" | "stop" | "restart" | "enable" | "disable") => {
    setBusy(s.unit);
    try {
      const done = await run(
        "service.action",
        { unit: s.unit, action },
        {
          title: t(`svc.ask.${action}`, { unit: s.unit }),
          text: s.unit === "ssh.service" ? t("svc.sshWarn") : undefined,
        },
      );
      if (done !== null) await load();
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(null);
    }
  };

  const q = filter.trim().toLowerCase();
  const shown = (list ?? []).filter(
    (s) =>
      (!running || s.active === "active") &&
      (!q || s.unit.toLowerCase().includes(q) || s.description.toLowerCase().includes(q)),
  );

  return (
    <>
      <div className="row board-bar">
        <input
          placeholder={t("svc.filter")}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <label className="check">
          <input type="checkbox" checked={running} onChange={(e) => setRunning(e.target.checked)} />
          {t("svc.onlyActive")}
        </label>
        <span className="muted small">
          {list ? t("svc.count", { n: shown.length, total: list.length }) : t("common.loading")}
        </span>
        <button onClick={() => void load()}>{t("common.refresh")}</button>
      </div>
      {error && <div className="banner error">{error}</div>}
      <div className="board-scroll">
        <table className="board-table">
          <thead>
            <tr>
              <th>{t("svc.unit")}</th>
              <th>{t("svc.state")}</th>
              <th>{t("svc.boot")}</th>
              <th>{t("svc.description")}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {shown.map((s) => (
              <tr key={s.unit}>
                <td className="mono">{s.unit.replace(/\.service$/, "")}</td>
                <td>
                  <span
                    className={`dot ${s.active === "active" ? "ok" : s.active === "failed" ? "bad" : ""}`}
                  />
                  {s.active === "active"
                    ? t(`svc.sub.${s.sub === "running" ? "running" : "exited"}`)
                    : t(`svc.active.${s.active === "failed" ? "failed" : "inactive"}`)}
                </td>
                <td className="muted">
                  {s.enabled
                    ? t(
                        `svc.enabled.${ENABLED.includes(s.enabled as Enabled) ? (s.enabled as Enabled) : "other"}`,
                      )
                    : ""}
                </td>
                <td className="muted ellipsis" title={s.description}>
                  {s.description}
                </td>
                <td className="board-actions">
                  {s.active === "active" ? (
                    <>
                      <button disabled={busy !== null} onClick={() => void act(s, "restart")}>
                        {t("svc.restart")}
                      </button>
                      <button disabled={busy !== null} onClick={() => void act(s, "stop")}>
                        {t("svc.stop")}
                      </button>
                    </>
                  ) : (
                    <button disabled={busy !== null} onClick={() => void act(s, "start")}>
                      {t("svc.start")}
                    </button>
                  )}
                  {s.enabled === "enabled" && (
                    <button disabled={busy !== null} onClick={() => void act(s, "disable")}>
                      {t("svc.disable")}
                    </button>
                  )}
                  {s.enabled === "disabled" && (
                    <button disabled={busy !== null} onClick={() => void act(s, "enable")}>
                      {t("svc.enable")}
                    </button>
                  )}
                  <button onClick={() => onJournal(s.unit)}>{t("svc.log")}</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

const MAX_LINES = 3000;

function Journal({
  session,
  unit,
  setUnit,
}: {
  session: ViewProps["session"];
  unit: string;
  setUnit: (u: string) => void;
}) {
  const { t } = useT();
  const [lines, setLines] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [follow, setFollow] = useState(true);
  const [draft, setDraft] = useState(unit);
  const box = useRef<HTMLPreElement>(null);
  const stick = useRef(true);

  useEffect(() => {
    if (!follow) return;
    let task: number | null = null;
    let stopped = false;
    boardApi
      .stream(session.info.id, "journal.follow", { unit, lines: 300 }, (m) => {
        if (m.type === "text") {
          setLines((cur) => {
            const next = cur.concat(m.data.replace(/\n$/, "").split("\n"));
            return next.length > MAX_LINES ? next.slice(next.length - MAX_LINES) : next;
          });
        } else if (m.type === "end" && m.error) setError(m.error);
      })
      .then((id) => {
        if (stopped) void boardApi.stop(session.info.id, id);
        else task = id;
      })
      .catch((e) => setError(errorOf(e).message));
    return () => {
      stopped = true;
      if (task !== null) void boardApi.stop(session.info.id, task);
    };
  }, [session, unit, follow]);

  useEffect(() => {
    const el = box.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [lines]);

  return (
    <>
      <form
        className="row board-bar"
        onSubmit={(e) => {
          e.preventDefault();
          setLines([]);
          setError(null);
          setUnit(draft.trim());
        }}
      >
        <input
          placeholder={t("svc.journalUnit")}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
        />
        <button type="submit">{t("svc.show")}</button>
        <label className="check">
          <input type="checkbox" checked={follow} onChange={(e) => setFollow(e.target.checked)} />
          {t("svc.follow")}
        </label>
        <span className="muted small">{unit ? unit : t("svc.wholeSystem")}</span>
        <button type="button" onClick={() => setLines([])}>
          {t("svc.clear")}
        </button>
      </form>
      {error && <div className="banner error">{error}</div>}
      <pre
        ref={box}
        className="board-log"
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 30;
        }}
      >
        {lines.join("\n")}
      </pre>
    </>
  );
}

const fmtTime = (s: number) => {
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m ${s % 60}s`;
};

function Processes({ session, active, run }: ViewProps & { run: Run }) {
  const { t } = useT();
  const [list, setList] = useState<Proc[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!active) return;
    let stop = false;
    const tick = async () => {
      try {
        const v = await boardApi.run<Proc[]>(session.info.id, "processes.list");
        if (!stop) {
          setList(v);
          setError(null);
        }
      } catch (e) {
        if (!stop) setError(errorOf(e).message);
      }
    };
    void tick();
    const timer = setInterval(() => void tick(), 3000);
    return () => {
      stop = true;
      clearInterval(timer);
    };
  }, [session, active]);

  const kill = async (p: Proc, signal: string) => {
    try {
      await run(
        "process.kill",
        { pid: p.pid, signal },
        {
          title: t(signal === "KILL" ? "svc.askKill" : "svc.askTerm", { name: p.name, pid: p.pid }),
        },
      );
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  return (
    <>
      {error && <div className="banner error">{error}</div>}
      <div className="board-scroll">
        <table className="board-table">
          <thead>
            <tr>
              <th>PID</th>
              <th>{t("svc.user")}</th>
              <th>CPU %</th>
              <th>{t("svc.mem")} %</th>
              <th>{t("svc.time")}</th>
              <th>{t("svc.command")}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {list.map((p) => (
              <tr key={p.pid}>
                <td className="mono">{p.pid}</td>
                <td>{p.user}</td>
                <td className="num">{p.cpu.toFixed(1)}</td>
                <td className="num">{p.mem.toFixed(1)}</td>
                <td className="muted">{fmtTime(p.seconds)}</td>
                <td className="mono ellipsis" title={p.args}>
                  {p.args}
                </td>
                <td className="board-actions">
                  <button onClick={() => void kill(p, "TERM")}>{t("svc.term")}</button>
                  <button className="danger" onClick={() => void kill(p, "KILL")}>
                    {t("svc.kill")}
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
