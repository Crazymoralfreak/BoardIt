import { useState } from "react";
import { api, errorOf, type DiagResult } from "../api";

const MARK = { ok: "✓", warn: "!", fail: "✗", skip: "–" } as const;

/** "Same Wi-Fi, but I can't see my board": step-by-step checks and one diagnosis. */
export function DiagWizard({ initial, onClose }: { initial: string; onClose: () => void }) {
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
        <h2>Не вижу плату</h2>
        <p className="muted">
          BoardIt проверит сеть шаг за шагом и подскажет, что мешает подключению. На плате ничего не
          меняется.
        </p>
        <div className="row">
          <input
            autoFocus
            placeholder="raspberrypi.local, IP-адрес или имя профиля"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && input.trim() && !running && run()}
          />
          <button className="primary" onClick={run} disabled={running || !input.trim()}>
            {running ? "Проверяю…" : "Проверить"}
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
                скрыть IP и MAC
              </label>
              <button onClick={copy}>{copied ? "Скопировано" : "Скопировать отчёт"}</button>
            </div>
          </>
        )}
        <div className="row end">
          <button onClick={onClose}>Закрыть</button>
        </div>
      </div>
    </div>
  );
}
