import { useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { useT } from "../i18n";
import {
  systemApi,
  type BomLine,
  type Diff,
  type Finding,
  type PartDef,
  type Program,
  type SimEvent,
  type System,
} from "./api";
import { LESSONS } from "./lessons";

export type PanelTab = "checks" | "sim" | "code" | "bom" | "versions" | "lessons";
export const PANEL_TABS: PanelTab[] = ["checks", "sim", "code", "bom", "versions", "lessons"];

interface Props {
  tab: PanelTab;
  setTab: (t: PanelTab) => void;
  sys: System;
  file: string;
  defs: Map<string, PartDef>;
  findings: Finding[];
  events: SimEvent[];
  simRunning: boolean;
  onFocus: (node: string) => void;
  onVcd: () => void;
  onRestore: (s: System) => void;
}

const ICON = { error: "⛔", warning: "⚠", info: "ℹ" } as const;

export function Panels(p: Props) {
  const { t, td, language } = useT();
  const ru = language === "ru";
  const errors = p.findings.filter((f) => f.level === "error").length;
  const warnings = p.findings.filter((f) => f.level === "warning").length;

  return (
    <div className="sys-panels">
      <div className="tabs">
        {PANEL_TABS.map((k) => (
          <button key={k} className={p.tab === k ? "active" : ""} onClick={() => p.setTab(k)}>
            {td(`system.panel.${k}`)}
            {k === "checks" && (errors || warnings) ? (
              <span className={`sys-count ${errors ? "bad" : "warn"}`}>{errors || warnings}</span>
            ) : null}
            {k === "sim" && p.simRunning ? <span className="sys-count ok">●</span> : null}
          </button>
        ))}
      </div>
      <div className="sys-panel-body">
        {p.tab === "checks" && (
          <ul className="sys-findings">
            {p.findings.length === 0 && <li className="ok-text">{t("system.checks.clean")}</li>}
            {p.findings.map((f, i) => (
              <li
                key={i}
                className={`level-${f.level}`}
                onClick={() => f.nodes[0] && p.onFocus(f.nodes[0])}
              >
                <span className="sys-icon">{ICON[f.level]}</span> {ru ? f.ru : f.en}
              </li>
            ))}
          </ul>
        )}
        {p.tab === "sim" && <Timeline {...p} />}
        {p.tab === "code" && <Code sys={p.sys} />}
        {p.tab === "bom" && <Bom sys={p.sys} name={p.sys.name} />}
        {p.tab === "versions" && <Versions file={p.file} sys={p.sys} onRestore={p.onRestore} />}
        {p.tab === "lessons" && <Lessons sys={p.sys} defs={p.defs} findings={p.findings} />}
      </div>
    </div>
  );
}

function Timeline(p: Props) {
  const { t, language } = useT();
  const ru = language === "ru";
  return (
    <div>
      <div className="row">
        <span className="muted small">
          {p.simRunning ? t("system.sim.running") : t("system.sim.idle")}
        </span>
        <button disabled={!p.simRunning} onClick={p.onVcd}>
          {t("system.sim.vcd")}
        </button>
      </div>
      <ul className="sys-timeline">
        {[...p.events].reverse().map((e, i) => (
          <li key={i} className={`ev-${e.kind}`} onClick={() => p.onFocus(e.node)}>
            <code>{(e.t / 1000).toFixed(2)} s</code> {ru ? e.ru : e.en}
          </li>
        ))}
      </ul>
    </div>
  );
}

function Code({ sys }: { sys: System }) {
  const { t } = useT();
  const [progs, setProgs] = useState<Program[] | null>(null);
  const [pick, setPick] = useState(0);
  const [note, setNote] = useState("");
  useEffect(() => {
    let live = true;
    void systemApi.code(sys).then((v) => live && setProgs(v));
    return () => {
      live = false;
    };
  }, [sys]);
  if (!progs) return <p className="muted">{t("common.loading")}</p>;
  if (!progs.length) return <p className="muted">{t("system.code.none")}</p>;
  const cur = progs[Math.min(pick, progs.length - 1)];
  const label = (id: string) => sys.nodes.find((n) => n.id === id)?.label ?? id;
  return (
    <div>
      <div className="row wrap">
        {progs.map((pr, i) => (
          <button key={pr.node} className={i === pick ? "active" : ""} onClick={() => setPick(i)}>
            {label(pr.node)} · {pr.lang}
          </button>
        ))}
        <span className="grow" />
        <button
          onClick={() => {
            void navigator.clipboard.writeText(cur.code);
            setNote(t("system.code.copied"));
          }}
        >
          {t("system.code.copy")}
        </button>
        <button
          onClick={async () => {
            const path = await save({ defaultPath: cur.file.split("/").pop() });
            if (path) {
              await api.saveText(path, cur.code);
              setNote(t("system.saved", { path }));
            }
          }}
        >
          {t("system.code.save")}
        </button>
      </div>
      <p className="muted small">
        {t("system.code.where", { file: cur.file })} {note}
      </p>
      <pre className="sys-code">{cur.code}</pre>
    </div>
  );
}

function Bom({ sys, name }: { sys: System; name: string }) {
  const { t, language } = useT();
  const ru = language === "ru";
  const [bom, setBom] = useState<{ lines: BomLine[]; csv: string } | null>(null);
  const [note, setNote] = useState("");
  useEffect(() => {
    let live = true;
    void systemApi.bom(sys, ru).then((v) => live && setBom(v));
    return () => {
      live = false;
    };
  }, [sys, ru]);
  if (!bom) return <p className="muted">{t("common.loading")}</p>;
  return (
    <div>
      <div className="row">
        <button
          onClick={async () => {
            const path = await save({
              defaultPath: `${name}.csv`,
              filters: [{ name: "CSV", extensions: ["csv"] }],
            });
            if (path) {
              await api.saveText(path, bom.csv);
              setNote(t("system.saved", { path }));
            }
          }}
        >
          {t("system.bom.csv")}
        </button>
        <span className="muted small">{note}</span>
      </div>
      <BomTable lines={bom.lines} />
    </div>
  );
}

export function BomTable({ lines }: { lines: BomLine[] }) {
  const { t, language } = useT();
  const ru = language === "ru";
  return (
    <table className="board-table sys-bom">
      <thead>
        <tr>
          <th>{t("system.bom.part")}</th>
          <th>{t("system.bom.qty")}</th>
          <th>{t("system.bom.where")}</th>
        </tr>
      </thead>
      <tbody>
        {lines.map((l) => (
          <tr key={l.part}>
            <td>
              {ru ? l.nameRu : l.name}
              {l.note && <div className="muted small">{ru ? l.noteRu || l.note : l.note}</div>}
            </td>
            <td>{l.qty}</td>
            <td className="small">{l.labels.join(", ")}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Versions({
  file,
  sys,
  onRestore,
}: {
  file: string;
  sys: System;
  onRestore: (s: System) => void;
}) {
  const { t, language } = useT();
  const [list, setList] = useState<number[] | null>(null);
  const [cmp, setCmp] = useState<{ stamp: number; old: System; diff: Diff } | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    let live = true;
    void systemApi.versions(file).then((v) => live && setList(v));
    return () => {
      live = false;
    };
  }, [file]);
  const when = (ms: number) => new Date(ms).toLocaleString(language);
  if (!list) return <p className="muted">{t("common.loading")}</p>;
  if (!list.length) return <p className="muted">{t("system.versions.none")}</p>;
  const d = cmp?.diff;
  return (
    <div className="sys-versions">
      <ul>
        {list.map((s) => (
          <li key={s}>
            <button
              className={cmp?.stamp === s ? "active" : ""}
              onClick={async () => {
                try {
                  const r = await systemApi.compare(file, s, sys);
                  setCmp({ stamp: s, ...r });
                } catch (e) {
                  setErr(errorOf(e).message);
                }
              }}
            >
              {when(s)}
            </button>
          </li>
        ))}
      </ul>
      {err && <p className="error-text">{err}</p>}
      {d && (
        <div>
          <h4>{t("system.versions.since", { when: when(cmp.stamp) })}</h4>
          <ul className="small">
            {d.addedNodes.map((x) => (
              <li key={"a" + x} className="ok-text">
                + {x}
              </li>
            ))}
            {d.removedNodes.map((x) => (
              <li key={"r" + x} className="error-text">
                − {x}
              </li>
            ))}
            {d.changedNodes.map((x) => (
              <li key={"c" + x}>~ {x}</li>
            ))}
            <li>
              {t("system.versions.counts", {
                wires: `+${d.addedWires}/−${d.removedWires}`,
                links: `+${d.addedLinks}/−${d.removedLinks}`,
                rules: d.changedRules,
              })}
            </li>
          </ul>
          <button onClick={() => onRestore(cmp.old)}>{t("system.versions.restore")}</button>
        </div>
      )}
    </div>
  );
}

function Lessons({
  sys,
  defs,
  findings,
}: {
  sys: System;
  defs: Map<string, PartDef>;
  findings: Finding[];
}) {
  const { t, td } = useT();
  const [pick, setPick] = useState(0);
  const lesson = LESSONS[pick];
  const done = lesson.steps.map((s) => s.done(sys, defs, findings));
  const next = done.indexOf(false);
  return (
    <div className="sys-lessons">
      <div className="row wrap">
        {LESSONS.map((l, i) => (
          <button key={l.id} className={i === pick ? "active" : ""} onClick={() => setPick(i)}>
            {td(`system.lesson.${l.id}.title`)}
          </button>
        ))}
      </div>
      <p className="muted small">{td(`system.lesson.${lesson.id}.about`)}</p>
      <ol>
        {lesson.steps.map((s, i) => (
          <li key={s.key} className={done[i] ? "done" : i === next ? "next" : ""}>
            {done[i] ? "✓ " : ""}
            {td(`system.lesson.step.${s.key}`)}
          </li>
        ))}
      </ol>
      {next === -1 && <p className="ok-text">{t("system.lesson.finished")}</p>}
    </div>
  );
}
