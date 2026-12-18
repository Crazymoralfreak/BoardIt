import { useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { boardApi } from "./api";

interface Cameras {
  tool: boolean;
  cameras: { index: number; sensor: string; width: number; height: number }[];
}

const SIZES = [
  [640, 480],
  [1280, 720],
  [1920, 1080],
] as const;

/** Live preview from the board's camera (MJPEG over SSH) and photos to this computer. */
export function CameraView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const [cams, setCams] = useState<Cameras | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cam, setCam] = useState(0);
  const [size, setSize] = useState(0);
  const [live, setLive] = useState(false);
  const [frame, setFrame] = useState<string | null>(null);
  const [fps, setFps] = useState(0);
  const [busy, setBusy] = useState(false);
  const [detect, setDetect] = useState("none");

  useEffect(() => {
    if (!active || cams) return;
    boardApi
      .run<Cameras>(id, "camera.list")
      .then(setCams)
      .catch((e) => setError(errorOf(e).message));
  }, [active, cams, id]);

  useEffect(() => {
    if (!live || !active) return;
    let task: number | null = null;
    let stopped = false;
    let frames = 0;
    const started = Date.now();
    const [width, height] = SIZES[size];
    boardApi
      .stream(id, "camera.mjpeg", { camera: cam, width, height, fps: 15, detect }, (m) => {
        if (m.type === "frame") {
          frames += 1;
          setFrame(m.jpeg);
          setFps(Math.round((frames * 1000) / Math.max(1, Date.now() - started)));
        } else if (m.type === "end") {
          setLive(false);
          if (m.code !== 0) setError(m.error || t("cam.ended"));
        }
      })
      .then((x) => {
        if (stopped) void boardApi.stop(id, x);
        else task = x;
      })
      .catch((e) => {
        setError(errorOf(e).message);
        setLive(false);
      });
    return () => {
      stopped = true;
      if (task !== null) void boardApi.stop(id, task);
    };
  }, [live, active, id, cam, size, detect, t]);

  const photo = async () => {
    setBusy(true);
    setError(null);
    try {
      const wasLive = live;
      setLive(false);
      if (wasLive) await new Promise((r) => setTimeout(r, 600));
      const [width, height] = SIZES[2];
      const v = await boardApi.run<{ jpeg: string }>(id, "camera.snapshot", {
        camera: cam,
        width,
        height,
      });
      setFrame(v.jpeg);
      const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-");
      const path = await save({
        defaultPath: `${session.info.title}-${stamp}.jpg`,
        filters: [{ name: "JPEG", extensions: ["jpg"] }],
      });
      if (path) await boardApi.saveBase64(path, v.jpeg);
      if (wasLive) setLive(true);
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  if (cams && !cams.tool) return <div className="pane-empty">{t("cam.noTool")}</div>;
  if (cams && cams.cameras.length === 0)
    return (
      <div className="pane-empty">
        <p>{t("cam.none")}</p>
        <p className="muted small">{t("cam.noneHint")}</p>
        <button onClick={() => setCams(null)}>{t("common.refresh")}</button>
      </div>
    );

  return (
    <div className="board-view">
      <div className="row board-bar">
        {cams && cams.cameras.length > 1 && (
          <select value={cam} onChange={(e) => setCam(Number(e.target.value))}>
            {cams.cameras.map((c) => (
              <option key={c.index} value={c.index}>
                {c.index}: {c.sensor}
              </option>
            ))}
          </select>
        )}
        {cams?.cameras[0] && <span className="muted small">{cams.cameras[cam]?.sensor}</span>}
        <select value={size} onChange={(e) => setSize(Number(e.target.value))}>
          {SIZES.map(([w, h], i) => (
            <option key={w} value={i}>
              {w}×{h}
            </option>
          ))}
        </select>
        <select
          value={detect}
          onChange={(e) => setDetect(e.target.value)}
          title={t("cam.detectHint")}
        >
          <option value="none">{t("cam.detectNone")}</option>
          <option value="hailo-yolov8">Hailo · YOLOv8</option>
          <option value="hailo-yolov6">Hailo · YOLOv6</option>
          <option value="hailo-pose">Hailo · {t("cam.pose")}</option>
          <option value="imx500-ssd">AI Camera · MobileNet SSD</option>
          <option value="imx500-posenet">AI Camera · PoseNet</option>
        </select>
        <button className={live ? "" : "primary"} onClick={() => setLive(!live)} disabled={!cams}>
          {live ? t("cam.stop") : t("cam.start")}
        </button>
        <button onClick={() => void photo()} disabled={!cams || busy}>
          {busy ? t("cam.taking") : t("cam.photo")}
        </button>
        {live && <span className="muted small">{t("cam.fps", { fps })}</span>}
      </div>
      {error && <div className="banner error">{error}</div>}
      <div className="cam-frame">
        {frame ? (
          <img alt="" src={`data:image/jpeg;base64,${frame}`} />
        ) : (
          <span className="muted">{t("cam.idle")}</span>
        )}
      </div>
    </div>
  );
}
