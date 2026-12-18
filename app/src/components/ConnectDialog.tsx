import { useState } from "react";
import type { ConnectRequest } from "../api";
import { useT } from "../i18n";
import { useEscape } from "../ui/useEscape";

export type DialogMode =
  { kind: "manual"; host?: string } | { kind: "password"; req: ConnectRequest; message: string };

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
  const { t } = useT();
  useEscape(onClose);
  const base = mode.kind === "password" ? mode.req : undefined;
  const [host, setHost] = useState(base?.host ?? (mode.kind === "manual" ? (mode.host ?? "") : ""));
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
            <h2>{t("connect.manualTitle")}</h2>
            <div className="form">
              <label>
                {t("connect.address")}
                <input
                  autoFocus
                  value={host}
                  onChange={(e) => setHost(e.target.value)}
                  placeholder={t("connect.addressHint")}
                />
              </label>
              <label>
                {t("common.user")}
                <input
                  value={user}
                  onChange={(e) => setUser(e.target.value)}
                  placeholder={t("connect.userHint")}
                />
              </label>
              <label>
                {t("connect.port")}
                <input value={port} onChange={(e) => setPort(e.target.value)} inputMode="numeric" />
              </label>
            </div>
          </>
        ) : (
          <>
            <h2>{t("connect.passwordTitle")}</h2>
            <p className="muted">{mode.message}</p>
            <p className="muted small">{t("connect.passwordNote")}</p>
            <div className="form">
              <label>
                {t("common.user")}
                <input value={user} onChange={(e) => setUser(e.target.value)} />
              </label>
              <label>
                {t("common.password")}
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
            {t("common.cancel")}
          </button>
          <button
            className="primary"
            type="submit"
            disabled={mode.kind === "manual" ? !host.trim() : !password}
          >
            {t("common.connect")}
          </button>
        </div>
      </form>
    </div>
  );
}
