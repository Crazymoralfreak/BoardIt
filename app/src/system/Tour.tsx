import { useEffect, useLayoutEffect, useState } from "react";
import { useT } from "../i18n";

/** The newcomer's tour of the System page: each step lights up one element. */
export const TOUR = [
  { target: "palette", key: "palette" },
  { target: "canvas", key: "wire" },
  { target: "inspector", key: "rule" },
  { target: "sim", key: "sim" },
  { target: "deploy", key: "deploy" },
] as const;

export const TOUR_SEEN = "boardit.tour.system";

export function Tour({ onClose }: { onClose: () => void }) {
  const { t, td } = useT();
  const [i, setI] = useState(0);
  const [box, setBox] = useState<DOMRect | null>(null);
  const step = TOUR[i];

  useLayoutEffect(() => {
    const measure = () => {
      const el = document.querySelector(`[data-tour="${step.target}"]`);
      setBox(el ? el.getBoundingClientRect() : null);
    };
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [step.target]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowRight" && i + 1 < TOUR.length) setI(i + 1);
      else if (e.key === "ArrowLeft" && i > 0) setI(i - 1);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [i, onClose]);

  const pad = 6;
  // The card sits beside the element, inside the window.
  const W = 320;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let left = box ? box.right + 14 : vw / 2 - W / 2;
  if (box && left + W > vw - 10) left = box.left - W - 14;
  if (box && left < 10) left = Math.min(vw - W - 10, Math.max(10, box.left));
  let top = box ? box.top : vh / 2 - 80;
  if (box && box.width > vw * 0.5) top = Math.min(box.bottom + 12, vh - 200);
  top = Math.max(10, Math.min(top, vh - 200));

  return (
    <div className="tour" role="dialog" aria-modal="true" aria-label={t("tour.title")}>
      {box && (
        <div
          className="tour-hole"
          style={{
            left: box.left - pad,
            top: box.top - pad,
            width: box.width + pad * 2,
            height: box.height + pad * 2,
          }}
        />
      )}
      <div className="tour-card" style={{ left, top, width: W }}>
        <p className="muted small">{t("tour.step", { n: i + 1, of: TOUR.length })}</p>
        <h3>{td(`tour.${step.key}.title`)}</h3>
        <p>{td(`tour.${step.key}.text`)}</p>
        <div className="row">
          <button className="link" onClick={onClose}>
            {t("tour.skip")}
          </button>
          <span className="grow" />
          {i > 0 && <button onClick={() => setI(i - 1)}>← {t("system.build.prev")}</button>}
          <button
            className="primary"
            autoFocus
            onClick={() => (i + 1 < TOUR.length ? setI(i + 1) : onClose())}
          >
            {i + 1 < TOUR.length ? `${t("system.build.next")} →` : t("tour.finish")}
          </button>
        </div>
      </div>
    </div>
  );
}
