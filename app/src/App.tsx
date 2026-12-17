import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

type AppInfo = { version: string; log_dir: string | null };

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<AppInfo>("app_info")
      .then(setInfo)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  return (
    <div className="shell">
      <header className="toolbar">
        <span className="brand">BoardIt</span>
        <div className="actions">
          <button disabled title="Появится на этапе 2">
            Сканировать
          </button>
          <button disabled title="Появится на этапе 6">
            Новая плата
          </button>
        </div>
      </header>

      <main className="content">
        <section className="group">
          <h2>Рядом (0)</h2>
          <p className="empty">
            Поиск плат в сети ещё не реализован. Здесь появятся Raspberry Pi из вашей сети.
          </p>
        </section>
        <section className="group">
          <h2>Мои (0)</h2>
          <p className="empty">Сохранённых плат пока нет.</p>
        </section>
      </main>

      <footer className="statusbar">
        {error ? (
          <span className="error">Ядро недоступно: {error}</span>
        ) : info ? (
          <span>
            v{info.version} · логи: {info.log_dir ?? "не заданы"}
          </span>
        ) : (
          <span>Загрузка…</span>
        )}
      </footer>
    </div>
  );
}

export default App;
