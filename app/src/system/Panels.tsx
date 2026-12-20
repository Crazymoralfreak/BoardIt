import { Build } from "./Build";
import { Graphs, type Sample } from "./Graphs";
import { useEffect, useRef, useState } from "react";
import { OverflowRow } from "../ui/OverflowRow";
import { CodeEditor } from "../components/CodeEditor";
import type { EditorView } from "codemirror";
import { save } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { useT } from "../i18n";
import {
  systemApi,
  type BomLine,
  type Deploy,
  type Diff,
  type Finding,
  type PartDef,
  type Program,
  type SimEvent,
  type System,
} from "./api";
import { LESSONS } from "./lessons";
import { GuideButton, GuideList } from "./GuidePanel";
import type { GuideId } from "./guides";
import { JournalView, type JournalApi } from "./Journal";
import { FINDING_HELP } from "./findingHelp";

export type PanelTab =
  "checks" | "sim" | "journal" | "code" | "build" | "bom" | "versions" | "lessons";
/** The bottom panel: its own height, only the tab row, or the whole canvas area. */
export type PanelSize = "normal" | "min" | "max";
const MIN_H = 96;
export const PANEL_TABS: PanelTab[] = [
  "checks",
  "sim",
  "journal",
  "code",
  "build",
  "bom",
  "versions",
  "lessons",
];

interface Props {
  tab: PanelTab;
  setTab: (t: PanelTab) => void;
  sys: System;
  file: string;
  defs: Map<string, PartDef>;
  findings: Finding[];
  events: SimEvent[];
  history: Sample[];
  simRunning: boolean;
  onFocus: (node: string) => void;
  onVcd: () => void;
  onRestore: (s: System) => void;
  deployTick: number;
  onRedeploy: (d: Deploy) => void;
  editable: boolean;
  /** Changes the system without an undo step (typing in the code editor). */
  onEdit: (s: System) => void;
  remoteFor: (node: string, program: Program) => { host: string; folder: string } | null;
  size: PanelSize;
  height: number;
  onSize: (s: PanelSize) => void;
  onHeight: (h: number) => void;
  liveI2c: (node: string) => Promise<number[] | null>;
  canLiveI2c: (node: string) => boolean;
  buildStep: number;
  onBuildStep: (i: number) => void;
  /** Saves a change as one undo step. */
  onChange: (s: System) => void;
  drawing: () => string | null;
  journal: JournalApi;
  onGuide: (id: GuideId) => void;
  onFix: (f: Finding) => void;
  onTour: () => void;
}

/** The guide that explains each tab. */
const TAB_GUIDE: Record<PanelTab, GuideId> = {
  checks: "check",
  sim: "check",
  journal: "deployPi",
  code: "deployPi",
  build: "safety",
  bom: "safety",
  versions: "deployPi",
  lessons: "connect",
};

const ICON = { error: "⛔", warning: "⚠", info: "ℹ" } as const;

/** A finding with its "why", its guide and, where one is safe, a fix. */
function FindingRow({
  f,
  ru,
  editable,
  onFocus,
  onGuide,
  onFix,
}: {
  f: Finding;
  ru: boolean;
  editable: boolean;
  onFocus: (node: string) => void;
  onGuide: (id: GuideId) => void;
  onFix: (f: Finding) => void;
}) {
  const { t, td } = useT();
  const [why, setWhy] = useState(false);
  const help = FINDING_HELP[f.code];
  return (
    <li className={`level-${f.level}`} onClick={() => f.nodes[0] && onFocus(f.nodes[0])}>
      <span className="sys-icon">{ICON[f.level]}</span> {ru ? f.ru : f.en}
      {help && (
        <span className="sys-finding-actions" onClick={(e) => e.stopPropagation()}>
          <button className="link" aria-expanded={why} onClick={() => setWhy(!why)}>
            {t("system.why.title")}
          </button>
          <button className="link" onClick={() => onGuide(help.guide)}>
            {t("guides.more")}
          </button>
          {help.fix && editable && (
            <button className="small" onClick={() => onFix(f)}>
              {t("system.why.fix")}
            </button>
          )}
        </span>
      )}
      {why && help && <p className="sys-why">{td(`system.why.${f.code}`)}</p>}
    </li>
  );
}

export function Panels(p: Props) {
  const { t, td, language } = useT();
  const ru = language === "ru";
  const errors = p.findings.filter((f) => f.level === "error").length;
  const warnings = p.findings.filter((f) => f.level === "warning").length;
  const open = (k: PanelTab) => {
    p.setTab(k);
    if (p.size === "min") p.onSize("normal");
  };

  const drag = useRef<{ y: number; h: number; max: number } | null>(null);
  const area = () =>
    (document.querySelector(".sys-center") as HTMLElement | null)?.clientHeight ?? 600;
  const clamp = (h: number) => Math.round(Math.max(MIN_H, Math.min(area() - 120, h)));

  return (
    <div
      className={`sys-panels size-${p.size}`}
      style={p.size === "normal" ? { height: p.height } : undefined}
    >
      <div
        className="sys-splitter"
        role="separator"
        aria-orientation="horizontal"
        aria-label={t("system.panel.resize")}
        aria-valuemin={MIN_H}
        aria-valuenow={p.height}
        tabIndex={0}
        title={t("system.panel.resizeHint")}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          const box = (e.currentTarget.parentElement as HTMLElement).getBoundingClientRect();
          drag.current = { y: e.clientY, h: box.height, max: area() - 120 };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (!d) return;
          if (Math.abs(e.clientY - d.y) < 3 && p.size !== "normal") return;
          if (p.size !== "normal") p.onSize("normal");
          p.onHeight(clamp(d.h - (e.clientY - d.y)));
        }}
        onPointerUp={() => (drag.current = null)}
        onDoubleClick={() => p.onSize(p.size === "min" ? "normal" : "min")}
        onKeyDown={(e) => {
          const step = e.shiftKey ? 80 : 20;
          if (e.key === "ArrowUp" || e.key === "ArrowDown") {
            e.preventDefault();
            p.onSize("normal");
            p.onHeight(clamp(p.height + (e.key === "ArrowUp" ? step : -step)));
          } else if (e.key === "Home") p.onSize("min");
          else if (e.key === "End") p.onSize("max");
          else if (e.key === "Enter") p.onSize(p.size === "min" ? "normal" : "min");
        }}
      />
      <div className="sys-panel-head">
        <OverflowRow
          className="tabs"
          grow
          moreTitle={t("app.moreActions")}
          items={PANEL_TABS.map((k) => ({
            key: k,
            active: p.tab === k,
            onSelect: () => open(k),
            menu: td(`system.panel.${k}`),
            node: (
              <button className={p.tab === k ? "active" : ""} onClick={() => open(k)}>
                {td(`system.panel.${k}`)}
                {k === "checks" && (errors || warnings) ? (
                  <span className={`sys-count ${errors ? "bad" : "warn"}`}>
                    {errors || warnings}
                  </span>
                ) : null}
                {k === "sim" && p.simRunning ? <span className="sys-count ok">●</span> : null}
                {k === "journal" && p.journal.lines.some((l) => l.bad) ? (
                  <span className="sys-count bad">!</span>
                ) : null}
              </button>
            ),
          }))}
        />
        <GuideButton id={TAB_GUIDE[p.tab]} onOpen={p.onGuide} />
        <button
          className="ghost icon"
          title={p.size === "min" ? t("system.panel.expand") : t("system.panel.collapse")}
          aria-label={p.size === "min" ? t("system.panel.expand") : t("system.panel.collapse")}
          onClick={() => p.onSize(p.size === "min" ? "normal" : "min")}
        >
          {p.size === "min" ? "▴" : "▾"}
        </button>
        <button
          className="ghost icon"
          title={p.size === "max" ? t("system.panel.restore") : t("system.panel.maximize")}
          aria-label={p.size === "max" ? t("system.panel.restore") : t("system.panel.maximize")}
          aria-pressed={p.size === "max"}
          onClick={() => p.onSize(p.size === "max" ? "normal" : "max")}
        >
          {p.size === "max" ? "❐" : "□"}
        </button>
      </div>
      <div className="sys-panel-body" hidden={p.size === "min"}>
        {p.tab === "checks" && (
          <ul className="sys-findings">
            {p.findings.length === 0 && <li className="ok-text">{t("system.checks.clean")}</li>}
            {p.findings.map((f) => (
              <FindingRow
                key={`${f.code}|${f.en}`}
                f={f}
                ru={ru}
                editable={p.editable}
                onFocus={p.onFocus}
                onGuide={p.onGuide}
                onFix={p.onFix}
              />
            ))}
          </ul>
        )}
        {p.tab === "sim" && <Timeline {...p} />}
        {p.tab === "journal" && <JournalView journal={p.journal} onShowNode={p.onFocus} />}
        {p.tab === "code" && (
          <Code
            sys={p.sys}
            file={p.file}
            editable={p.editable}
            onEdit={p.onEdit}
            remoteFor={p.remoteFor}
          />
        )}
        {p.tab === "build" && (
          <Build
            sys={p.sys}
            defs={p.defs}
            editable={p.editable}
            step={p.buildStep}
            onStep={p.onBuildStep}
            onChange={p.onChange}
            drawing={p.drawing}
            liveI2c={p.liveI2c}
            canLiveI2c={p.canLiveI2c}
            findings={p.findings}
          />
        )}
        {p.tab === "bom" && <Bom sys={p.sys} name={p.sys.name} />}
        {p.tab === "versions" && (
          <>
            <Versions file={p.file} sys={p.sys} onRestore={p.onRestore} />
            <Deploys file={p.file} sys={p.sys} tick={p.deployTick} onRedeploy={p.onRedeploy} />
          </>
        )}
        {p.tab === "lessons" && (
          <>
            <section className="guide-section">
              <h4>{t("guides.list")}</h4>
              <p className="muted small">{t("guides.listHint")}</p>
              <GuideList onOpen={p.onGuide} />
              <button className="link" onClick={p.onTour}>
                {t("tour.again")}
              </button>
            </section>
            <Lessons sys={p.sys} defs={p.defs} findings={p.findings} />
          </>
        )}
      </div>
    </div>
  );
}

function Timeline(p: Props) {
  const { t, language } = useT();
  const ru = language === "ru";
  const [view, setView] = useState<"graphs" | "events">(
    () => (localStorage.getItem("boardit.system.simView") as "graphs" | "events") ?? "graphs",
  );
  const pick = (v: "graphs" | "events") => {
    localStorage.setItem("boardit.system.simView", v);
    setView(v);
  };
  return (
    <div>
      <div className="row">
        <span className="muted small">
          {p.simRunning ? t("system.sim.running") : t("system.sim.idle")}
        </span>
        <div className="seg">
          <button className={view === "graphs" ? "on" : ""} onClick={() => pick("graphs")}>
            {t("system.graphs.title")}
          </button>
          <button className={view === "events" ? "on" : ""} onClick={() => pick("events")}>
            {t("system.graphs.events")}
          </button>
        </div>
        <button disabled={!p.simRunning} onClick={p.onVcd}>
          {t("system.sim.vcd")}
        </button>
      </div>
      {view === "graphs" && <Graphs history={p.history} sys={p.sys} defs={p.defs} />}
      {view === "events" && (
        <ul className="sys-timeline">
          {[...p.events].reverse().map((e, i) => (
            <li key={i} className={`ev-${e.kind}`} onClick={() => p.onFocus(e.node)}>
              <code>{(e.t / 1000).toFixed(2)} s</code> {ru ? e.ru : e.en}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** A program's file name, for the editor's language and the save dialog. */
const baseName = (f: string) => f.split("/").pop() || "main.py";

/** Lines of `a` and `b` marked kept, removed or added (a plain LCS; programs are short). */
export function lineDiff(a: string, b: string): { kind: " " | "-" | "+"; text: string }[] {
  const x = a.split("\n");
  const y = b.split("\n");
  const n = x.length;
  const m = y.length;
  const len: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      len[i][j] = x[i] === y[j] ? len[i + 1][j + 1] + 1 : Math.max(len[i + 1][j], len[i][j + 1]);
  const out: { kind: " " | "-" | "+"; text: string }[] = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (x[i] === y[j]) {
      out.push({ kind: " ", text: x[i] });
      i++;
      j++;
    } else if (len[i + 1][j] >= len[i][j + 1]) out.push({ kind: "-", text: x[i++] });
    else out.push({ kind: "+", text: y[j++] });
  }
  while (i < n) out.push({ kind: "-", text: x[i++] });
  while (j < m) out.push({ kind: "+", text: y[j++] });
  return out;
}

function Code({
  sys,
  file,
  editable,
  onEdit,
  remoteFor,
}: {
  sys: System;
  file: string;
  editable: boolean;
  onEdit: (s: System) => void;
  remoteFor: (node: string, program: Program) => { host: string; folder: string } | null;
}) {
  const { t } = useT();
  const [progs, setProgs] = useState<Program[] | null>(null);
  const [pick, setPick] = useState("");
  const [note, setNote] = useState("");
  const [wrap, setWrap] = useState(() => localStorage.getItem("boardit.system.codeWrap") === "1");
  const [diff, setDiff] = useState(false);
  const [vsMenu, setVsMenu] = useState(false);
  // A new editor document when the program, or its text from outside, changes.
  const [gen, setGen] = useState(0);
  const view = useRef<EditorView | null>(null);
  const pending = useRef<{ node: string; text: string } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const sysRef = useRef(sys);
  useEffect(() => {
    sysRef.current = sys;
  }, [sys]);

  useEffect(() => {
    let live = true;
    void systemApi.code(sys).then((v) => live && setProgs(v));
    return () => {
      live = false;
    };
  }, [sys]);

  // Typing is saved into the system a moment after it stops (and when leaving the tab).
  const flush = () => {
    window.clearTimeout(timer.current);
    const p = pending.current;
    pending.current = null;
    if (!p) return;
    const s = sysRef.current;
    const prog = progs?.find((x) => x.node === p.node);
    if (!prog) return;
    const code = { ...(s.code ?? {}) };
    if (p.text === prog.generated) delete code[p.node];
    else code[p.node] = { text: p.text, base: code[p.node]?.base || prog.generated };
    onEdit({ ...s, code });
  };
  useEffect(() => () => flush());

  if (!progs) return <p className="muted">{t("common.loading")}</p>;
  if (!progs.length) return <p className="muted">{t("system.code.none")}</p>;
  const cur = progs.find((p) => p.node === pick) ?? progs[0];
  const label = (id: string) => sys.nodes.find((n) => n.id === id)?.label ?? id;
  const remote = remoteFor(cur.node, cur);

  const setCode = (node: string, edit: { text: string; base: string } | null) => {
    const code = { ...(sys.code ?? {}) };
    if (edit) code[node] = edit;
    else delete code[node];
    onEdit({ ...sys, code });
    setGen((g) => g + 1);
  };

  const openVs = async (where: "local" | "remote") => {
    setVsMenu(false);
    try {
      if (where === "remote" && remote) await systemApi.openVscode(remote.folder, remote.host);
      else {
        flush();
        const dir = (await systemApi.codeFolder(file, sysRef.current)).root;
        await systemApi.openVscode(dir, null);
        setNote(t("system.code.vsOpened", { path: dir }));
      }
    } catch (e) {
      const err = errorOf(e);
      setNote(err.kind === "vscode-missing" ? t("system.code.vsMissing") : err.message);
    }
  };

  return (
    <div className="sys-code-panel">
      <div className="row wrap">
        {progs.map((pr) => (
          <button
            key={pr.node}
            className={pr.node === cur.node ? "active" : ""}
            onClick={() => {
              flush();
              setPick(pr.node);
              setDiff(false);
            }}
            title={pr.file}
          >
            {label(pr.node)} · {pr.lang}
            {pr.edited && (
              <span className="sys-edited" title={t("system.code.editedHint")}>
                ✎
              </span>
            )}
          </button>
        ))}
        <span className="grow" />
        <button
          title={t("system.code.copyHint")}
          onClick={() => {
            const v = view.current;
            const sel = v
              ? v.state.selection.ranges.map((r) => v.state.sliceDoc(r.from, r.to)).join("\n")
              : "";
            void navigator.clipboard.writeText(sel || (v ? v.state.doc.toString() : cur.code));
            setNote(sel ? t("system.code.copiedSel") : t("system.code.copied"));
          }}
        >
          ⧉ {t("system.code.copy")}
        </button>
        <button
          onClick={async () => {
            flush();
            const path = await save({ defaultPath: baseName(cur.file) });
            if (path) {
              await api.saveText(path, view.current?.state.doc.toString() ?? cur.code);
              setNote(t("system.saved", { path }));
            }
          }}
        >
          {t("system.code.save")}
        </button>
        <button
          className={wrap ? "active" : ""}
          aria-pressed={wrap}
          title={t("system.code.wrapHint")}
          onClick={() => {
            localStorage.setItem("boardit.system.codeWrap", wrap ? "0" : "1");
            setWrap(!wrap);
          }}
        >
          ↩ {t("system.code.wrap")}
        </button>
        <span className="sys-vs">
          <button onClick={() => (remote ? setVsMenu(!vsMenu) : void openVs("local"))}>
            {t("system.code.vscode")}
            {remote ? " ▾" : ""}
          </button>
          {vsMenu && remote && (
            <div className="ov-menu sys-vs-menu" role="menu">
              <button role="menuitem" onClick={() => void openVs("local")}>
                {t("system.code.vsLocal")}
              </button>
              <button role="menuitem" onClick={() => void openVs("remote")}>
                {t("system.code.vsRemote", { host: remote.host })}
              </button>
            </div>
          )}
        </span>
      </div>

      {cur.edited && (
        <div className={`sys-code-note ${cur.stale ? "warn" : ""}`}>
          <span>{cur.stale ? t("system.code.stale") : t("system.code.edited")}</span>
          <span className="grow" />
          {cur.stale && (
            <button onClick={() => setDiff(!diff)} className={diff ? "active" : ""}>
              {t("system.code.diff")}
            </button>
          )}
          {cur.stale && editable && (
            <button onClick={() => setCode(cur.node, { text: cur.code, base: cur.generated })}>
              {t("system.code.keepMine")}
            </button>
          )}
          {editable && (
            <button
              className={cur.stale ? "primary" : ""}
              onClick={() => {
                pending.current = null;
                setCode(cur.node, null);
                setDiff(false);
              }}
            >
              {cur.stale ? t("system.code.takeNew") : t("system.code.reset")}
            </button>
          )}
        </div>
      )}

      {diff && cur.stale ? (
        <pre className="sys-code sys-diff">
          {lineDiff(cur.code, cur.generated).map((l, i) => (
            <div key={i} className={l.kind === "+" ? "add" : l.kind === "-" ? "del" : ""}>
              {l.kind} {l.text}
            </div>
          ))}
        </pre>
      ) : (
        <CodeEditor
          docKey={`${cur.node}:${gen}`}
          value={cur.code}
          fileName={baseName(cur.file)}
          wrap={wrap}
          readOnly={!editable}
          viewRef={view}
          onChange={(text) => {
            pending.current = { node: cur.node, text };
            window.clearTimeout(timer.current);
            timer.current = window.setTimeout(flush, 700);
          }}
          onSave={flush}
        />
      )}
      <p className="muted small">
        {t("system.code.where", { file: cur.file })} {note}
      </p>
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

// What "Deploy all" sent where, newest first: see the code, compare it, put it back.
function Deploys({
  file,
  sys,
  tick,
  onRedeploy,
}: {
  file: string;
  sys: System;
  tick: number;
  onRedeploy: (d: Deploy) => void;
}) {
  const { t, language } = useT();
  const [list, setList] = useState<Deploy[]>([]);
  const [open, setOpen] = useState<{ stamp: number; node: string } | null>(null);
  const [now, setNow] = useState<Record<string, string>>({});
  useEffect(() => {
    let live = true;
    void systemApi.deploys(file).then((v) => live && setList(v));
    return () => {
      live = false;
    };
  }, [file, tick]);
  const show = async (stamp: number, node: string) => {
    if (open?.stamp === stamp && open.node === node) return setOpen(null);
    const programs = await systemApi.code(sys).catch(() => []);
    setNow(Object.fromEntries(programs.map((p) => [p.node, p.code])));
    setOpen({ stamp, node });
  };
  return (
    <div className="sys-deploys">
      <h4>{t("system.deploy.history")}</h4>
      {!list.length && <p className="muted small">{t("system.deploy.noHistory")}</p>}
      <ul>
        {list.map((d) => (
          <li key={d.stamp}>
            <div className="row">
              <b>{new Date(d.stamp).toLocaleString(language)}</b>
              <button onClick={() => onRedeploy(d)}>{t("system.deploy.rollback")}</button>
            </div>
            {d.items.map((it) => {
              const here = open?.stamp === d.stamp && open.node === it.node;
              const cur = now[it.node];
              return (
                <div key={it.node} className="sys-deploy-item">
                  <span className={it.ok ? "ok-text" : "error-text"}>{it.ok ? "✓" : "✕"}</span>{" "}
                  {it.label} →{" "}
                  {it.target.kind === "espPort"
                    ? it.target.port
                    : it.target.kind === "espNet"
                      ? it.target.host
                      : t("system.deploy.board")}{" "}
                  <code>{it.file}</code>
                  {it.error && <span className="error-text"> — {it.error}</span>}{" "}
                  <button className="link" onClick={() => void show(d.stamp, it.node)}>
                    {here ? t("common.close") : t("system.deploy.diff")}
                  </button>
                  {here && (
                    <pre className="sys-diff">
                      {cur === undefined
                        ? it.code
                        : cur === it.code
                          ? t("system.deploy.same")
                          : lineDiff(it.code, cur).map((l, i) => (
                              <div
                                key={i}
                                className={l.kind === "+" ? "add" : l.kind === "-" ? "del" : ""}
                              >
                                {l.kind} {l.text}
                              </div>
                            ))}
                    </pre>
                  )}
                </div>
              );
            })}
          </li>
        ))}
      </ul>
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
