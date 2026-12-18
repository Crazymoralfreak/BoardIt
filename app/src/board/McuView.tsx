import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { useT, type TKey } from "../i18n";
import type { ViewProps } from "../views";
import { useBoardActions } from "./actions";
import { boardApi } from "./api";

interface UsbDevice {
  vid: string;
  pid: string;
  product: string;
  manufacturer: string;
  known: string | null;
  kind: "pico" | "arduino" | "esp32" | "serial" | null;
  ports: string[];
  portIds: string[];
  bootsel: boolean;
}
interface McuList {
  devices: UsbDevice[];
  tools: Record<string, boolean>;
}
type Kind = "pico" | "arduino" | "esp32";
const TOOL: Record<Kind, string> = { pico: "picotool", arduino: "avrdude", esp32: "esptool" };
const EXT: Record<Kind, string[]> = {
  pico: ["uf2", "elf", "bin"],
  arduino: ["hex"],
  esp32: ["bin"],
};

/** Microcontrollers plugged into the board: list, flash, watch their serial port. */
export function McuView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const { run, stream, dialogs } = useBoardActions(session);
  const [list, setList] = useState<McuList | null>(null);
  const [kind, setKind] = useState<Kind>("pico");
  const [port, setPort] = useState("");
  const [mcu, setMcu] = useState("atmega328p");
  const [offset, setOffset] = useState("0x0");
  const [baud, setBaud] = useState("115200");
  const [log, setLog] = useState("");
  const [task, setTask] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const logRef = useRef<HTMLPreElement>(null);

  const refresh = useCallback(
    () =>
      run<McuList>("mcu.list").then(
        (l) => {
          if (!l) return;
          setList(l);
          const first =
            l.devices.find((d) => d.kind && d.kind !== "serial") ??
            l.devices.find((d) => d.ports.length);
          if (first?.kind && first.kind !== "serial") setKind(first.kind);
          const p = l.devices.flatMap((d) => d.ports)[0];
          if (p) setPort((cur) => cur || p);
        },
        (e) => setError(errorOf(e).message),
      ),
    [run],
  );

  useEffect(() => {
    if (active && !list) void refresh();
  }, [active, list, refresh]);

  useEffect(() => {
    logRef.current?.scrollTo(0, logRef.current.scrollHeight);
  }, [log]);

  const append = (s: string) => setLog((l) => (l + s).slice(-80_000));

  const runStream = async (
    recipe: string,
    params: Record<string, string>,
    title?: string,
    text?: string,
  ) => {
    setError(null);
    setLog("");
    const tk = await stream(
      recipe,
      params,
      (m) => {
        if (m.type === "text") append(m.data + "\n");
        if (m.type === "end") {
          append(
            m.code === 0
              ? `\n✓ ${t("apps.done")}\n`
              : `\n✗ ${m.error ?? t("apps.failed", { code: String(m.code) })}\n`,
          );
          setTask(null);
          void refresh();
        }
      },
      { title, text },
    ).catch((e) => {
      setError(errorOf(e).message);
      return null;
    });
    setTask(tk);
  };

  const flash = async () => {
    const picked = await open({ filters: [{ name: t("mcu.firmware"), extensions: EXT[kind] }] });
    if (!picked || Array.isArray(picked)) return;
    const name = picked.split(/[\\/]/).pop() ?? "firmware";
    const remote = `/tmp/boardit-fw-${Date.now()}-${name.replace(/[^\w.-]/g, "_")}`;
    try {
      setLog(t("drop.uploading", { name, pct: 0 }) + "\n");
      await api.upload(id, picked, remote, () => {});
    } catch (e) {
      setError(errorOf(e).message);
      return;
    }
    await runStream(
      "mcu.flash",
      { kind, file: remote, port, mcu, offset },
      t("mcu.flashTitle", { name }),
      t(`mcu.flashText.${kind}` as TKey),
    );
  };

  const tools = list?.tools ?? {};
  const haveTool = kind === "esp32" ? tools.esptool || tools["esptool.py"] : tools[TOOL[kind]];
  const ports = list?.devices.flatMap((d) => d.ports) ?? [];

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {error && <div className="banner error">{error}</div>}
      <section className="sys-card">
        <div className="row">
          <h3 className="grow">{t("mcu.devices")}</h3>
          <button className="ghost" onClick={() => void refresh()}>
            {t("common.refresh")}
          </button>
        </div>
        {!list ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <table className="board-table">
            <tbody>
              {list.devices.map((d) => (
                <tr key={`${d.vid}:${d.pid}:${d.product}:${d.ports.join()}`}>
                  <td>
                    <b>
                      {d.known ??
                        ([d.manufacturer, d.product].filter(Boolean).join(" ") || t("mcu.unknown"))}
                    </b>
                    {d.bootsel && <span className="badge"> {t("mcu.bootsel")}</span>}
                    <div className="muted small">
                      {d.vid}:{d.pid}{" "}
                      {d.known ? `· ${[d.manufacturer, d.product].filter(Boolean).join(" ")}` : ""}
                    </div>
                  </td>
                  <td className="small">{d.portIds.join(", ") || "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="muted small">{t("mcu.hint")}</p>
      </section>

      <section className="sys-card">
        <h3>{t("mcu.flash")}</h3>
        <div className="row">
          <select
            value={kind}
            onChange={(e) => setKind(e.target.value as Kind)}
            aria-label={t("mcu.kind")}
          >
            <option value="pico">Raspberry Pi Pico (UF2)</option>
            <option value="arduino">Arduino (HEX)</option>
            <option value="esp32">ESP32 (BIN)</option>
          </select>
          {kind !== "pico" && (
            <select
              value={port}
              onChange={(e) => setPort(e.target.value)}
              aria-label={t("mcu.port")}
            >
              {ports.length === 0 && <option value="">{t("mcu.noPort")}</option>}
              {ports.map((p) => (
                <option key={p}>{p}</option>
              ))}
            </select>
          )}
          {kind === "arduino" && (
            <select value={mcu} onChange={(e) => setMcu(e.target.value)} aria-label={t("mcu.chip")}>
              <option value="atmega328p">Uno / Nano (ATmega328P)</option>
              <option value="atmega2560">Mega 2560</option>
              <option value="atmega32u4">Leonardo / Micro (32U4)</option>
            </select>
          )}
          {kind === "esp32" && (
            <select
              value={offset}
              onChange={(e) => setOffset(e.target.value)}
              aria-label={t("mcu.offset")}
            >
              <option value="0x0">0x0 ({t("mcu.merged")})</option>
              <option value="0x10000">0x10000 ({t("mcu.app")})</option>
              <option value="0x1000">0x1000 (bootloader)</option>
            </select>
          )}
        </div>
        {!haveTool ? (
          <div className="row">
            <span className="muted">{t("mcu.noTool", { tool: TOOL[kind] })}</span>
            <button
              disabled={task != null}
              onClick={() =>
                void runStream(
                  "mcu.tools_install",
                  { tool: TOOL[kind] },
                  t("mcu.toolTitle", { tool: TOOL[kind] }),
                  t("apps.installText"),
                )
              }
            >
              {t("mcu.installTool", { tool: TOOL[kind] })}
            </button>
          </div>
        ) : (
          <button
            className="primary"
            disabled={task != null || (kind !== "pico" && !port)}
            onClick={() => void flash()}
          >
            {t("mcu.pickAndFlash")}
          </button>
        )}
        {kind === "pico" && <p className="muted small">{t("mcu.picoHint")}</p>}
      </section>

      <section className="sys-card">
        <h3>{t("mcu.monitor")}</h3>
        <div className="row">
          <select value={port} onChange={(e) => setPort(e.target.value)} aria-label={t("mcu.port")}>
            {ports.length === 0 && <option value="">{t("mcu.noPort")}</option>}
            {ports.map((p) => (
              <option key={p}>{p}</option>
            ))}
          </select>
          <select
            value={baud}
            onChange={(e) => setBaud(e.target.value)}
            aria-label={t("uart.baud")}
          >
            {["9600", "115200", "57600", "230400", "74880"].map((b) => (
              <option key={b}>{b}</option>
            ))}
          </select>
          {task == null ? (
            <button disabled={!port} onClick={() => void runStream("mcu.monitor", { port, baud })}>
              {t("mcu.watch")}
            </button>
          ) : (
            <button onClick={() => void boardApi.stop(id, task)}>{t("common.stop")}</button>
          )}
        </div>
      </section>

      {log && (
        <pre ref={logRef} className="log-box">
          {log}
        </pre>
      )}
    </div>
  );
}
