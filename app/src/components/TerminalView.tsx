import { useCallback, useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { toText, utf8ToB64 } from "../board/cast";
import { api, errorOf } from "../api";
import type { Session } from "../session";
import { baseNameOf, shQuote, useFileDrop } from "../drop";
import { useBoardActions } from "../board/actions";
import { boardApi } from "../board/api";
import { isDark, onThemeChange } from "../app/theme";
import { useT, type TKey } from "../i18n";
import { done, pendingFor } from "../board/provisionQueue";
import {
  forBoard,
  isBroadcast,
  loadSnippets,
  onSnippetsChange,
  registerTerminal,
  registerReader,
  saveSnippets,
  setBroadcast,
  terminalCount,
  typeInto,
  type Snippet,
} from "../board/snippets";

const THEMES = {
  dark: { background: "#0d1117", foreground: "#e6edf3", cursor: "#e6edf3" },
  light: { background: "#ffffff", foreground: "#1f2328", cursor: "#1f2328" },
};

/** xterm.js bound to a session's PTY. Output that arrived before mount is replayed. */
export function TerminalView({ session, active }: { session: Session; active: boolean }) {
  const { t } = useT();
  const host = useRef<HTMLDivElement>(null);
  const wrap = useRef<HTMLDivElement>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const [note, setNote] = useState<string | null>(null);

  // Dropped files go to the terminal's current folder (home without tmux); their
  // board paths are typed at the prompt, not run.
  const onDrop = useCallback(
    async (paths: string[]) => {
      if (session.state !== "open") return;
      const id = session.info.id;
      try {
        const dir = await invoke<string>("drop_dir", { id, kind: "cwd" });
        const done: string[] = [];
        for (const local of paths) {
          const name = baseNameOf(local);
          const remote = `${dir.replace(/\/$/, "")}/${name}`;
          await api.upload(id, local, remote, (x) =>
            setNote(
              t("drop.uploading", {
                name,
                pct: x.total ? Math.round((x.done / x.total) * 100) : 0,
              }),
            ),
          );
          done.push(remote);
        }
        setNote(t("drop.done", { dir }));
        void api.termWrite(id, done.map(shQuote).join(" ") + " ");
      } catch (e) {
        setNote(errorOf(e).message);
      }
      setTimeout(() => setNote(null), 4000);
    },
    [session, t],
  );
  useFileDrop(wrap, onDrop);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const term = new Terminal({
      cursorBlink: true,
      fontFamily: '"Cascadia Mono", Consolas, "SF Mono", Menlo, monospace',
      fontSize: 13,
      scrollback: 5000,
      theme: isDark() ? THEMES.dark : THEMES.light,
    });
    const stopTheme = onThemeChange(() => {
      term.options.theme = isDark() ? THEMES.dark : THEMES.light;
    });
    const fit = new FitAddon();
    fitRef.current = fit;
    term.loadAddon(fit);
    term.open(el);
    termRef.current = term;
    fit.fit();

    // Clipboard like Windows Terminal: Ctrl+V / Ctrl+Shift+V paste, Ctrl+C copies when
    // text is selected (otherwise it is ^C), Ctrl+Shift+C always copies. Returning false
    // lets the browser fire its native paste/copy events, which xterm handles itself.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown" || !(e.ctrlKey || e.metaKey) || e.altKey) return true;
      const key = e.key.toLowerCase();
      if (key === "v" || key === "м") return false;
      if ((key === "c" || key === "с") && (e.shiftKey || term.hasSelection())) return false;
      return true;
    });

    const unsubscribe = session.subscribe((data) => term.write(data));
    const input = term.onData((d) => typeInto(session, d));
    const unregister = registerTerminal(session);
    const unread = registerReader(session, () => {
      const b = term.buffer.active;
      const rows: string[] = [];
      for (let i = Math.max(0, b.length - 200); i < b.length; i++) {
        rows.push(b.getLine(i)?.translateToString(true) ?? "");
      }
      return rows.join("\n");
    });
    const resized = term.onResize(({ cols, rows }) => {
      if (session.state === "open") void api.termResize(session.info.id, cols, rows);
    });
    const ro = new ResizeObserver(() => {
      if (el.offsetWidth > 0) fit.fit();
    });
    ro.observe(el);
    term.focus();
    return () => {
      stopTheme();
      ro.disconnect();
      input.dispose();
      unregister();
      unread();
      resized.dispose();
      unsubscribe();
      term.dispose();
      fitRef.current = null;
      termRef.current = null;
    };
  }, [session]);

  useEffect(() => {
    if (active) requestAnimationFrame(() => fitRef.current?.fit());
  }, [active]);

  return (
    <div className="term-wrap" ref={wrap} style={{ position: "relative" }}>
      <SnippetBar session={session} />
      <TmuxHint session={session} />
      <FirstApps session={session} />
      <div className="terminal" ref={host} />
      <RecordButton
        session={session}
        size={() => [termRef.current?.cols ?? 80, termRef.current?.rows ?? 24]}
      />
      {note && <div className="drop-note">{note}</div>}
    </div>
  );
}

/** Record this terminal to an asciicast v2 file. */
function RecordButton({ session, size }: { session: Session; size: () => [number, number] }) {
  const { t } = useT();
  const [rec, setRec] = useState<{ started: number; events: [number, string][] } | null>(null);
  const [secs, setSecs] = useState(0);

  useEffect(() => {
    if (!rec) return;
    const un = session.tap((d) => rec.events.push([(performance.now() - rec.started) / 1000, d]));
    const timer = window.setInterval(
      () => setSecs(Math.floor((performance.now() - rec.started) / 1000)),
      1000,
    );
    return () => {
      un();
      window.clearInterval(timer);
    };
  }, [rec, session]);

  const stop = async () => {
    if (!rec) return;
    const r = rec;
    setRec(null);
    const [width, height] = size();
    const day = new Date().toISOString().replace(/[:T]/g, "-").slice(0, 16);
    const path = await save({
      defaultPath: `${session.info.title}-${day}.cast`,
      filters: [{ name: "asciicast", extensions: ["cast"] }],
    });
    if (!path) return;
    const text = toText(
      { width, height, title: session.info.title, events: r.events },
      Date.now() - secs * 1000,
    );
    await invoke("save_base64", { path, data: utf8ToB64(text) }).catch(() => {});
  };

  return (
    <button
      className={`term-rec ${rec ? "on" : ""}`}
      title={rec ? t("cast.stop") : t("cast.record")}
      onClick={() => {
        if (rec) void stop();
        else {
          setSecs(0);
          setRec({ started: performance.now(), events: [] });
        }
      }}
    >
      {rec ? `■ ${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}` : "⏺"}
    </button>
  );
}

/** Saved commands for this board and the "type into every terminal" switch. */
function SnippetBar({ session }: { session: Session }) {
  const { t } = useT();
  const [all, setAll] = useState<Snippet[]>([]);
  const [, redraw] = useState(0);
  const [editing, setEditing] = useState<Snippet | null>(null);

  useEffect(() => {
    let stop = false;
    const load = () =>
      loadSnippets().then((l) => {
        if (!stop) setAll(l);
      });
    void load();
    const un = onSnippetsChange(() => {
      redraw((n) => n + 1);
      void load();
    });
    return () => {
      stop = true;
      un();
    };
  }, []);

  const list = forBoard(all, session.info.profileId);
  const run = (sn: Snippet) => typeInto(session, sn.command.replace(/\n?$/, "\r"));
  const save = async (sn: Snippet) => {
    const rest = all.filter((x) => x.id !== sn.id);
    await saveSnippets(sn.command.trim() ? [...rest, sn] : rest);
    setEditing(null);
  };
  const many = terminalCount() > 1;

  return (
    <div className="snippet-bar">
      {list.map((sn) => (
        <span key={sn.id} className="snippet">
          <button title={sn.command} onClick={() => run(sn)}>
            ▸ {sn.name || sn.command}
          </button>
          <button className="ghost" title={t("snip.edit")} onClick={() => setEditing(sn)}>
            ✎
          </button>
        </span>
      ))}
      <button
        className="ghost"
        onClick={() =>
          setEditing({
            id: crypto.randomUUID(),
            name: "",
            command: "",
            profileId: session.info.profileId,
          })
        }
      >
        + {t("snip.add")}
      </button>
      <span className="spacer" />
      {many && (
        <label className={`check${isBroadcast() ? " broadcast-on" : ""}`}>
          <input
            type="checkbox"
            checked={isBroadcast()}
            onChange={(e) => setBroadcast(e.target.checked)}
          />
          {t("snip.broadcast", { count: terminalCount() })}
        </label>
      )}
      {editing && (
        <div className="modal-backdrop" onClick={() => setEditing(null)}>
          <form
            className="modal"
            onClick={(e) => e.stopPropagation()}
            onSubmit={(e) => {
              e.preventDefault();
              void save(editing);
            }}
          >
            <h3>{t("snip.title")}</h3>
            <label>
              {t("snip.name")}
              <input
                value={editing.name}
                autoFocus
                onChange={(e) => setEditing({ ...editing, name: e.target.value })}
              />
            </label>
            <label>
              {t("snip.command")}
              <textarea
                rows={3}
                value={editing.command}
                onChange={(e) => setEditing({ ...editing, command: e.target.value })}
              />
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={!editing.profileId}
                onChange={(e) =>
                  setEditing({
                    ...editing,
                    profileId: e.target.checked ? undefined : session.info.profileId,
                  })
                }
              />
              {t("snip.everyBoard")}
            </label>
            <div className="row end">
              {all.some((x) => x.id === editing.id) && (
                <button
                  type="button"
                  className="danger"
                  onClick={() => void save({ ...editing, command: "" })}
                >
                  {t("snip.delete")}
                </button>
              )}
              <button type="button" onClick={() => setEditing(null)}>
                {t("common.cancel")}
              </button>
              <button type="submit" className="primary" disabled={!editing.command.trim()}>
                {t("common.save")}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}

/** Offer tmux when terminals should survive a drop but the board has none. */
function TmuxHint({ session }: { session: Session }) {
  const { t } = useT();
  const [missing, setMissing] = useState(false);
  const [hidden, setHidden] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const { stream, dialogs } = useBoardActions(session);

  useEffect(() => {
    let alive = true;
    api
      .settingsGet()
      .then((s) =>
        s.terminalTmux
          ? boardApi.run<{ installed: boolean }>(session.info.id, "term.tmux")
          : { installed: true },
      )
      .then((r) => alive && setMissing(!r.installed))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [session]);

  if (!missing || hidden) return dialogs;
  return (
    <div className="notice tmux-hint">
      {dialogs}
      <span>{busy ?? t("tmux.hint")}</span>
      <button
        disabled={busy != null}
        onClick={() => {
          setBusy(t("tmux.installing"));
          void stream(
            "pkg.tmux",
            {},
            (m) => {
              if (m.type === "end") {
                setBusy(m.code === 0 ? t("tmux.installed") : (m.error ?? t("tmux.failed")));
                if (m.code === 0) setTimeout(() => setHidden(true), 6000);
              }
            },
            { title: t("tmux.title"), text: t("tmux.text") },
          ).then(
            (task) => task == null && setBusy(null),
            () => setBusy(null),
          );
        }}
      >
        {t("tmux.install")}
      </button>
      <button className="ghost" onClick={() => setHidden(true)}>
        ✕
      </button>
    </div>
  );
}

/** Apps the "new board" wizard queued for this board: offered once it is connected. */
function FirstApps({ session }: { session: Session }) {
  const { t } = useT();
  const [pending, setPending] = useState<{ key: string; apps: string[] } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const { stream, dialogs } = useBoardActions(session);

  useEffect(() => {
    let alive = true;
    const host = session.info.address.split(/[:%]/)[0];
    pendingFor([session.info.title, host])
      .then((p) => alive && setPending(p))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [session]);

  if (!pending) return dialogs;
  const names = pending.apps
    .map((a) => (a === "docker" ? "Docker" : t(`apps.${a}.name` as TKey)))
    .join(", ");

  const install = async () => {
    for (const [i, app] of pending.apps.entries()) {
      setBusy(t("firstApps.installing", { name: app, i: i + 1, n: pending.apps.length }));
      const code = await new Promise<number | null>((resolve) => {
        void stream(
          "apps.install",
          { app },
          (m) => m.type === "end" && resolve(m.code),
          i === 0
            ? { title: t("firstApps.title"), text: t("firstApps.text", { names }) }
            : undefined,
        ).then(
          (task) => task == null && resolve(null),
          () => resolve(null),
        );
      });
      if (code !== 0) {
        setBusy(code == null ? null : t("firstApps.failed", { name: app }));
        return;
      }
    }
    await done(pending.key);
    setBusy(t("firstApps.done"));
    setTimeout(() => setPending(null), 6000);
  };

  return (
    <div className="notice tmux-hint">
      {dialogs}
      <span>{busy ?? t("firstApps.hint", { names })}</span>
      {!busy && (
        <>
          <button onClick={() => void install()}>{t("firstApps.install")}</button>
          <button
            className="ghost"
            onClick={() => void done(pending.key).then(() => setPending(null))}
          >
            {t("firstApps.skip")}
          </button>
        </>
      )}
    </div>
  );
}
