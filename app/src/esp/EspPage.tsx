import { useCallback, useEffect, useRef, useState } from "react";
import { open as openDialog, save } from "@tauri-apps/plugin-dialog";
import { documentDir, join as joinLocal } from "@tauri-apps/api/path";
import { ask } from "../components/dialogs";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { errorOf } from "../api";
import { boardApi } from "../board/api";
import { useT } from "../i18n";
import {
  CHIP_LABEL,
  espApi,
  hex,
  mb,
  type ChipInfo,
  type Crash,
  type EspChip,
  type EspPin,
  type EspPort,
  type FlashProgress,
  type Entry,
  type NetDevice,
  type Problem,
  type Project,
  type SavedEsp,
} from "./api";
import {
  fileSafe,
  followPort,
  locate,
  normalizeMac,
  reloadSavedEsp,
  setSavedEsp,
  useSavedEsp,
  type LostPort,
} from "./saved";

type Tab = "monitor" | "firmware" | "files" | "gpio" | "build";
const TABS: Tab[] = ["monitor", "firmware", "files", "gpio", "build"];
const BAUDS = [115200, 9600, 57600, 74880, 230400, 460800, 921600];

/** Ports the user already agreed to open in this run of BoardIt. */
const agreed = new Set<string>();

/** ESP boards on this computer's USB and on the network. */
export function EspPage({
  visible,
  open,
}: {
  visible: boolean;
  /** A port the Boards page asked to show (`n` changes on every request). */
  open?: { port: string; n: number } | null;
}) {
  const { t } = useT();
  const [ports, setPorts] = useState<EspPort[] | null>(null);
  const [port, setPort] = useState("");
  const [net, setNet] = useState<NetDevice[] | null>(null);
  const [netBusy, setNetBusy] = useState(false);
  const [device, setDevice] = useState<NetDevice | null>(null);
  const [tab, setTab] = useState<Tab>("monitor");
  const [chip, setChip] = useState<EspChip | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useSavedEsp();
  const located = locate(saved, ports ?? []);

  useEffect(() => {
    if (visible) reloadSavedEsp();
  }, [visible]);

  const [opened, setOpened] = useState<number | null>(null);
  if (open && open.n !== opened) {
    setOpened(open.n);
    setDevice(null);
    setChip(null);
    setPort(open.port);
  }

  const seen = useRef<string[]>([]);
  const portRef = useRef(port);
  const locatedRef = useRef(located);
  /** The last time the page followed a board to a new port: from where to where. */
  const hop = useRef<{ from: string; to: string } | null>(null);
  useEffect(() => {
    portRef.current = port;
    locatedRef.current = located;
  });
  const attach = useCallback((id: string, port: string) => {
    void espApi
      .editSaved(id, { kind: "attachPort", port })
      .then(setSavedEsp)
      .catch(() => {});
  }, []);
  const lost = useRef<LostPort | null>(null);
  const [waiting, setWaiting] = useState<string | null>(null);
  /** The last chip read; it follows the board when the board changes port. */
  const [chipInfo, setChipInfo] = useState<{ port: string; info: ChipInfo } | null>(null);
  /** Counts the moves: the Flash tab starts clean after one (old hints no longer apply). */
  const [hops, setHops] = useState(0);
  const refresh = useCallback(() => {
    void espApi.ports().then((p) => {
      const r = followPort(
        {
          cur: portRef.current,
          seen: seen.current,
          lost: lost.current,
          boardOf: (name) => locatedRef.current.byPort.get(name)?.board.id,
        },
        p,
        Date.now(),
      );
      seen.current = p.map((x) => x.name);
      lost.current = r.lost;
      setWaiting(r.lost?.port ?? null);
      setPorts(p);
      setPort(r.port);
      if (r.hop) {
        const h = r.hop;
        hop.current = h;
        setHops((n) => n + 1);
        setChipInfo((c) => (c && c.port === h.from ? { ...c, port: h.to } : c));
        // A saved board keeps both of its ports (its program's and its bootloader's).
        const mine = r.hop.board;
        if (mine) attach(mine, r.hop.to);
      }
    });
  }, [attach]);
  /** Saving a board right after following it also keeps the port it came from. */
  const onSaved = (list: SavedEsp[]) => {
    setSaved(list);
    const h = hop.current;
    if (!h) return;
    const b = list.find((x) => x.ports[0] === h.to);
    if (b && !b.ports.includes(h.from)) attach(b.id, h.from);
  };

  useEffect(() => {
    if (!visible) return;
    refresh();
    const id = window.setInterval(refresh, 3000);
    return () => window.clearInterval(id);
  }, [visible, refresh]);

  const searchNet = async () => {
    setNetBusy(true);
    try {
      setNet(await espApi.net(3000));
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setNetBusy(false);
    }
  };

  /** Opening the port can restart the board: ask once per port. */
  const consent: Consent = async (p, what) => {
    if (agreed.has(p)) return true;
    const ok = await ask(what?.text ?? t("esp.openWarn", { port: p }), {
      title: what?.title ?? t("esp.title"),
      kind: "warning",
    });
    if (ok) agreed.add(p);
    return ok;
  };

  const current = ports?.find((p) => p.name === port) ?? null;

  return (
    <div className="esp-page">
      <aside className="esp-side">
        <div className="row">
          <h3 className="grow">{t("esp.usb")}</h3>
          <button className="ghost" onClick={refresh} title={t("common.refresh")}>
            ⟳
          </button>
        </div>
        {ports?.length === 0 && <p className="muted small">{t("esp.noPorts")}</p>}
        {ports?.map((p) => (
          <button
            key={p.name}
            className={`esp-item ${p.name === port && !device ? "on" : ""}`}
            onClick={() => {
              setDevice(null);
              if (p.name !== port) setChip(null);
              setPort(p.name);
            }}
          >
            <b>{located.byPort.get(p.name)?.board.name ?? p.name}</b>
            <span className="muted small">
              {located.byPort.has(p.name) ? `${p.name} · ` : ""}
              {p.certain ? t("esp.nativeUsb") : t(`esp.adapter.${p.adapter}`)}
              {p.product ? ` · ${p.product}` : ""}
            </span>
          </button>
        ))}
        <div className="row" style={{ marginTop: 12 }}>
          <h3 className="grow">{t("esp.network")}</h3>
          <button className="ghost" onClick={() => void searchNet()} disabled={netBusy}>
            {netBusy ? t("esp.searching") : t("esp.search")}
          </button>
        </div>
        {net === null && <p className="muted small">{t("esp.netHint")}</p>}
        {net?.length === 0 && <p className="muted small">{t("esp.netNone")}</p>}
        {net?.map((d) => (
          <button
            key={d.host + d.kind}
            className={`esp-item ${device === d ? "on" : ""}`}
            onClick={() => setDevice(d)}
          >
            <b>{d.name}</b>
            <span className="muted small">
              {t(`esp.kind.${d.kind}`)} · {d.addresses[0] ?? d.host}
            </span>
          </button>
        ))}
      </aside>

      <section className="esp-main">
        {error && (
          <div className="notice error" onClick={() => setError(null)}>
            {error}
          </div>
        )}
        {device ? (
          <NetCard device={device} />
        ) : ports === null ? (
          <p className="muted">{t("common.loading")}</p>
        ) : waiting && !current ? (
          <div className="sys-card">
            <h3>{t("esp.waiting.title", { port: waiting })}</h3>
            <p className="muted">{t("esp.waiting.text")}</p>
          </div>
        ) : !current ? (
          <div className="sys-card">
            <h3>{t("esp.title")}</h3>
            <p>{t("esp.intro")}</p>
            <p className="muted small">{t("esp.introDrivers")}</p>
          </div>
        ) : (
          <>
            <div className="row">
              <h2 className="grow">
                {located.byPort.get(current.name)?.board.name ?? current.name}
                {located.byPort.has(current.name) && (
                  <span className="muted"> · {current.name}</span>
                )}
                {chip && <span className="muted"> · {CHIP_LABEL[chip]}</span>}
              </h2>
              <div className="seg">
                {TABS.map((k) => (
                  <button key={k} className={tab === k ? "on" : ""} onClick={() => setTab(k)}>
                    {t(`esp.tab.${k}`)}
                  </button>
                ))}
              </div>
            </div>
            {!located.byPort.has(current.name) && (
              <AttachRow port={current.name} saved={saved} onSaved={setSaved} />
            )}
            {/* The monitor stays mounted so its link and log survive tab switches. */}
            <div style={{ display: tab === "monitor" ? "contents" : "none" }}>
              <Monitor
                key={current.name}
                port={current.name}
                consent={consent}
                nativeUsb={current.adapter === "espressifUsb"}
              />
            </div>
            {tab === "firmware" && (
              <Firmware
                key={hops}
                port={current.name}
                info={chipInfo?.port === current.name ? chipInfo.info : null}
                onInfo={(info) => setChipInfo({ port: current.name, info })}
                saved={saved}
                onSaved={onSaved}
                nativeUsb={current.adapter === "espressifUsb"}
                consent={consent}
                onChip={setChip}
              />
            )}
            {tab === "files" && <Files port={current.name} consent={consent} onChip={setChip} />}
            {tab === "gpio" && (
              <Gpio port={current.name} consent={consent} chip={chip} onChip={setChip} />
            )}
            {tab === "build" && <Build port={current.name} chip={chip} />}
          </>
        )}
      </section>
    </div>
  );
}

/**
 * Asks once per port before opening it (an open resets most boards). `what` replaces the
 * question for an action that says more precisely what will happen.
 */
type Consent = (port: string, what?: { text: string; title: string }) => Promise<boolean>;

function Monitor({
  port,
  consent,
  nativeUsb,
}: {
  port: string;
  consent: Consent;
  /** The chip's own USB: RTS does not reach EN, so MicroPython is restarted over its REPL. */
  nativeUsb: boolean;
}) {
  const { t } = useT();
  const host = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const log = useRef("");
  const [baud, setBaud] = useState(115200);
  const [linked, setLinked] = useState(false);
  const [crashes, setCrashes] = useState<Crash[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const tm = new Terminal({ fontFamily: '"Cascadia Mono", Consolas, monospace', fontSize: 13 });
    const fit = new FitAddon();
    tm.loadAddon(fit);
    tm.open(el);
    fit.fit();
    term.current = tm;
    const ro = new ResizeObserver(() => fit.fit());
    ro.observe(el);
    const d = tm.onData((data) => void espApi.send(port, data).catch(() => {}));
    return () => {
      d.dispose();
      ro.disconnect();
      tm.dispose();
      term.current = null;
      void espApi.close(port);
    };
  }, [port]);

  const connect = async () => {
    setError(null);
    if (!(await consent(port))) return;
    try {
      await espApi.open(port, baud, (e) => {
        if (e.kind === "data") {
          log.current = (log.current + e.data).slice(-300_000);
          term.current?.write(e.data);
          if (e.data.includes("Backtrace:")) {
            void espApi.crashes(log.current).then(setCrashes);
          }
        } else {
          setLinked(false);
          if (e.error) setError(e.error);
        }
      });
      setLinked(true);
      term.current?.focus();
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const saveLog = async () => {
    const path = await save({ defaultPath: `${port}-log.txt` });
    if (path) await boardApiWrite(path, log.current);
  };

  return (
    <div className="sys-card grow-card">
      <div className="row">
        <select
          style={{ flex: "none" }}
          value={baud}
          onChange={(e) => setBaud(Number(e.target.value))}
          disabled={linked}
          aria-label={t("uart.baud")}
        >
          {BAUDS.map((b) => (
            <option key={b} value={b}>
              {b}
            </option>
          ))}
        </select>
        {linked ? (
          <button
            onClick={() => {
              void espApi.close(port);
              setLinked(false);
            }}
          >
            {t("uart.disconnect")}
          </button>
        ) : (
          <button className="primary" onClick={() => void connect()}>
            {t("esp.monitorOpen")}
          </button>
        )}
        <button
          disabled={!linked}
          onClick={() =>
            void (nativeUsb ? espApi.softReboot(port) : espApi.reset(port)).catch((e) =>
              setError(errorOf(e).message),
            )
          }
          title={t("esp.resetHint")}
        >
          {t("esp.reset")}
        </button>
        <button
          disabled={!linked}
          onClick={() => void espApi.send(port, "\x03")}
          title={t("esp.stopHint")}
        >
          Ctrl-C
        </button>
        <span className="spacer" />
        <button onClick={() => term.current?.clear()}>{t("uart.clear")}</button>
        <button onClick={() => void saveLog()}>{t("esp.saveLog")}</button>
      </div>
      {error && <div className="notice error">{error}</div>}
      {crashes.length > 0 && (
        <div className="notice warn">
          <b>{t("esp.crash")}</b> {crashes[crashes.length - 1].reason}
          <div className="mono small">
            {crashes[crashes.length - 1].addresses.map((a) => hex(a)).join(" ")}
          </div>
          <div className="muted small">{t("esp.crashHint")}</div>
        </div>
      )}
      <div className="uart-term esp-term" ref={host} />
      <p className="muted small">{t("esp.monitorHint")}</p>
    </div>
  );
}

async function boardApiWrite(path: string, text: string) {
  const { api } = await import("../api");
  await api.localWrite(path, new TextEncoder().encode(text));
}

/** After the chip was read: keep the board as one of "my boards", or say which one it is. */
function RememberRow(p: {
  info: ChipInfo;
  port: string;
  saved: SavedEsp[];
  onSaved: (list: SavedEsp[]) => void;
}) {
  const { t } = useT();
  const id = normalizeMac(p.info.mac);
  const mine = p.saved.find((b) => b.id === id);
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  if (mine) return <p className="ok-text small">{t("espBoards.isMine", { name: mine.name })}</p>;
  const keep = async () => {
    try {
      p.onSaved(
        await espApi.remember(
          { mac: p.info.mac!, chip: p.info.chip, flashBytes: p.info.flashBytes },
          name.trim() || `${CHIP_LABEL[p.info.chip]} ${p.info.mac!.slice(-5)}`,
          p.port,
        ),
      );
    } catch (e) {
      setError(errorOf(e).message);
    }
  };
  return (
    <div className="esp-remember">
      <p className="small">{t("espBoards.rememberHint")}</p>
      <div className="row">
        <input
          value={name}
          placeholder={t("espBoards.namePlaceholder")}
          aria-label={t("espBoards.name")}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void keep()}
        />
        <button className="primary" onClick={() => void keep()}>
          {t("espBoards.remember")}
        </button>
      </div>
      {error && <p className="error-text small">{error}</p>}
    </div>
  );
}

/** A port no saved board is known on: the user can say which board it is. */
function AttachRow(p: { port: string; saved: SavedEsp[]; onSaved: (list: SavedEsp[]) => void }) {
  const { t } = useT();
  const [pick, setPick] = useState("");
  if (!p.saved.length) return null;
  return (
    <div className="row wrap esp-attach">
      <span className="muted small">{t("espBoards.attachHint")}</span>
      <select value={pick} onChange={(e) => setPick(e.target.value)}>
        <option value="">{t("espBoards.attachPick")}</option>
        {p.saved.map((b) => (
          <option key={b.id} value={b.id}>
            {b.name}
          </option>
        ))}
      </select>
      <button
        disabled={!pick}
        onClick={() =>
          void espApi
            .editSaved(pick, { kind: "attachPort", port: p.port })
            .then(p.onSaved)
            .catch(() => {})
        }
      >
        {t("espBoards.attach")}
      </button>
    </div>
  );
}

function Firmware({
  port,
  info,
  onInfo: setInfo,
  saved,
  onSaved,
  nativeUsb,
  consent,
  onChip,
}: {
  port: string;
  info: ChipInfo | null;
  onInfo: (info: ChipInfo) => void;
  saved: SavedEsp[];
  onSaved: (list: SavedEsp[]) => void;
  /** The chip's own USB port: its reset does not always start the program again. */
  nativeUsb: boolean;
  consent: Consent;
  onChip: (c: EspChip) => void;
}) {
  const { t } = useT();
  const [file, setFile] = useState<string | null>(null);
  const [img, setImg] = useState<{ size: number; chip: EspChip | null } | null>(null);
  const [addr, setAddr] = useState("0x10000");
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  /** Which card a step was started from: its progress and result show there. */
  type Card = "chip" | "flash" | "mpy";
  const [card, setCard] = useState<Card>("flash");
  const [msg, setMsg] = useState<{ ok: boolean; text: string; card: Card } | null>(null);
  const [pressRst, setPressRst] = useState<"chip" | "flash" | "mpy" | null>(null);
  // Seconds since a long step began: erasing tells nothing until it is done.
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    if (!busy) return;
    const started = Date.now();
    const timer = window.setInterval(
      () => setElapsed(Math.floor((Date.now() - started) / 1000)),
      1000,
    );
    return () => window.clearInterval(timer);
  }, [busy]);
  /** The saved name of the board on this port, for file names. */
  const boardName = saved.find((b) => b.ports[0] === port)?.name;
  const [stage, setStage] = useState<string | null>(null);
  const track = () => {
    let total = 0;
    return (p: FlashProgress) => {
      if (p.kind === "stage") {
        setStage(t(`esp.stage.${p.step}`));
        setProgress(null);
      }
      if (p.kind === "start") total = p.total;
      if (p.kind === "step") setProgress({ done: p.done, total });
      // The chip finishes writing and checks the MD5: nothing more to count.
      if (p.kind === "verifying") {
        setStage(t("esp.stage.verify"));
        setProgress(null);
      }
    };
  };

  const run = async (label: string, f: () => Promise<string | void>, where: Card = "flash") => {
    setCard(where);
    setElapsed(0);
    setBusy(label);
    setMsg(null);
    setPressRst(null);
    try {
      const r = await f();
      if (r) setMsg({ ok: true, text: r, card: where });
    } catch (e) {
      setMsg({ ok: false, text: errorOf(e).message, card: where });
    } finally {
      setBusy(null);
      setProgress(null);
      setStage(null);
    }
  };

  const readChip = () =>
    run(
      t("esp.chipRead"),
      async () => {
        // One question: the open and the reset into the bootloader are the same step here.
        const what = { text: t("esp.bootWarn"), title: t("esp.chipRead") };
        if (!(await consent(port, what))) return;
        const i = await espApi.chip(port);
        setInfo(i);
        onChip(i.chip);
        // A saved board learns its new port and USB serial number on its own.
        const id = normalizeMac(i.mac);
        if (id && saved.some((b) => b.id === id))
          onSaved(
            await espApi.remember(
              { mac: i.mac!, chip: i.chip, flashBytes: i.flashBytes },
              "",
              port,
            ),
          );
        setPressRst(nativeUsb ? "chip" : null);
      },
      "chip",
    );

  const pick = async () => {
    const p = await openDialog({ filters: [{ name: "Firmware", extensions: ["bin"] }] });
    if (typeof p !== "string") return;
    setFile(p);
    try {
      const i = await espApi.image(p);
      setImg(i);
      setAddr(hex(i.suggested));
    } catch (e) {
      setMsg({ ok: false, text: errorOf(e).message, card: "flash" });
    }
  };

  const address = Number.parseInt(addr.replace(/^0x/i, ""), 16);
  const mismatch = !!(info && img?.chip && img.chip !== "other" && img.chip !== info.chip);

  const flash = () =>
    run(t("esp.flash"), async () => {
      if (!file || Number.isNaN(address)) return;
      if (!(await consent(port))) return;
      const ok = await ask(
        t("esp.flashConfirm", {
          file: file.split(/[\\/]/).pop() ?? file,
          port,
          addr: hex(address),
        }),
        { kind: "warning", title: t("esp.flash") },
      );
      if (!ok) return;
      const name = await espApi.flash(port, file, address, track());
      setPressRst(nativeUsb ? "flash" : null);
      return t("esp.flashed", { chip: name });
    });

  const micropython = () =>
    run(
      t("esp.mpyInstall"),
      async () => {
        if (!(await consent(port))) return;
        if (
          !(await ask(t("esp.mpyConfirm", { port }), {
            kind: "warning",
            title: t("esp.mpyInstall"),
          }))
        )
          return;
        const r = await espApi.micropython(port, track());
        setPressRst(nativeUsb ? "mpy" : null);
        return t("esp.mpyDone", {
          version: r.version,
          build: r.build,
          chip: CHIP_LABEL[r.chip],
        });
      },
      "mpy",
    );

  const erase = () =>
    run(t("esp.erase"), async () => {
      if (!(await consent(port))) return;
      if (!(await ask(t("esp.eraseConfirm", { port }), { kind: "warning", title: t("esp.erase") })))
        return;
      await espApi.erase(port);
      setPressRst(nativeUsb ? "flash" : null);
      return t("esp.erased");
    });

  const backup = () =>
    run(t("esp.backup"), async () => {
      if (!(await consent(port))) return;
      const day = new Date().toISOString().slice(0, 10);
      const base = `${fileSafe(boardName ?? port)}-flash-${day}.bin`;
      const dir = await documentDir().catch(() => "");
      const dest = await save({
        defaultPath: dir ? await joinLocal(dir, base) : base,
        filters: [{ name: "Firmware", extensions: ["bin"] }],
      });
      if (!dest) return;
      const size = await espApi.backup(port, dest, track());
      setPressRst(nativeUsb ? "flash" : null);
      return t("esp.backedUp", { size: mb(size), file: dest });
    });

  // The running step: a bar (moving when the chip tells nothing until done), what and how long.
  const status = busy && (
    <>
      {progress ? (
        <progress value={progress.done} max={progress.total || 1} style={{ width: "100%" }} />
      ) : (
        <progress style={{ width: "100%" }} />
      )}
      <p className="muted small">
        {t("esp.busy", { what: stage ? `${busy} · ${stage}` : busy })}{" "}
        {progress &&
          progress.total > 0 &&
          `${Math.floor((progress.done * 100) / progress.total)}% · `}
        {t("esp.elapsed", { s: elapsed })}
      </p>
    </>
  );

  return (
    <div className="esp-cards">
      <div className="sys-card">
        <h3>{t("esp.chip")}</h3>
        {info ? (
          <table className="kv">
            <tbody>
              <tr>
                <td>{t("esp.chip")}</td>
                <td>
                  {CHIP_LABEL[info.chip]} {info.revision ?? ""}
                </td>
              </tr>
              <tr>
                <td>Flash</td>
                <td>{mb(info.flashBytes)}</td>
              </tr>
              <tr>
                <td>{t("esp.crystal")}</td>
                <td>{info.crystal}</td>
              </tr>
              <tr>
                <td>MAC</td>
                <td className="mono">{info.mac ?? "—"}</td>
              </tr>
              <tr>
                <td>{t("esp.features")}</td>
                <td>{info.features.join(", ")}</td>
              </tr>
            </tbody>
          </table>
        ) : (
          <p className="muted small">{t("esp.chipHint")}</p>
        )}
        <div className="row">
          <button disabled={!!busy} onClick={() => void readChip()}>
            {t("esp.chipRead")}
          </button>
        </div>
        {info && normalizeMac(info.mac) && (
          <RememberRow info={info} port={port} saved={saved} onSaved={onSaved} />
        )}
        {card === "chip" && status}
        {msg?.card === "chip" && <ChipMessage msg={msg} nativeUsb={nativeUsb} />}
        {pressRst === "chip" && <p className="notice small">{t("esp.pressRst")}</p>}
      </div>

      <div className="sys-card">
        <h3>{t("esp.flash")}</h3>
        <div className="row">
          <button onClick={() => void pick()} disabled={!!busy}>
            {t("esp.pickBin")}
          </button>
          <PathName path={file} empty={t("esp.noFile")} />
        </div>
        {img && (
          <p className="small">
            {img.chip ? t("esp.imageFor", { chip: CHIP_LABEL[img.chip] }) : t("esp.notImage")} ·{" "}
            {mb(img.size)}
          </p>
        )}
        {mismatch && (
          <div className="notice error">
            {t("esp.wrongChip", {
              image: CHIP_LABEL[img!.chip!],
              chip: CHIP_LABEL[info!.chip],
            })}
          </div>
        )}
        <label>
          {t("esp.address")}
          <input value={addr} onChange={(e) => setAddr(e.target.value)} className="mono" />
        </label>
        <p className="muted small">{t("esp.addressHint")}</p>
        <div className="row">
          <button
            className="primary"
            disabled={!file || !!busy || mismatch || Number.isNaN(address)}
            onClick={() => void flash()}
          >
            {busy === t("esp.flash") ? t("esp.flashing") : t("esp.flash")}
          </button>
          <button disabled={!!busy} onClick={() => void backup()}>
            {t("esp.backup")}
          </button>
          <button className="danger" disabled={!!busy} onClick={() => void erase()}>
            {t("esp.erase")}
          </button>
        </div>
        {card === "flash" && status}
        {msg?.card === "flash" && <ChipMessage msg={msg} nativeUsb={nativeUsb} />}
        {pressRst === "flash" && <p className="notice small">{t("esp.pressRst")}</p>}
      </div>

      <div className="sys-card">
        <h3>MicroPython</h3>
        <p className="small">{t("esp.mpyHow")}</p>
        <div className="row">
          <button className="primary" disabled={!!busy} onClick={() => void micropython()}>
            {t("esp.mpyInstall")}
          </button>
          <button
            onClick={() => void boardApi.openUrl("https://micropython.org/download/?port=esp32")}
          >
            {t("esp.mpyDownload")}
          </button>
        </div>
        {card === "mpy" && status}
        {msg?.card === "mpy" && <ChipMessage msg={msg} nativeUsb={nativeUsb} />}
        {pressRst === "mpy" && <p className="notice small">{t("esp.pressRst")}</p>}
        <p className="muted small">{t("esp.mpyHint")}</p>
      </div>
    </div>
  );
}

/** A chosen file or folder by its own name; the whole path is in the tooltip. */
function PathName({ path, empty }: { path: string | null; empty: string }) {
  return (
    <span className="grow mono small ellipsis" title={path ?? undefined}>
      {path ? (path.split(/[\\/]/).filter(Boolean).pop() ?? path) : empty}
    </span>
  );
}

function join(dir: string, name: string) {
  return (dir.endsWith("/") ? dir : dir + "/") + name;
}

function Files({
  port,
  consent,
  onChip,
}: {
  port: string;
  consent: Consent;
  onChip: (c: EspChip) => void;
}) {
  const { t } = useT();
  const [dir, setDir] = useState("/");
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [fw, setFw] = useState<string | null>(null);
  const [path, setPath] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [code, setCode] = useState("print('hello from', __import__('sys').platform)");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const guard = async <T,>(f: () => Promise<T>): Promise<T | undefined> => {
    if (!(await consent(port))) return;
    setBusy(true);
    setError(null);
    try {
      return await f();
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  const list = (d = dir) =>
    guard(async () => {
      if (!fw) {
        const id = await espApi.identify(port);
        setFw(`MicroPython ${id.release} · ${id.machine}`);
        onChip(id.chip);
      }
      setEntries(await espApi.fsList(port, d));
      setDir(d);
    });

  const openFile = (p: string) =>
    guard(async () => {
      setText(await espApi.fsRead(port, p));
      setPath(p);
    });

  const up = dir === "/" ? null : dir.replace(/\/[^/]+\/?$/, "") || "/";

  return (
    <div className="esp-cards">
      <div className="sys-card">
        <div className="row">
          <h3 className="grow">{t("esp.files")}</h3>
          <button disabled={busy} onClick={() => void list()}>
            {entries ? t("common.refresh") : t("esp.filesRead")}
          </button>
        </div>
        {fw && <p className="muted small">{fw}</p>}
        {!entries && <p className="muted small">{t("esp.filesHint")}</p>}
        {error && <div className="notice error">{error}</div>}
        {entries && (
          <>
            <div className="mono small">{dir}</div>
            <ul className="esp-files">
              {up && (
                <li>
                  <button className="link" onClick={() => void list(up)}>
                    ..
                  </button>
                </li>
              )}
              {entries.map((e) => (
                <li key={e.name}>
                  <button
                    className="link grow"
                    onClick={() =>
                      void (e.dir ? list(join(dir, e.name)) : openFile(join(dir, e.name)))
                    }
                  >
                    {e.dir ? "▸ " : ""}
                    {e.name}
                  </button>
                  <span className="muted small">{e.dir ? "" : `${e.size} B`}</span>
                  {!e.dir && (
                    <button
                      className="ghost small"
                      title={t("esp.download")}
                      onClick={async () => {
                        const dest = await save({ defaultPath: e.name });
                        if (dest)
                          await guard(() => espApi.fsDownload(port, join(dir, e.name), dest));
                      }}
                    >
                      ⤓
                    </button>
                  )}
                  <button
                    className="ghost small"
                    title={t("common.delete")}
                    onClick={async () => {
                      const p = join(dir, e.name);
                      if (await ask(t("esp.deleteConfirm", { path: p }), { kind: "warning" }))
                        await guard(async () => {
                          await espApi.fsRemove(port, p, e.dir);
                          setEntries(await espApi.fsList(port, dir));
                        });
                    }}
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
            <div className="row">
              <button
                disabled={busy}
                onClick={() => {
                  setPath(join(dir, "main.py"));
                  setText("");
                }}
              >
                {t("esp.newFile")}
              </button>
              <button
                disabled={busy}
                onClick={async () => {
                  const src = await openDialog({});
                  if (typeof src !== "string") return;
                  const name = src.split(/[\\/]/).pop()!;
                  await guard(async () => {
                    await espApi.fsUpload(port, src, join(dir, name));
                    setEntries(await espApi.fsList(port, dir));
                  });
                }}
              >
                {t("esp.upload")}
              </button>
              <button
                disabled={busy}
                onClick={async () => {
                  const name = window.prompt(t("esp.mkdir"));
                  if (name)
                    await guard(async () => {
                      await espApi.fsMkdir(port, join(dir, name));
                      setEntries(await espApi.fsList(port, dir));
                    });
                }}
              >
                {t("esp.mkdir")}
              </button>
            </div>
          </>
        )}
      </div>

      {path !== null && (
        <div className="sys-card">
          <div className="row">
            <input className="grow mono" value={path} onChange={(e) => setPath(e.target.value)} />
            <button
              className="primary"
              disabled={busy}
              onClick={() =>
                void guard(async () => {
                  await espApi.fsWrite(port, path, text);
                  setEntries(await espApi.fsList(port, dir));
                })
              }
            >
              {t("common.save")}
            </button>
            <button
              disabled={busy}
              onClick={() => void guard(async () => setOut(await espApi.exec(port, text)))}
              title={t("esp.runHint")}
            >
              {t("esp.run")}
            </button>
          </div>
          <textarea
            className="mono esp-editor"
            spellCheck={false}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
      )}

      <div className="sys-card">
        <h3>{t("esp.repl")}</h3>
        <textarea
          className="mono"
          rows={4}
          spellCheck={false}
          value={code}
          onChange={(e) => setCode(e.target.value)}
        />
        <div className="row">
          <button
            className="primary"
            disabled={busy || !code.trim()}
            onClick={() => void guard(async () => setOut(await espApi.exec(port, code)))}
          >
            {t("esp.run")}
          </button>
        </div>
        {out && <pre className="esp-out">{out}</pre>}
      </div>
    </div>
  );
}

const ROLE_CLASS: Record<EspPin["role"], string> = {
  free: "free",
  strapping: "strap",
  flash: "flash",
  inputOnly: "input",
  usb: "usb",
  console: "console",
};

function Gpio({
  port,
  consent,
  chip,
  onChip,
}: {
  port: string;
  consent: Consent;
  chip: EspChip | null;
  onChip: (c: EspChip) => void;
}) {
  const { t } = useT();
  const [pins, setPins] = useState<EspPin[]>([]);
  const [levels, setLevels] = useState<Map<number, number>>(new Map());
  const [outputs, setOutputs] = useState<Set<number>>(new Set());
  const [live, setLive] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const confirmed = useRef(new Set<number>());

  useEffect(() => {
    if (chip) void espApi.pins(chip).then(setPins);
  }, [chip]);

  const read = useCallback(async () => {
    if (!chip) return;
    try {
      setLevels(new Map(await espApi.gpioRead(port, chip)));
    } catch (e) {
      setError(errorOf(e).message);
      setLive(false);
    }
  }, [port, chip]);

  useEffect(() => {
    if (!live) return;
    const id = window.setInterval(() => void read(), 1000);
    return () => window.clearInterval(id);
  }, [live, read]);

  const detect = async () => {
    if (!(await consent(port))) return;
    setError(null);
    try {
      const id = await espApi.identify(port);
      onChip(id.chip);
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const drive = async (p: EspPin, level: boolean) => {
    if (!chip) return;
    if (!confirmed.current.has(p.gpio)) {
      const warn = p.role === "strapping" ? `\n\n${t("esp.strapWarn")}` : "";
      const ok = await ask(t("esp.driveConfirm", { gpio: p.gpio }) + warn, { kind: "warning" });
      if (!ok) return;
      confirmed.current.add(p.gpio);
    }
    try {
      await espApi.gpioWrite(port, chip, p.gpio, level);
      setOutputs((s) => new Set(s).add(p.gpio));
      setLevels((m) => new Map(m).set(p.gpio, level ? 1 : 0));
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const release = async (g: number) => {
    try {
      await espApi.gpioRelease(port, g);
      setOutputs((s) => {
        const n = new Set(s);
        n.delete(g);
        return n;
      });
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  if (!chip)
    return (
      <div className="sys-card">
        <p>{t("esp.gpioNeedChip")}</p>
        <div className="row">
          <button className="primary" onClick={() => void detect()}>
            {t("esp.detect")}
          </button>
        </div>
        {error && <div className="notice error">{error}</div>}
      </div>
    );

  if (pins.length === 0)
    return <div className="sys-card">{t("esp.gpioNoTable", { chip: CHIP_LABEL[chip] })}</div>;

  return (
    <div className="sys-card">
      <div className="row">
        <h3 className="grow">GPIO · {CHIP_LABEL[chip]}</h3>
        <button onClick={() => void read()}>{t("esp.readPins")}</button>
        <label className="check">
          <input type="checkbox" checked={live} onChange={(e) => setLive(e.target.checked)} />
          {t("esp.live")}
        </label>
      </div>
      {error && <div className="notice error">{error}</div>}
      <div className="esp-pins">
        {pins.map((p) => {
          const lv = levels.get(p.gpio);
          const out = outputs.has(p.gpio);
          const canDrive = p.role === "free" || p.role === "strapping" || p.role === "console";
          return (
            <div key={p.gpio} className={`esp-pin ${ROLE_CLASS[p.role]} ${lv === 1 ? "high" : ""}`}>
              <div className="row">
                <b>GPIO{p.gpio}</b>
                <span className="spacer" />
                <span className="mono small">{lv === undefined ? "·" : lv}</span>
              </div>
              <div className="muted small">{t(`esp.role.${p.role}`)}</div>
              {canDrive ? (
                <div className="row">
                  <button className="small" onClick={() => void drive(p, true)}>
                    1
                  </button>
                  <button className="small" onClick={() => void drive(p, false)}>
                    0
                  </button>
                  {out && (
                    <button className="small ghost" onClick={() => void release(p.gpio)}>
                      {t("esp.release")}
                    </button>
                  )}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
      <p className="muted small">{t("esp.gpioLegend")}</p>
    </div>
  );
}

const FQBN: Partial<Record<EspChip, string>> = {
  esp32: "esp32:esp32:esp32",
  esp32S2: "esp32:esp32:esp32s2",
  esp32S3: "esp32:esp32:esp32s3",
  esp32C3: "esp32:esp32:esp32c3",
  esp32C6: "esp32:esp32:esp32c6",
  esp32H2: "esp32:esp32:esp32h2",
  esp8266: "esp8266:esp8266:generic",
};

function Build({ port, chip }: { port: string; chip: EspChip | null }) {
  const { t } = useT();
  const [dir, setDir] = useState<string | null>(null);
  const [project, setProject] = useState<Project | null>(null);
  const [fqbn, setFqbn] = useState(FQBN[chip ?? "esp32"] ?? "esp32:esp32:esp32");
  const [log, setLog] = useState<string[]>([]);
  const [problems, setProblems] = useState<Problem[]>([]);
  const [state, setState] = useState<"idle" | "running" | "ok" | "failed">("idle");
  const [error, setError] = useState<string | null>(null);
  const pre = useRef<HTMLPreElement>(null);

  const pick = async () => {
    const d = await openDialog({ directory: true });
    if (typeof d !== "string") return;
    setDir(d);
    setProject(await espApi.project(d));
  };

  const go = async (upload: boolean) => {
    if (!dir) return;
    if (upload && !(await ask(t("esp.uploadConfirm", { port }), { kind: "warning" }))) return;
    setLog([]);
    setProblems([]);
    setError(null);
    setState("running");
    try {
      await espApi.build(
        dir,
        project?.kind === "arduino" ? fqbn : null,
        upload ? port : null,
        (e) => {
          if (e.type === "line") {
            setLog((l) => [...l.slice(-2000), e.data]);
            requestAnimationFrame(() => pre.current?.scrollTo(0, pre.current.scrollHeight));
          } else {
            setProblems(e.problems);
            setState(e.ok ? "ok" : "failed");
          }
        },
      );
    } catch (e) {
      const er = errorOf(e);
      setError(er.kind === "no_fqbn" ? t("esp.buildErr.no_fqbn") : er.message);
      setState("failed");
    }
  };

  const tools = project?.tools;
  const missing =
    project?.kind === "arduino"
      ? !tools?.arduinoCli
      : project?.kind === "platformIo"
        ? !tools?.pio
        : false;

  return (
    <div className="esp-cards">
      <div className="sys-card">
        <h3>{t("esp.buildTitle")}</h3>
        <div className="row">
          <button onClick={() => void pick()}>{t("esp.pickProject")}</button>
          <PathName path={dir} empty={t("esp.noProject")} />
        </div>
        {project && (
          <p className="small">
            {project.kind ? t(`esp.project.${project.kind}`) : t("esp.project.none")}
          </p>
        )}
        {missing && (
          <div className="notice warn">
            {project?.kind === "arduino" ? t("esp.needArduinoCli") : t("esp.needPio")}
          </div>
        )}
        {project?.kind === "arduino" && (
          <label>
            FQBN
            <input className="mono" value={fqbn} onChange={(e) => setFqbn(e.target.value)} />
          </label>
        )}
        <div className="row">
          <button
            disabled={!project?.kind || missing || state === "running"}
            onClick={() => void go(false)}
          >
            {t("esp.buildOnly")}
          </button>
          <button
            className="primary"
            disabled={!project?.kind || missing || state === "running"}
            onClick={() => void go(true)}
          >
            {t("esp.buildUpload", { port })}
          </button>
          {state === "ok" && <span className="ok-text">✓ {t("esp.buildOk")}</span>}
          {state === "failed" && <span className="error-text">✗ {t("esp.buildFailed")}</span>}
        </div>
        {error && <div className="notice error">{error}</div>}
        {problems.length > 0 && (
          <ul className="esp-problems">
            {problems.map((p, i) => (
              <li key={i} className={p.error ? "error-text" : "warn-text"}>
                <span className="mono small">
                  {p.file.split(/[\\/]/).pop()}:{p.line}
                  {p.column ? `:${p.column}` : ""}
                </span>{" "}
                {p.message}
              </li>
            ))}
          </ul>
        )}
        {log.length > 0 && (
          <pre className="esp-out esp-log" ref={pre}>
            {log.join("\n")}
          </pre>
        )}
        <p className="muted small">{t("esp.buildHint")}</p>
      </div>
    </div>
  );
}

function NetCard({ device }: { device: NetDevice }) {
  const { t } = useT();
  const [file, setFile] = useState<string | null>(null);
  const [password, setPassword] = useState("");
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const ip = device.addresses.find((a) => !a.includes(":")) ?? device.addresses[0] ?? "";
  const web =
    device.kind === "tasmota"
      ? `http://${ip}:${device.port}/`
      : device.kind === "esphome"
        ? `http://${ip}/`
        : null;
  const needsPass = device.txt.auth_upload === "yes";

  const upload = async () => {
    if (!file) return;
    const ok = await ask(
      t("esp.otaConfirm", { file: file.split(/[\\/]/).pop() ?? file, name: device.name, ip }),
      { kind: "warning" },
    );
    if (!ok) return;
    setMsg(null);
    try {
      await espApi.ota(ip, device.port, needsPass ? password : null, file, setProgress);
      setMsg({ ok: true, text: t("esp.otaDone") });
    } catch (e) {
      setMsg({ ok: false, text: errorOf(e).message });
    } finally {
      setProgress(null);
    }
  };

  return (
    <div className="esp-cards">
      <div className="sys-card">
        <h3>{device.name}</h3>
        <table className="kv">
          <tbody>
            <tr>
              <td>{t("esp.kindLabel")}</td>
              <td>{t(`esp.kind.${device.kind}`)}</td>
            </tr>
            <tr>
              <td>{t("esp.address")}</td>
              <td className="mono">
                {device.addresses.join(", ")} · {device.host}
              </td>
            </tr>
            {Object.entries(device.txt).map(([k, v]) => (
              <tr key={k}>
                <td>{k}</td>
                <td className="mono">{v}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {web && (
          <div className="row">
            <button onClick={() => void boardApi.openUrl(web)}>{t("esp.openWeb")}</button>
          </div>
        )}
      </div>
      {device.kind === "arduinoOta" ? (
        <div className="sys-card">
          <h3>{t("esp.ota")}</h3>
          <div className="row">
            <button
              onClick={async () => {
                const p = await openDialog({
                  filters: [{ name: "Firmware", extensions: ["bin"] }],
                });
                if (typeof p === "string") setFile(p);
              }}
            >
              {t("esp.pickBin")}
            </button>
            <PathName path={file} empty={t("esp.noFile")} />
          </div>
          {needsPass && (
            <label>
              {t("esp.otaPassword")}
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </label>
          )}
          {progress && (
            <progress value={progress.done} max={progress.total || 1} style={{ width: "100%" }} />
          )}
          <div className="row">
            <button
              className="primary"
              disabled={!file || !!progress}
              onClick={() => void upload()}
            >
              {t("esp.otaSend")}
            </button>
          </div>
          {msg && <div className={`notice ${msg.ok ? "ok" : "error"}`}>{msg.text}</div>}
          <p className="muted small">{t("esp.otaHint")}</p>
        </div>
      ) : (
        <div className="sys-card">
          <p className="small">{t(`esp.netAbout.${device.kind}`)}</p>
        </div>
      )}
    </div>
  );
}

/** A chip read that found no bootloader says how to enter it on this kind of board. */
function ChipMessage({
  msg,
  nativeUsb,
}: {
  msg: { ok: boolean; text: string };
  nativeUsb: boolean;
}) {
  const { t } = useT();
  const noBoot = !msg.ok && msg.text.startsWith("ESP не отвечает загрузчиком");
  if (!noBoot) return <div className={`notice ${msg.ok ? "ok" : "error"}`}>{msg.text}</div>;
  return (
    <div className="notice error">
      <b>{t("esp.boot.title")}</b>
      <ol className="esp-boot-steps">
        <li>{t("esp.boot.step1")}</li>
        <li>{nativeUsb ? t("esp.boot.step2usb") : t("esp.boot.step2uart")}</li>
        {nativeUsb && <li>{t("esp.boot.step3usb")}</li>}
      </ol>
      <details>
        <summary>{t("esp.boot.details")}</summary>
        <code className="small">{msg.text}</code>
      </details>
    </div>
  );
}
