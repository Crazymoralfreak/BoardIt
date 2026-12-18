import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { useBoardActions } from "./actions";

interface JetsonPower {
  present: boolean;
  current?: string;
  id?: number | null;
  modes: { id: number; name: string }[];
}

/** NVIDIA Jetson power modes (nvpmodel): see the current one and switch, after a confirmation. */
export function JetsonPowerCard({ session }: { session: Session }) {
  const { t } = useT();
  const { run, dialogs } = useBoardActions(session);
  const [power, setPower] = useState<JetsonPower | null>(null);
  const [pick, setPick] = useState<number | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    () =>
      run<JetsonPower>("jetson.power").then(
        (p) => {
          if (!p) return;
          setPower(p);
          setPick(p.id ?? null);
        },
        (e) => setNote(errorOf(e).message),
      ),
    [run],
  );
  useEffect(() => {
    void load();
  }, [load]);

  if (!power?.present) return dialogs;
  const apply = async () => {
    if (pick == null) return;
    setBusy(true);
    setNote(null);
    try {
      const name = power.modes.find((m) => m.id === pick)?.name ?? String(pick);
      const out = await run<{ text?: string }>(
        "jetson.power_set",
        { mode: String(pick) },
        { title: t("jetson.setTitle", { name }), text: t("jetson.setText") },
      );
      if (out != null) {
        setNote(out.text?.trim() || t("jetson.done"));
        await load();
      }
    } catch (e) {
      setNote(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="sys-card">
      {dialogs}
      <h3>{t("jetson.title")}</h3>
      <p>{t("jetson.current", { name: power.current || "?" })}</p>
      {power.modes.length > 0 && (
        <div className="row">
          <select value={pick ?? ""} onChange={(e) => setPick(Number(e.target.value))}>
            {power.modes.map((m) => (
              <option key={m.id} value={m.id}>
                {m.id}: {m.name}
              </option>
            ))}
          </select>
          <button disabled={busy || pick == null || pick === power.id} onClick={() => void apply()}>
            {t("jetson.apply")}
          </button>
        </div>
      )}
      <p className="muted small">{t("jetson.hint")}</p>
      {note && <pre className="board-log">{note}</pre>}
    </section>
  );
}
