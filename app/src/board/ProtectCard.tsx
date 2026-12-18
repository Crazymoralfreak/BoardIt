import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { useBoardActions } from "./actions";

interface Protect {
  overlayNow: boolean;
  overlayBoot: boolean;
  journal: string;
  watchdog: string;
  watchdogDevice: boolean;
  watchdogOurs: boolean;
  raspiConfig: boolean;
}

/** Spare the SD card and recover from hangs: read-only overlay, journal in RAM, watchdog. */
export function ProtectCard({ session }: { session: Session }) {
  const { t } = useT();
  const { run, dialogs } = useBoardActions(session);
  const [st, setSt] = useState<Protect | null>(null);
  const [note, setNote] = useState<string | null>(null);

  const load = useCallback(
    () =>
      run<Protect>("protect.status").then(
        (v) => v && setSt(v),
        (e) => setNote(errorOf(e).message),
      ),
    [run],
  );
  useEffect(() => {
    void Promise.resolve().then(load);
  }, [load]);

  const act = async (
    recipe: string,
    params: Record<string, string>,
    title: string,
    text?: string,
  ) => {
    setNote(null);
    try {
      const v = await run<{ reboot?: boolean }>(recipe, params, { title, text });
      if (v === null) return;
      setNote(v.reboot ? t("protect.rebootNeeded") : t("protect.done"));
      void load();
    } catch (e) {
      setNote(errorOf(e).message);
    }
  };

  return (
    <section className="sys-card">
      {dialogs}
      <h3>{t("protect.title")}</h3>
      {st && (
        <>
          {st.overlayNow && <p className="banner warn">{t("protect.overlayActive")}</p>}
          <div className="row">
            <span className="grow">
              <b>{t("protect.overlay")}</b>: {st.overlayNow ? t("protect.on") : t("protect.off")}
              {st.overlayBoot !== st.overlayNow &&
                ` → ${t("protect.afterReboot", { state: st.overlayBoot ? t("protect.on") : t("protect.off") })}`}
              <div className="muted small">{t("protect.overlayHint")}</div>
            </span>
            {st.raspiConfig && (
              <button
                onClick={() =>
                  void act(
                    "protect.overlay",
                    { on: st.overlayBoot ? "off" : "on" },
                    st.overlayBoot ? t("protect.overlayOffAsk") : t("protect.overlayOnAsk"),
                    st.overlayBoot ? undefined : t("protect.overlayOnText"),
                  )
                }
              >
                {st.overlayBoot ? t("protect.turnOff") : t("protect.turnOn")}
              </button>
            )}
          </div>
          <div className="row">
            <span className="grow">
              <b>{t("protect.journal")}</b>:{" "}
              {st.journal === "volatile" ? t("protect.journalRam") : t("protect.journalCard")}
              <div className="muted small">{t("protect.journalHint")}</div>
            </span>
            <button
              onClick={() =>
                void act(
                  "protect.journal",
                  { mode: st.journal === "volatile" ? "persistent" : "volatile" },
                  st.journal === "volatile"
                    ? t("protect.journalCardAsk")
                    : t("protect.journalRamAsk"),
                )
              }
            >
              {st.journal === "volatile" ? t("protect.journalToCard") : t("protect.journalToRam")}
            </button>
          </div>
          <div className="row">
            <span className="grow">
              <b>{t("protect.watchdog")}</b>:{" "}
              {st.watchdog === "0" || st.watchdog === "infinity" || !st.watchdogDevice
                ? t("protect.off")
                : t("protect.watchdogOn", { time: st.watchdog })}
              <div className="muted small">{t("protect.watchdogHint")}</div>
            </span>
            <select
              value=""
              disabled={!st.watchdogDevice}
              onChange={(e) =>
                e.target.value &&
                void act(
                  "protect.watchdog",
                  { seconds: e.target.value },
                  t("protect.watchdogAsk", {
                    value: e.target.value === "off" ? t("protect.off") : `${e.target.value} s`,
                  }),
                )
              }
            >
              <option value="">{t("protect.change")}</option>
              <option value="15">15 s</option>
              <option value="30">30 s</option>
              <option value="60">60 s</option>
              {st.watchdogOurs && <option value="off">{t("protect.watchdogDefault")}</option>}
            </select>
          </div>
        </>
      )}
      {note && <p className="notice">{note}</p>}
    </section>
  );
}
