import { useCallback, useEffect, useState } from "react";
import { errorOf } from "../api";
import { useT, type TKey } from "../i18n";
import type { Session } from "../session";
import { useBoardActions } from "./actions";

interface Check {
  id: string;
  status: "ok" | "warn" | "bad" | "unknown";
  value?: string;
  fix?: string | null;
  security?: number;
  total?: number;
  ports?: string[];
  keys?: boolean;
}

const ICON = { ok: "✓", warn: "!", bad: "✕", unknown: "?" } as const;

/** Read-only security audit with "fix" buttons that ask first and can be undone. */
export function SecurityCard({ session }: { session: Session }) {
  const { t } = useT();
  const { run, stream, dialogs } = useBoardActions(session);
  const [checks, setChecks] = useState<Check[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [log, setLog] = useState("");

  const load = useCallback(
    () =>
      run<{ checks: Check[] }>("security.audit").then(
        (r) => {
          if (r) setChecks(r.checks);
          setError(null);
        },
        (e) => setError(errorOf(e).message),
      ),
    [run],
  );

  const audit = useCallback(async () => {
    setBusy(true);
    await load();
    setBusy(false);
  }, [load]);

  useEffect(() => {
    load().finally(() => setBusy(false));
  }, [load]);

  const fix = async (c: Check) => {
    if (!c.fix) return;
    setError(null);
    try {
      if (c.fix === "security.auto_updates") {
        setLog("");
        await stream(
          c.fix,
          {},
          (m) => {
            if (m.type === "text") setLog((l) => (l + m.data + "\n").slice(-20000));
            if (m.type === "end") void audit();
          },
          { title: t("sec.fixTitle"), text: t("sec.fix.auto_updates") },
        );
        return;
      }
      const r = await run(
        c.fix,
        {},
        { title: t("sec.fixTitle"), text: t(`sec.fix.${c.id}` as TKey) },
      );
      if (r) await audit();
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const detail = (c: Check) => {
    if (c.id === "updates")
      return t("sec.updatesDetail", { security: c.security ?? 0, total: c.total ?? 0 });
    if (c.id === "listening") return (c.ports ?? []).join(", ");
    if (c.id === "firewall") return c.value === "none" ? t("sec.noFirewall") : c.value;
    if (c.value) return c.value;
    return "";
  };

  return (
    <section className="sys-card">
      {dialogs}
      <h3>{t("sec.title")}</h3>
      <p className="muted">{t("sec.hint")}</p>
      <div className="row">
        <button disabled={busy} onClick={() => void audit()}>
          {busy ? t("common.loading") : t("sec.recheck")}
        </button>
      </div>
      {error && <div className="banner error">{error}</div>}
      {checks && (
        <ul className="sec-list">
          {checks.map((c) => (
            <li key={c.id} className={`sec-${c.status}`}>
              <span className="sec-icon" aria-hidden>
                {ICON[c.status]}
              </span>
              <div>
                <b>{t(`sec.check.${c.id}` as TKey)}</b>
                <span className="muted"> — {t(`sec.status.${c.status}`)}</span>
                {detail(c) && <div className="muted small">{detail(c)}</div>}
                {(c.status === "warn" || c.status === "bad") && (
                  <div className="small">{t(`sec.advice.${c.id}` as TKey)}</div>
                )}
              </div>
              {c.fix && c.status !== "ok" && (
                <button onClick={() => void fix(c)}>{t("sec.fixButton")}</button>
              )}
            </li>
          ))}
        </ul>
      )}
      {log && <pre className="board-log">{log}</pre>}
    </section>
  );
}
