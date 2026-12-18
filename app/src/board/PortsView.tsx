import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { boardApi, type Forward, type Port } from "./api";

/** What the board listens on, and web panels opened through an SSH tunnel. */
export function PortsView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const [ports, setPorts] = useState<Port[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [forwards, setForwards] = useState<Map<number, Forward>>(new Map());
  const [shown, setShown] = useState<number | null>(null);
  const [custom, setCustom] = useState("");

  const load = useCallback(async () => {
    try {
      setPorts(await boardApi.run<Port[]>(id, "ports.list"));
      setError(null);
    } catch (e) {
      setError(errorOf(e).message);
    }
  }, [id]);

  useEffect(() => {
    if (!active || ports !== null) return;
    boardApi
      .run<Port[]>(id, "ports.list")
      .then(setPorts)
      .catch((e) => setError(errorOf(e).message));
  }, [active, ports, id]);

  // Tunnels end with the view.
  useEffect(
    () => () => {
      setForwards((cur) => {
        cur.forEach((f) => void boardApi.stop(id, f.task).catch(() => {}));
        return cur;
      });
    },
    [id],
  );

  const open = async (port: number): Promise<Forward | null> => {
    const have = forwards.get(port);
    if (have) return have;
    try {
      const f = await boardApi.forward(id, port);
      setForwards((cur) => new Map(cur).set(port, f));
      return f;
    } catch (e) {
      setError(errorOf(e).message);
      return null;
    }
  };

  const close = async (port: number) => {
    const f = forwards.get(port);
    if (!f) return;
    await boardApi.stop(id, f.task).catch(() => {});
    setForwards((cur) => {
      const next = new Map(cur);
      next.delete(port);
      return next;
    });
    if (shown === port) setShown(null);
  };

  const view = shown !== null ? forwards.get(shown) : undefined;

  return (
    <div className="board-view">
      <div className="row board-bar">
        <span className="muted small">{t("ports.intro")}</span>
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault();
            const n = Number(custom);
            if (n >= 1 && n <= 65535) void open(n).then((f) => f && setShown(n));
          }}
        >
          <input
            className="ports-custom"
            placeholder={t("ports.other")}
            inputMode="numeric"
            value={custom}
            onChange={(e) => setCustom(e.target.value.replace(/\D/g, "").slice(0, 5))}
          />
          <button type="submit" disabled={!custom}>
            {t("ports.open")}
          </button>
        </form>
        <button onClick={() => void load()}>{t("common.refresh")}</button>
      </div>
      {error && <div className="banner error">{error}</div>}
      <div className={view ? "ports-split" : "board-scroll"}>
        <div className="board-scroll">
          <table className="board-table">
            <thead>
              <tr>
                <th>{t("ports.port")}</th>
                <th>{t("ports.what")}</th>
                <th>{t("ports.program")}</th>
                <th>{t("ports.reach")}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {(ports ?? []).map((p) => {
                const f = forwards.get(p.port);
                return (
                  <tr key={p.port} className={shown === p.port ? "on" : ""}>
                    <td className="mono">{p.port}</td>
                    <td>{p.name ?? ""}</td>
                    <td className="muted">{p.program ?? ""}</td>
                    <td className="muted">{p.local ? t("ports.onlyBoard") : t("ports.network")}</td>
                    <td className="board-actions">
                      {p.web && (
                        <button
                          className="primary"
                          onClick={() => void open(p.port).then((x) => x && setShown(p.port))}
                        >
                          {t("ports.show")}
                        </button>
                      )}
                      {p.web && (
                        <button
                          onClick={() =>
                            void open(p.port).then((x) => x && void boardApi.openUrl(x.url))
                          }
                        >
                          {t("ports.browser")}
                        </button>
                      )}
                      {!p.web && !f && (
                        <button onClick={() => void open(p.port)}>{t("ports.tunnel")}</button>
                      )}
                      {f && (
                        <>
                          <span className="mono small" title={t("ports.tunnelHint")}>
                            127.0.0.1:{f.localPort}
                          </span>
                          <button onClick={() => void close(p.port)}>{t("ports.close")}</button>
                        </>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        {view && (
          <div className="ports-web">
            <div className="row board-bar">
              <span className="mono small">{view.url}</span>
              <button onClick={() => void boardApi.openUrl(view.url)}>{t("ports.browser")}</button>
              <button onClick={() => setShown(null)}>{t("common.close")}</button>
            </div>
            <iframe title={view.url} src={view.url} />
          </div>
        )}
      </div>
    </div>
  );
}
