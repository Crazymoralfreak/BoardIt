import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorOf, type Settings } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { terminalText } from "./snippets";

interface Msg {
  role: "user" | "assistant";
  content: string;
  tools?: { name: string; ok: boolean; result: string }[];
}

const PRESETS = [
  { id: "ollama", url: "http://localhost:11434/v1" },
  { id: "lmstudio", url: "http://localhost:1234/v1" },
] as const;

/** Chat with a local or hosted model that can use the same tools as `BoardIt mcp`. */
export function AssistantView({ session }: ViewProps) {
  const { t } = useT();
  const [settings, setSettings] = useState<Settings | null>(null);
  const [models, setModels] = useState<string[] | null>(null);
  const [hasKey, setHasKey] = useState(false);
  const [key, setKey] = useState("");
  const [showSetup, setShowSetup] = useState(false);
  const [msgs, setMsgs] = useState<Msg[]>([]);
  const [input, setInput] = useState("");
  const [withTerm, setWithTerm] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    api.settingsGet().then(
      (s) => {
        setSettings(s);
        if (!s.assistant.model) setShowSetup(true);
      },
      () => {},
    );
    invoke<boolean>("assistant_has_key").then(setHasKey, () => {});
  }, []);

  useEffect(() => {
    listRef.current?.scrollTo(0, listRef.current.scrollHeight);
  }, [msgs, busy]);

  const save = (patch: Partial<Settings["assistant"]>) => {
    if (!settings) return;
    const next = { ...settings, assistant: { ...settings.assistant, ...patch } };
    setSettings(next);
    void api.settingsSet(next).then(setSettings, (e) => setError(errorOf(e).message));
  };

  const loadModels = (url: string) => {
    setModels(null);
    setError(null);
    invoke<string[]>("assistant_models", { baseUrl: url }).then(
      (m) => {
        setModels(m);
        if (m.length && settings && !m.includes(settings.assistant.model)) save({ model: m[0] });
      },
      (e) => {
        setModels([]);
        setError(errorOf(e).message);
      },
    );
  };

  const send = async (text: string) => {
    const q = text.trim();
    if (!q || busy) return;
    const history: Msg[] = [...msgs, { role: "user", content: q }];
    setMsgs(history);
    setInput("");
    setBusy(true);
    setError(null);
    const ctx = [
      t("ai.ctxBoard", {
        name: session.info.title,
        host: session.info.address,
        profile: session.info.profileId,
      }),
      withTerm ? terminalText(session.info.id) : "",
    ]
      .filter(Boolean)
      .join("\n\nTerminal:\n");
    try {
      const r = await invoke<{ text: string; tools: Msg["tools"] }>("assistant_chat", {
        history: history.map(({ role, content }) => ({ role, content })),
        context: ctx,
      });
      setMsgs([...history, { role: "assistant", content: r.text || "…", tools: r.tools }]);
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  if (!settings) return <div className="board-view muted">{t("common.loading")}</div>;
  const a = settings.assistant;

  return (
    <div className="board-view ai-view">
      <div className="ai-bar">
        <span className="muted small">
          {a.model ? t("ai.using", { model: a.model }) : t("ai.noModel")}
        </span>
        <button className="ghost" onClick={() => setShowSetup(!showSetup)}>
          {t("ai.setup")}
        </button>
        {msgs.length > 0 && (
          <button className="ghost" onClick={() => setMsgs([])}>
            {t("ai.clear")}
          </button>
        )}
      </div>

      {showSetup && (
        <section className="sys-card ai-setup">
          <p className="muted small">{t("ai.setupHint")}</p>
          <div className="row">
            {PRESETS.map((p) => (
              <button
                key={p.id}
                className={a.baseUrl === p.url ? "primary" : ""}
                onClick={() => {
                  save({ baseUrl: p.url });
                  loadModels(p.url);
                }}
              >
                {t(`ai.preset.${p.id}`)}
              </button>
            ))}
          </div>
          <label>
            {t("ai.baseUrl")}
            <input
              value={a.baseUrl}
              onChange={(e) =>
                setSettings({ ...settings, assistant: { ...a, baseUrl: e.target.value } })
              }
              onBlur={(e) => save({ baseUrl: e.target.value })}
            />
          </label>
          <div className="row">
            <label className="grow">
              {t("ai.model")}
              {models && models.length > 0 ? (
                <select value={a.model} onChange={(e) => save({ model: e.target.value })}>
                  {models.map((m) => (
                    <option key={m}>{m}</option>
                  ))}
                </select>
              ) : (
                <input
                  value={a.model}
                  placeholder="llama3.2"
                  onChange={(e) =>
                    setSettings({ ...settings, assistant: { ...a, model: e.target.value } })
                  }
                  onBlur={(e) => save({ model: e.target.value })}
                />
              )}
            </label>
            <button onClick={() => loadModels(a.baseUrl)}>{t("ai.loadModels")}</button>
          </div>
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              invoke("assistant_set_key", { key }).then(
                () => {
                  setHasKey(key.trim() !== "");
                  setKey("");
                },
                (err) => setError(errorOf(err).message),
              );
            }}
          >
            <input
              type="password"
              autoComplete="off"
              value={key}
              placeholder={hasKey ? t("ai.keySaved") : t("ai.keyOptional")}
              onChange={(e) => setKey(e.target.value)}
            />
            <button type="submit">
              {key ? t("ai.keySave") : hasKey ? t("ai.keyDelete") : t("ai.keySave")}
            </button>
          </form>
          <p className="muted small">{t("ai.permissions")}</p>
        </section>
      )}

      <div className="ai-list" ref={listRef}>
        {msgs.length === 0 && (
          <div className="ai-empty">
            <p className="muted">{t("ai.empty")}</p>
            {(["ai.ex1", "ai.ex2", "ai.ex3"] as const).map((k) => (
              <button key={k} className="ghost" disabled={!a.model} onClick={() => void send(t(k))}>
                {t(k)}
              </button>
            ))}
          </div>
        )}
        {msgs.map((m, i) => (
          <div key={i} className={`ai-msg ${m.role}`}>
            {m.tools && m.tools.length > 0 && (
              <details className="ai-tools">
                <summary>
                  {t("ai.toolsUsed", { list: m.tools.map((x) => x.name).join(", ") })}
                </summary>
                {m.tools.map((x, j) => (
                  <pre key={j} className={x.ok ? "" : "bad"}>
                    {x.name}: {x.result}
                  </pre>
                ))}
              </details>
            )}
            <div className="ai-text">{m.content}</div>
          </div>
        ))}
        {busy && <div className="ai-msg assistant muted">{t("ai.thinking")}</div>}
      </div>

      {error && <div className="banner error">{error}</div>}
      <form
        className="ai-input"
        onSubmit={(e) => {
          e.preventDefault();
          void send(input);
        }}
      >
        <textarea
          rows={2}
          value={input}
          placeholder={t("ai.placeholder")}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send(input);
            }
          }}
        />
        <div className="col">
          <label className="check small">
            <input
              type="checkbox"
              checked={withTerm}
              onChange={(e) => setWithTerm(e.target.checked)}
            />
            {t("ai.withTerm")}
          </label>
          <button type="submit" className="primary" disabled={busy || !input.trim() || !a.model}>
            {t("ai.send")}
          </button>
        </div>
      </form>
    </div>
  );
}
