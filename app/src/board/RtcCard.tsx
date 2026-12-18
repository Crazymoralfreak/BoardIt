import { NotHere } from "../ui/NotHere";
import { useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { useBoardActions } from "./actions";

interface Rtc {
  present: boolean;
  name: string | null;
  rtcTime: string | null;
  systemTime: number;
  ntp: boolean;
  synced: boolean;
  timezone: string | null;
  batteryUv: number | null;
  chargingUv: number | null;
  wakeAt: number | null;
}

/** Pi 5 real-time clock: time, battery, charging, and power off with a timed wake-up. */
export function RtcCard({ session }: { session: Session }) {
  const { t } = useT();
  const { run, dialogs } = useBoardActions(session);
  const [rtc, setRtc] = useState<Rtc | null>(null);
  const [minutes, setMinutes] = useState(60);
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    run<Rtc>("rtc.status").then(
      (r) => r && setRtc(r),
      () => {},
    );
  }, [run]);

  if (!rtc?.present) {
    // Known board without it: say why; unknown board or still loading: nothing.
    if (session.board && (rtc !== null || !session.board.capabilities.rtc))
      return (
        <>
          {dialogs}
          <NotHere title={t("rtc.title")} reason={t("caps.noRtc")} />
        </>
      );
    return dialogs;
  }
  const drift = rtc.rtcTime ? Number(rtc.rtcTime) - rtc.systemTime : null;
  const bat = rtc.batteryUv ? rtc.batteryUv / 1e6 : 0;
  const charging = (rtc.chargingUv ?? 0) > 0;

  return (
    <section className="sys-card">
      {dialogs}
      <h3>{t("rtc.title")}</h3>
      <p>
        {rtc.synced
          ? t("rtc.synced", { tz: rtc.timezone ?? "" })
          : rtc.ntp
            ? t("rtc.notSynced")
            : t("rtc.noNtp")}
        {drift != null && Math.abs(drift) > 2 && (
          <span className="muted"> · {t("rtc.drift", { s: drift })}</span>
        )}
      </p>
      <p className="muted small">
        {bat > 0.5 ? t("rtc.battery", { v: bat.toFixed(2) }) : t("rtc.noBattery")}
        {" · "}
        {charging ? t("rtc.charging") : t("rtc.notCharging")}
      </p>
      <div className="row">
        <button
          onClick={() =>
            void run<{ ok: boolean }>(
              "rtc.charging",
              { on: charging ? "no" : "yes" },
              {
                title: charging ? t("rtc.chargeOff") : t("rtc.chargeOn"),
                text: t("rtc.chargeText"),
              },
            ).then(
              (r) => r && setNote(t("cfg.rebootNeeded")),
              (e) => setNote(errorOf(e).message),
            )
          }
        >
          {charging ? t("rtc.chargeOff") : t("rtc.chargeOn")}
        </button>
      </div>
      <h4>{t("rtc.wakeTitle")}</h4>
      <div className="row">
        <select
          value={minutes}
          onChange={(e) => setMinutes(Number(e.target.value))}
          aria-label={t("rtc.after")}
        >
          {[10, 30, 60, 180, 480, 1440].map((m) => (
            <option key={m} value={m}>
              {m < 60 ? t("rtc.min", { n: m }) : t("rtc.hours", { n: m / 60 })}
            </option>
          ))}
        </select>
        <button
          className="danger"
          onClick={() =>
            void run(
              "rtc.wake",
              { minutes },
              { title: t("rtc.wakeConfirm"), text: t("rtc.wakeText", { n: minutes }) },
            ).then(
              (r) => {
                if (r) {
                  session.expectReboot = true;
                  setNote(t("rtc.wakeSet"));
                }
              },
              (e) => setNote(errorOf(e).message),
            )
          }
        >
          {t("rtc.wakeButton")}
        </button>
      </div>
      {note && <p className="notice">{note}</p>}
    </section>
  );
}
