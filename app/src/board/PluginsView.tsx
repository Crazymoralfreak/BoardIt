import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { useBoardActions } from "./actions";
import { boardApi } from "./api";
import {
  addExamplePlugins,
  listPlugins,
  takePendingPlugin,
  type Plugin,
  type PluginList,
} from "./plugins";

type Out =
  | { kind: "text"; text: string }
  | { kind: "json"; value: unknown }
  | { kind: "table"; rows: Record<string, unknown>[] };

function toOut(p: Plugin, v: unknown): Out {
  const text =
    typeof v === "object" && v && "text" in v ? String((v as { text: unknown }).text) : null;
  if (p.output === "table" && Array.isArray(v))
    return { kind: "table", rows: v as Record<string, unknown>[] };
  if (p.output === "json" || (text == null && typeof v === "object"))
    return { kind: "json", value: v };
  return { kind: "text", text: text ?? String(v) };
}

/** The user's own board actions from the plugins folder. */
export function PluginsView({ session, active }: ViewProps) {
  const { t } = useT();
  const id = session.info.id;
  const { run, stream, dialogs } = useBoardActions(session);
  const [list, setList] = useState<PluginList | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [values, setValues] = useState<Record<string, string>>({});
  const [out, setOut] = useState<Out | null>(null);
  const [task, setTask] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const logRef = useRef<HTMLPreElement>(null);

  const refresh = useCallback(
    () => listPlugins().then(setList, (e) => setError(errorOf(e).message)),
    [],
  );
  useEffect(() => {
    if (active) void refresh();
  }, [active, refresh]);
  useEffect(() => {
    logRef.current?.scrollTo(0, logRef.current.scrollHeight);
  }, [out]);

  const plugin = list?.plugins.find((p) => p.id === open) ?? null;

  const pick = useCallback((p: Plugin) => {
    setOpen(p.id);
    setOut(null);
    setError(null);
    setValues(Object.fromEntries(p.recipe.params.map((x) => [x.name, x.default ?? ""])));
  }, []);

  // The command palette asks for a plugin: open it once the list is here.
  useEffect(() => {
    const take = () => {
      if (!active || !list) return;
      const id = takePendingPlugin();
      const p = id ? list.plugins.find((x) => x.id === id) : undefined;
      if (p) pick(p);
    };
    void Promise.resolve().then(take);
    window.addEventListener("boardit:plugin", take);
    return () => window.removeEventListener("boardit:plugin", take);
  }, [active, list, pick]);

  const start = async (p: Plugin) => {
    setError(null);
    setOut(null);
    const params = Object.fromEntries(
      p.recipe.params
        .filter((x) => values[x.name] !== "" || x.default == null)
        .map((x) => [x.name, values[x.name] ?? ""]),
    );
    const text = `${p.description}\n\n${p.recipe.params.map((x) => `${x.name} = ${values[x.name] ?? ""}`).join("\n")}`;
    try {
      if (p.recipe.stream) {
        setOut({ kind: "text", text: "" });
        const tk = await stream(
          p.id,
          params,
          (m) => {
            if (m.type === "text")
              setOut((o) => ({
                kind: "text",
                text: (o?.kind === "text" ? o.text : "") + m.data + "\n",
              }));
            if (m.type === "end") {
              setTask(null);
              if (m.code !== 0) setError(m.error ?? t("apps.failed", { code: String(m.code) }));
            }
          },
          { title: t("plugins.confirm", { title: p.title }), text },
        );
        setTask(tk);
      } else {
        const v = await run<unknown>(p.id, params, {
          title: t("plugins.confirm", { title: p.title }),
          text,
        });
        if (v !== null) setOut(toOut(p, v));
      }
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const label = (p: Plugin, name: string) => p.labels.find(([n]) => n === name)?.[1] ?? name;

  return (
    <div className="board-view board-scroll">
      {dialogs}
      <section className="sys-card">
        <div className="row">
          <h3 className="grow">{t("plugins.title")}</h3>
          <button className="ghost" onClick={() => void refresh()}>
            {t("common.refresh")}
          </button>
          <button
            className="ghost"
            onClick={() => list && void invoke("open_path", { path: list.dir })}
          >
            {t("plugins.openFolder")}
          </button>
          <button onClick={() => void addExamplePlugins().then(() => refresh())}>
            {t("plugins.examples")}
          </button>
        </div>
        <p className="muted small">{t("plugins.hint")}</p>
        {list && list.plugins.length === 0 && (
          <p className="muted">{t("plugins.none", { dir: list.dir })}</p>
        )}
        <div className="apps-grid">
          {list?.plugins.map((p) => (
            <button
              key={p.id}
              className={`apps-card plugin ${open === p.id ? "on" : ""}`}
              onClick={() => pick(p)}
            >
              <span className="plugin-icon">{p.icon}</span>
              <b>{p.title}</b>
              <span className="muted small">{p.description}</span>
              <span className="muted small">
                {p.recipe.sudo && "sudo · "}
                {p.recipe.stream && `${t("plugins.stream")} · `}
                {p.id}
              </span>
            </button>
          ))}
        </div>
        {list?.broken.map((b) => (
          <p key={b.dir} className="error small">
            {b.dir}: {b.error}
          </p>
        ))}
      </section>

      {plugin && (
        <section className="sys-card">
          <h3>
            {plugin.icon} {plugin.title}
          </h3>
          <div className="sched-form">
            {plugin.recipe.params.map((x) => (
              <label key={x.name}>
                {label(plugin, x.name)}
                {x.kind === "choice" ? (
                  <select
                    value={values[x.name] ?? ""}
                    onChange={(e) => setValues({ ...values, [x.name]: e.target.value })}
                  >
                    {x.options?.map((o) => (
                      <option key={o}>{o}</option>
                    ))}
                  </select>
                ) : (
                  <input
                    type={x.kind === "int" ? "number" : "text"}
                    min={x.min}
                    max={x.max}
                    value={values[x.name] ?? ""}
                    onChange={(e) => setValues({ ...values, [x.name]: e.target.value })}
                  />
                )}
              </label>
            ))}
          </div>
          <div className="row">
            {task == null ? (
              <button className="primary" onClick={() => void start(plugin)}>
                {t("plugins.run")}
              </button>
            ) : (
              <button onClick={() => void boardApi.stop(id, task)}>{t("common.stop")}</button>
            )}
          </div>
          {error && <p className="error">{error}</p>}
          {out?.kind === "text" && (
            <pre ref={logRef} className="log-box">
              {out.text}
            </pre>
          )}
          {out?.kind === "json" && (
            <pre className="log-box">{JSON.stringify(out.value, null, 2)}</pre>
          )}
          {out?.kind === "table" && out.rows.length > 0 && (
            <table className="board-table">
              <thead>
                <tr>
                  {Object.keys(out.rows[0]).map((k) => (
                    <th key={k}>{k}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {out.rows.map((r, i) => (
                  <tr key={i}>
                    {Object.keys(out.rows[0]).map((k) => (
                      <td key={k}>
                        {typeof r[k] === "object" ? JSON.stringify(r[k]) : String(r[k] ?? "")}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}
    </div>
  );
}
