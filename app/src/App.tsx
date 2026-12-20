import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { ask, DialogHost, message } from "./components/dialogs";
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
import { AgentConfirm } from "./agents/Agents";
import { Session, VIRTUAL_PROFILE } from "./session";
import { Workspace, startDrag } from "./workspace/Workspace";
import { UpdateBanner, useUpdates } from "./components/Updates";
import {
  findPane,
  pane,
  panes,
  paneShowing,
  parseLayout,
  removePane,
  setRatio,
  splitAt,
  updatePane,
  type Edge,
  type LayoutNode,
} from "./workspace/layout";
import { VIEWS, viewsFor } from "./views";
import { boardIcon, type BoardProfile } from "./boardProfile";
import { DiagWizard } from "./components/DiagWizard";
import { NewBoardWizard } from "./components/NewBoardWizard";
import { ConnectDialog, type DialogMode } from "./components/ConnectDialog";
import { TailnetList } from "./components/TailnetList";
import { importBoard } from "./board/PassportView";
import { UartConsole } from "./components/UartConsole";
import { Palette, type Cmd } from "./components/Palette";
import { SupportBundle } from "./components/SupportBundle";
import { Lessons } from "./components/Lessons";
import { ProjectsDialog } from "./components/ProjectsMenu";
import { WallView } from "./components/WallView";
import { EspBoards } from "./esp/EspBoards";
import { EspPage } from "./esp/EspPage";
import { SystemPage } from "./system/SystemPage";
import { OverflowRow } from "./ui/OverflowRow";
import { ShareDialog } from "./components/ShareDialog";
import { CastPlayer } from "./components/CastPlayer";
import { loadProjects, type Project } from "./projects";
import { RecipeRunner, type RunRequest } from "./components/RecipeRunner";
import { forBoard, loadSnippets, typeInto, type Snippet } from "./board/snippets";
import { listPlugins, requestPlugin, type Plugin } from "./board/plugins";
import "./App.css";

type Page = "home" | "work" | "settings" | "wall" | "esp" | "system";

function DeviceCard({
  title,
  subtitle,
  device,
  online,
  busy,
  onConnect,
  onDiag,
  onForget,
  board,
}: {
  title: string;
  subtitle: string;
  board?: BoardProfile | null;
  device?: Device;
  online: boolean;
  busy: boolean;
  onConnect: () => void;
  onDiag: () => void;
  onForget?: () => void;
}) {
  const { t } = useT();
  const ssh = device?.ssh ?? "unknown";
  // One plain status the user can read, and the one action that helps with it.
  const state = !online ? "offline" : ssh === "disabled" ? "noSsh" : "online";
  const stateLabel = {
    online: t("home.stateOnline"),
    offline: t("home.stateOffline"),
    noSsh: t("home.stateNoSsh"),
  }[state];
  const stateHint = {
    online: t("home.stateOnlineHint"),
    offline: t("home.stateOfflineHint"),
    noSsh: t("home.stateNoSshHint"),
  }[state];
  return (
    <div className={`card ${online ? "online" : "offline"}`}>
      <div className="card-main">
        <div className="card-title">
          {board && (
            <span className="board-icon" title={board.label}>
              {boardIcon(board)}
            </span>
          )}
          {title}
          <span className={`card-state ${state}`} title={stateHint}>
            <span className="dot" />
            {stateLabel}
          </span>
        </div>
        <div className="card-sub">
          {[subtitle, board?.label ?? device?.model].filter(Boolean).join(" · ")}
        </div>
      </div>
      <div className="card-actions">
        {state !== "online" && (
          <button onClick={onDiag} title={stateHint}>
            {state === "noSsh" ? t("home.howSsh") : t("home.checkLink")}
          </button>
        )}
        <button className="primary" onClick={onConnect} disabled={busy || state === "noSsh"}>
          {busy ? t("common.connecting") : t("common.connect")}
        </button>
        {!onForget && (
          // Keeps "Connect" in line with the saved boards' rows above.
          <button className="ghost icon card-forget-gap" tabIndex={-1} aria-hidden="true">
            ✕
          </button>
        )}
        {onForget && (
          <button
            className="ghost icon"
            title={t("home.forget")}
            aria-label={t("home.forget")}
            onClick={onForget}
          >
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
  /** Open connections, by profile id, in the order they were opened. */
  const [sessions, setSessions] = useState<Map<string, Session>>(new Map());
  const [shareOpen, setShareOpen] = useState(false);
  const [castOpen, setCastOpen] = useState(false);
  const [active, setActive] = useState<Page>("home");
  const [layout, setLayout] = useState<LayoutNode | null>(null);
  const [focused, setFocused] = useState("");
  const update = useUpdates();
  const [whatsNew, setWhatsNew] = useState(
    () => !!settings.seenVersion && settings.seenVersion !== info.version,
  );
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [error, setError] = useState<{ message: string; target?: string } | null>(null);
  const [dialog, setDialog] = useState<DialogMode | null>(null);
  const [diag, setDiag] = useState<string | null>(null);
  const [wizard, setWizard] = useState(false);
  const [uart, setUart] = useState(false);
  const [palette, setPalette] = useState(false);
  const [paletteData, setPaletteData] = useState<{ snippets: Snippet[]; plugins: Plugin[] }>({
    snippets: [],
    plugins: [],
  });
  const [runReq, setRunReq] = useState<RunRequest | null>(null);
  const sessionsRef = useRef<Map<string, Session>>(new Map());
  const showBoardRef = useRef<(profileId: string) => void>(() => {});
  const [toast, setToast] = useState<string | null>(null);
  const [support, setSupport] = useState(false);
  const [lessons, setLessons] = useState(false);
  const [projectsOpen, setProjectsOpen] = useState(false);
  const [projectList, setProjectList] = useState<Project[]>([]);
  const [project, setProject] = useState<Project | null>(null);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 5000);
    return () => window.clearTimeout(timer);
  }, [toast]);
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
      const inTerminal = (e.target as HTMLElement | null)?.closest?.(".xterm") != null;
      // Physical keys, so the shortcuts work in any keyboard layout (e.g. Russian).
      if (
        (e.code === "KeyK" && !e.shiftKey && !inTerminal) ||
        (e.code === "KeyP" && e.shiftKey) ||
        (e.code === "KeyK" && e.shiftKey)
      ) {
        e.preventDefault();
        e.stopPropagation();
        setPalette((v) => !v);
        return;
      }
      if (/^[1-9]$/.test(e.key) && !e.shiftKey && !inTerminal) {
        const s = [...sessionsRef.current.values()][Number(e.key) - 1];
        if (s) {
          e.preventDefault();
          showBoardRef.current(s.info.profileId);
        }
        return;
      }
      if ((e.code === "Comma" || e.key === ",") && !inTerminal) {
        e.preventDefault();
        setActive((a) => (a === "settings" ? "home" : "settings"));
        return;
      }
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

  useEffect(() => {
    if (!palette) return;
    let alive = true;
    void Promise.all([
      loadSnippets(),
      listPlugins()
        .then((l) => l.plugins)
        .catch(() => []),
      loadProjects(),
    ]).then(([snippets, plugins, projects]) => {
      if (!alive) return;
      setPaletteData({ snippets, plugins });
      setProjectList(projects);
    });
    return () => {
      alive = false;
    };
  }, [palette]);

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

  // The split layout is remembered between runs (by profile, not by connection).
  const layoutLoaded = useRef(false);
  useEffect(() => {
    api
      .docGet<LayoutNode>("layout")
      .then((saved) => {
        const root = parseLayout(saved ? JSON.stringify(saved) : "");
        if (root) {
          setLayout(root);
          setFocused(panes(root)[0].id);
        }
      })
      .finally(() => (layoutLoaded.current = true));
  }, []);
  useEffect(() => {
    if (!layoutLoaded.current) return;
    const timer = window.setTimeout(() => void api.docSet("layout", layout), 400);
    return () => window.clearTimeout(timer);
  }, [layout]);

  /** Shows a board in the work area: its pane if it has one, else the focused pane. */
  const showBoard = (profileId: string, view = "term") => {
    setActive("work");
    setLayout((root) => {
      if (!root) {
        const p = pane(profileId, view);
        setFocused(p.id);
        return p;
      }
      const existing = panes(root).find((p) => p.profileId === profileId);
      if (existing) {
        setFocused(existing.id);
        return root;
      }
      const target = findPane(root, focused) ?? panes(root)[0];
      setFocused(target.id);
      return updatePane(root, target.id, (p) => ({
        ...p,
        profileId,
        view: profileId === VIRTUAL_PROFILE ? "gpio" : p.view,
      }));
    });
  };

  useEffect(() => {
    sessionsRef.current = sessions;
    showBoardRef.current = showBoard;
  });

  // The virtual board is named by BoardIt, so its name follows the language.
  const virtualTitle = t("virtual.title");
  useEffect(() => {
    const v = sessions.get(VIRTUAL_PROFILE);
    if (!v || v.info.title === virtualTitle) return;
    v.info = { ...v.info, title: virtualTitle };
    Promise.resolve().then(() => setSessions((cur) => new Map(cur)));
  }, [sessions, virtualTitle]);

  const openVirtual = () => {
    const s = sessions.get(VIRTUAL_PROFILE) ?? Session.virtual(t("virtual.title"));
    setSessions((cur) => new Map(cur).set(VIRTUAL_PROFILE, s));
    showBoard(VIRTUAL_PROFILE, "gpio");
  };

  const openTab = (s: Session, stay = false) => {
    s.onStateChange(() => force((n) => n + 1));
    setSessions((cur) => new Map(cur).set(s.info.profileId, s));
    if (!stay) showBoard(s.info.profileId);
  };

  /** A pane switches board or view; a (board, view) pair is shown in one pane only. */
  const choose = (paneId: string, profileId: string, wanted: string) =>
    setLayout((root) => {
      // The virtual board has only the GPIO view.
      const view = profileId === VIRTUAL_PROFILE ? "gpio" : wanted;
      if (!root) return root;
      const current = findPane(root, paneId);
      const other = profileId ? paneShowing(root, profileId, view) : undefined;
      if (other && other.id !== paneId) {
        setFocused(other.id);
        return root;
      }
      if (!current) return root;
      return updatePane(root, paneId, (p) => ({ ...p, profileId, view }));
    });

  const split = (paneId: string, edge: Edge, src: { profileId: string; view: string }) =>
    setLayout((root) => {
      if (!root) return root;
      // A view already open elsewhere gets the next free view of that board.
      let view = src.view;
      if (edge !== "center" && paneShowing(root, src.profileId, view)) {
        const free = VIEWS.map((v) => v.id).find((v) => !paneShowing(root, src.profileId, v));
        if (!free) return root;
        view = free;
      }
      const incoming = pane(src.profileId, view);
      const next = splitAt(root, paneId, edge, incoming);
      if (next !== root) setFocused(edge === "center" ? paneId : incoming.id);
      return next;
    });

  const closePane = (paneId: string) =>
    setLayout((root) => {
      if (!root) return root;
      const next = removePane(root, paneId);
      if (next && focused === paneId) setFocused(panes(next)[0].id);
      return next;
    });

  /** Opens a session; true when the board is connected. */
  const connect = async (
    req: ConnectRequest,
    key: string,
    label: string,
    stay = false,
  ): Promise<boolean> => {
    setBusyKey(key);
    setError(null);
    try {
      const s = await Session.open(req);
      openTab(s, stay);
      reloadProfiles();
      return true;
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
        if (ok) return await connect({ ...req, acceptNewHostKey: true }, key, label, stay);
      } else {
        setError({ message: `${label}: ${err.message}`, target: req.host ?? label });
      }
      return false;
    } finally {
      setBusyKey(null);
    }
  };

  // A saved board chosen in the tray menu.
  // A port the Boards page asked the ESP page to show.
  const [espOpen, setEspOpen] = useState<{ port: string; n: number } | null>(null);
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

  const connectProfile = (p: Profile, stay = false) => {
    if (sessions.get(p.id)?.state === "open") {
      if (!stay) showBoard(p.id);
      return Promise.resolve(true);
    }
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
      stay,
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

  const closeSession = async (session: Session) => {
    await session.close();
    setSessions((cur) => {
      const next = new Map(cur);
      next.delete(session.info.profileId);
      if (next.size === 0) setActive("home");
      return next;
    });
  };

  const reconnect = async (session: Session, quiet = false): Promise<boolean> => {
    try {
      const s = await Session.open({ ...session.request, password: undefined });
      s.onStateChange(() => force((n) => n + 1));
      setSessions((cur) =>
        cur.get(s.info.profileId) === session ? new Map(cur).set(s.info.profileId, s) : cur,
      );
      return true;
    } catch (e) {
      if (!quiet) setError({ message: errorOf(e).message, target: session.info.address });
      return false;
    }
  };

  // After a reboot from BoardIt: wait for the board and reconnect (up to 4 minutes).
  const waiting = useRef(new Set<Session>());
  useEffect(() => {
    for (const s of sessions.values()) {
      if (s.state !== "closed" || !s.expectReboot || waiting.current.has(s)) continue;
      waiting.current.add(s);
      void (async () => {
        const until = Date.now() + 240_000;
        await new Promise((r) => setTimeout(r, 15_000));
        while (Date.now() < until && s.expectReboot) {
          if (await reconnect(s, true)) break;
          await new Promise((r) => setTimeout(r, 5_000));
        }
        s.expectReboot = false;
        waiting.current.delete(s);
        force((n) => n + 1);
      })();
    }
  });

  const connectById = (profileId: string) => {
    const p = profiles.find((x) => x.id === profileId);
    if (p) void connectProfile(p);
  };

  const openProject = (p: Project) => {
    setProjectsOpen(false);
    setProject(p);
    for (const id of p.boards) {
      const prof = profiles.find((x) => x.id === id);
      if (prof) void connectProfile(prof);
    }
    if (p.layout) {
      const root = parseLayout(JSON.stringify(p.layout));
      if (root) {
        setLayout(root);
        setFocused(panes(root)[0].id);
        setActive("work");
      }
    }
  };
  const profileName = (id: string) => profiles.find((p) => p.id === id)?.name ?? id;

  const commands = (): Cmd[] => {
    const g = {
      app: t("palette.g.app"),
      board: t("palette.g.boards"),
      view: t("palette.g.views"),
      snip: t("palette.g.snippets"),
      plug: t("palette.g.plugins"),
      power: t("palette.g.power"),
    };
    const list: Cmd[] = [
      { id: "home", group: g.app, title: t("app.home"), run: () => setActive("home") },
      {
        id: "settings",
        group: g.app,
        title: t("app.settings"),
        keys: "Ctrl+,",
        run: () => setActive("settings"),
      },
      { id: "new", group: g.app, title: t("home.newBoard"), run: () => setWizard(true) },
      { id: "diag", group: g.app, title: t("home.cantSee"), run: () => setDiag("") },
      { id: "scan", group: g.app, title: t("home.scan"), run: () => (setActive("home"), rescan()) },
      {
        id: "manual",
        group: g.app,
        title: t("home.connectByAddress"),
        run: () => setDialog({ kind: "manual" }),
      },
      { id: "virtual", group: g.app, title: t("virtual.open"), run: openVirtual },
      {
        id: "projects",
        group: g.app,
        title: t("projects.title"),
        run: () => setProjectsOpen(true),
      },
      ...projectList.map((p) => ({
        id: `pr:${p.id}`,
        group: t("projects.title"),
        title: t("projects.openNamed", { name: p.name }),
        hint: p.boards.map(profileName).join(", "),
        run: () => openProject(p),
      })),
      ...(project
        ? project.commands.map((c, i) => ({
            id: `prc:${i}`,
            group: project.name,
            title: c.name || c.command,
            hint: c.command,
            run: () => {
              const s = sessions.get(project.boards[0]);
              if (!s || s.state !== "open") return setToast(t("projects.notConnected"));
              showBoard(s.info.profileId, "term");
              typeInto(s, c.command + "\r");
            },
          }))
        : []),
      { id: "wall", group: g.app, title: t("wall.title"), run: () => setActive("wall") },
      { id: "system", group: g.app, title: t("system.title"), run: () => setActive("system") },
      { id: "esp", group: g.app, title: t("esp.title"), run: () => setActive("esp") },
      { id: "share", group: g.app, title: t("share.button"), run: () => setShareOpen(true) },
      { id: "cast", group: g.app, title: t("cast.player"), run: () => setCastOpen(true) },
      { id: "lessons", group: g.app, title: t("lessons.title"), run: () => setLessons(true) },
      { id: "uart", group: g.app, title: t("uart.open"), run: () => setUart(true) },
      { id: "support", group: g.app, title: t("support.make"), run: () => setSupport(true) },
      { id: "whatsnew", group: g.app, title: t("palette.whatsNew"), run: () => setWhatsNew(true) },
    ];
    const open = [...sessions.values()];
    for (const p of profiles) {
      if (!sessions.has(p.id))
        list.push({
          id: `c:${p.id}`,
          group: g.board,
          title: t("palette.connect", { name: p.name }),
          hint: p.host,
          run: () => connectProfile(p),
        });
    }
    open.forEach((s, i) => {
      const name = s.info.title;
      list.push({
        id: `go:${s.info.profileId}`,
        group: g.board,
        title: t("palette.goto", { name }),
        keys: i < 9 ? `Ctrl+${i + 1}` : undefined,
        run: () => showBoard(s.info.profileId),
      });
      for (const v of viewsFor(s, s.info.profileId === VIRTUAL_PROFILE)) {
        list.push({
          id: `v:${s.info.profileId}:${v.id}`,
          group: g.view,
          title: `${name}: ${t(v.label)}`,
          run: () => {
            setActive("work");
            const target = findPane(layout, focused)?.id ?? (layout ? panes(layout)[0].id : null);
            if (target) choose(target, s.info.profileId, v.id);
            else showBoard(s.info.profileId, v.id);
          },
        });
        list.push({
          id: `vs:${s.info.profileId}:${v.id}`,
          group: g.view,
          title: t("palette.splitRight", { name, view: t(v.label) }),
          run: () => {
            setActive("work");
            const target = findPane(layout, focused)?.id ?? (layout ? panes(layout)[0].id : null);
            if (target) split(target, "right", { profileId: s.info.profileId, view: v.id });
            else showBoard(s.info.profileId, v.id);
          },
        });
      }
      if (s.info.profileId === VIRTUAL_PROFILE || s.state !== "open") return;
      for (const sn of forBoard(paletteData.snippets, s.info.profileId)) {
        list.push({
          id: `sn:${s.info.profileId}:${sn.id}`,
          group: g.snip,
          title: `${sn.name} → ${name}`,
          hint: sn.command.length > 40 ? sn.command.slice(0, 40) + "…" : sn.command,
          run: () => {
            showBoard(s.info.profileId, "term");
            typeInto(s, sn.command + "\r");
          },
        });
      }
      for (const pl of paletteData.plugins) {
        list.push({
          id: `pl:${s.info.profileId}:${pl.id}`,
          group: g.plug,
          title: `${pl.icon} ${pl.title} → ${name}`,
          run: () => {
            requestPlugin(pl.id);
            setActive("work");
            const target = findPane(layout, focused)?.id ?? (layout ? panes(layout)[0].id : null);
            if (target) choose(target, s.info.profileId, "plug");
            else showBoard(s.info.profileId, "plug");
          },
        });
      }
      list.push(
        {
          id: `rb:${s.info.profileId}`,
          group: g.power,
          title: t("palette.reboot", { name }),
          run: () =>
            setRunReq({
              session: s,
              recipe: "power.reboot",
              title: t("palette.rebootAsk", { name }),
            }),
        },
        {
          id: `off:${s.info.profileId}`,
          group: g.power,
          title: t("palette.shutdown", { name }),
          run: () =>
            setRunReq({
              session: s,
              recipe: "power.shutdown",
              title: t("palette.shutdownAsk", { name }),
            }),
        },
      );
    });
    return list;
  };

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
          <OverflowRow
            className="tab-strip"
            grow
            moreTitle={t("app.moreBoards")}
            items={[...sessions.values()].map((session) => {
              const on =
                active === "work" &&
                findPane(layout, focused)?.profileId === session.info.profileId;
              const dot = <span className={`dot ${session.state === "open" ? "ok" : "off"}`} />;
              return {
                key: String(session.info.id),
                active: on,
                onSelect: () => showBoard(session.info.profileId),
                menu: (
                  <>
                    {dot}
                    {session.info.title}
                  </>
                ),
                node: (
                  <button
                    className={`tab ${on ? "on" : ""}`}
                    draggable
                    title={t("work.dragHint")}
                    onDragStart={(e) =>
                      startDrag(e, { profileId: session.info.profileId, view: "term" })
                    }
                    onClick={() => showBoard(session.info.profileId)}
                  >
                    {dot}
                    {session.info.title}
                    <span
                      className="close"
                      onClick={(e) => {
                        e.stopPropagation();
                        void closeSession(session);
                      }}
                    >
                      ×
                    </span>
                  </button>
                ),
              };
            })}
          />
        </div>
        <div className="actions">
          <OverflowRow
            className="action-strip"
            moreTitle={t("app.moreActions")}
            items={[
              {
                key: "wall",
                active: active === "wall",
                onSelect: () => setActive(active === "wall" ? "home" : "wall"),
                label: `▦ ${t("wall.title")}`,
                title: t("wall.hint"),
              },
              {
                key: "system",
                active: active === "system",
                onSelect: () => setActive(active === "system" ? "home" : "system"),
                label: `◇ ${t("system.title")}`,
                title: t("system.hint"),
              },
              {
                key: "esp",
                active: active === "esp",
                onSelect: () => setActive(active === "esp" ? "home" : "esp"),
                label: `⌁ ${t("esp.title")}`,
                title: t("esp.hint"),
              },
              {
                key: "share",
                onSelect: () => setShareOpen(true),
                label: `⇄ ${t("share.button")}`,
                title: t("share.hint"),
              },
              {
                key: "projects",
                onSelect: () => setProjectsOpen(true),
                label: `▤ ${project ? project.name : t("projects.title")}`,
                title: t("projects.hint"),
              },
              { key: "diag", onSelect: () => setDiag(""), label: t("home.cantSee") },
              { key: "new", onSelect: () => setWizard(true), label: t("home.newBoard") },
            ].map((a) => ({
              key: a.key,
              onSelect: a.onSelect,
              menu: a.label,
              node: (
                <button className={a.active ? "on" : ""} title={a.title} onClick={a.onSelect}>
                  {a.label}
                </button>
              ),
            }))}
          />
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

      <UpdateBanner status={update} settings={settings} />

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
          <button onClick={openVirtual} title={t("virtual.hint")}>
            {t("virtual.open")}
          </button>
          <button onClick={() => setLessons(true)} title={t("lessons.hint")}>
            {t("lessons.title")}
          </button>
          <button onClick={() => setUart(true)} title={t("uart.homeHint")}>
            {t("uart.open")}
          </button>
          <button
            title={t("passport.importHint")}
            onClick={() =>
              void openDialog({ filters: [{ name: "BoardIt", extensions: ["json"] }] }).then(
                async (path) => {
                  if (!path || Array.isArray(path)) return;
                  try {
                    const p = await importBoard(path);
                    reloadProfiles();
                    void message(t("passport.imported", { name: p.name }));
                  } catch (e) {
                    void message(errorOf(e).message, { kind: "error" });
                  }
                },
              )
            }
          >
            {t("passport.import")}
          </button>
        </div>

        <section className="group board-cards">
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
                board={p.board}
              />
            );
          })}
        </section>

        <EspBoards
          visible={active === "home"}
          onOpen={(port) => {
            setEspOpen({ port, n: Date.now() });
            setActive("esp");
          }}
        />

        <section className="group board-cards">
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
                  {t("home.findCause")}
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

        <TailnetList onConnect={(host) => setDialog({ kind: "manual", host })} />
      </main>

      {layout && (
        <Workspace
          root={layout}
          focused={focused}
          sessions={sessions}
          profiles={profiles}
          visible={active === "work"}
          onFocus={setFocused}
          onChoose={choose}
          onSplit={split}
          onClose={closePane}
          onRatio={(id, r) => setLayout((root) => root && setRatio(root, id, r))}
          onConnect={connectById}
          onReconnect={(s) => void reconnect(s)}
        />
      )}

      {active === "wall" && (
        <main className="content">
          <WallView sessions={[...sessions.values()]} visible onOpen={(p) => showBoard(p)} />
        </main>
      )}

      <main className="content" style={{ display: active === "system" ? undefined : "none" }}>
        <SystemPage
          visible={active === "system"}
          sessions={[...sessions.values()]}
          onOpenBoard={(id) => showBoard(id)}
          onConnectBoard={(id) => {
            const prof = profiles.find((x) => x.id === id);
            return prof ? connectProfile(prof, true) : Promise.resolve(false);
          }}
        />
      </main>

      <main className="content" style={{ display: active === "esp" ? undefined : "none" }}>
        <EspPage visible={active === "esp"} open={espOpen} />
      </main>

      {active === "settings" && (
        <main className="content">
          <SettingsPage
            info={info}
            settings={settings}
            onChange={saveSettings}
            onWhatsNew={() => setWhatsNew(true)}
            update={update}
          />
        </main>
      )}

      <footer className="statusbar">
        <span>{t("app.status", { version: info.version, count: devices.size })}</span>
      </footer>

      <AgentConfirm />
      {palette && <Palette commands={commands()} onClose={() => setPalette(false)} />}
      {runReq && (
        <RecipeRunner
          req={runReq}
          onDone={(err, v) => {
            setRunReq(null);
            if (err) setToast(err);
            else if (v !== null) setToast(t("palette.done"));
          }}
        />
      )}
      {toast && (
        <div className="toast" onClick={() => setToast(null)}>
          {toast}
        </div>
      )}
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
      {diag !== null && (
        <DiagWizard
          initial={diag}
          onClose={() => setDiag(null)}
          onUart={() => {
            setDiag(null);
            setUart(true);
          }}
        />
      )}
      {uart && <UartConsole onClose={() => setUart(false)} />}
      {support && <SupportBundle onClose={() => setSupport(false)} />}
      {shareOpen && <ShareDialog onClose={() => setShareOpen(false)} />}
      {castOpen && <CastPlayer onClose={() => setCastOpen(false)} />}
      {projectsOpen && (
        <ProjectsDialog
          layout={layout}
          openBoards={[...sessions.keys()]}
          boardName={profileName}
          onOpen={openProject}
          onClose={() => setProjectsOpen(false)}
        />
      )}
      {lessons && <Lessons sessions={[...sessions.values()]} onClose={() => setLessons(false)} />}
      {wizard && (
        <NewBoardWizard
          onClose={() => setWizard(false)}
          onConnect={(d, user) => {
            setWizard(false);
            void connectDevice(d.mac ?? deviceName(d), d, user);
          }}
        />
      )}
      <DialogHost />
    </div>
  );
}

export default App;
