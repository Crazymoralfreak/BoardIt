import { useCallback, useEffect, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ask } from "./dialogs";
import { TextFileEditor } from "./TextFileEditor";
import { downloadDir, join as joinLocal } from "@tauri-apps/api/path";
import { api, errorOf, formatBytes, type FileEntry } from "../api";
import type { Session } from "../session";
import { useT } from "../i18n";
import { useFileDrop } from "../drop";

function parent(path: string): string {
  const t = path.replace(/\/+$/, "");
  const i = t.lastIndexOf("/");
  return i <= 0 ? "/" : t.slice(0, i);
}

function join(dir: string, name: string): string {
  return dir.endsWith("/") ? dir + name : `${dir}/${name}`;
}

/** Small in-app text prompt (window.prompt shows a browser-style "localhost" title). */
export function NamePrompt({
  title,
  initial,
  onDone,
  allowSlash = false,
}: {
  title: string;
  initial: string;
  onDone: (value: string | null) => void;
  allowSlash?: boolean;
}) {
  const { t } = useT();
  const [value, setValue] = useState(initial);
  const ok = value.trim() !== "" && (allowSlash || !value.includes("/"));
  return (
    <div className="modal-backdrop" onClick={() => onDone(null)}>
      <form
        className="modal"
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          if (ok) onDone(value.trim());
        }}
      >
        <h2>{title}</h2>
        <div className="row">
          <input autoFocus value={value} onChange={(e) => setValue(e.target.value)} />
        </div>
        <div className="row end">
          <button type="button" onClick={() => onDone(null)}>
            {t("common.cancel")}
          </button>
          <button className="primary" type="submit" disabled={!ok}>
            OK
          </button>
        </div>
      </form>
    </div>
  );
}

function baseName(local: string): string {
  return local.split(/[\\/]/).pop() ?? local;
}

/** SFTP file browser: navigate, download, upload, create folder, rename, delete. */
export function FilesView({ session }: { session: Session }) {
  const { t } = useT();
  const id = session.info.id;
  const [dir, setDir] = useState<string | null>(null);
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [prompt, setPrompt] = useState<{
    title: string;
    initial: string;
    then: (name: string) => void;
  } | null>(null);

  const load = useCallback(
    async (path: string) => {
      setError(null);
      try {
        setEntries(await api.filesList(id, path));
        setDir(path);
        setSelected(null);
      } catch (e) {
        setError(errorOf(e).message);
      }
    },
    [id],
  );

  useEffect(() => {
    api
      .filesHome(id)
      .then(load)
      .catch((e) => setError(errorOf(e).message));
  }, [id, load]);

  const run = async (
    label: string,
    fn: (progress: (d: number, t: number) => void) => Promise<unknown>,
  ) => {
    setError(null);
    setBusy(label);
    try {
      await fn((d, t) => setBusy(`${label} ${t ? Math.round((d / t) * 100) : 0}%`));
      if (dir) await load(dir);
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(null);
    }
  };

  const download = async (f: FileEntry) => {
    const defaultPath = await downloadDir()
      .then((d) => joinLocal(d, f.name))
      .catch(() => f.name);
    const local = await save({ defaultPath });
    if (!local) return;
    await run(t("files.downloading", { name: f.name }), (p) =>
      api.download(id, f.path, local, (x) => p(x.done, x.total)),
    );
  };

  const uploadPaths = async (locals: string[]) => {
    if (!dir) return;
    for (const local of locals) {
      const name = baseName(local);
      await run(t("files.uploading", { name }), (p) =>
        api.upload(id, local, join(dir, name), (x) => p(x.done, x.total)),
      );
    }
  };

  const upload = async () => {
    const picked = await open({ multiple: true, directory: false });
    if (picked) await uploadPaths(Array.isArray(picked) ? picked : [picked]);
  };

  const box = useRef<HTMLDivElement>(null);
  useFileDrop(box, (paths) => void uploadPaths(paths), !!dir);

  const mkdir = () => {
    if (!dir) return;
    setPrompt({
      title: t("files.newFolder"),
      initial: "",
      then: (name) => void run(t("files.creating"), () => api.mkdir(id, join(dir, name))),
    });
  };

  const rename = (f: FileEntry) =>
    setPrompt({
      title: t("files.renameTitle", { name: f.name }),
      initial: f.name,
      then: (name) => {
        if (name !== f.name)
          void run(t("files.renaming"), () => api.rename(id, f.path, join(parent(f.path), name)));
      },
    });

  const remove = async (f: FileEntry) => {
    const sure = await ask(
      t(f.is_dir ? "files.deleteAskDir" : "files.deleteAsk", { name: f.name }),
      {
        title: t("files.deleteTitle"),
        kind: "warning",
        okLabel: t("common.delete"),
        cancelLabel: t("common.cancel"),
      },
    );
    if (sure) await run(t("files.deleting"), () => api.remove(id, f.path));
  };

  return (
    <div className="files" ref={box}>
      {prompt && (
        <NamePrompt
          title={prompt.title}
          initial={prompt.initial}
          onDone={(v) => {
            setPrompt(null);
            if (v) prompt.then(v);
          }}
        />
      )}
      <div className="files-bar">
        <button
          onClick={() => dir && load(parent(dir))}
          disabled={!dir || dir === "/"}
          title={t("files.up")}
        >
          ↑
        </button>
        <input
          className="path"
          value={dir ?? ""}
          onChange={(e) => setDir(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && dir && load(dir)}
          spellCheck={false}
        />
        <button onClick={() => dir && load(dir)} title={t("common.refresh")}>
          ⟳
        </button>
        <button onClick={upload} disabled={!!busy}>
          {t("files.upload")}
        </button>
        <button onClick={mkdir} disabled={!!busy}>
          {t("files.folder")}
        </button>
      </div>
      {busy && <div className="notice">{busy}</div>}
      {error && <div className="notice error">{error}</div>}
      <div className="files-list">
        <table>
          <thead>
            <tr>
              <th>{t("files.name")}</th>
              <th className="num">{t("files.size")}</th>
              <th>{t("files.modified")}</th>
              <th>{t("files.mode")}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {entries.map((f) => (
              <tr
                key={f.path}
                className={selected === f.path ? "selected" : undefined}
                onClick={() => setSelected(f.path)}
                onDoubleClick={() => (f.is_dir ? load(f.path) : download(f))}
              >
                <td>
                  <span className="ficon">{f.is_dir ? "📁" : f.is_symlink ? "🔗" : "📄"}</span>
                  {f.name}
                </td>
                <td className="num">{f.is_dir ? "" : formatBytes(f.size)}</td>
                <td>{f.modified ? new Date(f.modified * 1000).toLocaleString() : ""}</td>
                <td className="mono">{f.mode}</td>
                <td className="row-actions">
                  {!f.is_dir && f.size <= 2 * 1024 * 1024 && (
                    <button onClick={() => setEditing(f.path)} title={t("editor.open")}>
                      ✍
                    </button>
                  )}
                  {!f.is_dir && (
                    <button onClick={() => download(f)} title={t("files.download")}>
                      ⬇
                    </button>
                  )}
                  <button onClick={() => rename(f)} title={t("files.rename")}>
                    ✎
                  </button>
                  <button onClick={() => remove(f)} title={t("common.delete")}>
                    🗑
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {editing && (
          <TextFileEditor
            id={id}
            path={editing}
            onClose={() => {
              setEditing(null);
              if (dir) void load(dir);
            }}
          />
        )}
        {dir && entries.length === 0 && !error && <p className="empty">{t("files.empty")}</p>}
      </div>
    </div>
  );
}
