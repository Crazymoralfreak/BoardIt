// "Microcontrollers" on the Boards page: the user's own ESP boards and ESP ports found now.
// Nothing here opens a port: the list comes from the port list only.
import { ask } from "@tauri-apps/plugin-dialog";
import { useState } from "react";

import { useT } from "../i18n";
import { errorOf } from "../api";
import { CHIP_LABEL, espApi, type EspPort, type SavedEsp } from "./api";
import { useEspBoards } from "./saved";

const mb = (bytes: number) => (bytes ? `${Math.round(bytes / (1 << 20))} MB` : "");

function SavedCard(p: {
  board: SavedEsp;
  at?: { port: EspPort; sure: boolean };
  onOpen: (port: string) => void;
  onChange: (list: SavedEsp[]) => void;
}) {
  const { t } = useT();
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(p.board.name);
  const [error, setError] = useState("");
  const online = !!p.at;
  const where = p.at
    ? t(p.at.sure ? "espBoards.onPort" : "espBoards.probablyOn", { port: p.at.port.name })
    : p.board.ports[0]
      ? t("espBoards.lastOn", { port: p.board.ports[0] })
      : "";
  const edit = async (e: Parameters<typeof espApi.editSaved>[1]) => {
    try {
      p.onChange(await espApi.editSaved(p.board.id, e));
      setError("");
    } catch (x) {
      setError(errorOf(x).message);
    }
  };
  return (
    <div className={`card ${online ? "online" : "offline"}`}>
      <div className="card-main">
        <div className="card-title">
          <span className="board-icon" title={CHIP_LABEL[p.board.chip]}>
            ⌁
          </span>
          {editing ? (
            <input
              className="esp-rename"
              value={name}
              autoFocus
              aria-label={t("espBoards.rename")}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && name.trim()) {
                  void edit({ kind: "rename", name });
                  setEditing(false);
                }
                if (e.key === "Escape") {
                  setName(p.board.name);
                  setEditing(false);
                }
              }}
            />
          ) : (
            p.board.name
          )}
          <span className={`card-state ${online ? "online" : "offline"}`}>
            <span className="dot" />
            {online ? t("espBoards.connected") : t("espBoards.disconnected")}
          </span>
        </div>
        <div className="card-sub">
          {[CHIP_LABEL[p.board.chip], mb(p.board.flashBytes), where].filter(Boolean).join(" · ")}
        </div>
        {error && <div className="error-text small">{error}</div>}
      </div>
      <div className="card-actions">
        {editing && (
          <button
            onClick={() => {
              setName(p.board.name);
              setEditing(false);
            }}
          >
            {t("common.cancel")}
          </button>
        )}
        <button
          disabled={editing && !name.trim()}
          onClick={() => {
            if (editing) {
              void edit({ kind: "rename", name });
              setEditing(false);
            } else {
              setName(p.board.name);
              setEditing(true);
            }
          }}
        >
          {editing ? t("common.save") : t("espBoards.rename")}
        </button>
        <button
          className="primary"
          disabled={!p.at}
          title={p.at ? undefined : t("espBoards.plugIn")}
          onClick={() => p.at && p.onOpen(p.at.port.name)}
        >
          {t("espBoards.open")}
        </button>
        <button
          className="ghost icon"
          title={t("espBoards.forget")}
          aria-label={t("espBoards.forget")}
          onClick={() =>
            void ask(t("espBoards.forgetAsk", { name: p.board.name }), {
              title: t("espBoards.forget"),
              kind: "warning",
            }).then((ok) => {
              if (ok) void edit({ kind: "forget" });
            })
          }
        >
          ✕
        </button>
      </div>
    </div>
  );
}

function PortCard({ port, onOpen }: { port: EspPort; onOpen: (port: string) => void }) {
  const { t } = useT();
  return (
    <div className="card online">
      <div className="card-main">
        <div className="card-title">
          <span className="board-icon">⌁</span>
          {port.certain ? t("espBoards.newEsp", { port: port.name }) : port.name}
        </div>
        <div className="card-sub">
          {port.certain ? t("espBoards.newHint") : (port.product ?? t("espBoards.serialPort"))}
        </div>
      </div>
      <div className="card-actions">
        <button className="primary" onClick={() => onOpen(port.name)}>
          {t("espBoards.open")}
        </button>
        <button className="ghost icon card-forget-gap" tabIndex={-1} aria-hidden="true">
          ✕
        </button>
      </div>
    </div>
  );
}

/** The Boards page section. `onOpen` shows the ESP page on that port. */
export function EspBoards({
  visible,
  onOpen,
}: {
  visible: boolean;
  onOpen: (port: string) => void;
}) {
  const { t } = useT();
  const { ports, saved, setSaved, located } = useEspBoards(visible);
  const fresh = ports.filter((p) => !located.byPort.has(p.name));
  const sure = fresh.filter((p) => p.certain);
  const maybe = fresh.filter((p) => !p.certain);
  return (
    <section className="group board-cards">
      <h2>{t("espBoards.title", { count: saved.length + sure.length })}</h2>
      {saved.length === 0 && sure.length === 0 && <p className="empty">{t("espBoards.empty")}</p>}
      {saved.map((b) => (
        <SavedCard
          key={b.id}
          board={b}
          at={located.byBoard.get(b.id)}
          onOpen={onOpen}
          onChange={setSaved}
        />
      ))}
      {sure.map((p) => (
        <PortCard key={p.name} port={p} onOpen={onOpen} />
      ))}
      {maybe.length > 0 && (
        <details className="esp-maybe">
          <summary>
            {t("espBoards.maybe", {
              count: maybe.length,
              ports: maybe.map((p) => p.name).join(", "),
            })}
          </summary>
          {maybe.map((p) => (
            <PortCard key={p.name} port={p} onOpen={onOpen} />
          ))}
        </details>
      )}
    </section>
  );
}
