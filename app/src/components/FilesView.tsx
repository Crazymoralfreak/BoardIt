import { useCallback, useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, errorOf, formatBytes, type FileEntry } from "../api";
import type { Session } from "../session";

function parent(path: string): string {
  const t = path.replace(/\/+$/, "");
  const i = t.lastIndexOf("/");
  return i <= 0 ? "/" : t.slice(0, i);
}

function join(dir: string, name: string): string {
  return dir.endsWith("/") ? dir + name : `${dir}/${name}`;
}

function baseName(local: string): string {
  return local.split(/[\\/]/).pop() ?? local;
}

/** SFTP file browser: navigate, download, upload, create folder, rename, delete. */
export function FilesView({ session }: { session: Session }) {
  const id = session.info.id;
  const [dir, setDir] = useState<string | null>(null);
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);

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
    const local = await save({ defaultPath: f.name });
    if (!local) return;
    await run(`Скачивание ${f.name}`, (p) =>
      api.download(id, f.path, local, (x) => p(x.done, x.total)),
    );
  };

  const upload = async () => {
    if (!dir) return;
    const picked = await open({ multiple: true, directory: false });
    if (!picked) return;
    for (const local of Array.isArray(picked) ? picked : [picked]) {
      const name = baseName(local);
      await run(`Загрузка ${name}`, (p) =>
        api.upload(id, local, join(dir, name), (x) => p(x.done, x.total)),
      );
    }
  };

  const mkdir = async () => {
    if (!dir) return;
    const name = window.prompt("Имя новой папки");
    if (name) await run("Создание папки", () => api.mkdir(id, join(dir, name)));
  };

  const rename = async (f: FileEntry) => {
    const name = window.prompt("Новое имя", f.name);
    if (name && name !== f.name)
      await run("Переименование", () => api.rename(id, f.path, join(parent(f.path), name)));
  };

  const remove = async (f: FileEntry) => {
    if (window.confirm(`Удалить «${f.name}»${f.is_dir ? " (папка должна быть пустой)" : ""}?`)) {
      await run("Удаление", () => api.remove(id, f.path));
    }
  };

  return (
    <div className="files">
      <div className="files-bar">
        <button
          onClick={() => dir && load(parent(dir))}
          disabled={!dir || dir === "/"}
          title="Вверх"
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
        <button onClick={() => dir && load(dir)} title="Обновить">
          ⟳
        </button>
        <button onClick={upload} disabled={!!busy}>
          Загрузить…
        </button>
        <button onClick={mkdir} disabled={!!busy}>
          Папка
        </button>
      </div>
      {busy && <div className="notice">{busy}</div>}
      {error && <div className="notice error">{error}</div>}
      <div className="files-list">
        <table>
          <thead>
            <tr>
              <th>Имя</th>
              <th className="num">Размер</th>
              <th>Изменён</th>
              <th>Права</th>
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
                  {!f.is_dir && (
                    <button onClick={() => download(f)} title="Скачать">
                      ⬇
                    </button>
                  )}
                  <button onClick={() => rename(f)} title="Переименовать">
                    ✎
                  </button>
                  <button onClick={() => remove(f)} title="Удалить">
                    🗑
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {dir && entries.length === 0 && !error && <p className="empty">Папка пуста</p>}
      </div>
    </div>
  );
}
