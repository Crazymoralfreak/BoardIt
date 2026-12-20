import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open as openDialog, save } from "@tauri-apps/plugin-dialog";
import { ask } from "../components/dialogs";
import { api, errorOf } from "../api";
import { gpioApi } from "../gpio/api";
import { espApi, type EspPort } from "../esp/api";
import { locate, portOf, reloadSavedEsp, useSavedEsp } from "../esp/saved";
import { useT } from "../i18n";
import type { Session } from "../session";
import {
  CATEGORIES,
  LINK_KINDS,
  systemApi,
  type BomLine,
  type Binding,
  type End,
  type Deploy,
  type Deployed,
  type Program,
  type RunMode,
  type Finding,
  type Frame,
  type LinkKind,
  type PartDef,
  type SimEvent,
  type System,
  type SystemEntry,
  type TemplateInfo,
} from "./api";
import { Canvas, selectedNodes, type CanvasHandle, type Live, type Selection } from "./Canvas";
import {
  assemblySteps,
  copyNodes,
  freeSpot,
  mountOf,
  parseClip,
  pasteClip,
  removeNodes,
  replug,
  snapToHoles,
  type Clip,
} from "./edit";
import { Inspector, describeRule, type I2cHit } from "./Inspector";
import { BomTable, Panels, type PanelSize, type PanelTab } from "./Panels";
import { arrange } from "./arrange";
import { bounds, nextId, removeNode, turnNode, type ViewMode } from "./geometry";
import { standaloneSvg, svgToPng } from "./exportSvg";
import { OverflowRow } from "../ui/OverflowRow";
import { addSample, type Sample } from "./Graphs";
import { DeployDialog, ProgramBox, type DeployItem } from "./Deploy";
import { checklistLeft } from "./checklist";
import { Tour, TOUR_SEEN } from "./Tour";
import { GuideButton, GuidePanel } from "./GuidePanel";
import type { GuideId } from "./guides";
import { useJournal } from "./Journal";

const UNDO_MAX = 100;
const NO_LIVE = new Map<string, Live>();
const SIM_TICK = 100;
/** Emulation speeds: a day of a greenhouse passes in under two minutes at 1000×. */
const SPEEDS = [1, 2, 5, 10, 100, 1000];

/** Emulated time as 12.3 s, 4:05 or 2:03:04. */
export function simClock(ms: number): string {
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(1)} s`;
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(Math.floor(s % 60)).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

/** The System canvas: a whole product from boards, ESPs, parts and links. */
export function SystemPage({
  visible,
  sessions,
  onOpenBoard,
  onConnectBoard,
}: {
  visible: boolean;
  sessions: Session[];
  onOpenBoard: (profileId: string) => void;
  /** Connects a saved board and stays on this page. */
  onConnectBoard?: (profileId: string) => Promise<boolean>;
}) {
  const { t, td, language } = useT();
  const ru = language === "ru";

  const [entries, setEntries] = useState<SystemEntry[]>([]);
  const [templates, setTemplates] = useState<TemplateInfo[]>([]);
  const [parts, setParts] = useState<PartDef[]>([]);
  const [partsDir, setPartsDir] = useState("");
  const [file, setFile] = useState("");
  const [sys, setSys] = useState<System | null>(null);
  const [undo, setUndo] = useState<System[]>([]);
  const [redo, setRedo] = useState<System[]>([]);
  const [mode, setMode] = useState<ViewMode>("layout");
  const [powerLabels, setPowerLabels] = useState(
    () => localStorage.getItem("boardit.system.powerLabels") === "1",
  );
  const [allLabels, setAllLabels] = useState(
    () => localStorage.getItem("boardit.system.allLabels") === "1",
  );
  const [tool, setTool] = useState<"select" | "link">("select");
  const [linkKind, setLinkKind] = useState<LinkKind>("wifi");
  const [selection, setSelection] = useState<Selection>(null);
  const [buildStep, setBuildStep] = useState(0);
  const [findings, setFindings] = useState<Finding[]>([]);
  const [tab, setTab] = useState<PanelTab>("checks");
  const [panelSize, setPanelSize] = useState<PanelSize>(() => {
    const v = localStorage.getItem("boardit.system.panelSize");
    return v === "min" || v === "max" ? v : "normal";
  });
  const [panelH, setPanelH] = useState(
    () => Number(localStorage.getItem("boardit.system.panelHeight")) || 240,
  );
  useEffect(() => localStorage.setItem("boardit.system.panelSize", panelSize), [panelSize]);
  useEffect(() => localStorage.setItem("boardit.system.panelHeight", String(panelH)), [panelH]);
  const [search, setSearch] = useState("");
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [creating, setCreating] = useState(false);
  const [profiles, setProfiles] = useState<{ id: string; name: string }[]>([]);
  // How VS Code's Remote-SSH reaches each saved board: its SSH alias, or user@host.
  const [sshHosts, setSshHosts] = useState<Map<string, { host: string; home: string }>>(new Map());
  const [espPortList, setEspPortList] = useState<EspPort[]>([]);
  const [savedEsp] = useSavedEsp();
  const espPorts = useMemo(() => espPortList.map((p) => p.name), [espPortList]);
  const located = useMemo(() => locate(savedEsp, espPortList), [savedEsp, espPortList]);
  /** A node bound to a saved ESP uses the port that board is on now. */
  const resolveBinding = (b: Binding | undefined): Binding | undefined =>
    b?.kind === "espPort" && b.board ? { ...b, port: portOf(b, located, espPorts).port } : b;
  const [live, setLive] = useState<Map<string, Live>>(new Map());
  const [scan, setScan] = useState<{ node: string; hits: I2cHit[] } | null>(null);
  const [scanning, setScanning] = useState(false);
  const [printing, setPrinting] = useState<{ svg: string; bom: BomLine[] } | null>(null);

  // Emulation
  const [simId, setSimId] = useState<number | null>(null);
  const [frame, setFrame] = useState<Frame | null>(null);
  const [history, setHistory] = useState<Sample[]>([]);
  const [events, setEvents] = useState<SimEvent[]>([]);
  const [paused, setPaused] = useState(false);
  const [speed, setSpeed] = useState(1);
  const seen = useRef(0);

  const canvas = useRef<CanvasHandle>(null);
  const savedAt = useRef(0);
  const pendingSave = useRef<number | null>(null);
  const sysRef = useRef<System | null>(null);
  useEffect(() => {
    sysRef.current = sys;
  }, [sys]);

  const defs = useMemo(() => new Map(parts.map((p) => [p.id, p])), [parts]);
  // In the assembly tab, the canvas lights the wires of the current step.
  const buildFocus = useMemo(() => {
    if (tab !== "build" || panelSize === "min" || !sys) return undefined;
    const steps = assemblySteps(sys, defs);
    const st = steps[Math.min(buildStep, steps.length - 1)];
    return st ? new Set(st.wires) : undefined;
  }, [tab, panelSize, sys, defs, buildStep]);
  // For loading before the next render sees the library.
  const lib = useRef(new Map<string, PartDef>());
  useEffect(() => {
    lib.current = defs;
  }, [defs]);
  const editable = simId === null;
  const partName = useCallback((d?: PartDef) => (d ? (ru ? d.nameRu : d.name) : "?"), [ru]);

  const refreshList = useCallback(async () => {
    const r = await systemApi.list();
    setEntries(r.systems);
    setTemplates(r.templates);
    return r.systems;
  }, []);

  const loadFile = useCallback(async (f: string) => {
    try {
      const r = await systemApi.load(f);
      setFile(f);
      // Saved before parts were drawn at their real size: the old places overlap.
      setSys(
        r.system.format < 2 && lib.current.size
          ? { ...arrange(r.system, lib.current), format: 2 }
          : r.system,
      );
      savedAt.current = r.modifiedMs;
      setUndo([]);
      setRedo([]);
      setSelection(null);
      setScan(null);
      localStorage.setItem("boardit.system.last", f);
      window.setTimeout(() => canvas.current?.fit(), 50);
    } catch (e) {
      setError(errorOf(e).message);
    }
  }, []);

  // First open: the library, the list, the last system.
  const started = useRef(false);
  useEffect(() => {
    if (!visible || started.current) return;
    started.current = true;
    void (async () => {
      const got = await systemApi.parts();
      lib.current = new Map(got.parts.map((p) => [p.id, p]));
      setParts(got.parts);
      setPartsDir(got.dir);
      if (got.broken.length) setError(got.broken.join("\n"));
      const list = await refreshList();
      const last = localStorage.getItem("boardit.system.last");
      const pick = list.find((e) => e.file === last) ?? list[0];
      if (pick) await loadFile(pick.file);
      else setCreating(true);
    })();
  }, [visible, refreshList, loadFile]);

  useEffect(() => {
    if (!visible) return;
    void api.profiles().then((ps) => {
      setProfiles(ps.map((p) => ({ id: p.id, name: p.name })));
      setSshHosts(
        new Map(
          ps
            .map((p) => {
              const host = p.ssh_alias ?? (p.port === 22 ? `${p.user}@${p.host}` : null);
              const home = p.user === "root" ? "/root" : `/home/${p.user}`;
              return [p.id, host ? { host, home } : null] as const;
            })
            .filter((e): e is [string, { host: string; home: string }] => e[1] !== null),
        ),
      );
    });
    reloadSavedEsp();
    const ports = () =>
      void espApi
        .ports()
        .then(setEspPortList)
        .catch(() => {});
    ports();
    const timer = window.setInterval(ports, 5000);
    return () => window.clearInterval(timer);
  }, [visible]);

  // Every change: undo step, checks, autosave.
  const change = useCallback((next: System, opts: { undoable?: boolean } = {}) => {
    const cur = sysRef.current;
    if (!cur) return;
    if (opts.undoable !== false) {
      setUndo((u) => [...u.slice(-UNDO_MAX + 1), cur]);
      setRedo([]);
    }
    setSys(next);
  }, []);

  useEffect(() => {
    if (!sys || !file) return;
    const timer = window.setTimeout(() => {
      void systemApi.check(sys).then(setFindings);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [sys, file]);

  useEffect(() => {
    if (!sys || !file) return;
    if (pendingSave.current) window.clearTimeout(pendingSave.current);
    pendingSave.current = window.setTimeout(() => {
      pendingSave.current = null;
      void systemApi
        .save(file, sys)
        .then((m) => {
          savedAt.current = m;
        })
        .catch((e) => setError(errorOf(e).message));
    }, 700);
  }, [sys, file]);

  // An agent changed the file (MCP): load its version.
  useEffect(() => {
    if (!visible || !file) return;
    const timer = window.setInterval(async () => {
      if (pendingSave.current) return;
      const m = await systemApi.modified(file).catch(() => 0);
      if (m && savedAt.current && m > savedAt.current + 5) {
        const r = await systemApi.load(file);
        savedAt.current = r.modifiedMs;
        setUndo((u) => (sysRef.current ? [...u, sysRef.current] : u));
        setSys(r.system);
        setNotice(t("system.reloaded"));
      }
    }, 2000);
    return () => window.clearInterval(timer);
  }, [visible, file, t]);

  const doUndo = useCallback(() => {
    setUndo((u) => {
      if (!u.length || !sysRef.current) return u;
      setRedo((r) => [...r, sysRef.current!]);
      setSys(u[u.length - 1]);
      return u.slice(0, -1);
    });
  }, []);
  const doRedo = useCallback(() => {
    setRedo((r) => {
      if (!r.length || !sysRef.current) return r;
      setUndo((u) => [...u, sysRef.current!]);
      setSys(r[r.length - 1]);
      return r.slice(0, -1);
    });
  }, []);

  const moveMany = (moves: { id: string; x: number; y: number }[]) => {
    const at = new Map(moves.map((m) => [m.id, m]));
    setSys((s) =>
      s
        ? {
            ...s,
            nodes: s.nodes.map((n) => {
              const m = at.get(n.id);
              return m ? { ...n, x: m.x, y: m.y } : n;
            }),
          }
        : s,
    );
  };
  /** After a drop: a part over a breadboard snaps into its holes, and its legs plug in. */
  const settle = useCallback((s: System, ids: string[]): System => {
    let next = s;
    for (const id of ids) {
      const n = next.nodes.find((x) => x.id === id);
      if (!n || lib.current.get(n.part)?.sim === "breadboard") continue;
      // Parts that move along with their breadboard stay plugged as they are.
      const board = mountOf(next, id);
      if (board && ids.includes(board)) continue;
      const shift = snapToHoles(next, lib.current, n);
      if (shift)
        next = {
          ...next,
          nodes: next.nodes.map((x) =>
            x.id === id ? { ...x, x: x.x + shift.dx, y: x.y + shift.dy } : x,
          ),
        };
      next = replug(next, lib.current, id);
    }
    return next;
  }, []);
  const moveEnd = (ids: string[]) =>
    setSys((s) => {
      if (!s) return s;
      const next = settle(s, ids);
      return next;
    });

  // ---------- Several parts: copy, paste, duplicate ----------
  const pasteFrom = useCallback(
    (clip: Clip, dx: number, dy: number) => {
      const s = sysRef.current;
      if (!s || !editable) return;
      const r = pasteClip(s, clip, dx, dy, lib.current);
      if (!r.ids.length) return;
      change(r.sys);
      setSelection(
        r.ids.length > 1 ? { type: "nodes", ids: r.ids } : { type: "node", id: r.ids[0] },
      );
      setNotice(t("system.pasted", { n: r.ids.length }));
    },
    [change, editable, t],
  );

  // Keys: undo/redo, delete the selection, Escape.
  useEffect(() => {
    if (!visible) return;
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement)?.closest(
        "input, textarea, select, [contenteditable]",
      );
      if (typing) return;
      if ((e.ctrlKey || e.metaKey) && e.code === "KeyZ") {
        e.preventDefault();
        if (e.shiftKey) doRedo();
        else doUndo();
      } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyY") {
        e.preventDefault();
        doRedo();
      } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyC" && selectedNodes(selection).length) {
        if (window.getSelection()?.toString()) return;
        e.preventDefault();
        void navigator.clipboard.writeText(
          JSON.stringify(copyNodes(sysRef.current!, selectedNodes(selection))),
        );
      } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyV" && editable) {
        void navigator.clipboard.readText().then((text) => {
          const clip = parseClip(text);
          if (clip) pasteFrom(clip, 40, 40);
        });
      } else if (
        (e.ctrlKey || e.metaKey) &&
        e.code === "KeyD" &&
        editable &&
        selectedNodes(selection).length
      ) {
        e.preventDefault();
        pasteFrom(copyNodes(sysRef.current!, selectedNodes(selection)), 40, 40);
      } else if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selection &&
        editable &&
        sysRef.current
      ) {
        const s = sysRef.current;
        if (selection.type === "nodes") change(removeNodes(s, selection.ids));
        if (selection.type === "node") change(removeNode(s, selection.id));
        if (selection.type === "wire")
          change({ ...s, wires: s.wires.filter((w) => w.id !== selection.id) });
        if (selection.type === "link")
          change({ ...s, links: s.links.filter((l) => l.id !== selection.id) });
        setSelection(null);
      } else if (
        e.code === "KeyR" &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        selectedNodes(selection).length &&
        editable &&
        sysRef.current
      ) {
        let next = sysRef.current;
        for (const id of selectedNodes(selection)) next = turnNode(next, id, lib.current);
        change(settle(next, selectedNodes(selection)));
      } else if (e.key === "Escape" && panelSize === "max") {
        setPanelSize("normal");
      } else if (e.key === "Escape") {
        setTool("select");
        setSelection(null);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [visible, selection, editable, change, doUndo, doRedo, panelSize, pasteFrom, settle]);

  // ---------- Editing ----------

  const arrangeAll = async () => {
    if (!sys) return;
    let next = sys;
    // Parts move: the bend points the user set would pull the wires across the canvas.
    if (
      sys.wires.some((w) => w.points?.length) &&
      (await ask(t("system.bend.arrangeAsk"), { title: t("system.arrange"), kind: "info" }))
    )
      next = { ...next, wires: next.wires.map((w) => ({ ...w, points: undefined })) };
    change(arrange(next, defs));
    window.setTimeout(() => canvas.current?.fit(), 30);
  };

  const addPart = (part: string, x?: number, y?: number) => {
    if (!sys || !editable) return;
    const def = defs.get(part);
    const id = nextId(sys.nodes, "n");
    const props: Record<string, unknown> = {};
    const seen = canvas.current?.visible() ?? undefined;
    const spot = x === undefined || y === undefined ? freeSpot(sys, defs, part, seen) : { x, y };
    const added: System = {
      ...sys,
      nodes: [
        ...sys.nodes,
        {
          id,
          part,
          label: partName(def),
          x: spot.x,
          y: spot.y,
          ...(Object.keys(props).length ? { props } : {}),
        },
      ],
    };
    change(settle(added, [id]));
    setSelection({ type: "node", id });
    // No room on screen: bring the new part into view.
    if (
      seen &&
      (spot.x < seen.x || spot.y < seen.y || spot.x > seen.x + seen.w || spot.y > seen.y + seen.h)
    )
      requestAnimationFrame(() => canvas.current?.focus(id));
  };

  const addWire = (a: End, b: End) => {
    if (!sys) return;
    if (
      sys.wires.some(
        (w) =>
          (w.a.node === a.node && w.a.pin === a.pin && w.b.node === b.node && w.b.pin === b.pin) ||
          (w.a.node === b.node && w.a.pin === b.pin && w.b.node === a.node && w.b.pin === a.pin),
      )
    )
      return;
    const id = nextId(sys.wires, "w");
    change({ ...sys, wires: [...sys.wires, { id, a, b }] });
    setSelection({ type: "wire", id });
  };

  const addLink = (a: string, b: string) => {
    if (!sys) return;
    const id = nextId(sys.links, "l");
    change({ ...sys, links: [...sys.links, { id, kind: linkKind, a, b }] });
    setSelection({ type: "link", id });
    setTool("select");
  };

  const moveStart = () => sysRef.current && change(sysRef.current);
  const move = (id: string, x: number, y: number) =>
    setSys((s) =>
      s ? { ...s, nodes: s.nodes.map((n) => (n.id === id ? { ...n, x, y } : n)) } : s,
    );
  // ---------- Files ----------

  const create = async (name: string, template: string | null) => {
    try {
      const f = await systemApi.create(name, template);
      await refreshList();
      await loadFile(f);
      setCreating(false);
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const importSystem = async () => {
    const path = await openDialog({
      filters: [{ name: "BoardIt System / Wokwi diagram.json", extensions: ["json"] }],
    });
    if (typeof path !== "string") return;
    try {
      const r = await systemApi.importFile(path);
      await refreshList();
      await loadFile(r.file);
      if (r.wokwi) {
        const w = r.wokwi;
        const parts = [t("system.wokwi.opened")];
        if (w.program) parts.push(t("system.wokwi.withCode", { file: w.program }));
        if (w.unknown.length) parts.push(t("system.wokwi.unknown", { list: w.unknown.join(", ") }));
        if (w.skippedWires) parts.push(t("system.wokwi.lostWires", { n: w.skippedWires }));
        parts.push(t("system.wokwi.arrangeHint"));
        setNotice(parts.join(" "));
      }
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const exportSystem = async () => {
    if (!sys) return;
    const path = await save({
      defaultPath: file,
      filters: [{ name: "BoardIt System", extensions: ["json"] }],
    });
    if (path) {
      await api.saveText(path, JSON.stringify(sys, null, 2));
      setNotice(t("system.saved", { path }));
    }
  };

  // A Wokwi project of the selected controller (or the only one), to run the real firmware there.
  const WOKWI_BOARDS = ["esp32-devkitc", "arduino-uno"];
  const wokwiNode = () => {
    if (!sys) return null;
    const picked = selectedNodes(selection)
      .map((id) => sys.nodes.find((n) => n.id === id))
      .find((n) => n && WOKWI_BOARDS.includes(n.part));
    return picked ?? sys.nodes.find((n) => WOKWI_BOARDS.includes(n.part)) ?? null;
  };
  const exportWokwi = async () => {
    const node = wokwiNode();
    if (!sys || !node) {
      setError(t("system.wokwi.noBoard"));
      return;
    }
    const dir = await openDialog({ directory: true, title: t("system.wokwi.pickFolder") });
    if (typeof dir !== "string") return;
    try {
      const r = await systemApi.wokwiExport(sys, node.id, dir);
      const parts = [t("system.wokwi.saved", { node: node.label, files: r.files.join(", "), dir })];
      if (r.skipped.length) parts.push(t("system.wokwi.skipped", { list: r.skipped.join(", ") }));
      if (r.skippedWires) parts.push(t("system.wokwi.lostWires", { n: r.skippedWires }));
      setNotice(parts.join(" "));
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const deleteSystem = async () => {
    if (!sys || !(await ask(t("system.deleteConfirm", { name: sys.name }), { kind: "warning" })))
      return;
    await systemApi.remove(file);
    setSys(null);
    setFile("");
    const list = await refreshList();
    if (list[0]) await loadFile(list[0].file);
    else setCreating(true);
  };

  // ---------- Emulation ----------

  const applyFrame = useCallback((f: Frame) => {
    setFrame(f);
    const cur = sysRef.current;
    if (cur) setHistory((h) => addSample(h, f.snapshot, cur, lib.current));
    if (f.events.length) {
      setEvents((ev) => (f.total < seen.current ? f.events : [...ev, ...f.events]).slice(-1000));
    }
    seen.current = f.total;
  }, []);

  const startSim = async () => {
    if (!sys) return;
    try {
      const [id, f] = await systemApi.simStart(sys);
      seen.current = 0;
      setEvents([]);
      setHistory([]);
      applyFrame(f);
      setSimId(id);
      setPaused(false);
      setTab("sim");
      setTool("select");
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const stopSim = useCallback(() => {
    setSimId((id) => {
      if (id !== null) void systemApi.simStop(id);
      return null;
    });
    setFrame(null);
  }, []);

  useEffect(() => {
    if (simId === null || paused || !visible) return;
    const timer = window.setInterval(() => {
      void systemApi
        .simStep(simId, SIM_TICK * speed, seen.current)
        .then(applyFrame)
        .catch(() => stopSim());
    }, SIM_TICK);
    return () => window.clearInterval(timer);
  }, [simId, paused, speed, visible, applyFrame, stopSim]);

  useEffect(() => () => stopSim(), [stopSim]);

  const simInput = (node: string, input: string, value: number) => {
    if (simId === null) return;
    // An input that arrives after Stop (a button let go) has nothing to act on.
    void systemApi
      .simInput(simId, node, input, value, seen.current)
      .then(applyFrame)
      .catch(() => {});
  };

  const saveVcd = async () => {
    if (simId === null) return;
    const text = await systemApi.simVcd(simId);
    const path = await save({
      defaultPath: `${sys?.name ?? "system"}.vcd`,
      filters: [{ name: "VCD", extensions: ["vcd"] }],
    });
    if (path) {
      await api.saveText(path, text);
      setNotice(t("system.saved", { path }));
    }
  };

  // ---------- Live boards ----------

  const sessionFor = useCallback(
    (profileId: string) =>
      sessions.find((s) => s.info.profileId === profileId && s.state === "open"),
    [sessions],
  );

  useEffect(() => {
    if (!visible || !sys || simId !== null) return;
    const bound = sys.nodes.filter((n) => n.binding);
    if (!bound.length) return;
    let stop = false;
    const poll = async () => {
      const next = new Map<string, Live>();
      for (const n of bound) {
        if (n.binding?.kind === "espPort") {
          const at = portOf(n.binding, located, espPorts);
          next.set(n.id, { online: at.online, title: at.port });
          continue;
        }
        // A board on Wi-Fi is only reached when deploying: no live state for it.
        if (n.binding?.kind === "espNet") continue;
        const s = n.binding ? sessionFor(n.binding.id) : undefined;
        if (!s) {
          next.set(n.id, { online: false });
          continue;
        }
        const info: Live = { online: true, title: s.info.title };
        try {
          const r = await gpioApi.call<{
            state?: { pins: { pin: number; level: number | null }[] };
          }>(s.info.id, {
            op: "state",
          });
          const levels: Record<string, number> = {};
          for (const p of r.state?.pins ?? [])
            if (p.level !== null) levels[`GPIO${p.pin}`] = p.level;
          info.levels = levels;
        } catch {
          // No GPIO on this board: the node still shows it online.
        }
        if (!s.isVirtual) {
          const tl = await api.telemetry(s.info.id).catch(() => null);
          info.temp = tl?.temp_c ?? null;
        }
        const prev = scan?.node === n.id ? scan.hits : null;
        if (prev) {
          // I2C parts wired to this board that the scan did not find.
          for (const other of sys.nodes) {
            const d = defs.get(other.part);
            if (!d?.i2c?.length) continue;
            const onBoard = sys.wires.some(
              (w) =>
                (w.a.node === other.id && w.b.node === n.id) ||
                (w.b.node === other.id && w.a.node === n.id),
            );
            const addr = Number(other.props?.address ?? d.i2c[0]);
            if (onBoard && !prev.some((h) => h.addr === addr))
              next.set(other.id, { online: false, missing: true });
          }
        }
        next.set(n.id, info);
      }
      if (!stop) setLive(next);
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 2000);
    return () => {
      stop = true;
      window.clearInterval(timer);
    };
  }, [visible, sys, simId, sessionFor, espPorts, located, scan, defs]);

  const scanI2c = async (node: string) => {
    const n = sys?.nodes.find((x) => x.id === node);
    const s = n?.binding?.kind === "profile" ? sessionFor(n.binding.id) : undefined;
    if (!s || !sys) return;
    setScanning(true);
    try {
      const r = await gpioApi.call<{ found?: number[] }>(s.info.id, { op: "i2c_scan", bus: 1 });
      if (!r.ok) throw new Error(r.error ?? "i2c");
      const found = r.found ?? [];
      const names = await systemApi.i2cParts(found);
      const hits: I2cHit[] = found.map((addr) => ({
        addr,
        parts: names[String(addr)] ?? [],
        present: sys.nodes.some((o) => {
          const d = defs.get(o.part);
          return !!d?.i2c?.length && Number(o.props?.address ?? d.i2c[0]) === addr;
        }),
      }));
      setScan({ node, hits });
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setScanning(false);
    }
  };

  /** For the assembly mode: what a live board finds on its I2C bus, or null when it cannot. */
  const liveI2c = async (node: string): Promise<number[] | null> => {
    const n = sysRef.current?.nodes.find((x) => x.id === node);
    const s = n?.binding?.kind === "profile" ? sessionFor(n.binding.id) : undefined;
    if (!s) return null;
    const r = await gpioApi.call<{ found?: number[] }>(s.info.id, { op: "i2c_scan", bus: 1 });
    return r.ok ? (r.found ?? []) : null;
  };
  const canLiveI2c = (node: string) => {
    const n = sys?.nodes.find((x) => x.id === node);
    return n?.binding?.kind === "profile" && !!sessionFor(n.binding.id);
  };

  /** A part the scan found: put it next to the board, wired to its I2C pins, power and ground. */
  const addFound = (board: string, part: string, addr: number) => {
    if (!sys) return;
    const b = sys.nodes.find((n) => n.id === board)!;
    const bdef = defs.get(b.part);
    const def = defs.get(part);
    if (!bdef || !def) return;
    const id = nextId(sys.nodes, "n");
    const findPin = (f: (p: PartDef["pins"][number]) => boolean) => bdef.pins.find(f)?.id;
    const wires: { a: End; b: End }[] = [];
    const join = (mine: string, theirs?: string) => {
      if (theirs && def.pins.some((p) => p.id === mine))
        wires.push({ a: { node: id, pin: mine }, b: { node: board, pin: theirs } });
    };
    join(
      "SDA",
      findPin((p) => !!p.funcs?.includes("SDA")),
    );
    join(
      "SCL",
      findPin((p) => !!p.funcs?.includes("SCL")),
    );
    join(
      "VCC",
      findPin((p) => p.kind === "power" && p.source && Math.abs(p.v - 3.3) < 0.1),
    );
    join(
      "GND",
      findPin((p) => p.kind === "ground"),
    );
    let ws = sys.wires;
    for (const w of wires) ws = [...ws, { id: nextId(ws, "w"), ...w }];
    change({
      ...sys,
      nodes: [
        ...sys.nodes,
        {
          id,
          part,
          label: partName(def),
          x: b.x - 260,
          y: b.y + 40 * sys.nodes.length,
          ...(def.i2c && def.i2c[0] !== addr ? { props: { address: addr } } : {}),
        },
      ],
      wires: ws,
    });
    setScan(
      (sc) =>
        sc && { ...sc, hits: sc.hits.map((h) => (h.addr === addr ? { ...h, present: true } : h)) },
    );
  };

  const openNode = (id: string) => {
    const n = sys?.nodes.find((x) => x.id === id);
    if (n?.binding?.kind === "profile") onOpenBoard(n.binding.id);
  };

  // ---------- Export, passport, deploy ----------

  const exportImage = async (kind: "svg" | "png") => {
    const el = canvas.current?.svg();
    if (!el || !sys) return;
    const box = bounds(sys, defs, mode);
    const bg =
      getComputedStyle(document.documentElement).getPropertyValue("--panel").trim() || "#fff";
    const text = standaloneSvg(el, box, bg);
    const path = await save({
      defaultPath: `${sys.name}.${kind}`,
      filters: [{ name: kind.toUpperCase(), extensions: [kind] }],
    });
    if (!path) return;
    try {
      if (kind === "svg") await api.saveText(path, text);
      else await api.localWrite(path, await svgToPng(text, box.w, box.h));
      setNotice(t("system.saved", { path }));
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  const passport = async () => {
    const el = canvas.current?.svg();
    if (!el || !sys) return;
    const box = bounds(sys, defs, "layout");
    const svg = standaloneSvg(el, box, "#ffffff");
    const bom = await systemApi.bom(sys, ru);
    setPrinting({ svg, bom: bom.lines });
  };
  useEffect(() => {
    if (!printing) return;
    const timer = window.setTimeout(() => {
      window.print();
      setPrinting(null);
    }, 100);
    return () => window.clearTimeout(timer);
  }, [printing]);

  const fixFinding = async (f: Finding) => {
    if (!sys) return;
    try {
      change(await systemApi.fix(sys, f));
      setNotice(t("system.why.fixed"));
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  // ---------- Deploy ----------
  const [deployTick, setDeployTick] = useState(0);
  const [deploying, setDeploying] = useState<{
    items: DeployItem[];
    title: string;
    intro: string;
  } | null>(null);
  const [guideOpen, setGuideOpen] = useState<GuideId | null>(null);
  const [touring, setTouring] = useState(false);
  // The tour comes once, the first time a system is open.
  useEffect(() => {
    if (!visible || !sys || localStorage.getItem(TOUR_SEEN)) return;
    localStorage.setItem(TOUR_SEEN, "1");
    const timer = window.setTimeout(() => setTouring(true), 400);
    return () => window.clearTimeout(timer);
  }, [visible, sys]);
  const journal = useJournal();
  // Another system opened, or this one deleted: its programs' output does not belong here.
  const { stopAll: stopJournal, clear: clearJournal } = journal;
  useEffect(() => {
    stopJournal();
    clearJournal();
  }, [file, stopJournal, clearJournal]);
  const safetySeen = () => localStorage.getItem("boardit.guides.safetySeen") === "1";

  const openDeploy = (items: DeployItem[], title: string, intro: string) => {
    // The safety guide comes once, before the first deploy.
    if (!safetySeen()) {
      localStorage.setItem("boardit.guides.safetySeen", "1");
      setGuideOpen("safety");
    }
    setDeploying({ items, title, intro });
  };

  const itemFor = (pr: Program): DeployItem | null => {
    const n = sys?.nodes.find((x) => x.id === pr.node);
    if (!n) return null;
    return {
      node: n.id,
      label: n.label,
      part: n.part,
      target: resolveBinding(n.binding),
      file:
        n.binding?.kind === "profile" ? pr.file : pr.lang === "micropython" ? "main.py" : pr.file,
      code: pr.code,
      lang: pr.lang,
      needs: pr.needs ?? [],
      fqbn: pr.fqbn,
    };
  };

  const deployAll = async () => {
    if (!sys) return;
    const programs = await systemApi.code(sys);
    const items = programs.map(itemFor).filter((x): x is DeployItem => !!x);
    if (!items.length) {
      setError(t("system.deploy.nothing"));
      return;
    }
    openDeploy(items, t("system.deploy.title"), t("system.deploy.confirm"));
  };

  /** One node, from its inspector ("deploy this node"). */
  const deployNode = async (node: string) => {
    if (!sys) return;
    const pr = (await systemApi.code(sys)).find((x) => x.node === node);
    const it = pr && itemFor(pr);
    if (it) openDeploy([it], t("system.deploy.title"), t("system.deploy.confirm"));
  };

  // Put the programs of an earlier deploy back where they went, started the same way.
  const redeploy = async (d: Deploy) => {
    if (!sys) return;
    const programs = await systemApi.code(sys);
    const items: DeployItem[] = d.items.map((it) => {
      const pr = programs.find((x) => x.node === it.node);
      const n = sys.nodes.find((x) => x.id === it.node);
      const lang = pr?.lang ?? defs.get(n?.part ?? "")?.controller?.lang ?? "python";
      return {
        node: it.node,
        label: it.label,
        part: n?.part ?? "",
        target: it.target,
        file: it.file.replace(/^\//, ""),
        code: it.code,
        lang,
        needs: pr?.needs ?? [],
        fqbn: pr?.fqbn,
        run: it.run === "copy" || it.run === "run" || it.run === "service" ? it.run : undefined,
      };
    });
    openDeploy(
      items,
      t("system.deploy.rollbackTitle"),
      t("system.deploy.rollbackConfirm", { when: new Date(d.stamp).toLocaleString(language) }),
    );
  };

  const deployDone = async (done: Deployed[], modes: Record<string, RunMode>) => {
    if (file && done.length) {
      await systemApi.recordDeploy(file, done).catch(() => {});
      setDeployTick((n) => n + 1);
    }
    if (sys && Object.keys(modes).length)
      change({ ...sys, deploy: { ...(sys.deploy ?? {}), ...modes } }, { undoable: false });
    if (done.some((d) => d.run !== "copy")) {
      setTab("journal");
      if (panelSize === "min") setPanelSize("normal");
    }
  };

  // Nodes with an error in the journal get a mark on the canvas (not in the Checks list).
  const canvasFindings = useMemo(() => {
    const bad = [...new Set(journal.lines.filter((l) => l.bad).map((l) => l.node))];
    if (!bad.length) return findings;
    return [
      ...findings,
      ...bad.map((node): Finding => ({
        level: "error",
        code: "journal",
        nodes: [node],
        pins: [],
        en: t("system.journal.marked"),
        ru: t("system.journal.marked"),
      })),
    ];
  }, [findings, journal.lines, t]);

  // ---------- Render ----------

  const q = search.trim().toLowerCase();
  const shown = parts.filter(
    (p) =>
      !q ||
      p.name.toLowerCase().includes(q) ||
      p.nameRu.toLowerCase().includes(q) ||
      p.id.includes(q),
  );
  const label = (id: string) => sys?.nodes.find((n) => n.id === id)?.label ?? id;

  // The toolbar's right part: what does not fit goes under "⋯", most used first.
  const toolbarActions: {
    key: string;
    label: string;
    title?: string;
    run: () => void;
    disabled?: boolean;
    on?: boolean;
    danger?: boolean;
  }[] = [
    {
      key: "arrange",
      label: `▦ ${t("system.arrange")}`,
      title: t("system.arrangeHint"),
      disabled: !sys || !editable,
      run: () => void arrangeAll(),
    },
    { key: "fit", label: `⤢ ${t("system.fit")}`, run: () => canvas.current?.fit() },
    ...(mode === "layout"
      ? [
          {
            key: "power",
            label: `⏚ ${t("system.powerLabels")}`,
            title: t("system.powerLabelsHint"),
            on: powerLabels,
            run: () => {
              localStorage.setItem("boardit.system.powerLabels", powerLabels ? "0" : "1");
              setPowerLabels(!powerLabels);
            },
          },
          {
            key: "labels",
            label: t("system.allLabels"),
            title: t("system.allLabelsHint"),
            on: allLabels,
            run: () => {
              localStorage.setItem("boardit.system.allLabels", allLabels ? "0" : "1");
              setAllLabels(!allLabels);
            },
          },
        ]
      : []),
    {
      key: "guides",
      label: `📖 ${t("guides.list")}`,
      title: t("guides.listHint"),
      disabled: !sys,
      run: () => {
        setTab("lessons");
        if (panelSize === "min") setPanelSize("normal");
      },
    },
    { key: "new", label: t("system.new"), run: () => setCreating(true) },
    { key: "import", label: t("system.import"), run: () => void importSystem() },
    {
      key: "export",
      label: t("system.exportFile"),
      disabled: !sys,
      run: () => void exportSystem(),
    },
    {
      key: "wokwi",
      label: "Wokwi…",
      title: t("system.wokwi.hint"),
      disabled: !sys || !wokwiNode(),
      run: () => void exportWokwi(),
    },
    { key: "passport", label: t("system.passport"), disabled: !sys, run: () => void passport() },
    { key: "svg", label: "SVG", disabled: !sys, run: () => void exportImage("svg") },
    { key: "png", label: "PNG", disabled: !sys, run: () => void exportImage("png") },
    {
      key: "delete",
      label: t("common.delete"),
      danger: true,
      disabled: !sys,
      run: () => void deleteSystem(),
    },
  ];

  return (
    <div className="sys-page">
      <div className="sys-toolbar no-print">
        <select
          value={file}
          onChange={(e) =>
            e.target.value === "+" ? setCreating(true) : void loadFile(e.target.value)
          }
        >
          {!file && <option value="">—</option>}
          {entries.map((e) => (
            <option key={e.file} value={e.file}>
              {e.name}
            </option>
          ))}
          <option value="+">+ {t("system.new")}</option>
        </select>
        {sys && (
          <input
            className="sys-name"
            value={sys.name}
            disabled={!editable}
            onChange={(e) => change({ ...sys, name: e.target.value }, { undoable: false })}
            onBlur={() => void refreshList()}
          />
        )}
        <span className="sep" />
        <button disabled={!undo.length || !editable} onClick={doUndo} title="Ctrl+Z">
          ↶
        </button>
        <button disabled={!redo.length || !editable} onClick={doRedo} title="Ctrl+Y">
          ↷
        </button>
        <div className="seg">
          {(["layout", "blocks"] as ViewMode[]).map((m) => (
            <button key={m} className={mode === m ? "active" : ""} onClick={() => setMode(m)}>
              {td(`system.view.${m}`)}
            </button>
          ))}
        </div>
        <button
          className={tool === "link" ? "active" : ""}
          disabled={!editable}
          onClick={() => setTool(tool === "link" ? "select" : "link")}
          title={t("system.linkHint")}
        >
          ⇢ {t("system.link.button")}
        </button>
        {tool === "link" && (
          <select value={linkKind} onChange={(e) => setLinkKind(e.target.value as LinkKind)}>
            {LINK_KINDS.map((k) => (
              <option key={k} value={k}>
                {td(`system.link.${k}`)}
              </option>
            ))}
          </select>
        )}
        <span className="sep" />
        {simId === null ? (
          <button
            className="primary"
            data-tour="sim"
            disabled={!sys}
            onClick={() => void startSim()}
          >
            ▶ {t("system.sim.start")}
          </button>
        ) : (
          <>
            <button className="primary" onClick={stopSim}>
              ■ {t("system.sim.stop")}
            </button>
            <button onClick={() => setPaused(!paused)}>{paused ? "▶" : "❚❚"}</button>
            <select value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
              {SPEEDS.map((s) => (
                <option key={s} value={s}>
                  {s}×
                </option>
              ))}
            </select>
            <span className="muted small">{simClock(frame?.snapshot.t ?? 0)}</span>
          </>
        )}
        <GuideButton id="check" onOpen={setGuideOpen} />
        <span className="sep" />
        <button
          data-tour="deploy"
          disabled={!sys || !editable || simId !== null}
          title={t("system.deploy.hint")}
          onClick={() => void deployAll()}
        >
          ⇪ {t("system.deploy.button")}
        </button>
        <GuideButton id="deployPi" onOpen={setGuideOpen} />
        <span className="sep" />
        <OverflowRow
          className="sys-actions"
          grow
          moreTitle={t("app.moreActions")}
          // The handlers run on a click only, never while drawing.
          // eslint-disable-next-line react-hooks/refs
          items={toolbarActions.map((a) => ({
            key: a.key,
            onSelect: a.run,
            disabled: a.disabled,
            menu: (
              <>
                <span className="pane-view-icon">{a.on ? "✓" : ""}</span>
                {a.label}
              </>
            ),
            node: (
              <button
                className={`${a.on ? "active" : ""} ${a.danger ? "danger" : ""}`}
                aria-pressed={a.on}
                disabled={a.disabled}
                title={a.title}
                onClick={a.run}
              >
                {a.label}
              </button>
            ),
          }))}
        />
      </div>

      {(notice || error) && (
        <div className={`notice no-print ${error ? "error" : "ok"}`}>
          <pre>{error || notice}</pre>
          <button
            className="link"
            onClick={() => {
              setNotice("");
              setError("");
            }}
          >
            ✕
          </button>
        </div>
      )}

      {creating && (
        <NewSystem
          templates={templates}
          onCreate={(n, tpl) => void create(n, tpl)}
          onCancel={sys ? () => setCreating(false) : undefined}
        />
      )}

      {sys && (
        <div className={`sys-body no-print${guideOpen ? " with-guide" : ""}`}>
          <aside className="sys-palette" data-tour="palette">
            <input
              placeholder={t("system.searchParts")}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
            {CATEGORIES.map((c) => {
              const items = shown.filter((p) => p.category === c);
              if (!items.length) return null;
              return (
                <div key={c}>
                  <h4>{td(`system.category.${c}`)}</h4>
                  {items.map((p) => (
                    <button
                      key={p.id}
                      className="sys-part"
                      draggable={editable}
                      disabled={!editable}
                      onDragStart={(e) =>
                        e.dataTransfer.setData("application/x-boardit-part", p.id)
                      }
                      onClick={() => addPart(p.id)}
                      title={p.bomNote || partName(p)}
                    >
                      {partName(p)}
                      {p.custom && <span className="muted small"> ★</span>}
                    </button>
                  ))}
                </div>
              );
            })}
            <p className="muted small">{t("system.ownParts", { dir: partsDir })}</p>
          </aside>
          <div className={`sys-center panel-${panelSize}`} data-tour="canvas">
            {simId !== null && <div className="sys-sim-banner">{t("system.sim.banner")}</div>}
            <Canvas
              ref={canvas}
              sys={sys}
              defs={defs}
              mode={mode}
              findings={canvasFindings}
              selection={selection}
              snapshot={frame?.snapshot ?? null}
              live={sys.nodes.some((n) => n.binding) && simId === null ? live : NO_LIVE}
              editable={editable}
              tool={tool}
              linkKind={linkKind}
              russian={ru}
              powerLabels={powerLabels}
              allLabels={allLabels}
              labels={{
                on: t("system.sim.on"),
                missing: t("system.live.missing"),
                offline: t("system.live.offline"),
                linkHint: t("system.linkHint"),
                bendHint: t("system.bend.hint"),
              }}
              onSelect={setSelection}
              onMoveStart={moveStart}
              onMove={move}
              onMoveMany={moveMany}
              focusWires={buildFocus}
              onMoveEnd={moveEnd}
              onWire={addWire}
              onLink={addLink}
              onSimInput={simInput}
              onDropPart={addPart}
              onOpenNode={openNode}
              onBendStart={moveStart}
              onBend={(wire, points) =>
                setSys((s) =>
                  s
                    ? {
                        ...s,
                        wires: s.wires.map((w) =>
                          w.id === wire ? { ...w, points: points.length ? points : undefined } : w,
                        ),
                      }
                    : s,
                )
              }
            />
            <Panels
              tab={tab}
              setTab={setTab}
              sys={sys}
              file={file}
              defs={defs}
              findings={findings}
              events={events}
              history={history}
              simRunning={simId !== null}
              onFocus={(id) => {
                setSelection({ type: "node", id });
                canvas.current?.focus(id);
              }}
              onVcd={() => void saveVcd()}
              onRestore={(old) => change({ ...old, name: sys.name })}
              deployTick={deployTick}
              onRedeploy={(d) => void redeploy(d)}
              editable={editable}
              onEdit={(next) => change(next, { undoable: false })}
              remoteFor={(node, prog) => {
                const n = sys.nodes.find((x) => x.id === node);
                if (n?.binding?.kind !== "profile" || prog.lang !== "python") return null;
                const h = sshHosts.get(n.binding.id);
                if (!h) return null;
                const dir = prog.file.split("/").slice(0, -1).join("/");
                return { host: h.host, folder: `${h.home}/${dir}` };
              }}
              size={panelSize}
              height={panelH}
              onSize={setPanelSize}
              onHeight={setPanelH}
              liveI2c={liveI2c}
              canLiveI2c={canLiveI2c}
              buildStep={buildStep}
              onBuildStep={setBuildStep}
              onChange={(next) => change(next)}
              drawing={() => {
                const el = canvas.current?.svg();
                return el ? standaloneSvg(el, bounds(sys, defs, "layout"), "#ffffff") : null;
              }}
              journal={journal}
              onGuide={setGuideOpen}
              onFix={(f) => void fixFinding(f)}
              onTour={() => setTouring(true)}
            />
          </div>
          <Inspector
            sys={sys}
            defs={defs}
            selection={selection}
            editable={editable}
            snapshot={frame?.snapshot ?? null}
            profiles={[
              ...profiles,
              ...sessions
                .filter((s) => s.isVirtual)
                .map((s) => ({ id: s.info.profileId, name: s.info.title })),
            ]}
            espPorts={espPorts}
            savedEsp={savedEsp}
            located={located}
            canScan={
              selection?.type === "node" &&
              (() => {
                const n = sys.nodes.find((x) => x.id === selection.id);
                return n?.binding?.kind === "profile" && !!sessionFor(n.binding.id);
              })()
            }
            scan={selection?.type === "node" && scan?.node === selection.id ? scan.hits : null}
            scanning={scanning}
            onChange={change}
            onSelect={setSelection}
            onSimInput={simInput}
            onScan={(id) => void scanI2c(id)}
            onAddFound={addFound}
            onOpenBoard={openNode}
            program={
              selection?.type === "node" ? (
                <ProgramBox
                  key={selection.id}
                  sys={sys}
                  resolve={(b) => resolveBinding(b) ?? b}
                  node={selection.id}
                  file={file}
                  session={(() => {
                    const n = sys.nodes.find((x) => x.id === selection.id);
                    return n?.binding?.kind === "profile" ? sessionFor(n.binding.id) : undefined;
                  })()}
                  tick={deployTick}
                  journal={journal}
                  onDeploy={(id) => void deployNode(id)}
                  onShowJournal={() => {
                    setTab("journal");
                    if (panelSize === "min") setPanelSize("normal");
                  }}
                />
              ) : null
            }
          />
          {guideOpen && (
            <GuidePanel id={guideOpen} onOpen={setGuideOpen} onClose={() => setGuideOpen(null)} />
          )}
        </div>
      )}

      {touring && <Tour onClose={() => setTouring(false)} />}

      {deploying && sys && (
        <DeployDialog
          sys={sys}
          file={file}
          items={deploying.items}
          title={deploying.title}
          intro={deploying.intro}
          defs={defs}
          findings={findings}
          sessionFor={sessionFor}
          onConnect={onConnectBoard}
          espPorts={espPorts}
          checklistLeft={checklistLeft(sys, defs)}
          journal={journal}
          onGuide={setGuideOpen}
          onChecklist={() => {
            setDeploying(null);
            setTab("build");
          }}
          onClose={() => setDeploying(null)}
          onDone={(done, modes) => void deployDone(done, modes)}
        />
      )}

      {printing && sys && (
        <article className="passport-page print-only sys-passport">
          <h2>{sys.name}</h2>
          {sys.note && <p>{sys.note}</p>}
          <p className="muted">{new Date().toLocaleDateString(language)}</p>
          <img
            alt=""
            src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(printing.svg)}`}
          />
          <h3>{t("system.panel.bom")}</h3>
          <BomTable lines={printing.bom} />
          <h3>{t("system.passportWiring")}</h3>
          <table className="board-table">
            <tbody>
              {sys.wires.map((w) => (
                <tr key={w.id}>
                  <td>
                    {label(w.a.node)} · {w.a.pin}
                  </td>
                  <td>→</td>
                  <td>
                    {label(w.b.node)} · {w.b.pin}
                  </td>
                </tr>
              ))}
              {sys.links.map((l) => (
                <tr key={l.id}>
                  <td>{label(l.a)}</td>
                  <td>{td(`system.link.${l.kind}`)}</td>
                  <td>{label(l.b)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {sys.rules.length > 0 && (
            <>
              <h3>{t("system.rule.title")}</h3>
              <ul>
                {sys.rules.map((r) => (
                  <li key={r.id}>
                    <b>{label(r.node)}</b>: {describeRule(r, label, td)}
                  </li>
                ))}
              </ul>
            </>
          )}
          <h3>{t("system.panel.checks")}</h3>
          {findings.filter((f) => f.level !== "info").length === 0 ? (
            <p>{t("system.checks.clean")}</p>
          ) : (
            <ul>
              {findings
                .filter((f) => f.level !== "info")
                .map((f, i) => (
                  <li key={i}>{ru ? f.ru : f.en}</li>
                ))}
            </ul>
          )}
        </article>
      )}
    </div>
  );
}

const TEMPLATE_GROUPS = ["home", "security", "learn", "monitor"] as const;

function NewSystem({
  templates,
  onCreate,
  onCancel,
}: {
  templates: TemplateInfo[];
  onCreate: (name: string, template: string | null) => void;
  onCancel?: () => void;
}) {
  const { t, language } = useT();
  const ru = language === "ru";
  const [name, setName] = useState("");
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const groups = TEMPLATE_GROUPS.map((g) => {
    const list = templates.filter(
      (tp) =>
        (tp.group || "home") === g &&
        (!q || [tp.name, tp.nameRu, tp.about, tp.aboutRu].some((x) => x.toLowerCase().includes(q))),
    );
    return [g, list] as const;
  }).filter(([, list]) => list.length > 0);
  // Esc closes the picker when there is a system to go back to.
  useEffect(() => {
    if (!onCancel) return;
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onCancel]);
  return (
    <div className="sys-new-layer no-print" role="dialog" aria-label={t("system.newTitle")}>
      <div className="sys-new">
        <h2>{t("system.newTitle")}</h2>
        <p className="muted">{t("system.about")}</p>
        <div className="row">
          <input
            autoFocus
            placeholder={t("system.namePlaceholder")}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button
            className="primary"
            disabled={!name.trim()}
            onClick={() => onCreate(name.trim(), null)}
          >
            {t("system.empty")}
          </button>
          {onCancel && <button onClick={onCancel}>{t("common.cancel")}</button>}
        </div>
        <div className="sys-tpl-head">
          <h3>{t("system.templates")}</h3>
          <input
            type="search"
            className="sys-tpl-search"
            placeholder={t("system.tplSearch")}
            aria-label={t("system.tplSearch")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
        {groups.length === 0 && <p className="muted">{t("system.tplNone")}</p>}
        {groups.map(([g, list]) => (
          <section key={g} className="sys-tpl-group">
            <h4>{t(`system.tplGroup.${g}`)}</h4>
            <div className="sys-templates">
              {list.map((tp) => (
                <button
                  key={tp.id}
                  data-template={tp.id}
                  onClick={() => onCreate(name.trim() || (ru ? tp.nameRu : tp.name), tp.id)}
                >
                  <b>{ru ? tp.nameRu : tp.name}</b>
                  <span className="muted small">{ru ? tp.aboutRu : tp.about}</span>
                </button>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
