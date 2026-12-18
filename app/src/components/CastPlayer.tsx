import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { parse, type Cast } from "../board/cast";
import { useT } from "../i18n";
import { useEscape } from "../ui/useEscape";

/** Play a terminal recording (.cast). Long pauses are cut to 2 s. */
export function CastPlayer({ onClose }: { onClose: () => void }) {
  const { t } = useT();
  useEscape(onClose);
  const host = useRef<HTMLDivElement>(null);
  const [cast, setCast] = useState<Cast | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [speed, setSpeed] = useState(1);
  const [pos, setPos] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [run, setRun] = useState(0);

  const pick = async (f: File | undefined) => {
    if (!f) return;
    try {
      setCast(parse(await f.text()));
      setError(null);
      setRun((n) => n + 1);
    } catch (e) {
      setError(String(e instanceof Error ? e.message : e));
    }
  };

  useEffect(() => {
    if (!cast || !host.current) return;
    const term = new Terminal({
      cols: cast.width,
      rows: cast.height,
      disableStdin: true,
      fontSize: 13,
    });
    term.open(host.current);
    let i = 0;
    let clock = 0;
    let timer = 0;
    const step = () => {
      if (i >= cast.events.length) {
        setPlaying(false);
        return;
      }
      const [at, data] = cast.events[i];
      term.write(data);
      i += 1;
      setPos(i);
      const next = cast.events[i];
      if (!next) return step();
      const gap = Math.min(2, Math.max(0, next[0] - at));
      clock = next[0];
      timer = window.setTimeout(step, (gap * 1000) / speed);
    };
    void clock;
    void Promise.resolve().then(() => setPlaying(true));
    step();
    return () => {
      window.clearTimeout(timer);
      term.dispose();
    };
  }, [cast, speed, run]);

  return (
    <div className="modal-backdrop">
      <div className="modal wide">
        <h2>{t("cast.player")}</h2>
        <div className="row">
          <input
            type="file"
            accept=".cast,application/x-asciicast"
            onChange={(e) => void pick(e.target.files?.[0])}
          />
          <select value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
            {[1, 2, 4, 8].map((s) => (
              <option key={s} value={s}>
                {s}×
              </option>
            ))}
          </select>
          <button disabled={!cast} onClick={() => setRun((n) => n + 1)}>
            {t("cast.replay")}
          </button>
          {cast && (
            <span className="muted small">
              {playing ? "▶" : "■"} {pos} / {cast.events.length}
            </span>
          )}
        </div>
        {error && <p className="error">{error}</p>}
        <div ref={host} className="cast-screen" />
        <div className="actions">
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
      </div>
    </div>
  );
}
