import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { api, type AgentAsk, type AgentLogEntry, type AgentSettings, type Profile } from "../api";
import { useT } from "../i18n";
import { Row, Section, Switch } from "../ui";

/** "Agents" section of the settings page: MCP access, permissions, journal. */
export function AgentsSection({
  value,
  onChange,
}: {
  value: AgentSettings;
  onChange: (v: AgentSettings) => void;
}) {
  const { t } = useT();
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [config, setConfig] = useState("");
  const [log, setLog] = useState<AgentLogEntry[]>([]);
  const [copied, setCopied] = useState(false);
  const set = <K extends keyof AgentSettings>(k: K, v: AgentSettings[K]) =>
    onChange({ ...value, [k]: v });

  const reload = useCallback(() => {
    api.agentJournal(50).then(setLog, () => {});
  }, []);

  useEffect(() => {
    api.profiles().then(setProfiles, () => {});
    api.agentClientConfig().then(setConfig, () => {});
    reload();
    const timer = setInterval(reload, 3000);
    return () => clearInterval(timer);
  }, [reload]);

  const allBoards = value.boards.length === 0;
  const toggleBoard = (id: string, on: boolean) => {
    const current = allBoards ? profiles.map((p) => p.id) : value.boards;
    const next = on ? [...new Set([...current, id])] : current.filter((b) => b !== id);
    set("boards", next.length === profiles.length ? [] : next);
  };

  return (
    <Section title={t("agents.title")}>
      <p className="muted small">{t("agents.intro")}</p>
      <Row label={t("agents.enabled")} hint={t("agents.enabledHint")}>
        <Switch
          checked={value.enabled}
          onChange={(v) => set("enabled", v)}
          label={t("agents.enabled")}
        />
      </Row>
      {value.enabled && (
        <>
          <Row label={t("agents.boards")} hint={t("agents.boardsHint")}>
            <div className="agents-boards">
              {profiles.length === 0 && <span className="muted">{t("agents.noBoards")}</span>}
              {profiles.map((p) => (
                <label key={p.id} className="check">
                  <input
                    type="checkbox"
                    checked={allBoards || value.boards.includes(p.id)}
                    onChange={(e) => toggleBoard(p.id, e.target.checked)}
                  />
                  {p.name}
                </label>
              ))}
            </div>
          </Row>
          <Row label={t("agents.read")} hint={t("agents.readHint")}>
            <span className="muted">{t("agents.always")}</span>
          </Row>
          <Row label={t("agents.commands")} hint={t("agents.confirmHint")}>
            <Switch
              checked={value.allowCommands}
              onChange={(v) => set("allowCommands", v)}
              label={t("agents.commands")}
            />
          </Row>
          <Row label={t("agents.files")} hint={t("agents.confirmHint")}>
            <Switch
              checked={value.allowFileWrite}
              onChange={(v) => set("allowFileWrite", v)}
              label={t("agents.files")}
            />
          </Row>
          <Row label={t("agents.gpio")} hint={t("agents.gpioHint")}>
            <Switch
              checked={value.allowGpioWrite}
              onChange={(v) => set("allowGpioWrite", v)}
              label={t("agents.gpio")}
            />
          </Row>
        </>
      )}
      <h3>{t("agents.connect")}</h3>
      <p className="muted small">{t("agents.connectHint")}</p>
      <pre className="agents-config">{config}</pre>
      <div className="row">
        <button
          onClick={() =>
            void writeText(config).then(() => {
              setCopied(true);
              setTimeout(() => setCopied(false), 1500);
            })
          }
        >
          {copied ? t("agents.copied") : t("agents.copy")}
        </button>
      </div>
      <h3>{t("agents.journal")}</h3>
      {log.length === 0 ? (
        <p className="muted small">{t("agents.journalEmpty")}</p>
      ) : (
        <>
          <table className="agents-log">
            <tbody>
              {log.map((e, i) => (
                <tr key={i} className={`agent-${e.outcome}`}>
                  <td className="muted">{new Date(e.atMs).toLocaleTimeString()}</td>
                  <td>{e.client}</td>
                  <td>
                    <code>{e.tool}</code>
                  </td>
                  <td>{e.board}</td>
                  <td>{t(`agents.outcome.${e.outcome}`)}</td>
                  <td className="muted agents-detail" title={e.detail}>
                    {e.detail}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="row">
            <button onClick={() => void api.agentJournalClear().then(reload)}>
              {t("agents.clear")}
            </button>
          </div>
        </>
      )}
    </Section>
  );
}

/** Asks the user about an agent's risky action. One question at a time, oldest first. */
export function AgentConfirm() {
  const { t, td } = useT();
  const [queue, setQueue] = useState<AgentAsk[]>([]);
  const [left, setLeft] = useState(0);

  useEffect(() => {
    const a = listen<AgentAsk>("agent:confirm", (e) => setQueue((q) => [...q, e.payload]));
    const b = listen<number>("agent:closed", (e) =>
      setQueue((q) => q.filter((x) => x.id !== e.payload)),
    );
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, []);

  const ask = queue[0];
  useEffect(() => {
    if (!ask) return;
    const end = Date.now() + ask.timeoutS * 1000;
    const tick = () => setLeft(Math.max(0, Math.round((end - Date.now()) / 1000)));
    tick();
    const timer = setInterval(tick, 500);
    return () => clearInterval(timer);
  }, [ask]);

  if (!ask) return null;
  const answer = (allowed: boolean) => {
    void api.agentAnswer(ask.id, allowed);
    setQueue((q) => q.filter((x) => x.id !== ask.id));
  };
  return (
    <div className="modal-backdrop">
      <div className="modal agent-confirm" role="alertdialog">
        <h2>{t("agents.askTitle", { client: ask.client || "agent" })}</h2>
        <p>
          {td(`agents.tool.${ask.tool}`, undefined, ask.tool)} · <b>{ask.board}</b>
        </p>
        <pre className="agent-summary">{ask.summary}</pre>
        {ask.tool === "gpio_write" && <p className="notice warn small">{t("agents.gpioWarn")}</p>}
        <p className="muted small">{t("agents.askLeft", { s: left })}</p>
        <div className="row end">
          <button onClick={() => answer(false)}>{t("agents.deny")}</button>
          <button className="primary" onClick={() => answer(true)}>
            {t("agents.allow")}
          </button>
        </div>
      </div>
    </div>
  );
}
