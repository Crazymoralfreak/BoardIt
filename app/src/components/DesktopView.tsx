import { useEffect, useRef, useState } from "react";
import RFB from "@novnc/novnc";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { api, errorOf } from "../api";
import type { Session } from "../session";
import { useT } from "../i18n";

type Phase = "starting" | "connecting" | "connected" | "reconnecting" | "closed" | "error";

/** Automatic retries after the picture drops (e.g. the board's monitor was unplugged). */
const MAX_RETRIES = 3;

/**
 * The board's screen with mouse and keyboard: noVNC talking to a private wayvnc on the
 * board through this tab's SSH connection (see src-tauri/src/desktop.rs).
 */
export function DesktopView({ session, active }: { session: Session; active: boolean }) {
  const { t } = useT();
  const id = session.info.id;
  const screen = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const rfb = useRef<RFB | null>(null);
  const [phase, setPhase] = useState<Phase>("starting");
  const [error, setError] = useState<{ kind: string; message: string } | null>(null);
  const [name, setName] = useState("");
  const [viewOnly, setViewOnly] = useState(false);
  const [fit, setFit] = useState(true);
  const [attempt, setAttempt] = useState(0);
  const retries = useRef(0);

  useEffect(() => {
    const el = screen.current;
    if (!el) return;
    let cancelled = false;
    let client: RFB | null = null;
    let retryTimer: number | undefined;
    setPhase("starting");
    setError(null);

    api
      .desktopStart(id)
      .then(({ url }) => {
        if (cancelled) return;
        setPhase("connecting");
        client = new RFB(el, url, { shared: true });
        client.scaleViewport = true;
        client.resizeSession = false;
        client.background = "#0b0d10";
        client.qualityLevel = 6;
        client.compressionLevel = 2;
        client.addEventListener("connect", () => {
          retries.current = 0;
          setPhase("connected");
          client?.focus();
        });
        client.addEventListener("disconnect", () => {
          rfb.current = null;
          if (cancelled) return;
          if (session.state === "open" && retries.current < MAX_RETRIES) {
            retries.current += 1;
            setPhase("reconnecting");
            retryTimer = window.setTimeout(() => setAttempt((a) => a + 1), 1500);
          } else {
            setPhase("closed");
          }
        });
        client.addEventListener("desktopname", (e) => setName(e.detail.name));
        // Board → local clipboard (text copied on the board's desktop).
        client.addEventListener("clipboard", (e) => {
          lastClip.current = e.detail.text;
          void writeText(e.detail.text).catch(() => {});
        });
        rfb.current = client;
      })
      .catch((e) => {
        if (cancelled) return;
        setError(errorOf(e));
        setPhase("error");
      });

    return () => {
      cancelled = true;
      window.clearTimeout(retryTimer);
      client?.disconnect();
      rfb.current = null;
    };
  }, [id, attempt, session]);

  // Stop wayvnc on the board when the tab goes away.
  useEffect(() => () => void api.desktopStop(id).catch(() => {}), [id]);

  useEffect(() => {
    if (rfb.current) rfb.current.viewOnly = viewOnly;
  }, [viewOnly, phase]);

  useEffect(() => {
    if (rfb.current) {
      rfb.current.scaleViewport = fit;
      rfb.current.clipViewport = false;
    }
  }, [fit, phase]);

  useEffect(() => {
    if (active && phase === "connected") rfb.current?.focus();
  }, [active, phase]);

  // Local → board clipboard, like TeamViewer: while the screen is shown, keep the
  // board's clipboard equal to this computer's, so any paste on the board (Ctrl+V,
  // Ctrl+Shift+V in a terminal, a menu) inserts what was copied here.
  const lastClip = useRef<string | null>(null);
  useEffect(() => {
    if (!active || phase !== "connected" || viewOnly) return;
    let busy = false;
    const sync = () => {
      if (busy || !document.hasFocus()) return;
      busy = true;
      readText()
        .then((text) => {
          if (text && text !== lastClip.current) {
            lastClip.current = text;
            rfb.current?.clipboardPasteFrom(text);
          }
        })
        .catch(() => {})
        .finally(() => (busy = false));
    };
    sync();
    const timer = window.setInterval(sync, 700);
    window.addEventListener("focus", sync);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", sync);
    };
  }, [active, phase, viewOnly]);

  const fullscreen = () => {
    const f = frame.current;
    if (!f) return;
    if (document.fullscreenElement) void document.exitFullscreen();
    else void f.requestFullscreen().then(() => rfb.current?.focus());
  };

  const status =
    phase === "starting"
      ? t("desk.starting")
      : phase === "connecting"
        ? t("desk.connecting")
        : phase === "connected"
          ? name || t("desk.screen")
          : phase === "reconnecting"
            ? t("desk.reconnecting")
            : phase === "closed"
              ? t("desk.closed")
              : t("desk.unavailable");

  return (
    <div className="desk" ref={frame}>
      <div className="desk-bar">
        <span className={`dot ${phase === "connected" ? "on" : ""}`} />
        <span className="desk-status">{status}</span>
        <span className="spacer" />
        <label className="check">
          <input
            type="checkbox"
            checked={viewOnly}
            onChange={(e) => setViewOnly(e.target.checked)}
          />
          {t("desk.viewOnly")}
        </label>
        <button onClick={() => setFit((f) => !f)} disabled={phase !== "connected"}>
          {fit ? t("desk.oneToOne") : t("desk.fit")}
        </button>
        <button onClick={fullscreen} disabled={phase !== "connected"}>
          {t("desk.fullscreen")}
        </button>
        {(phase === "closed" || phase === "error") && (
          <button
            className="primary"
            onClick={() => {
              retries.current = 0;
              setAttempt((a) => a + 1);
            }}
          >
            {t("desk.reconnect")}
          </button>
        )}
      </div>
      {error && (
        <div className="desk-error">
          <strong>{t("desk.failed")}</strong> {error.message}
        </div>
      )}
      <div className="desk-screen" ref={screen} hidden={phase === "error"} />
    </div>
  );
}
