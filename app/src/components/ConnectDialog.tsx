import { useState } from "react";
import type { ConnectRequest } from "../api";

export type DialogMode =
  { kind: "manual" } | { kind: "password"; req: ConnectRequest; message: string };

/**
 * Manual connect (host/user/port) and the one-time password prompt shown when no key
 * is accepted. After a password login BoardIt installs its key on the board.
 */
export function ConnectDialog({
  mode,
  onSubmit,
  onClose,
}: {
  mode: DialogMode;
  onSubmit: (req: ConnectRequest) => void;
  onClose: () => void;
}) {
  const base = mode.kind === "password" ? mode.req : undefined;
  const [host, setHost] = useState(base?.host ?? "");
  const [user, setUser] = useState(base?.user ?? "");
  const [port, setPort] = useState(String(base?.port ?? 22));
  const [password, setPassword] = useState("");

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (mode.kind === "password") {
      onSubmit({ ...mode.req, user: user || mode.req.user, password });
    } else {
      onSubmit({
        host: host.trim(),
        user: user.trim() || undefined,
        port: Number(port) || 22,
        cols: 80,
        rows: 24,
      });
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <form className="modal" onClick={(e) => e.stopPropagation()} onSubmit={submit}>
        {mode.kind === "manual" ? (
          <>
            <h2>Подключиться по адресу</h2>
            <div className="form">
              <label>
                Адрес
                <input
                  autoFocus
                  value={host}
                  onChange={(e) => setHost(e.target.value)}
                  placeholder="192.168.0.42, pi.local или alias из ~/.ssh/config"
                />
              </label>
              <label>
                Пользователь
                <input
                  value={user}
                  onChange={(e) => setUser(e.target.value)}
                  placeholder="из ~/.ssh/config или ваш логин"
                />
              </label>
              <label>
                Порт
                <input value={port} onChange={(e) => setPort(e.target.value)} inputMode="numeric" />
              </label>
            </div>
          </>
        ) : (
          <>
            <h2>Нужен пароль</h2>
            <p className="muted">{mode.message}</p>
            <p className="muted small">
              Пароль используется один раз: BoardIt установит на плату свой ключ, дальше вход будет
              без пароля. Пароль не сохраняется.
            </p>
            <div className="form">
              <label>
                Пользователь
                <input value={user} onChange={(e) => setUser(e.target.value)} />
              </label>
              <label>
                Пароль
                <input
                  autoFocus
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                />
              </label>
            </div>
          </>
        )}
        <div className="row end">
          <button type="button" onClick={onClose}>
            Отмена
          </button>
          <button
            className="primary"
            type="submit"
            disabled={mode.kind === "manual" ? !host.trim() : !password}
          >
            Подключиться
          </button>
        </div>
      </form>
    </div>
  );
}
