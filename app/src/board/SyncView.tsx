import { useEffect, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { useBoardActions } from "./actions";
import { boardApi, type SyncSpec } from "./api";

interface SyncSaved {
  local: string;
  remote: string;
  exclude: string;
  after: string;
}

const mb = (n: number) => (n / 1048576).toFixed(n < 10 * 1048576 ? 1 : 0);
const stamp = () => new Date().toISOString().slice(0, 16).replace(/[:T]/g, "-");

/** Folder sync to the board, folder and whole-card backups, restore of a folder. */
export function SyncView({ session }: { session: Session; active: boolean }) {
  const { t } = useT();
  const { run, toFile, dialogs } = useBoardActions(session);
  const id = session.info.id;
  const docName = `sync-${session.info.profileId || "adhoc"}`;
  const [form, setForm] = useState<SyncSaved>({ local: "", remote: "", exclude: "", after: "" });
  const [task, setTask] = useState<number | null>(null);
  const [log, setLog] = useState<string[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [backupDir, setBackupDir] = useState("~");
  const backupTask = useRef<number | null>(null);

  const push = (line: string) =>
    setLog((l) => [...l.slice(-300), `${new Date().toLocaleTimeString()}  ${line}`]);

  useEffect(() => {
    let stop = false;
    Promise.all([api.docGet<SyncSaved>(docName), boardApi.syncDefaultExclude(), api.filesHome(id)])
      .then(([saved, ex, home]) => {
        if (stop) return;
        setForm(
          saved ?? { local: "", remote: `${home}/project`, exclude: ex.join(", "), after: "" },
        );
      })
      .catch(() => {});
    return () => {
      stop = true;
    };
  }, [docName, id]);

  useEffect(
    () => () => {
      if (task != null) void boardApi.stop(id, task);
    },
    [id, task],
  );

  const startSync = async () => {
    setError(null);
    const spec: SyncSpec = {
      local: form.local,
      remote: form.remote.trim(),
      exclude: form.exclude
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      after: form.after,
      initial: true,
    };
    try {
      await api.docSet(docName, form);
      const tk = await boardApi.syncStart(id, spec, (m) => {
        if (m.type === "uploaded") push(`↑ ${m.path} (${m.bytes} B)`);
        else if (m.type === "batch") push(t("sync.batch", { files: m.files, ms: m.ms }));
        else if (m.type === "command")
          push(`$ ${form.after} → ${m.code ?? "?"}\n${m.output.trimEnd()}`);
        else push(`⚠ ${m.message}`);
      });
      setTask(tk);
      push(t("sync.started", { local: spec.local, remote: spec.remote }));
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const stopSync = async () => {
    if (task != null) await boardApi.stop(id, task).catch(() => {});
    setTask(null);
    push(t("sync.stopped"));
  };

  const backup = async (kind: "folder" | "card") => {
    setError(null);
    let total = 0;
    try {
      if (kind === "folder") {
        const info = await run<{ dir: string; bytes: number }>("backup.size", { dir: backupDir });
        total = info?.bytes ?? 0;
      } else {
        const info = await run<{ device: string; bytes: number }>("backup.card_info");
        if (!info) return;
        total = info.bytes;
      }
    } catch (e) {
      setError(errorOf(e).message);
      return;
    }
    const name =
      kind === "folder"
        ? `${session.info.title}-${backupDir.replace(/[^\w.-]+/g, "_")}-${stamp()}.tar.gz`
        : `${session.info.title}-card-${stamp()}.img.gz`;
    const path = await save({
      defaultPath: name,
      filters: [{ name: "gzip", extensions: [kind === "folder" ? "tar.gz" : "img.gz", "gz"] }],
    });
    if (!path) return;
    setBusy(kind);
    setProgress("");
    const started = Date.now();
    try {
      const tk = await toFile(
        kind === "folder" ? "backup.folder" : "backup.card",
        kind === "folder" ? { dir: backupDir } : {},
        path,
        (m) => {
          if (m.type === "progress") {
            const secs = (Date.now() - started) / 1000;
            setProgress(
              t(kind === "folder" ? "backup.progressFolder" : "backup.progressCard", {
                got: mb(m.bytes),
                total: mb(total),
                speed: mb(m.bytes / Math.max(secs, 1)),
              }),
            );
          } else {
            backupTask.current = null;
            setBusy(null);
            if (m.type === "done") {
              setProgress("");
              push(t("backup.done", { path, size: mb(m.bytes) }));
            } else {
              setError(m.message === "sudo_password" ? t("board.sudoNeeded") : m.message);
            }
          }
        },
        kind === "card"
          ? { title: t("backup.cardConfirm"), text: t("backup.cardText", { size: mb(total) }) }
          : {},
      );
      if (tk == null) setBusy(null);
      else backupTask.current = tk;
    } catch (e) {
      setBusy(null);
      setError(errorOf(e).message);
    }
  };

  const cancelBackup = async () => {
    if (backupTask.current != null) await boardApi.stop(id, backupTask.current).catch(() => {});
    backupTask.current = null;
    setBusy(null);
    push(t("backup.cancelled"));
  };

  const restore = async () => {
    setError(null);
    const local = await open({ filters: [{ name: "tar.gz", extensions: ["gz", "tgz"] }] });
    if (typeof local !== "string") return;
    const remote = `/tmp/boardit-restore-${Date.now()}.tar.gz`;
    setBusy("restore");
    try {
      await api.upload(id, local, remote, () => {});
      const r = await run(
        "backup.restore",
        { archive: remote, dir: backupDir },
        { title: t("backup.restoreConfirm"), text: t("backup.restoreText", { dir: backupDir }) },
      );
      if (r) push(t("backup.restored", { dir: backupDir }));
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(null);
    }
  };

  const syncing = task != null;
  return (
    <div className="board-view sync-view">
      {dialogs}
      <section className="sys-card">
        <h3>{t("sync.title")}</h3>
        <p className="muted">{t("sync.hint")}</p>
        <div className="form-grid">
          <label>{t("sync.local")}</label>
          <div className="row">
            <input value={form.local} readOnly placeholder={t("sync.pick")} />
            <button
              disabled={syncing}
              onClick={() =>
                void open({ directory: true }).then((d) => {
                  if (typeof d === "string") setForm({ ...form, local: d });
                })
              }
            >
              {t("sync.choose")}
            </button>
          </div>
          <label>{t("sync.remote")}</label>
          <input
            value={form.remote}
            disabled={syncing}
            onChange={(e) => setForm({ ...form, remote: e.target.value })}
          />
          <label>{t("sync.exclude")}</label>
          <input
            value={form.exclude}
            disabled={syncing}
            onChange={(e) => setForm({ ...form, exclude: e.target.value })}
          />
          <label>{t("sync.after")}</label>
          <input
            value={form.after}
            disabled={syncing}
            placeholder="python3 main.py"
            onChange={(e) => setForm({ ...form, after: e.target.value })}
          />
        </div>
        <div className="row">
          {syncing ? (
            <button className="danger" onClick={() => void stopSync()}>
              {t("sync.stop")}
            </button>
          ) : (
            <button
              className="primary"
              disabled={!form.local || !form.remote.startsWith("/")}
              onClick={() => void startSync()}
            >
              {t("sync.start")}
            </button>
          )}
          {syncing && <span className="badge ok">● {t("sync.watching")}</span>}
        </div>
      </section>

      <section className="sys-card">
        <h3>{t("backup.title")}</h3>
        <p className="muted">{t("backup.hint")}</p>
        <div className="row">
          <label>{t("backup.folder")}</label>
          <input
            value={backupDir}
            disabled={busy != null}
            onChange={(e) => setBackupDir(e.target.value)}
          />
          <button disabled={busy != null || !backupDir} onClick={() => void backup("folder")}>
            {t("backup.saveFolder")}
          </button>
          <button disabled={busy != null || !backupDir} onClick={() => void restore()}>
            {t("backup.restore")}
          </button>
        </div>
        <div className="row">
          <button disabled={busy != null} onClick={() => void backup("card")}>
            {t("backup.saveCard")}
          </button>
          <span className="muted">{t("backup.cardHint")}</span>
        </div>
        {busy && (
          <div className="row">
            <span>{progress || t("common.loading")}</span>
            {(busy === "folder" || busy === "card") && (
              <button onClick={() => void cancelBackup()}>{t("common.cancel")}</button>
            )}
          </div>
        )}
      </section>

      {error && <div className="banner error">{error}</div>}
      {log.length > 0 && <pre className="board-log">{log.join("\n")}</pre>}
    </div>
  );
}
