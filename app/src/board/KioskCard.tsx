import { NotHere } from "../ui/NotHere";
import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { useBoardActions } from "./actions";

interface Kiosk {
  labwc: boolean;
  on: boolean;
  browser: string | null;
  config: Partial<Record<"url" | "rotate" | "cursor" | "panel" | "blank", string>>;
}

/** Kiosk mode: the board's desktop opens one web page full screen at start. */
export function KioskCard({ session }: { session: Session }) {
  const { t } = useT();
  const { run, dialogs } = useBoardActions(session);
  const [k, setK] = useState<Kiosk | null>(null);
  const [url, setUrl] = useState("http://localhost:8123");
  const [rotate, setRotate] = useState("normal");
  const [cursor, setCursor] = useState(true);
  const [panel, setPanel] = useState(false);
  const [blank, setBlank] = useState(false);
  const [note, setNote] = useState<string | null>(null);

  const load = useCallback(
    () =>
      run<Kiosk>("kiosk.status").then(
        (r) => {
          if (!r) return;
          setK(r);
          if (r.on) {
            setUrl(r.config.url ?? "");
            setRotate(r.config.rotate ?? "normal");
            setCursor(r.config.cursor !== "show");
            setPanel(r.config.panel === "yes");
            setBlank(r.config.blank === "yes");
          }
        },
        () => {},
      ),
    [run],
  );
  useEffect(() => {
    void load();
  }, [load]);

  if (!k?.labwc) {
    // Known board without it: say why; unknown board or still loading: nothing.
    if (session.board && (k !== null || !session.board.capabilities.labwc))
      return (
        <>
          {dialogs}
          <NotHere title={t("kiosk.title")} reason={t("caps.needLabwc")} />
        </>
      );
    return dialogs;
  }
  const valid = /^(https?|file):\/\/\S+$/.test(url.trim());

  const apply = async (on: boolean) => {
    setNote(null);
    try {
      const r = on
        ? await run(
            "kiosk.enable",
            {
              url: url.trim(),
              rotate,
              cursor: cursor ? "hide" : "show",
              panel: panel ? "yes" : "no",
              blank: blank ? "yes" : "no",
            },
            { title: t("kiosk.enableConfirm"), text: t("kiosk.enableText", { url: url.trim() }) },
          )
        : await run(
            "kiosk.disable",
            {},
            { title: t("kiosk.disableConfirm"), text: t("kiosk.disableText") },
          );
      if (r) {
        setNote(t("kiosk.relogin"));
        void load();
      }
    } catch (e) {
      setNote(errorOf(e).message);
    }
  };

  return (
    <section className="sys-card">
      {dialogs}
      <h3>{t("kiosk.title")}</h3>
      <p className="muted small">{k.on ? t("kiosk.on") : t("kiosk.hint")}</p>
      {!k.browser && <p className="notice">{t("kiosk.noBrowser")}</p>}
      <div className="sched-form">
        <label>
          {t("kiosk.url")}
          <input
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder="http://localhost:1880/ui"
          />
        </label>
        <label>
          {t("kiosk.rotate")}
          <select value={rotate} onChange={(e) => setRotate(e.target.value)}>
            <option value="normal">0°</option>
            <option value="90">90°</option>
            <option value="180">180°</option>
            <option value="270">270°</option>
          </select>
        </label>
        <label className="check">
          <input type="checkbox" checked={cursor} onChange={(e) => setCursor(e.target.checked)} />
          {t("kiosk.hideCursor")}
        </label>
        <label className="check">
          <input type="checkbox" checked={panel} onChange={(e) => setPanel(e.target.checked)} />
          {t("kiosk.keepPanel")}
        </label>
        <label className="check">
          <input type="checkbox" checked={blank} onChange={(e) => setBlank(e.target.checked)} />
          {t("kiosk.blank")}
        </label>
      </div>
      <div className="row">
        <button
          className="primary"
          disabled={!valid || !k.browser}
          onClick={() => void apply(true)}
        >
          {k.on ? t("kiosk.update") : t("kiosk.enable")}
        </button>
        {k.on && (
          <button className="danger" onClick={() => void apply(false)}>
            {t("kiosk.disable")}
          </button>
        )}
      </div>
      {note && <p className="notice">{note}</p>}
    </section>
  );
}
