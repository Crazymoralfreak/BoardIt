import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { errorOf } from "../api";
import { useT } from "../i18n";

interface PortInfo {
  name: string;
  description: string | null;
  vid: number | null;
  pid: number | null;
}
type SerialEvent = { kind: "data"; data: string } | { kind: "closed"; error: string | null };

const BAUDS = [115200, 9600, 57600, 230400, 921600];

/** Serial console on this computer, for a board whose network is down. */
export function UartConsole({ onClose }: { onClose: () => void }) {
  const { t } = useT();
  const [ports, setPorts] = useState<PortInfo[] | null>(null);
  const [port, setPort] = useState("");
  const [baud, setBaud] = useState(115200);
  const [open, setOpen] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const host = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const log = useRef("");

  const refresh = () =>
    invoke<PortInfo[]>("serial_list").then((p) => {
      setPorts(p);
      setPort((cur) => cur || p[0]?.name || "");
    });

  useEffect(() => {
    void refresh();
  }, []);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const tm = new Terminal({
      fontFamily: '"Cascadia Mono", Consolas, monospace',
      fontSize: 13,
      convertEol: false,
    });
    const fit = new FitAddon();
    tm.loadAddon(fit);
    tm.open(el);
    fit.fit();
    term.current = tm;
    const ro = new ResizeObserver(() => fit.fit());
    ro.observe(el);
    return () => {
      ro.disconnect();
      tm.dispose();
      term.current = null;
    };
  }, []);

  useEffect(() => {
    if (open == null || !term.current) return;
    const d = term.current.onData(
      (data) => void invoke("serial_write", { id: open, data }).catch(() => {}),
    );
    term.current.focus();
    return () => d.dispose();
  }, [open]);

  useEffect(() => () => void (open != null && invoke("serial_close", { id: open })), [open]);

  const connect = async () => {
    setError(null);
    const ch = new Channel<SerialEvent>();
    ch.onmessage = (e) => {
      if (e.kind === "data") {
        log.current = (log.current + e.data).slice(-500_000);
        term.current?.write(e.data);
      } else {
        setOpen(null);
        if (e.error) setError(e.error);
      }
    };
    try {
      setOpen(await invoke<number>("serial_open", { name: port, baud, onEvent: ch }));
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  return (
    <div className="modal-backdrop">
      <div className="modal uart">
        <h2>{t("uart.title")}</h2>
        <details>
          <summary>{t("uart.howTo")}</summary>
          <p className="small">{t("uart.wiringPi5")}</p>
          <p className="small">{t("uart.wiringOther")}</p>
          <p className="small">{t("uart.enable")}</p>
        </details>
        <div className="row">
          <select
            className="grow"
            value={port}
            onChange={(e) => setPort(e.target.value)}
            disabled={open != null}
            aria-label={t("uart.port")}
          >
            {ports?.length === 0 && <option value="">{t("uart.noPorts")}</option>}
            {ports?.map((p) => (
              <option key={p.name} value={p.name}>
                {p.name}
                {p.description ? ` — ${p.description}` : ""}
              </option>
            ))}
          </select>
          <button
            className="ghost"
            onClick={() => void refresh()}
            disabled={open != null}
            title={t("common.refresh")}
          >
            ⟳
          </button>
          <select
            style={{ flex: "none" }}
            value={baud}
            onChange={(e) => setBaud(Number(e.target.value))}
            disabled={open != null}
            aria-label={t("uart.baud")}
          >
            {BAUDS.map((b) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
          {open == null ? (
            <button className="primary" disabled={!port} onClick={() => void connect()}>
              {t("common.connect")}
            </button>
          ) : (
            <button
              onClick={() => {
                void invoke("serial_close", { id: open });
                setOpen(null);
              }}
            >
              {t("uart.disconnect")}
            </button>
          )}
          <span className="spacer" />
          <button onClick={() => term.current?.clear()}>{t("uart.clear")}</button>
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
        {error && <div className="notice error">{error}</div>}
        <div className="uart-term" ref={host} />
        <p className="muted small">{t("uart.hint")}</p>
      </div>
    </div>
  );
}
