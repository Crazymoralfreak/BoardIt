import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import {
  api,
  deviceName,
  errorOf,
  profileMatches,
  type AppInfo,
  type ConnectRequest,
  type Device,
  type Profile,
} from "./api";
import { Session } from "./session";
import { TerminalView } from "./components/TerminalView";
import { FilesView } from "./components/FilesView";
import { TelemetryView } from "./components/TelemetryView";
import { DesktopView } from "./components/DesktopView";
import { DiagWizard } from "./components/DiagWizard";
import { NewBoardWizard } from "./components/NewBoardWizard";
import { ConnectDialog, type DialogMode } from "./components/ConnectDialog";
import "./App.css";

type View = "term" | "desk" | "files" | "tele";
const VIEW_NAMES: Record<View, string> = {
  term: "Терминал",
  desk: "Экран",
  files: "Файлы",
  tele: "Состояние",
};
interface Tab {
  session: Session;
  view: View;
  /** The Screen view was opened: keep it mounted so switching views keeps the stream. */
  deskOpened?: boolean;
}

const SSH_LABEL = {
  available: "SSH",
  disabled: "SSH выкл.",
  auth_required: "SSH",
  unknown: "…",
} as const;

function DeviceCard({
  title,
  subtitle,
  device,
  online,
  busy,
  onConnect,
  onDiag,
  onForget,
}: {
  title: string;
  subtitle: string;
  device?: Device;
  online: boolean;
  busy: boolean;
  onConnect: () => void;
  onDiag: () => void;
  onForget?: () => void;
}) {
  const ssh = device?.ssh ?? "unknown";
  return (
    <div className={`card ${online ? "online" : "offline"}`}>
      <div className="card-main">
        <div className="card-title">
          <span className={`dot ${online ? (ssh === "disabled" ? "warn" : "ok") : "off"}`} />
          {title}
        </div>
        <div className="card-sub">{subtitle}</div>
        {device?.model && <div className="card-sub">{device.model}</div>}
      </div>
      <div className="card-actions">
        {device && <span className={`badge ${ssh}`}>{SSH_LABEL[ssh]}</span>}
        {ssh === "disabled" || (!online && onForget) ? (
          <button onClick={onDiag}>Почему?</button>
        ) : null}
        <button className="primary" onClick={onConnect} disabled={busy || ssh === "disabled"}>
          {busy ? "Подключение…" : "Подключиться"}
        </button>
        {onForget && (
          <button className="ghost" title="Забыть" onClick={onForget}>
            ✕
          </button>
        )}
      </div>
    </div>
  );
}

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [devices, setDevices] = useState<Map<string, Device>>(new Map());
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [scanning, setScanning] = useState(true);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, setActive] = useState<number | "home">("home");
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [error, setError] = useState<{ message: string; target?: string } | null>(null);
  const [dialog, setDialog] = useState<DialogMode | null>(null);
  const [diag, setDiag] = useState<string | null>(null);
  const [wizard, setWizard] = useState(false);
  const [, force] = useState(0);
  const started = useRef(false);

  const reloadProfiles = useCallback(() => {
    api
      .profiles()
      .then(setProfiles)
      .catch(() => {});
  }, []);

  useEffect(() => {
    api
      .appInfo()
      .then(setInfo)
      .catch((e) => setError({ message: `Ядро недоступно: ${errorOf(e).message}` }));
    reloadProfiles();
    if (started.current) return;
    started.current = true;
    void api.discoveryStart((e) => {
      if (e.kind === "scanDone") {
        setScanning(false);
        return;
      }
      setDevices((cur) => {
        const next = new Map(cur);
        if (e.kind === "upsert") next.set(e.key, e.device);
        else next.delete(e.key);
        return next;
      });
    });
  }, [reloadProfiles]);

  const rescan = () => {
    setScanning(true);
    void api.rescan();
  };

  const nearby = useMemo(
    () =>
      [...devices.entries()]
        .filter(([, d]) => !profiles.some((p) => profileMatches(p, d)))
        .sort(([, a], [, b]) => deviceName(a).localeCompare(deviceName(b))),
    [devices, profiles],
  );

  const deviceFor = (p: Profile) => [...devices.values()].find((d) => profileMatches(p, d));

  const openTab = (s: Session) => {
    s.onStateChange(() => force((n) => n + 1));
    setTabs((t) => [...t, { session: s, view: "term" }]);
    setActive(s.info.id);
  };

  const connect = async (req: ConnectRequest, key: string, label: string) => {
    setBusyKey(key);
    setError(null);
    try {
      const s = await Session.open(req);
      openTab(s);
      reloadProfiles();
    } catch (e) {
      const err = errorOf(e);
      if (err.kind === "auth_failed") {
        setDialog({ kind: "password", req, message: err.message });
      } else if (err.kind === "host_key_unknown") {
        const ok = await ask(
          `${label} подключается впервые. Отпечаток ключа хоста:\n\n${err.message}\n\nДоверять этой плате?`,
          { title: "Новая плата", kind: "info", okLabel: "Доверять", cancelLabel: "Отмена" },
        );
        if (ok) await connect({ ...req, acceptNewHostKey: true }, key, label);
      } else {
        setError({ message: `${label}: ${err.message}`, target: req.host ?? label });
      }
    } finally {
      setBusyKey(null);
    }
  };

  const connectDevice = (key: string, d: Device, user?: string) =>
    connect(
      {
        host: d.hostname ?? d.addresses[0],
        addrs: d.addresses.filter((a) => !a.includes(":")),
        mac: d.mac,
        user,
        name: deviceName(d),
        cols: 80,
        rows: 24,
      },
      key,
      deviceName(d),
    );

  const connectProfile = (p: Profile) => {
    const d = deviceFor(p);
    return connect(
      {
        profileId: p.id,
        addrs: d?.addresses.filter((a) => !a.includes(":")) ?? [],
        mac: d?.mac,
        cols: 80,
        rows: 24,
      },
      p.id,
      p.name,
    );
  };

  const forget = async (p: Profile) => {
    if (await ask(`Удалить «${p.name}» из списка?`, { title: "Забыть плату", kind: "warning" })) {
      await api.deleteProfile(p.id);
      reloadProfiles();
    }
  };

  const closeTab = async (tab: Tab) => {
    await tab.session.close();
    setTabs((t) => t.filter((x) => x !== tab));
    setActive("home");
  };

  const reconnect = async (tab: Tab) => {
    try {
      const s = await Session.open({ ...tab.session.request, password: undefined });
      s.onStateChange(() => force((n) => n + 1));
      setTabs((t) =>
        t.map((x) => (x === tab ? { session: s, view: x.view, deskOpened: x.view === "desk" } : x)),
      );
      setActive(s.info.id);
    } catch (e) {
      setError({ message: errorOf(e).message, target: tab.session.info.address });
    }
  };

  const setView = (tab: Tab, view: View) =>
    setTabs((t) =>
      t.map((x) => (x === tab ? { ...x, view, deskOpened: x.deskOpened || view === "desk" } : x)),
    );

  return (
    <div className="shell">
      <header className="toolbar">
        <div className="tabs">
          <button
            className={`tab ${active === "home" ? "on" : ""}`}
            onClick={() => setActive("home")}
          >
            BoardIt
          </button>
          {tabs.map((t) => (
            <button
              key={t.session.info.id}
              className={`tab ${active === t.session.info.id ? "on" : ""}`}
              onClick={() => setActive(t.session.info.id)}
            >
              <span className={`dot ${t.session.state === "open" ? "ok" : "off"}`} />
              {t.session.info.title}
              <span
                className="close"
                onClick={(e) => {
                  e.stopPropagation();
                  void closeTab(t);
                }}
              >
                ×
              </span>
            </button>
          ))}
        </div>
        <div className="actions">
          <button onClick={() => setDiag("")}>Не вижу плату</button>
          <button onClick={() => setWizard(true)}>Новая плата</button>
        </div>
      </header>

      {error && (
        <div className="banner error">
          <span>{error.message}</span>
          <span>
            {error.target !== undefined && (
              <button onClick={() => setDiag(error.target ?? "")}>Диагностика</button>
            )}
            <button className="ghost" onClick={() => setError(null)}>
              ✕
            </button>
          </span>
        </div>
      )}

      <main className="content" hidden={active !== "home"}>
        <div className="home-bar">
          <button onClick={rescan} disabled={scanning}>
            {scanning ? "Поиск…" : "Сканировать"}
          </button>
          <button onClick={() => setDialog({ kind: "manual" })}>Подключиться по адресу…</button>
        </div>

        <section className="group">
          <h2>Мои ({profiles.length})</h2>
          {profiles.length === 0 && (
            <p className="empty">Здесь появятся платы, к которым вы подключались.</p>
          )}
          {profiles.map((p) => {
            const d = deviceFor(p);
            return (
              <DeviceCard
                key={p.id}
                title={p.name}
                subtitle={`${p.user}@${p.host}${p.port !== 22 ? `:${p.port}` : ""}${d ? ` · ${d.addresses[0]}` : ""}`}
                device={d}
                online={!!d}
                busy={busyKey === p.id}
                onConnect={() => connectProfile(p)}
                onDiag={() => setDiag(p.ssh_alias ?? p.host)}
                onForget={() => forget(p)}
              />
            );
          })}
        </section>

        <section className="group">
          <h2>Рядом ({nearby.length})</h2>
          {nearby.length === 0 && (
            <p className="empty">
              {scanning ? "Ищу Raspberry Pi в сети…" : "Других плат в сети не найдено. "}
              {!scanning && (
                <a
                  href="#"
                  onClick={(e) => {
                    e.preventDefault();
                    setDiag("raspberrypi.local");
                  }}
                >
                  Почему?
                </a>
              )}
            </p>
          )}
          {nearby.map(([key, d]) => (
            <DeviceCard
              key={key}
              title={deviceName(d)}
              subtitle={[d.addresses.join(", "), d.mac].filter(Boolean).join(" · ")}
              device={d}
              online
              busy={busyKey === key}
              onConnect={() => connectDevice(key, d)}
              onDiag={() => setDiag(d.addresses[0] ?? deviceName(d))}
            />
          ))}
        </section>
      </main>

      {tabs.map((t) => {
        const on = active === t.session.info.id;
        return (
          <section key={t.session.info.id} className="session" hidden={!on}>
            <div className="session-bar">
              <div className="seg">
                {(["term", "desk", "files", "tele"] as View[]).map((v) => (
                  <button
                    key={v}
                    className={t.view === v ? "on" : ""}
                    onClick={() => setView(t, v)}
                  >
                    {VIEW_NAMES[v]}
                  </button>
                ))}
              </div>
              <span className="muted">
                {t.session.info.user}@{t.session.info.address} · {t.session.info.connectMs} мс
                {t.session.info.keyInstalled && " · ключ установлен"}
              </span>
              {t.session.state === "closed" && (
                <button className="primary" onClick={() => reconnect(t)}>
                  Переподключиться
                </button>
              )}
            </div>
            <div className="session-body" hidden={t.view !== "term"}>
              <TerminalView session={t.session} active={on && t.view === "term"} />
            </div>
            {t.deskOpened && t.session.state !== "closed" && (
              <div className="session-body" hidden={t.view !== "desk"}>
                <DesktopView session={t.session} active={on && t.view === "desk"} />
              </div>
            )}
            {t.view === "files" && (
              <div className="session-body">
                <FilesView session={t.session} />
              </div>
            )}
            {t.view === "tele" && (
              <div className="session-body">
                <TelemetryView session={t.session} active={on} />
              </div>
            )}
          </section>
        );
      })}

      <footer className="statusbar">
        {info ? (
          <span>
            v{info.version} · найдено плат: {devices.size} · логи: {info.log_dir ?? "не заданы"}
          </span>
        ) : (
          <span>Загрузка…</span>
        )}
      </footer>

      {dialog && (
        <ConnectDialog
          mode={dialog}
          onClose={() => setDialog(null)}
          onSubmit={(req) => {
            setDialog(null);
            void connect(req, req.profileId ?? req.host ?? "manual", req.host ?? "плата");
          }}
        />
      )}
      {diag !== null && <DiagWizard initial={diag} onClose={() => setDiag(null)} />}
      {wizard && (
        <NewBoardWizard
          onClose={() => setWizard(false)}
          onConnect={(d, user) => {
            setWizard(false);
            void connectDevice(d.mac ?? deviceName(d), d, user);
          }}
        />
      )}
    </div>
  );
}

export default App;
