import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { errorOf } from "../api";
import { useT } from "../i18n";
import { useEscape } from "../ui/useEscape";

interface Grant {
  token: string;
  mode: "view" | "control";
  label: string;
  expiresMs: number;
}
interface Client {
  id: number;
  addr: string;
  agent: string;
  mode: string;
  label: string;
  sinceMs: number;
}
interface Status {
  running: boolean;
  port: number;
  address: string | null;
  grants: Grant[];
  clients: Client[];
}
interface Link {
  url: string;
  qrSvg: string;
  grant: Grant;
}

const PORT = 8766;

/** Shared access and the phone remote: a short-lived link to a web panel in the local network. */
export function ShareDialog({ onClose }: { onClose: () => void }) {
  const { t } = useT();
  useEscape(onClose);
  const [st, setSt] = useState<Status | null>(null);
  const [mode, setMode] = useState<"view" | "control">("view");
  const [minutes, setMinutes] = useState(30);
  const [label, setLabel] = useState("");
  const [link, setLink] = useState<Link | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [now, setNow] = useState(0);

  const load = useCallback(() => invoke<Status>("share_status").then(setSt, () => {}), []);
  useEffect(() => {
    void Promise.resolve().then(load);
    const un = listen("share:changed", () => void load());
    const clock = () => setNow(Date.now());
    void Promise.resolve().then(clock);
    const timer = window.setInterval(clock, 15_000);
    return () => {
      void un.then((f) => f());
      window.clearInterval(timer);
    };
  }, [load]);

  const fail = (e: unknown) => setNote(errorOf(e).message);
  const start = () => invoke<Status>("share_start", { port: PORT }).then(setSt, fail);
  const stop = () => invoke("share_stop").then(() => setLink(null), fail);
  const create = () =>
    invoke<Link>("share_grant", { mode, minutes, label }).then((l) => {
      setLink(l);
      setNote(null);
    }, fail);

  const left = (ms: number) => Math.max(0, Math.round((ms - now) / 60_000));

  return (
    <div className="modal-backdrop">
      <div className="modal wide">
        <h2>{t("share.title")}</h2>
        <p className="muted small">{t("share.hint")}</p>
        {st && !st.running && (
          <div className="row">
            <button className="primary" onClick={() => void start()}>
              {t("share.start")}
            </button>
            <span className="muted small">{t("share.firewall")}</span>
          </div>
        )}
        {st?.running && (
          <>
            <p className="muted small">
              {t("share.running", { addr: `${st.address ?? "?"}:${st.port}` })}
            </p>
            <div className="row">
              <select value={mode} onChange={(e) => setMode(e.target.value as "view" | "control")}>
                <option value="view">{t("share.view")}</option>
                <option value="control">{t("share.control")}</option>
              </select>
              <select value={minutes} onChange={(e) => setMinutes(Number(e.target.value))}>
                {[10, 30, 60, 240].map((m) => (
                  <option key={m} value={m}>
                    {t("share.minutes", { n: m })}
                  </option>
                ))}
              </select>
              <input
                placeholder={t("share.label")}
                value={label}
                onChange={(e) => setLabel(e.target.value)}
              />
              <button className="primary" onClick={() => void create()}>
                {t("share.create")}
              </button>
            </div>
            {mode === "control" && <p className="banner warn">{t("share.controlWarn")}</p>}
            {link && (
              <div className="row" style={{ alignItems: "flex-start" }}>
                <div className="share-qr" dangerouslySetInnerHTML={{ __html: link.qrSvg }} />
                <div className="grow">
                  <p>{t("share.scan")}</p>
                  <p className="share-url">{link.url}</p>
                  <button
                    onClick={() => void writeText(link.url).then(() => setNote(t("share.copied")))}
                  >
                    {t("share.copy")}
                  </button>
                </div>
              </div>
            )}

            <h3>{t("share.links")}</h3>
            {st.grants.length === 0 && <p className="muted">{t("share.noLinks")}</p>}
            {st.grants.map((g) => (
              <div key={g.token} className="row">
                <span className="grow">
                  {g.mode === "control" ? t("share.control") : t("share.view")}
                  {g.label && ` · ${g.label}`}
                  <span className="muted small">
                    {" "}
                    · {t("share.left", { n: left(g.expiresMs) })}
                  </span>
                </span>
                <button onClick={() => void invoke("share_revoke", { token: g.token })}>
                  {t("share.revoke")}
                </button>
              </div>
            ))}

            <h3>{t("share.devices")}</h3>
            {st.clients.length === 0 && <p className="muted">{t("share.noDevices")}</p>}
            {st.clients.map((c) => (
              <div key={c.id} className="row">
                <span className="grow">
                  {c.agent} · <span className="mono">{c.addr}</span>
                  {c.label && ` · ${c.label}`}
                </span>
                <span className="muted small">
                  {c.mode === "control" ? t("share.control") : t("share.view")}
                </span>
              </div>
            ))}
          </>
        )}
        {note && <p className="notice">{note}</p>}
        <div className="actions">
          {st?.running && (
            <>
              <button onClick={() => void invoke("share_kick_all")}>{t("share.kickAll")}</button>
              <button onClick={() => void stop()}>{t("share.stop")}</button>
            </>
          )}
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
      </div>
    </div>
  );
}
