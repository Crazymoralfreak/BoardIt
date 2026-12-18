import { useCallback, useEffect, useRef, useState } from "react";
import { errorOf } from "../api";
import { useT, type TKey } from "../i18n";
import type { ViewProps } from "../views";
import { useBoardActions } from "./actions";
import { boardApi } from "./api";

interface Status {
  docker: boolean;
  dockerRunning: boolean;
  nodered: boolean;
  noderedRunning: boolean;
  mosquitto: boolean;
  tailscale: boolean;
  rpiConnect: boolean;
  homeassistant: string | null;
  pihole: string | null;
  grafana: string | null;
  portainer: string | null;
}
interface Container {
  id: string;
  name: string;
  image: string;
  state: string;
  status: string;
  ports: string;
}

/** Catalog apps: how to tell they are there, and which port their web panel uses. */
const CATALOG: { id: string; installed: (s: Status) => boolean; port?: number; https?: boolean }[] =
  [
    { id: "docker", installed: (s) => s.docker },
    { id: "nodered", installed: (s) => s.nodered, port: 1880 },
    { id: "mosquitto", installed: (s) => s.mosquitto },
    { id: "homeassistant", installed: (s) => s.homeassistant != null, port: 8123 },
    { id: "pihole", installed: (s) => s.pihole != null, port: 8081 },
    { id: "grafana", installed: (s) => s.grafana != null, port: 3000 },
    { id: "portainer", installed: (s) => s.portainer != null, port: 9443, https: true },
    { id: "tailscale", installed: (s) => s.tailscale },
    { id: "rpi-connect", installed: (s) => s.rpiConnect },
  ];

/** App catalog, Docker containers and access from outside the home network. */
export function AppsView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const { run, stream, dialogs } = useBoardActions(session);
  const [status, setStatus] = useState<Status | null>(null);
  const [containers, setContainers] = useState<Container[] | null>(null);
  const [connect, setConnect] = useState<{ installed: boolean; status?: string } | null>(null);
  const [log, setLog] = useState<{ title: string; text: string; task: number | null } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const logRef = useRef<HTMLPreElement>(null);

  const refresh = useCallback(
    () =>
      Promise.all([
        run<Status>("apps.status").then((v) => v && setStatus(v)),
        run<{ installed: boolean; containers: Container[] }>("docker.list")
          .then((v) => v && setContainers(v.installed ? v.containers : null))
          .catch(() => setContainers(null)),
        run<{ installed: boolean; status?: string }>("connect.status").then(
          (v) => v && setConnect(v),
        ),
      ]).catch((e) => setError(errorOf(e).message)),
    [run],
  );

  useEffect(() => {
    if (active && status === null) void refresh();
  }, [active, status, refresh]);

  useEffect(() => {
    logRef.current?.scrollTo(0, logRef.current.scrollHeight);
  }, [log?.text]);

  const streamLog = async (
    title: string,
    recipe: string,
    params: Record<string, string>,
    confirmText?: string,
  ) => {
    setError(null);
    setBusy(recipe);
    const task = await stream(
      recipe,
      params,
      (m) => {
        if (m.type === "text")
          setLog((l) => (l ? { ...l, text: (l.text + m.data + "\n").slice(-60000) } : l));
        if (m.type === "end") {
          setLog((l) =>
            l
              ? {
                  ...l,
                  task: null,
                  text:
                    l.text +
                    (m.code === 0
                      ? `\n✓ ${t("apps.done")}\n`
                      : `\n✗ ${m.error ?? t("apps.failed", { code: String(m.code) })}\n`),
                }
              : l,
          );
          setBusy(null);
          void refresh();
        }
      },
      { title, text: confirmText },
    ).catch((e) => {
      setError(errorOf(e).message);
      return null;
    });
    if (task == null) setBusy(null);
    else setLog({ title, text: "", task });
  };

  const openPanel = async (port: number, https?: boolean) => {
    try {
      const f = await boardApi.forward(id, port);
      await boardApi.openUrl(https ? f.url.replace("http://", "https://") : f.url);
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const dockerAction = (name: string, action: string) =>
    run(
      "docker.action",
      { name, action },
      { title: t("apps.dockerConfirm", { action: t(`apps.do.${action}` as TKey), name }) },
    )
      .then(() => refresh())
      .catch((e) => setError(errorOf(e).message));

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {error && <div className="banner error">{error}</div>}

      <section className="sys-card">
        <h3>{t("apps.catalog")}</h3>
        <p className="muted small">{t("apps.catalogHint")}</p>
        {!status ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <div className="apps-grid">
            {CATALOG.map((a) => {
              const installed = a.installed(status);
              return (
                <div key={a.id} className="apps-card">
                  <b>{t(`apps.${a.id}.name` as TKey)}</b>
                  <p className="muted small">{t(`apps.${a.id}.desc` as TKey)}</p>
                  <div className="row">
                    {installed ? (
                      <span className="badge ok">{t("apps.installed")}</span>
                    ) : (
                      <button
                        disabled={busy != null}
                        onClick={() =>
                          void streamLog(
                            t("apps.installTitle", { name: t(`apps.${a.id}.name` as TKey) }),
                            "apps.install",
                            { app: a.id },
                            t("apps.installText"),
                          )
                        }
                      >
                        {t("apps.install")}
                      </button>
                    )}
                    {installed && a.port && (
                      <button className="ghost" onClick={() => void openPanel(a.port!, a.https)}>
                        {t("apps.open", { port: a.port })}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {log && (
        <section className="sys-card">
          <h3>{log.title}</h3>
          <pre ref={logRef} className="log-box">
            {log.text || t("apps.starting")}
          </pre>
          <div className="row">
            {log.task != null ? (
              <button onClick={() => log.task != null && void boardApi.stop(id, log.task)}>
                {t("common.stop")}
              </button>
            ) : (
              <button onClick={() => setLog(null)}>{t("common.close")}</button>
            )}
          </div>
        </section>
      )}

      <section className="sys-card">
        <h3>{t("apps.docker")}</h3>
        {containers === null ? (
          <p className="muted">{status?.docker ? t("apps.dockerNoAccess") : t("apps.noDocker")}</p>
        ) : containers.length === 0 ? (
          <p className="muted">{t("apps.noContainers")}</p>
        ) : (
          <table className="board-table">
            <thead>
              <tr>
                <th>{t("apps.ctrName")}</th>
                <th>{t("apps.ctrImage")}</th>
                <th>{t("apps.ctrState")}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {containers.map((c) => (
                <tr key={c.id}>
                  <td>
                    <span className={c.state === "running" ? "dot ok" : "dot"} aria-hidden />{" "}
                    {c.name}
                  </td>
                  <td className="muted small">{c.image}</td>
                  <td className="small">
                    {c.status}
                    {c.ports && <div className="muted">{c.ports}</div>}
                  </td>
                  <td className="row">
                    {c.state === "running" ? (
                      <>
                        <button
                          className="ghost"
                          onClick={() => void dockerAction(c.name, "restart")}
                        >
                          {t("apps.do.restart")}
                        </button>
                        <button className="ghost" onClick={() => void dockerAction(c.name, "stop")}>
                          {t("apps.do.stop")}
                        </button>
                      </>
                    ) : (
                      <button className="ghost" onClick={() => void dockerAction(c.name, "start")}>
                        {t("apps.do.start")}
                      </button>
                    )}
                    <button
                      className="ghost"
                      onClick={() =>
                        void streamLog(t("apps.logsTitle", { name: c.name }), "docker.logs", {
                          name: c.name,
                        })
                      }
                    >
                      {t("apps.logs")}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section className="sys-card">
        <h3>{t("apps.remote")}</h3>
        <p className="muted small">{t("apps.remoteHint")}</p>
        <h4>Raspberry Pi Connect</h4>
        {!connect ? (
          <p className="muted">{t("common.loading")}</p>
        ) : !connect.installed ? (
          <p className="muted">{t("apps.connectMissing")}</p>
        ) : (
          <>
            <pre className="log-box short">{connect.status}</pre>
            <div className="row">
              {(["on", "off"] as const).map((a) => (
                <button
                  key={a}
                  onClick={() =>
                    void run(
                      "connect.toggle",
                      { action: a },
                      { title: t(`apps.connect.${a}` as TKey) },
                    )
                      .then(() => refresh())
                      .catch((e) => setError(errorOf(e).message))
                  }
                >
                  {t(`apps.connect.${a}` as TKey)}
                </button>
              ))}
            </div>
            <p className="muted small">{t("apps.connectSignin")}</p>
          </>
        )}
        <h4>Tailscale</h4>
        <p className="muted small">
          {status?.tailscale ? t("apps.tailscaleOn") : t("apps.tailscaleOff")}
        </p>
      </section>
    </div>
  );
}
