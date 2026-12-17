import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import {
  api,
  deviceName,
  errorOf,
  profileMatches,
  type AppInfo,
  type ConnectRequest,
  type Device,
  type Profile,
  type Settings,
} from "./api";
import { I18nProvider, useT, type Language } from "./i18n";
import { applyTheme } from "./app/theme";
import { SettingsPage } from "./components/SettingsPage";
import { WhatsNew } from "./components/WhatsNew";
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
const VIEWS: View[] = ["term", "desk", "files", "tele"];
interface Tab {
  session: Session;
  view: View;
  /** The Screen view was opened: keep it mounted so switching views keeps the stream. */
  deskOpened?: boolean;
}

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
  const { t } = useT();
  const ssh = device?.ssh ?? "unknown";
  const sshLabel = ssh === "disabled" ? t("home.sshOff") : ssh === "unknown" ? "…" : "SSH";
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
        {device && <span className={`badge ${ssh}`}>{sshLabel}</span>}
        {ssh === "disabled" || (!online && onForget) ? (
          <button onClick={onDiag}>{t("home.why")}</button>
        ) : null}
        <button className="primary" onClick={onConnect} disabled={busy || ssh === "disabled"}>
          {busy ? t("common.connecting") : t("common.connect")}
        </button>
        {onForget && (
          <button className="ghost" title={t("home.forget")} onClick={onForget}>
            ✕
          </button>
        )}
      </div>
    </div>
  );
}

/** Loads the facts and the settings, then shows the window in their language and theme. */
function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([api.appInfo(), api.settingsGet()])
      .then(([i, s]) => {
        applyTheme(s);
        setInfo(i);
        setSettings(s);
      })
      .catch((e) => setBootError(errorOf(e).message));
    const un = listen<Settings>("settings:changed", (e) => {
      applyTheme(e.payload);
      setSettings(e.payload);
    });
    return () => void un.then((f) => f());
  }, []);

  if (bootError) return <div className="boot-error">{bootError}</div>;
  if (!info || !settings) return null;
  const language: Language = settings.language || info.systemLanguage;
  return (
    <I18nProvider language={language}>
      <Main info={info} settings={settings} onSettings={setSettings} />
    </I18nProvider>
  );
}

function Main({
  info,
  settings,
  onSettings,
}: {
  info: AppInfo;
  settings: Settings;
  onSettings: (s: Settings) => void;
}) {
  const { t } = useT();
  const [devices, setDevices] = useState<Map<string, Device>>(new Map());
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [scanning, setScanning] = useState(true);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, setActive] = useState<number | "home" | "settings">("home");
  const [whatsNew, setWhatsNew] = useState(
    () => !!settings.seenVersion && settings.seenVersion !== info.version,
  );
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

  const saveSettings = useCallback(
    (next: Settings) => {
      onSettings(next);
      api
        .settingsSet(next)
        .then(onSettings)
        .catch((e) => setError({ message: errorOf(e).message }));
    },
    [onSettings],
  );

  // "What's new" once after an update; a fresh install just remembers the version.
  const seenChecked = useRef(false);
  useEffect(() => {
    if (seenChecked.current || settings.seenVersion === info.version) return;
    seenChecked.current = true;
    saveSettings({ ...settings, seenVersion: info.version });
  }, [info.version, settings, saveSettings]);

  // Ctrl + = / Ctrl + - / Ctrl + 0 zoom the whole interface, like a browser.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const dir =
        e.key === "=" || e.key === "+" || e.code === "NumpadAdd"
          ? 1
          : e.key === "-" || e.code === "NumpadSubtract"
            ? -1
            : e.key === "0" || e.code === "Numpad0"
              ? 0
              : null;
      if (dir === null) return;
      e.preventDefault();
      e.stopPropagation();
      void api.zoomStep(dir);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  useEffect(() => {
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
        const ok = await ask(t("hostKey.ask", { name: label, fingerprint: err.message }), {
          title: t("hostKey.title"),
          kind: "info",
          okLabel: t("hostKey.trust"),
          cancelLabel: t("common.cancel"),
        });
        if (ok) await connect({ ...req, acceptNewHostKey: true }, key, label);
      } else {
        setError({ message: `${label}: ${err.message}`, target: req.host ?? label });
      }
    } finally {
      setBusyKey(null);
    }
  };

  // A saved board chosen in the tray menu.
  const connectProfileRef = useRef<(id: string) => void>(() => {});
  useEffect(() => {
    const un = listen<string>("tray:connect", (e) => connectProfileRef.current(e.payload));
    return () => void un.then((f) => f());
  }, []);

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

  useEffect(() => {
    connectProfileRef.current = (id: string) => {
      const p = profiles.find((x) => x.id === id);
      if (p) {
        setActive("home");
        void connectProfile(p);
      }
    };
  });

  const forget = async (p: Profile) => {
    if (
      await ask(t("home.forgetAsk", { name: p.name }), {
        title: t("home.forgetTitle"),
        kind: "warning",
      })
    ) {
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
            {t("app.home")}
          </button>
          {tabs.map((tab) => (
            <button
              key={tab.session.info.id}
              className={`tab ${active === tab.session.info.id ? "on" : ""}`}
              onClick={() => setActive(tab.session.info.id)}
            >
              <span className={`dot ${tab.session.state === "open" ? "ok" : "off"}`} />
              {tab.session.info.title}
              <span
                className="close"
                onClick={(e) => {
                  e.stopPropagation();
                  void closeTab(tab);
                }}
              >
                ×
              </span>
            </button>
          ))}
        </div>
        <div className="actions">
          <button onClick={() => setDiag("")}>{t("home.cantSee")}</button>
          <button onClick={() => setWizard(true)}>{t("home.newBoard")}</button>
          <button
            className={`icon ${active === "settings" ? "on" : ""}`}
            title={t("app.settings")}
            aria-label={t("app.settings")}
            onClick={() => setActive(active === "settings" ? "home" : "settings")}
          >
            ⚙
          </button>
        </div>
      </header>

      {error && (
        <div className="banner error">
          <span>{error.message}</span>
          <span>
            {error.target !== undefined && (
              <button onClick={() => setDiag(error.target ?? "")}>{t("home.diagnostics")}</button>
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
            {scanning ? t("home.scanning") : t("home.scan")}
          </button>
          <button onClick={() => setDialog({ kind: "manual" })}>
            {t("home.connectByAddress")}
          </button>
        </div>

        <section className="group">
          <h2>{t("home.mine", { count: profiles.length })}</h2>
          {profiles.length === 0 && <p className="empty">{t("home.mineEmpty")}</p>}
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
          <h2>{t("home.nearby", { count: nearby.length })}</h2>
          {nearby.length === 0 && (
            <p className="empty">
              {scanning ? t("home.searching") : t("home.noneFound")}
              {!scanning && (
                <a
                  href="#"
                  onClick={(e) => {
                    e.preventDefault();
                    setDiag("raspberrypi.local");
                  }}
                >
                  {t("home.why")}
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

      {tabs.map((tab) => {
        const on = active === tab.session.info.id;
        return (
          <section key={tab.session.info.id} className="session" hidden={!on}>
            <div className="session-bar">
              <div className="seg">
                {VIEWS.map((v) => (
                  <button
                    key={v}
                    className={tab.view === v ? "on" : ""}
                    onClick={() => setView(tab, v)}
                  >
                    {t(`views.${v}`)}
                  </button>
                ))}
              </div>
              <span className="muted">
                {t("session.info", {
                  user: tab.session.info.user,
                  address: tab.session.info.address,
                  ms: tab.session.info.connectMs,
                })}
                {tab.session.info.keyInstalled && t("session.keyInstalled")}
              </span>
              {tab.session.state === "closed" && (
                <button className="primary" onClick={() => reconnect(tab)}>
                  {t("session.reconnect")}
                </button>
              )}
            </div>
            <div className="session-body" hidden={tab.view !== "term"}>
              <TerminalView session={tab.session} active={on && tab.view === "term"} />
            </div>
            {tab.deskOpened && tab.session.state !== "closed" && (
              <div className="session-body" hidden={tab.view !== "desk"}>
                <DesktopView session={tab.session} active={on && tab.view === "desk"} />
              </div>
            )}
            {tab.view === "files" && (
              <div className="session-body">
                <FilesView session={tab.session} />
              </div>
            )}
            {tab.view === "tele" && (
              <div className="session-body">
                <TelemetryView session={tab.session} active={on} />
              </div>
            )}
          </section>
        );
      })}

      {active === "settings" && (
        <main className="content">
          <SettingsPage
            info={info}
            settings={settings}
            onChange={saveSettings}
            onWhatsNew={() => setWhatsNew(true)}
          />
        </main>
      )}

      <footer className="statusbar">
        <span>{t("app.status", { version: info.version, count: devices.size })}</span>
      </footer>

      {whatsNew && <WhatsNew version={info.version} onClose={() => setWhatsNew(false)} />}

      {dialog && (
        <ConnectDialog
          mode={dialog}
          onClose={() => setDialog(null)}
          onSubmit={(req) => {
            setDialog(null);
            void connect(req, req.profileId ?? req.host ?? "manual", req.host ?? t("common.board"));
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
