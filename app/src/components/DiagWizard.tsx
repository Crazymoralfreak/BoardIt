import { useState } from "react";
import { api, errorOf, type DiagResult } from "../api";
import { useT } from "../i18n";
import { useEscape } from "../ui/useEscape";

const MARK = { ok: "✓", warn: "!", fail: "✗", skip: "–" } as const;

/** "Same Wi-Fi, but I can't see my board": step-by-step checks and one diagnosis. */
export function DiagWizard({
  initial,
  onClose,
  onUart,
}: {
  initial: string;
  onClose: () => void;
  onUart?: () => void;
}) {
  const { t } = useT();
  useEscape(onClose);
  const [input, setInput] = useState(initial);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<DiagResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [hide, setHide] = useState(true);
  const [copied, setCopied] = useState(false);

  const run = async () => {
    setRunning(true);
    setResult(null);
    setError(null);
    try {
      setResult(await api.diag(input.trim()));
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setRunning(false);
    }
  };

  const copy = async () => {
    if (!result) return;
    await navigator.clipboard.writeText(hide ? result.textMasked : result.text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const d = result?.report.diagnosis;
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>{t("diag.title")}</h2>
        <p className="muted">{t("diag.intro")}</p>
        <div className="row">
          <input
            autoFocus
            placeholder={t("diag.placeholder")}
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && input.trim() && !running && run()}
          />
          <button className="primary" onClick={run} disabled={running || !input.trim()}>
            {running ? t("diag.running") : t("diag.run")}
          </button>
        </div>
        {error && <p className="error">{error}</p>}
        {result && (
          <>
            <ul className="checks">
              {result.report.checks.map((c) => (
                <li key={c.id} className={c.status}>
                  <span className="mark">{MARK[c.status]}</span>
                  <span className="title">{c.title}</span>
                  <span className="detail">{c.detail}</span>
                </li>
              ))}
            </ul>
            {d && (
              <div className={`diagnosis ${d.kind === "ok" ? "good" : "bad"}`}>
                <h3>{d.title}</h3>
                <p>{d.explanation}</p>
                {d.solutions.length > 0 && (
                  <ol>
                    {d.solutions.map((s) => (
                      <li key={s}>{s}</li>
                    ))}
                  </ol>
                )}
              </div>
            )}
            <div className="row end">
              <label className="check">
                <input type="checkbox" checked={hide} onChange={(e) => setHide(e.target.checked)} />
                {t("diag.hide")}
              </label>
              <button onClick={copy}>{copied ? t("diag.copied") : t("diag.copy")}</button>
            </div>
          </>
        )}
        {onUart && <p className="muted small">{t("uart.fromDiag")}</p>}
        <div className="row end">
          {onUart && <button onClick={onUart}>{t("uart.open")}</button>}
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
      </div>
    </div>
  );
}
