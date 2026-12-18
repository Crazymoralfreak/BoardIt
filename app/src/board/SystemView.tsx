import { useCallback, useEffect, useRef, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { boardApi, type AptStatus } from "./api";
import { RtcCard } from "./RtcCard";
import { JetsonPowerCard } from "./JetsonPowerCard";
import { SecurityCard } from "./SecurityCard";
import { ProtectCard } from "./ProtectCard";
import { useBoardActions } from "./actions";

const ago = (
  s: number,
  t: (k: "sys.agoH" | "sys.agoD" | "sys.agoM", p: { n: number }) => string,
) =>
  s >= 86400
    ? t("sys.agoD", { n: Math.floor(s / 86400) })
    : s >= 3600
      ? t("sys.agoH", { n: Math.floor(s / 3600) })
      : t("sys.agoM", { n: Math.max(1, Math.floor(s / 60)) });

/** Power (reboot, shutdown) and OS updates. */
export function SystemView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const actions = useBoardActions(session);
  const [apt, setApt] = useState<AptStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [log, setLog] = useState<string>("");
  const [running, setRunning] = useState<string | null>(null);
  const [showAll, setShowAll] = useState(false);
  const box = useRef<HTMLPreElement>(null);

  const load = useCallback(async () => {
    try {
      setApt(await boardApi.run<AptStatus>(id, "apt.status"));
    } catch (e) {
      setError(errorOf(e).message);
    }
  }, [id]);

  useEffect(() => {
    if (!active || apt) return;
    boardApi
      .run<AptStatus>(id, "apt.status")
      .then(setApt)
      .catch((e) => setError(errorOf(e).message));
  }, [active, apt, id]);

  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [log]);

  const power = async (recipe: "power.reboot" | "power.shutdown") => {
    setError(null);
    try {
      const done = await actions.run(
        recipe,
        {},
        {
          title: t(recipe === "power.reboot" ? "sys.askReboot" : "sys.askShutdown", {
            name: session.info.title,
          }),
          text: t(recipe === "power.reboot" ? "sys.rebootText" : "sys.shutdownText"),
        },
      );
      if (done !== null && recipe === "power.reboot") session.markReboot();
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const apt_ = async (recipe: "apt.refresh" | "apt.upgrade") => {
    setError(null);
    setLog("");
    try {
      const task = await actions.stream(
        recipe,
        {},
        (m) => {
          if (m.type === "text") setLog((cur) => (cur + m.data).slice(-200_000));
          else if (m.type === "end") {
            setRunning(null);
            if (m.code !== 0) setError(m.error || t("sys.aptFailed"));
            void load();
          }
        },
        recipe === "apt.upgrade"
          ? {
              title: t("sys.askUpgrade", { n: apt?.packages.length ?? 0 }),
              text: t("sys.upgradeText"),
            }
          : { title: t("sys.askRefresh") },
      );
      if (task !== null) setRunning(recipe);
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const pk = apt?.packages ?? [];
  return (
    <div className="board-view board-scroll">
      {error && <div className="banner error">{error}</div>}
      <section className="sys-card">
        <h3>{t("sys.power")}</h3>
        <p className="muted small">{t("sys.powerHint")}</p>
        <div className="row">
          <button onClick={() => void power("power.reboot")}>{t("sys.reboot")}</button>
          <button className="danger" onClick={() => void power("power.shutdown")}>
            {t("sys.shutdown")}
          </button>
        </div>
      </section>
      <section className="sys-card">
        <h3>{t("sys.updates")}</h3>
        {!apt ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <>
            <p>
              {pk.length === 0
                ? t("sys.upToDate")
                : t("sys.available", { n: pk.length, s: apt.security })}
              {apt.listsAgeS !== null && (
                <span className="muted small">
                  {" "}
                  · {t("sys.checked", { when: ago(apt.listsAgeS, t) })}
                </span>
              )}
            </p>
            {apt.rebootRequired && <p className="notice warn">{t("sys.rebootRequired")}</p>}
            <div className="row">
              <button disabled={running !== null} onClick={() => void apt_("apt.refresh")}>
                {running === "apt.refresh" ? t("sys.refreshing") : t("sys.refresh")}
              </button>
              <button
                className="primary"
                disabled={running !== null || pk.length === 0}
                onClick={() => void apt_("apt.upgrade")}
              >
                {running === "apt.upgrade" ? t("sys.upgrading") : t("sys.upgrade")}
              </button>
              {pk.length > 0 && (
                <button onClick={() => setShowAll(!showAll)}>
                  {showAll ? t("sys.hideList") : t("sys.showList")}
                </button>
              )}
            </div>
            {showAll && (
              <table className="board-table">
                <tbody>
                  {pk.map((p) => (
                    <tr key={p.name}>
                      <td className="mono">{p.name}</td>
                      <td className="muted">{p.version}</td>
                      <td>
                        {p.security ? (
                          <span className="badge warn">{t("sys.security")}</span>
                        ) : null}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </>
        )}
        {log && (
          <pre ref={box} className="board-log sys-log">
            {log}
          </pre>
        )}
      </section>
      <RtcCard session={session} />
      {session.board?.capabilities.nvpmodel && <JetsonPowerCard session={session} />}
      <ProtectCard session={session} />
      <SecurityCard session={session} />
      {actions.dialogs}
    </div>
  );
}
