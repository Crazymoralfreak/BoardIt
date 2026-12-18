import { useCallback, useEffect, useRef, useState } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { api, errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { CodeEditor } from "../components/CodeEditor";
import { NamePrompt } from "../components/FilesView";
import { useBoardActions } from "./actions";
import { boardApi, type StreamMsg } from "./api";

interface Env {
  path: string;
  python: string;
  version: string | null;
  system: boolean;
  systemSite: boolean;
}
interface Pkg {
  name: string;
  version: string;
}
interface Tools {
  cargo: boolean;
  rustTarget: boolean;
  zigbuild: boolean;
  zig: boolean;
  go: boolean;
  gnuLinker: boolean;
}
type BuildMsg =
  | { type: "line"; data: string }
  | { type: "done"; path: string }
  | { type: "failed"; error: string };

const SAMPLE = `import time

for i in range(5):
    print("tick", i, flush=True)
    time.sleep(1)
`;

const docName = (profileId: string) =>
  "dev-" +
  profileId
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, "-")
    .slice(0, 56);

/** Write and run scripts, manage Python, build programs for the board and copy them over. */
export function DevView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const { run, stream, dialogs } = useBoardActions(session);

  // ---- Script ----
  const [code, setCode] = useState<string | null>(null);
  const [args, setArgs] = useState("");
  const [python, setPython] = useState("python3");
  const [log, setLog] = useState("");
  const [task, setTask] = useState<number | null>(null);
  const [debug, setDebug] = useState<{ port: number; folder: string; fwd: number } | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const folder = useRef("");
  const logRef = useRef<HTMLPreElement>(null);

  useEffect(() => {
    let alive = true;
    void api
      .docGet<{ code: string; args: string; python: string }>(docName(session.info.profileId))
      .then(
        (v) => {
          if (!alive) return;
          setCode(v?.code ?? SAMPLE);
          setArgs(v?.args ?? "");
          setPython(v?.python ?? "python3");
        },
        () => alive && setCode(SAMPLE),
      );
    return () => {
      alive = false;
    };
  }, [session.info.profileId]);

  // Keep the script between runs of the app.
  useEffect(() => {
    if (code === null) return;
    const timer = window.setTimeout(
      () =>
        void api.docSet(docName(session.info.profileId), { code, args, python }).catch(() => {}),
      600,
    );
    return () => window.clearTimeout(timer);
  }, [code, args, python, session.info.profileId]);

  useEffect(() => {
    logRef.current?.scrollTo(0, logRef.current.scrollHeight);
  }, [log]);

  const stopDebug = useCallback(() => {
    setDebug((d) => {
      if (d) void boardApi.stop(id, d.fwd).catch(() => {});
      return null;
    });
  }, [id]);

  const start = async (dbg: boolean) => {
    if (code === null) return;
    setLog("");
    setMsg(null);
    stopDebug();
    const on = (m: StreamMsg) => {
      if (m.type === "text") {
        setLog((l) => l + m.data + "\n");
        const f = m.data.match(/^>>> folder: (.+)$/);
        if (f) folder.current = f[1];
        if (m.data.startsWith(">>> waiting for the debugger")) {
          void boardApi.forward(id, 5678).then(
            (fw) => setDebug({ port: fw.localPort, folder: folder.current, fwd: fw.task }),
            (e) => setMsg(errorOf(e).message),
          );
        }
      }
      if (m.type === "end") {
        setTask(null);
        stopDebug();
        setLog(
          (l) =>
            l +
            (m.code === 0 ? t("dev.exit0") : t("dev.exitN", { code: String(m.code ?? "?") })) +
            "\n",
        );
      }
    };
    try {
      const tk = await stream("script.run", { code, args, python, debug: dbg ? "yes" : "no" }, on, {
        title: t("dev.runAsk", { board: session.info.title }),
      });
      setTask(tk);
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  };

  const launchJson = (d: { port: number; folder: string }) =>
    JSON.stringify(
      {
        name: `BoardIt: ${session.info.title}`,
        type: "debugpy",
        request: "attach",
        connect: { host: "127.0.0.1", port: d.port },
        pathMappings: [{ localRoot: "${workspaceFolder}", remoteRoot: d.folder }],
        justMyCode: true,
      },
      null,
      2,
    );

  const [ask, setAsk] = useState<"open" | "save" | null>(null);

  const fromBoard = async (path: string) => {
    try {
      const home = path.startsWith("~/") ? path.slice(2) : path;
      setCode(await api.readText(id, home));
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  };
  const toBoard = async (path: string) => {
    if (code === null) return;
    try {
      await api.writeText(id, path.startsWith("~/") ? path.slice(2) : path, code);
      setMsg(t("dev.savedTo", { path }));
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  };

  // ---- Python environments ----
  const [envs, setEnvs] = useState<Env[] | null>(null);
  const [pkgs, setPkgs] = useState<Pkg[] | null>(null);
  const [envSel, setEnvSel] = useState("python3");
  const [install, setInstall] = useState("");
  const [pipLog, setPipLog] = useState("");
  const [newVenv, setNewVenv] = useState("~/venvs/project");

  const loadEnvs = useCallback(async () => {
    try {
      setEnvs(await boardApi.run<Env[]>(id, "py.envs"));
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  }, [id]);
  const loadPkgs = useCallback(
    async (py: string) => {
      setPkgs(null);
      try {
        setPkgs(await boardApi.run<Pkg[]>(id, "py.pip_list", { python: py }));
      } catch (e) {
        setMsg(errorOf(e).message);
      }
    },
    [id],
  );
  useEffect(() => {
    if (!active || envs) return;
    void Promise.resolve().then(loadEnvs);
  }, [active, envs, loadEnvs]);

  const pip = async (params: Record<string, string>, title: string) => {
    setPipLog("");
    await stream(
      params.action === "create" ? "py.venv_create" : "py.pip",
      params.action === "create" ? { path: params.path } : { python: envSel, ...params },
      (m) => {
        if (m.type === "text") setPipLog((l) => l + m.data + "\n");
        if (m.type === "end") {
          if (params.action === "create") void loadEnvs();
          else void loadPkgs(envSel);
        }
      },
      { title },
    ).catch((e) => setMsg(errorOf(e).message));
  };

  const requirements = async () => {
    const local = await openDialog({ filters: [{ name: "requirements", extensions: ["txt"] }] });
    if (!local || Array.isArray(local)) return;
    const remote = `/tmp/boardit-req-${Date.now()}.txt`;
    try {
      await api.upload(id, local, remote, () => {});
      await pip({ action: "requirements", file: remote }, t("dev.reqAsk"));
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  };

  // ---- Build and deploy ----
  const [tools, setTools] = useState<Tools | null>(null);
  const [dir, setDir] = useState<string | null>(null);
  const [lang, setLang] = useState<string | null>(null);
  const [buildLog, setBuildLog] = useState("");
  const [built, setBuilt] = useState<string | null>(null);
  const [building, setBuilding] = useState(false);
  const [remote, setRemote] = useState("~/bin/app");
  const [after, setAfter] = useState("");

  const pickDir = async () => {
    const d = await openDialog({ directory: true });
    if (!d || Array.isArray(d)) return;
    setDir(d);
    setBuilt(null);
    setBuildLog("");
    setLang(await invoke<string | null>("build_detect", { dir: d }));
    setTools(await invoke<Tools>("build_tools"));
    const name = d.split(/[\\/]/).pop() ?? "app";
    setRemote(`~/bin/${name}`);
  };

  const missingText = (e: string) => {
    if (e === "missing:cargo") return t("dev.missing.cargo");
    if (e.startsWith("missing:rust_target")) return t("dev.missing.target");
    if (e === "missing:linker") return t("dev.missing.linker");
    if (e === "missing:go") return t("dev.missing.go");
    if (e === "missing:zig") return t("dev.missing.zig");
    if (e === "unknown_project") return t("dev.unknown");
    return e;
  };

  const doBuild = async () => {
    if (!dir) return;
    setBuilding(true);
    setBuilt(null);
    setBuildLog("");
    const ch = new Channel<BuildMsg>();
    ch.onmessage = (m) => {
      if (m.type === "line") setBuildLog((l) => l + m.data + "\n");
      if (m.type === "done") setBuilt(m.path);
      if (m.type === "failed") setBuildLog((l) => l + "✗ " + missingText(m.error) + "\n");
    };
    try {
      await invoke("build_run", { dir, lang, onEvent: ch });
    } catch (e) {
      setBuildLog((l) => l + errorOf(e).message + "\n");
    } finally {
      setBuilding(false);
    }
  };

  const deploy = async () => {
    if (!built) return;
    const path = remote.trim();
    if (!/^[~/]?[\w./~-]+$/.test(path)) {
      setMsg(t("dev.badPath"));
      return;
    }
    const shPath = path.startsWith("~/") ? `"$HOME"/'${path.slice(2)}'` : `'${path}'`;
    const sh = `mkdir -p "$(dirname ${shPath})" && echo ready`;
    try {
      const ok = await run<unknown>(
        "script.run",
        { code: sh, lang: "sh" },
        { title: t("dev.deployAsk", { path, board: session.info.title }), text: built },
      );
      if (ok === null) return;
      setBuildLog((l) => l + t("dev.copying", { path }) + "\n");
      await api.upload(id, built, path.startsWith("~/") ? path.slice(2) : path, () => {});
      const cmd =
        `chmod 755 ${shPath} && echo "copied: $(ls -l ${shPath} | cut -c1-80)"` +
        (after.trim() ? `\n${after}` : "");
      await boardApi.stream(id, "script.run", { code: cmd, lang: "sh" }, (m) => {
        if (m.type === "text") setBuildLog((l) => l + m.data + "\n");
      });
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  };

  return (
    <div className="board-view board-scroll">
      {dialogs}
      {ask && (
        <NamePrompt
          allowSlash
          title={ask === "open" ? t("dev.openPath") : t("dev.savePath")}
          initial={ask === "open" ? "~/" : "~/main.py"}
          onDone={(v) => {
            const which = ask;
            setAsk(null);
            if (!v) return;
            void (which === "open" ? fromBoard(v) : toBoard(v));
          }}
        />
      )}
      {msg && (
        <p className="notice" onClick={() => setMsg(null)}>
          {msg}
        </p>
      )}

      <section className="sys-card">
        <div className="row">
          <h3 className="grow">{t("dev.script")}</h3>
          <button className="ghost" onClick={() => setAsk("open")}>
            {t("dev.openFromBoard")}
          </button>
          <button className="ghost" onClick={() => setAsk("save")}>
            {t("dev.saveToBoard")}
          </button>
        </div>
        <div className="dev-editor">
          {code !== null && (
            <CodeEditor
              docKey={`dev-${session.info.profileId}`}
              value={code}
              fileName="main.py"
              onChange={setCode}
            />
          )}
        </div>
        <div className="row">
          <label>
            {t("dev.python")}{" "}
            <select value={python} onChange={(e) => setPython(e.target.value)}>
              <option value="python3">python3</option>
              {envs
                ?.filter((e) => !e.system)
                .map((e) => (
                  <option key={e.python} value={e.python}>
                    {e.path}
                  </option>
                ))}
            </select>
          </label>
          <input
            className="grow"
            placeholder={t("dev.args")}
            value={args}
            onChange={(e) => setArgs(e.target.value)}
          />
          {task == null ? (
            <>
              <button className="primary" onClick={() => void start(false)}>
                ▶ {t("dev.run")}
              </button>
              <button onClick={() => void start(true)} title={t("dev.debugHint")}>
                🐞 {t("dev.debug")}
              </button>
            </>
          ) : (
            <button onClick={() => void boardApi.stop(id, task)}>■ {t("common.stop")}</button>
          )}
        </div>
        {debug && (
          <div className="notice">
            <p>{t("dev.debugReady", { port: String(debug.port) })}</p>
            <button onClick={() => void writeText(launchJson(debug))}>{t("dev.copyLaunch")}</button>
          </div>
        )}
        {log && (
          <pre ref={logRef} className="log-box">
            {log}
          </pre>
        )}
      </section>

      <section className="sys-card">
        <div className="row">
          <h3 className="grow">{t("dev.envs")}</h3>
          <button className="ghost" onClick={() => void loadEnvs()}>
            {t("common.refresh")}
          </button>
        </div>
        {envs && (
          <table className="board-table">
            <tbody>
              {envs.map((e) => (
                <tr key={e.path} className={envSel === e.python ? "selected" : undefined}>
                  <td className="mono">{e.path}</td>
                  <td>{e.version}</td>
                  <td className="muted small">
                    {e.system ? t("dev.system") : e.systemSite ? t("dev.seesSystem") : ""}
                  </td>
                  <td className="actions">
                    <button
                      onClick={() => {
                        setEnvSel(e.python);
                        void loadPkgs(e.python);
                      }}
                    >
                      {t("dev.packages")}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <div className="row">
          <input value={newVenv} onChange={(e) => setNewVenv(e.target.value)} />
          <button
            onClick={() =>
              void pip({ action: "create", path: newVenv }, t("dev.venvAsk", { path: newVenv }))
            }
          >
            {t("dev.createVenv")}
          </button>
        </div>
        {pkgs && (
          <>
            <div className="row">
              <span className="mono grow">{envSel}</span>
              <input
                placeholder="requests==2.32.3 gpiozero"
                value={install}
                onChange={(e) => setInstall(e.target.value)}
              />
              <button
                disabled={!install.trim()}
                onClick={() =>
                  void pip(
                    { action: "install", packages: install.trim() },
                    t("dev.installAsk", { pkgs: install }),
                  )
                }
              >
                {t("dev.install")}
              </button>
              <button onClick={() => void requirements()}>{t("dev.requirements")}</button>
            </div>
            <table className="board-table">
              <tbody>
                {pkgs.map((p) => (
                  <tr key={p.name}>
                    <td>{p.name}</td>
                    <td className="mono">{p.version}</td>
                    <td className="actions">
                      <button
                        className="ghost"
                        onClick={() =>
                          void pip(
                            { action: "uninstall", packages: p.name },
                            t("dev.uninstallAsk", { pkg: p.name }),
                          )
                        }
                      >
                        {t("common.delete")}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </>
        )}
        {pipLog && <pre className="log-box">{pipLog}</pre>}
      </section>

      <section className="sys-card">
        <h3>{t("dev.build")}</h3>
        <p className="muted small">{t("dev.buildHint")}</p>
        <div className="row">
          <button onClick={() => void pickDir()}>{t("dev.pickFolder")}</button>
          {dir && <span className="mono grow">{dir}</span>}
          {dir && (
            <select value={lang ?? ""} onChange={(e) => setLang(e.target.value || null)}>
              <option value="">—</option>
              <option value="rust">Rust</option>
              <option value="go">Go</option>
              <option value="c">C (zig cc)</option>
            </select>
          )}
          <button
            className="primary"
            disabled={!dir || !lang || building}
            onClick={() => void doBuild()}
          >
            {building ? t("dev.building") : t("dev.buildButton")}
          </button>
        </div>
        {tools && (
          <p className="muted small">
            {(
              [
                ["cargo", tools.cargo],
                ["aarch64 target", tools.rustTarget],
                ["cargo-zigbuild", tools.zigbuild],
                ["zig", tools.zig],
                ["go", tools.go],
                ["aarch64-linux-gnu-gcc", tools.gnuLinker],
              ] as [string, boolean][]
            )
              .map(([n, ok]) => `${ok ? "✓" : "✗"} ${n}`)
              .join("   ")}
          </p>
        )}
        {built && (
          <div className="row">
            <span className="muted small">{t("dev.built", { path: built })}</span>
            <input value={remote} onChange={(e) => setRemote(e.target.value)} />
            <input
              className="grow"
              placeholder={t("dev.after")}
              value={after}
              onChange={(e) => setAfter(e.target.value)}
            />
            <button className="primary" onClick={() => void deploy()}>
              {t("dev.deploy")}
            </button>
          </div>
        )}
        {buildLog && <pre className="log-box">{buildLog}</pre>}
      </section>
    </div>
  );
}
