import { useEffect, useState } from "react";
import { api, type Telemetry } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { boardApi } from "../board/api";

interface Thumb {
  desktop: boolean;
  mime?: string;
  data?: string;
  error?: string;
}

/** One board on the wall: a rare low-quality screen frame and its state. */
function Tile({
  session,
  visible,
  onOpen,
}: {
  session: Session;
  visible: boolean;
  onOpen: () => void;
}) {
  const { t } = useT();
  const id = session.info.id;
  const [thumb, setThumb] = useState<Thumb | null>(null);
  const [tel, setTel] = useState<Telemetry | null>(null);
  const open = session.state === "open";

  useEffect(() => {
    if (!visible || !open) return;
    let alive = true;
    const tick = () => {
      void boardApi.run<Thumb>(id, "desktop.thumb", { width: 480 }).then(
        (v) => alive && setThumb(v),
        () => {},
      );
      void api.telemetry(id).then(
        (v) => alive && setTel(v),
        () => {},
      );
    };
    tick();
    const timer = window.setInterval(tick, 10_000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [id, visible, open]);

  const warn = tel?.throttled?.under_voltage_now || tel?.throttled?.throttled_now;
  return (
    <button className="wall-tile" onClick={onOpen}>
      <div className="wall-screen">
        {thumb?.desktop && thumb.data ? (
          <img src={`data:${thumb.mime ?? "image/jpeg"};base64,${thumb.data}`} alt="" />
        ) : (
          <span className="muted">
            {!open ? t("wall.offline") : thumb ? t("wall.noDesktop") : "…"}
          </span>
        )}
      </div>
      <div className="wall-info">
        <span className={`dot ${open ? "ok" : "off"}`} />
        <b className="grow">{session.info.title}</b>
        {tel?.temp_c != null && (
          <span className={tel.temp_c >= 75 ? "error" : ""}>{tel.temp_c.toFixed(0)} °C</span>
        )}
        {tel?.cpu_usage_pct != null && <span>CPU {tel.cpu_usage_pct.toFixed(0)}%</span>}
        {warn && <span className="error">⚡</span>}
      </div>
    </button>
  );
}

/** Every connected board at a glance; click one to open it. */
export function WallView({
  sessions,
  visible,
  onOpen,
}: {
  sessions: Session[];
  visible: boolean;
  onOpen: (profileId: string) => void;
}) {
  const { t } = useT();
  const real = sessions.filter((s) => !s.isVirtual);
  return (
    <div className="wall">
      {real.length === 0 && <p className="muted">{t("wall.empty")}</p>}
      {real.map((s) => (
        <Tile
          key={s.info.id}
          session={s}
          visible={visible}
          onOpen={() => onOpen(s.info.profileId)}
        />
      ))}
    </div>
  );
}
