import { useCallback, useEffect, useRef, useState } from "react";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { boardApi } from "../board/api";
import { espApi } from "../esp/api";
import { useT } from "../i18n";

/** Where a node's output comes from after a deploy. */
export type Source =
  { kind: "board"; session: number; unit: string } | { kind: "serial"; port: string };

export interface JournalLine {
  at: number;
  node: string;
  label: string;
  text: string;
  /** An error, a traceback, a panic: the node is marked on the canvas. */
  bad: boolean;
}

const KEEP = 3000;

/** Lines that mean the program is in trouble, in Python, MicroPython and ESP-IDF output. */
export function isBad(text: string): boolean {
  return /Traceback \(most recent call last\)|^\s*\w*(Error|Exception)\b.*:|Guru Meditation|Backtrace:|abort\(\) was called|rst:0x[0-9a-f]+ \((?:TG|RTC)WDT|Brownout detector|panic/i.test(
    text,
  );
}

/** Text arrives in pieces: keep the unfinished tail until its newline comes. */
export function splitLines(tail: string, chunk: string): [string[], string] {
  const all = (tail + chunk).replace(/\r\n?/g, "\n").split("\n");
  const rest = all.pop() ?? "";
  return [all.filter((l) => l.trim() !== ""), rest];
}

interface Running {
  stop: () => void;
}

/** Output of every deployed node in one place. */
export function useJournal() {
  const [lines, setLines] = useState<JournalLine[]>([]);
  const [paused, setPaused] = useState(false);
  const running = useRef(new Map<string, Running>());
  const held = useRef<JournalLine[]>([]);
  const pausedRef = useRef(false);
  /** Nodes being followed, as state so the toolbar updates when they change. */
  const [following, setFollowing] = useState<string[]>([]);
  const sync = useCallback(() => setFollowing([...running.current.keys()]), []);

  const push = useCallback((l: JournalLine[]) => {
    if (!l.length) return;
    if (pausedRef.current) {
      held.current.push(...l);
      return;
    }
    setLines((old) => [...old, ...l].slice(-KEEP));
  }, []);

  const stop = useCallback(
    (node: string) => {
      running.current.get(node)?.stop();
      running.current.delete(node);
      sync();
    },
    [sync],
  );

  const start = useCallback(
    async (node: string, label: string, src: Source) => {
      stop(node);
      let tail = "";
      const feed = (chunk: string) => {
        const [done, rest] = splitLines(tail, chunk);
        tail = rest;
        push(done.map((text) => ({ at: Date.now(), node, label, text, bad: isBad(text) })));
      };
      const note = (text: string, bad = false) =>
        push([{ at: Date.now(), node, label, text, bad }]);
      if (src.kind === "board") {
        let task: number | null = null;
        let ended = false;
        running.current.set(node, {
          stop: () => {
            ended = true;
            if (task !== null) void boardApi.stop(src.session, task).catch(() => {});
          },
        });
        try {
          task = await boardApi.stream(src.session, "app.log_follow", { unit: src.unit }, (m) => {
            if (m.type === "text") feed(m.data);
            else if (m.type === "end" && !ended && m.error) note(m.error, true);
          });
          if (ended) void boardApi.stop(src.session, task).catch(() => {});
          sync();
        } catch (e) {
          note(errorOf(e).message, true);
        }
      } else {
        running.current.set(node, { stop: () => espApi.close(src.port) });
        sync();
        // A panic's backtrace: say in words what crashed, once it is all in.
        let recent = "";
        const explain = (chunk: string) => {
          recent = (recent + chunk).slice(-4000);
          if (!/Backtrace:[^\n]*\n/.test(recent)) return;
          const log = recent;
          recent = "";
          void espApi
            .crashes(log)
            .then((cs) => cs.forEach((c) => note(`⚠ ${c.reason}`, true)))
            .catch(() => {});
        };
        try {
          await espApi.open(src.port, 115200, (e) => {
            if (e.kind === "data") {
              feed(e.data);
              explain(e.data);
            } else if (e.error) note(e.error, true);
          });
        } catch (e) {
          note(errorOf(e).message, true);
        }
      }
    },
    [push, stop, sync],
  );

  const stopAll = useCallback(() => {
    for (const r of running.current.values()) r.stop();
    running.current.clear();
    sync();
  }, [sync]);

  useEffect(() => stopAll, [stopAll]);

  const clear = useCallback(() => {
    held.current = [];
    setLines([]);
  }, []);

  const setPause = (p: boolean) => {
    pausedRef.current = p;
    setPaused(p);
    if (!p && held.current.length) {
      const h = held.current;
      held.current = [];
      setLines((old) => [...old, ...h].slice(-KEEP));
    }
  };

  return {
    lines,
    paused,
    setPause,
    start,
    stop,
    stopAll,
    clear,
    nodes: () => following,
  };
}

export type JournalApi = ReturnType<typeof useJournal>;

/** Node colours: stable per node, readable on both themes. */
const COLORS = ["#2f81f7", "#d29922", "#3fb950", "#db61a2", "#a371f7", "#39c5cf", "#f0883e"];
export const nodeColor = (nodes: string[], node: string) =>
  COLORS[Math.max(0, nodes.indexOf(node)) % COLORS.length];

export function JournalView({
  journal,
  onShowNode,
}: {
  journal: JournalApi;
  onShowNode: (node: string) => void;
}) {
  const { t } = useT();
  const [only, setOnly] = useState<string>("");
  const [errorsOnly, setErrorsOnly] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const nodes = [...new Set(journal.lines.map((l) => l.node))];
  const labels = new Map(journal.lines.map((l) => [l.node, l.label]));
  const shown = journal.lines.filter((l) => (!only || l.node === only) && (!errorsOnly || l.bad));
  useEffect(() => {
    const el = box.current;
    if (el && !journal.paused) el.scrollTop = el.scrollHeight;
  }, [shown.length, journal.paused]);

  const saveLog = async () => {
    const path = await saveDialog({ defaultPath: "boardit-journal.txt" });
    if (!path) return;
    const text = journal.lines
      .map((l) => `${new Date(l.at).toISOString()} [${l.label}] ${l.text}`)
      .join("\n");
    await api.saveText(path, text);
  };

  return (
    <div className="sys-journal">
      <div className="row wrap">
        <select
          value={only}
          onChange={(e) => setOnly(e.target.value)}
          aria-label={t("system.journal.node")}
        >
          <option value="">{t("system.journal.all")}</option>
          {nodes.map((n) => (
            <option key={n} value={n}>
              {labels.get(n)}
            </option>
          ))}
        </select>
        <label className="check">
          <input
            type="checkbox"
            checked={errorsOnly}
            onChange={(e) => setErrorsOnly(e.target.checked)}
          />
          {t("system.journal.errorsOnly")}
        </label>
        <button onClick={() => journal.setPause(!journal.paused)}>
          {journal.paused ? t("system.journal.resume") : t("system.journal.pause")}
        </button>
        <button onClick={journal.clear} disabled={!journal.lines.length}>
          {t("system.journal.clear")}
        </button>
        <button onClick={() => void saveLog()} disabled={!journal.lines.length}>
          {t("system.journal.save")}
        </button>
        <button onClick={journal.stopAll} disabled={!journal.nodes().length}>
          {t("system.journal.stop")}
        </button>
      </div>
      {!journal.lines.length && <p className="muted">{t("system.journal.empty")}</p>}
      <div className="sys-journal-lines" ref={box}>
        {shown.map((l, i) => (
          <div key={i} className={l.bad ? "bad" : undefined}>
            <time>{new Date(l.at).toLocaleTimeString()}</time>
            <button
              className="link"
              style={{ color: nodeColor(nodes, l.node) }}
              onClick={() => onShowNode(l.node)}
            >
              {l.label}
            </button>
            <span>{l.text}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
