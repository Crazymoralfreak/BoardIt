import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { useBoardActions } from "./actions";
import { boardApi } from "./api";

interface Ping {
  host: string;
  ok: boolean;
  loss: number;
  rtt: string;
  dns: boolean;
  gateway: string;
}
interface Link {
  latencyMs: number[];
  downMbps: number;
  upMbps: number;
}
interface CecPort {
  dev: string;
  physical: string | null;
  connected: boolean;
  tv: { name?: string; power?: string } | null;
}
interface Bt {
  mac: string;
  name: string | null;
  rssi: number | null;
  paired: boolean;
  connected: boolean;
  trusted: boolean;
  icon: string | null;
}
interface Ai {
  hailo: {
    pcie: boolean;
    device: boolean;
    tool: boolean;
    firmware: string | null;
    arch: string | null;
  };
  imx500: boolean;
  packages: string[];
  demos: string[];
}

const median = (a: number[]) => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)] ?? 0;

/** Network, HDMI-CEC, Bluetooth and AI hardware of the board. */
export function PeripheralsView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const { run, stream, dialogs } = useBoardActions(session);
  const [note, setNote] = useState<string | null>(null);
  const fail = (e: unknown) => setNote(errorOf(e).message);

  // ---- Network ----
  const [ping, setPing] = useState<Ping | null>(null);
  const [host, setHost] = useState("1.1.1.1");
  const [link, setLink] = useState<Link | null>(null);
  const [linkBusy, setLinkBusy] = useState(false);
  const [mac, setMac] = useState<string | null>(null);
  const [share, setShare] = useState(false);

  useEffect(() => {
    void api.profiles().then(
      (l) => setMac(l.find((p) => p.id === session.info.profileId)?.mac ?? null),
      () => {},
    );
  }, [session.info.profileId]);

  const doPing = () => boardApi.run<Ping>(id, "net.ping", { host }).then(setPing, fail);
  const doLink = async () => {
    setLinkBusy(true);
    setLink(null);
    try {
      setLink(await invoke<Link>("net_link_test", { id }));
    } catch (e) {
      fail(e);
    } finally {
      setLinkBusy(false);
    }
  };

  // ---- CEC ----
  const [cec, setCec] = useState<{ tool: boolean; ports: CecPort[] } | null>(null);
  const loadCec = useCallback(
    () => boardApi.run<{ tool: boolean; ports: CecPort[] }>(id, "cec.status").then(setCec, fail),
    [id],
  );
  const cecDo = (action: string, dev: string) =>
    run(
      "cec.action",
      { action, dev },
      { title: t("periph.cecAsk", { action: t(`periph.cec.${action}` as never) }) },
    ).catch(fail);

  // ---- Bluetooth ----
  const [bt, setBt] = useState<Bt[] | null>(null);
  const [btBusy, setBtBusy] = useState(false);
  const [btLog, setBtLog] = useState("");
  const scan = async () => {
    setBtBusy(true);
    try {
      setBt(await boardApi.run<Bt[]>(id, "bt.scan", { seconds: 8 }));
    } catch (e) {
      fail(e);
    } finally {
      setBtBusy(false);
    }
  };
  const btDo = async (action: string, d: Bt) => {
    try {
      const v = await run<{ text?: string } | string>(
        "bt.action",
        { action, mac: d.mac },
        {
          title: t("periph.btAsk", {
            action: t(`periph.bt.${action}` as never),
            name: d.name ?? d.mac,
          }),
        },
      );
      if (v !== null) setBtLog(typeof v === "string" ? v : (v.text ?? ""));
      void scan();
    } catch (e) {
      fail(e);
    }
  };

  // ---- AI ----
  const [ai, setAi] = useState<Ai | null>(null);
  const [aiLog, setAiLog] = useState("");
  const loadAi = useCallback(() => boardApi.run<Ai>(id, "ai.status").then(setAi, fail), [id]);
  const installAi = (pkg: string) => {
    setAiLog("");
    void stream(
      "ai.install",
      { package: pkg },
      (m) => {
        if (m.type === "text") setAiLog((l) => (l + m.data + "\n").slice(-20000));
        if (m.type === "end") void loadAi();
      },
      { title: t("periph.aiInstallAsk", { pkg }), text: t("periph.aiInstallText") },
    ).catch(fail);
  };

  useEffect(() => {
    if (!active) return;
    void Promise.resolve().then(() => {
      if (!cec) void loadCec();
      if (!ai) void loadAi();
    });
  }, [active, cec, ai, loadCec, loadAi]);

  const ms = (s: string) => s.split("/")[1];

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {note && (
        <p className="notice" onClick={() => setNote(null)}>
          {note}
        </p>
      )}

      <section className="sys-card">
        <h3>{t("periph.net")}</h3>
        <div className="row">
          <button disabled={linkBusy} onClick={() => void doLink()}>
            {linkBusy ? t("periph.measuring") : t("periph.linkTest")}
          </button>
          {link && (
            <span>
              {t("periph.linkResult", {
                ms: median(link.latencyMs).toFixed(1),
                down: link.downMbps.toFixed(0),
                up: link.upMbps.toFixed(0),
              })}
            </span>
          )}
        </div>
        <div className="row">
          <input value={host} onChange={(e) => setHost(e.target.value)} />
          <button onClick={() => void doPing()}>{t("periph.ping")}</button>
          {ping && (
            <span className={ping.ok ? "" : "error"}>
              {ping.ok
                ? t("periph.pingOk", { ms: ms(ping.rtt) ?? "?", loss: String(ping.loss) })
                : t("periph.pingFail", { loss: String(ping.loss) })}{" "}
              · DNS {ping.dns ? "✓" : "✗"}
            </span>
          )}
        </div>
        <div className="row">
          <button
            disabled={!mac}
            title={mac ? undefined : t("periph.noMac")}
            onClick={() =>
              void invoke("net_wake", { mac }).then(
                () => setNote(t("periph.wolSent", { mac: mac ?? "" })),
                fail,
              )
            }
          >
            {t("periph.wol")}
          </button>
          <span className="muted small">{t("periph.wolNote")}</span>
        </div>
        <button className="ghost" onClick={() => setShare((v) => !v)}>
          {t("periph.share")} {share ? "▴" : "▾"}
        </button>
        {share && (
          <div className="muted small">
            <p>{t("periph.shareIntro")}</p>
            <ul>
              <li>{t("periph.shareWin")}</li>
              <li>{t("periph.shareMac")}</li>
              <li>{t("periph.shareLinux")}</li>
            </ul>
            <p>{t("periph.shareCheck")}</p>
          </div>
        )}
      </section>

      <section className="sys-card">
        <div className="row">
          <h3 className="grow">HDMI-CEC</h3>
          <button className="ghost" onClick={() => void loadCec()}>
            {t("common.refresh")}
          </button>
        </div>
        {cec && !cec.tool && <p className="muted">{t("periph.noCecTool")}</p>}
        {cec?.ports.map((p) => (
          <div key={p.dev} className="row">
            <span className="mono">{p.dev}</span>
            {p.connected ? (
              <>
                <span className="grow">
                  {p.tv?.name ?? t("periph.tv")} {p.tv?.power ? `· ${p.tv.power}` : ""}
                </span>
                {["on", "standby", "input", "volup", "voldown", "mute"].map((a) => (
                  <button key={a} onClick={() => void cecDo(a, p.dev)}>
                    {t(`periph.cec.${a}` as never)}
                  </button>
                ))}
              </>
            ) : (
              <span className="muted grow">{t("periph.noTv")}</span>
            )}
          </div>
        ))}
      </section>

      <section className="sys-card">
        <div className="row">
          <h3 className="grow">Bluetooth</h3>
          <button disabled={btBusy} onClick={() => void scan()}>
            {btBusy ? t("periph.scanning") : t("periph.scan")}
          </button>
        </div>
        {bt && bt.length === 0 && <p className="muted">{t("periph.btNone")}</p>}
        {bt && bt.length > 0 && (
          <table className="board-table">
            <tbody>
              {bt.map((d) => (
                <tr key={d.mac}>
                  <td>
                    {d.name ?? <span className="muted">{t("periph.unnamed")}</span>}
                    <div className="muted small mono">{d.mac}</div>
                  </td>
                  <td className="muted small">{d.icon ?? ""}</td>
                  <td className="num">{d.rssi != null ? `${d.rssi} dBm` : ""}</td>
                  <td className="small">
                    {d.connected ? t("periph.btConnected") : d.paired ? t("periph.btPaired") : ""}
                  </td>
                  <td className="actions">
                    {!d.paired && (
                      <button onClick={() => void btDo("pair", d)}>{t("periph.bt.pair")}</button>
                    )}
                    {d.paired && !d.connected && (
                      <button onClick={() => void btDo("connect", d)}>
                        {t("periph.bt.connect")}
                      </button>
                    )}
                    {d.connected && (
                      <button onClick={() => void btDo("disconnect", d)}>
                        {t("periph.bt.disconnect")}
                      </button>
                    )}
                    {d.paired && !d.trusted && (
                      <button className="ghost" onClick={() => void btDo("trust", d)}>
                        {t("periph.bt.trust")}
                      </button>
                    )}
                    {d.paired && (
                      <button className="ghost" onClick={() => void btDo("remove", d)}>
                        {t("periph.bt.remove")}
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {btLog && <pre className="log-box">{btLog}</pre>}
      </section>

      <section className="sys-card">
        <div className="row">
          <h3 className="grow">{t("periph.ai")}</h3>
          <button className="ghost" onClick={() => void loadAi()}>
            {t("common.refresh")}
          </button>
        </div>
        {ai && (
          <>
            <p>
              Hailo:{" "}
              {ai.hailo.pcie
                ? t("periph.hailoFound", {
                    arch: ai.hailo.arch ?? "?",
                    fw: ai.hailo.firmware ?? "?",
                  })
                : t("periph.notFound")}
              {ai.hailo.pcie && !ai.hailo.device && ` · ${t("periph.noDriver")}`}
            </p>
            <p>AI Camera (IMX500): {ai.imx500 ? t("periph.found") : t("periph.notFound")}</p>
            <p className="muted small">
              {t("periph.aiPackages", { list: ai.packages.join(", ") || "—" })}
            </p>
            <div className="row">
              {ai.hailo.pcie && !ai.packages.includes("hailo-all") && (
                <button onClick={() => installAi("hailo-all")}>
                  {t("periph.install", { pkg: "hailo-all" })}
                </button>
              )}
              {ai.imx500 && !ai.packages.includes("imx500-all") && (
                <button onClick={() => installAi("imx500-all")}>
                  {t("periph.install", { pkg: "imx500-all" })}
                </button>
              )}
            </div>
            {ai.demos.length > 0 && (
              <p className="muted small">{t("periph.demos", { list: ai.demos.join(", ") })}</p>
            )}
            {!ai.hailo.pcie && !ai.imx500 && <p className="muted small">{t("periph.aiNone")}</p>}
          </>
        )}
        {aiLog && <pre className="log-box">{aiLog}</pre>}
      </section>
    </div>
  );
}
