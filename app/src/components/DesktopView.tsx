import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import RFB from "@novnc/novnc";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { save } from "@tauri-apps/plugin-dialog";
import { pictureDir, videoDir, join as joinLocal } from "@tauri-apps/api/path";
import { api, errorOf } from "../api";
import { boardApi } from "../board/api";
import { useFileDrop } from "../drop";
import { useBoardActions } from "../board/actions";
import { listen, speak } from "../board/audio";
import type { Session } from "../session";
import { useT } from "../i18n";

interface Output {
  name: string;
  description: string;
  enabled: boolean;
  headless: boolean;
  width: number | null;
  height: number | null;
}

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
  const [sound, setSound] = useState<(() => void) | null>(null);
  const [mic, setMic] = useState<(() => void) | null>(null);
  const [audioNote, setAudioNote] = useState<string | null>(null);
  const { stream: streamRecipe, dialogs: audioDialogs } = useBoardActions(session);
  const [installing, setInstalling] = useState(false);

  // Sound and microphone stop with the view.
  const soundRef = useRef(sound);
  const micRef = useRef(mic);
  useEffect(() => {
    soundRef.current = sound;
    micRef.current = mic;
  });
  useEffect(
    () => () => {
      soundRef.current?.();
      micRef.current?.();
    },
    [],
  );

  const toggleSound = async () => {
    if (sound) {
      sound();
      setSound(null);
      return;
    }
    setAudioNote(null);
    try {
      const stop = await listen(session.info.id, (err) => {
        setSound(null);
        if (err) setAudioNote(err);
      });
      setSound(() => stop);
    } catch (e) {
      setAudioNote(errorOf(e).message);
    }
  };

  const toggleMic = async () => {
    if (mic) {
      mic();
      setMic(null);
      return;
    }
    setAudioNote(null);
    try {
      const task = await streamRecipe(
        "audio.speak",
        {},
        (m) => {
          if (m.type === "end") {
            setMic((f) => {
              f?.();
              return null;
            });
            if (m.code) setAudioNote(m.error ?? `exit ${m.code}`);
          }
        },
        { title: t("desk.micAsk", { board: session.info.title }) },
      );
      if (task === null) return;
      const stop = await speak(session.info.id, task);
      setMic(() => stop);
    } catch (e) {
      setAudioNote(errorOf(e).message);
    }
  };
  const [fit, setFit] = useState(true);
  const [attempt, setAttempt] = useState(0);
  const retries = useRef(0);
  const [outputs, setOutputs] = useState<Output[]>([]);
  const [output, setOutput] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [recording, setRecording] = useState<number | null>(null);
  const recorder = useRef<MediaRecorder | null>(null);

  const flash = (text: string) => {
    setNote(text);
    window.setTimeout(() => setNote(null), 4000);
  };

  const loadOutputs = () =>
    boardApi.run<Output[]>(id, "screen.outputs").then(setOutputs, () => setOutputs([]));

  useEffect(() => {
    boardApi.run<Output[]>(id, "screen.outputs").then(setOutputs, () => setOutputs([]));
  }, [id]);

  // Files dropped on the screen land on the board's desktop.
  useFileDrop(
    screen,
    (paths) => {
      void (async () => {
        try {
          const dir = await invoke<string>("drop_dir", { id, kind: "desktop" });
          for (const local of paths) {
            const name = local.split(/[\\/]/).pop() ?? local;
            await api.upload(id, local, `${dir}/${name}`, (x) =>
              setNote(
                t("drop.uploading", {
                  name,
                  pct: x.total ? Math.round((x.done / x.total) * 100) : 0,
                }),
              ),
            );
          }
          flash(t("drop.done", { dir }));
        } catch (e) {
          flash(errorOf(e).message);
        }
      })();
    },
    phase === "connected",
  );

  const canvas = () => screen.current?.querySelector("canvas") ?? null;
  const stamp = () => new Date().toISOString().slice(0, 19).replace(/[T:]/g, "-");

  const snapshot = async () => {
    const c = canvas();
    if (!c) return;
    const blob = await new Promise<Blob | null>((r) => c.toBlob(r, "image/png"));
    if (!blob) return;
    const defaultPath = await pictureDir()
      .then((d) => joinLocal(d, `${session.info.title}-${stamp()}.png`))
      .catch(() => `screen-${stamp()}.png`);
    const path = await save({ defaultPath, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!path) return;
    await api.localWrite(path, new Uint8Array(await blob.arrayBuffer()));
    flash(t("desk.saved", { path }));
  };

  const toggleRecord = async () => {
    if (recorder.current) {
      recorder.current.stop();
      return;
    }
    const c = canvas();
    if (!c) return;
    const chunks: Blob[] = [];
    const type = MediaRecorder.isTypeSupported("video/webm;codecs=vp9")
      ? "video/webm;codecs=vp9"
      : "video/webm";
    const r = new MediaRecorder(c.captureStream(15), {
      mimeType: type,
      videoBitsPerSecond: 4_000_000,
    });
    r.ondataavailable = (e) => e.data.size && chunks.push(e.data);
    r.onstop = async () => {
      recorder.current = null;
      setRecording(null);
      const defaultPath = await videoDir()
        .then((d) => joinLocal(d, `${session.info.title}-${stamp()}.webm`))
        .catch(() => `screen-${stamp()}.webm`);
      const path = await save({ defaultPath, filters: [{ name: "WebM", extensions: ["webm"] }] });
      if (!path) return;
      const bytes = new Uint8Array(await new Blob(chunks, { type }).arrayBuffer());
      await api.localWrite(path, bytes);
      flash(t("desk.saved", { path }));
    };
    r.start(1000);
    recorder.current = r;
    setRecording(Date.now());
  };

  const switchOutput = async (name: string) => {
    setOutput(name);
    await api.desktopStop(id).catch(() => {});
    retries.current = 0;
    setAttempt((a) => a + 1);
  };

  const setMode = async (o: Output, size: string) => {
    try {
      await boardApi.run(id, "screen.mode", { output: o.name, size });
      await loadOutputs();
    } catch (e) {
      flash(errorOf(e).message);
    }
  };

  useEffect(() => {
    const el = screen.current;
    if (!el) return;
    let cancelled = false;
    let client: RFB | null = null;
    let retryTimer: number | undefined;
    setPhase("starting");
    setError(null);

    api
      .desktopStart(id, output || undefined)
      .then(({ url, password }) => {
        if (cancelled) return;
        setPhase("connecting");
        // An X11 desktop (x11vnc) has a one-time password only this connection knows.
        client = new RFB(
          el,
          url,
          password ? { shared: true, credentials: { password } } : { shared: true },
        );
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
  }, [id, attempt, session]); // eslint-disable-line react-hooks/exhaustive-deps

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

  /** Install the VNC server the board's desktop needs (asks first), then start again. */
  const installVnc = async (app: "x11vnc" | "wayvnc") => {
    setInstalling(true);
    try {
      const code = await new Promise<number | null>((resolve, reject) => {
        streamRecipe(
          "apps.install",
          { app },
          (m) => {
            if (m.type === "end") resolve(m.code ?? 0);
          },
          { title: t("desk.installVnc", { name: app }), text: t("desk.installText") },
        ).then((started) => started === null && resolve(null), reject);
      });
      if (code === 0) {
        retries.current = 0;
        setAttempt((a) => a + 1);
      }
    } catch (e) {
      setError(errorOf(e));
    } finally {
      setInstalling(false);
    }
  };
  return (
    <div className="desk" ref={frame}>
      {audioDialogs}
      <div className="desk-bar">
        <button
          className={sound ? "on" : ""}
          onClick={() => void toggleSound()}
          title={t("desk.soundHint")}
        >
          {sound ? "🔊" : "🔈"} {t("desk.sound")}
        </button>
        <button
          className={mic ? "on" : ""}
          onClick={() => void toggleMic()}
          title={t("desk.micHint")}
        >
          🎙 {t("desk.mic")}
        </button>
        {audioNote && <span className="muted small">{audioNote}</span>}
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
        <button
          onClick={() => void snapshot()}
          disabled={phase !== "connected"}
          title={t("desk.snapshotHint")}
        >
          {t("desk.snapshot")}
        </button>
        <button
          className={recording ? "danger" : ""}
          onClick={() => void toggleRecord()}
          disabled={phase !== "connected" && !recording}
        >
          {recording ? t("desk.recStop") : t("desk.record")}
        </button>
        {outputs.length > 1 && (
          <select
            value={output}
            aria-label={t("desk.output")}
            onChange={(e) => void switchOutput(e.target.value)}
          >
            <option value="">{t("desk.outputAuto")}</option>
            {outputs.map((o) => (
              <option key={o.name} value={o.name}>
                {o.name}
              </option>
            ))}
          </select>
        )}
        {outputs
          .filter((o) => o.headless && (!output || o.name === output))
          .slice(0, 1)
          .map((o) => (
            <select
              key={o.name}
              value={`${o.width}x${o.height}`}
              aria-label={t("desk.resolution")}
              title={t("desk.resolutionHint")}
              onChange={(e) => void setMode(o, e.target.value)}
            >
              {["1280x720", "1600x900", "1920x1080", "2560x1440", "1024x768"].map((m) => (
                <option key={m}>{m}</option>
              ))}
              {!["1280x720", "1600x900", "1920x1080", "2560x1440", "1024x768"].includes(
                `${o.width}x${o.height}`,
              ) && <option>{`${o.width}x${o.height}`}</option>}
            </select>
          ))}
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
          {(error.kind === "desktop_no_x11vnc" || error.kind === "desktop_no_wayvnc") && (
            <div className="row">
              <button
                className="primary"
                disabled={installing}
                onClick={() =>
                  void installVnc(error.kind === "desktop_no_x11vnc" ? "x11vnc" : "wayvnc")
                }
              >
                {installing
                  ? t("desk.installing")
                  : t("desk.installVnc", {
                      name: error.kind === "desktop_no_x11vnc" ? "x11vnc" : "wayvnc",
                    })}
              </button>
            </div>
          )}
        </div>
      )}
      <div className="desk-screen" ref={screen} hidden={phase === "error"} />
      {note && <div className="drop-note">{note}</div>}
    </div>
  );
}
