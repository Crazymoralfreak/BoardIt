import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useT } from "../i18n";

interface Peer {
  name: string;
  dnsName: string;
  ip: string | null;
  online: boolean;
}

/** Linux machines from the user's tailnet (Tailscale on this computer). Hidden without one. */
export function TailnetList({ onConnect }: { onConnect: (host: string) => void }) {
  const { t } = useT();
  const [peers, setPeers] = useState<Peer[]>([]);

  useEffect(() => {
    let alive = true;
    const load = () =>
      invoke<Peer[]>("tailscale_peers").then(
        (p) => alive && setPeers(p),
        () => {},
      );
    void load();
    const timer = setInterval(load, 60_000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, []);

  if (peers.length === 0) return null;
  return (
    <section className="group">
      <h2>{t("home.tailnet")}</h2>
      <p className="muted small">{t("home.tailnetHint")}</p>
      {peers.map((p) => (
        <div key={p.dnsName || p.name} className="card tailnet-card">
          <div>
            <b>{p.name}</b>
            <div className="muted small">
              {[p.dnsName, p.ip].filter(Boolean).join(" · ")}
              {!p.online && ` · ${t("home.offline")}`}
            </div>
          </div>
          <button disabled={!p.online} onClick={() => onConnect(p.dnsName || p.ip || p.name)}>
            {t("common.connect")}
          </button>
        </div>
      ))}
    </section>
  );
}
