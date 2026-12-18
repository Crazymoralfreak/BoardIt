import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ask, open as openDialog, save } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { gpioApi } from "../gpio/api";
import { espApi } from "../esp/api";
import { useT } from "../i18n";
import type { Session } from "../session";
import {
  CATEGORIES,
  LINK_KINDS,
  systemApi,
  type BomLine,
  type End,
  type Finding,
  type Frame,
  type LinkKind,
  type PartDef,
  type SimEvent,
  type System,
  type SystemEntry,
  type TemplateInfo,
} from "./api";
import { Canvas, type CanvasHandle, type Live, type Selection } from "./Canvas";
import { Inspector, describeRule, type I2cHit } from "./Inspector";
import { BomTable, Panels, type PanelTab } from "./Panels";
import { arrange } from "./arrange";
import { bounds, nextId, removeNode, turnNode, type ViewMode } from "./geometry";
import { standaloneSvg, svgToPng } from "./exportSvg";

const UNDO_MAX = 100;
const NO_LIVE = new Map<string, Live>();
const SIM_TICK = 100;

/** The System canvas: a whole product from boards, ESPs, parts and links. */
export function SystemPage({
  visible,
  sessions,
  onOpenBoard,
}: {
  visible: boolean;
  sessions: Session[];
  onOpenBoard: (profileId: string) => void;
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
  const [findings, setFindings] = useState<Finding[]>([]);
  const [tab, setTab] = useState<PanelTab>("checks");
  const [search, setSearch] = useState("");
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [creating, setCreating] = useState(false);
  const [profiles, setProfiles] = useState<{ id: string; name: string }[]>([]);
  const [espPorts, setEspPorts] = useState<string[]>([]);
  const [live, setLive] = useState<Map<string, Live>>(new Map());
  const [scan, setScan] = useState<{ node: string; hits: I2cHit[] } | null>(null);
  const [scanning, setScanning] = useState(false);
  const [printing, setPrinting] = useState<{ svg: string; bom: BomLine[] } | null>(null);

  // Emulation
  const [simId, setSimId] = useState<number | null>(null);
  const [frame, setFrame] = useState<Frame | null>(null);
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
    void api.profiles().then((ps) => setProfiles(ps.map((p) => ({ id: p.id, name: p.name }))));
    const ports = () => void espApi.ports().then((ps) => setEspPorts(ps.map((p) => p.name)));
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

  // Keys: undo/redo, delete the selection, Escape.
  useEffect(() => {
    if (!visible) return;
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement)?.closest("input, textarea, select");
      if (typing) return;
      if ((e.ctrlKey || e.metaKey) && e.code === "KeyZ") {
        e.preventDefault();
        if (e.shiftKey) doRedo();
        else doUndo();
      } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyY") {
        e.preventDefault();
        doRedo();
      } else if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selection &&
        editable &&
        sysRef.current
      ) {
        const s = sysRef.current;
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
        selection?.type === "node" &&
        editable &&
        sysRef.current
      ) {
        change(turnNode(sysRef.current, selection.id, lib.current));
      } else if (e.key === "Escape") {
        setTool("select");
        setSelection(null);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [visible, selection, editable, change, doUndo, doRedo]);

  // ---------- Editing ----------

  const addPart = (part: string, x?: number, y?: number) => {
    if (!sys || !editable) return;
    const def = defs.get(part);
    const id = nextId(sys.nodes, "n");
    const i = sys.nodes.length;
    const props: Record<string, unknown> = {};
    change({
      ...sys,
      nodes: [
        ...sys.nodes,
        {
          id,
          part,
          label: partName(def),
          x: x ?? 80 + (i % 4) * 280,
          y: y ?? 60 + Math.floor(i / 4) * 260,
          ...(Object.keys(props).length ? { props } : {}),
        },
      ],
    });
    setSelection({ type: "node", id });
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
    const path = await openDialog({ filters: [{ name: "BoardIt System", extensions: ["json"] }] });
    if (typeof path !== "string") return;
    try {
      const f = await systemApi.importFile(path);
      await refreshList();
      await loadFile(f);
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
    void systemApi.simInput(simId, node, input, value, seen.current).then(applyFrame);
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
          next.set(n.id, { online: espPorts.includes(n.binding.port), title: n.binding.port });
          continue;
        }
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
  }, [visible, sys, simId, sessionFor, espPorts, scan, defs]);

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

  const deployAll = async () => {
    if (!sys) return;
    const programs = await systemApi.code(sys);
    const plan: { label: string; run: () => Promise<void> }[] = [];
    const skipped: string[] = [];
    for (const pr of programs) {
      const n = sys.nodes.find((x) => x.id === pr.node)!;
      if (n.binding?.kind === "profile") {
        const s = sessionFor(n.binding.id);
        if (!s || s.isVirtual) {
          skipped.push(t("system.deploy.offline", { node: n.label }));
          continue;
        }
        plan.push({
          label: t("system.deploy.toBoard", { node: n.label, file: `~/${pr.file}` }),
          run: async () => {
            const home = await api.filesHome(s.info.id);
            const path = `${home}/${pr.file}`;
            const parts = pr.file.split("/").slice(0, -1);
            let dir = home;
            for (const p of parts) {
              dir = `${dir}/${p}`;
              await api.mkdir(s.info.id, dir).catch(() => {});
            }
            await api.writeText(s.info.id, path, pr.code);
          },
        });
      } else if (n.binding?.kind === "espPort" && pr.lang === "micropython") {
        const port = n.binding.port;
        plan.push({
          label: t("system.deploy.toEsp", { node: n.label, port }),
          run: () => espApi.fsWrite(port, "/main.py", pr.code),
        });
      } else {
        skipped.push(t("system.deploy.unbound", { node: n.label }));
      }
    }
    if (!plan.length) {
      setError([t("system.deploy.nothing"), ...skipped].join("\n"));
      return;
    }
    const errs = findings.filter((f) => f.level === "error").length;
    const text = [
      t("system.deploy.confirm"),
      ...plan.map((p) => "• " + p.label),
      ...(skipped.length ? ["", t("system.deploy.skipped"), ...skipped.map((s) => "• " + s)] : []),
      ...(errs ? ["", t("system.deploy.withErrors", { n: errs })] : []),
    ].join("\n");
    if (!(await ask(text, { kind: "warning", title: t("system.deploy.title") }))) return;
    const report: string[] = [];
    for (const p of plan) {
      try {
        await p.run();
        report.push("✓ " + p.label);
      } catch (e) {
        report.push("✕ " + p.label + ": " + errorOf(e).message);
      }
    }
    setNotice(report.join("\n"));
  };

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
        <button onClick={() => setCreating(true)}>{t("system.new")}</button>
        <button onClick={() => void importSystem()}>{t("system.import")}</button>
        <button disabled={!sys} onClick={() => void exportSystem()}>
          {t("system.exportFile")}
        </button>
        <button disabled={!sys} className="danger" onClick={() => void deleteSystem()}>
          {t("common.delete")}
        </button>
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
        {mode === "layout" && (
          <>
            <button
              className={powerLabels ? "active" : ""}
              aria-pressed={powerLabels}
              title={t("system.powerLabelsHint")}
              onClick={() => {
                localStorage.setItem("boardit.system.powerLabels", powerLabels ? "0" : "1");
                setPowerLabels(!powerLabels);
              }}
            >
              ⏚ {t("system.powerLabels")}
            </button>
            <button
              className={allLabels ? "active" : ""}
              aria-pressed={allLabels}
              title={t("system.allLabelsHint")}
              onClick={() => {
                localStorage.setItem("boardit.system.allLabels", allLabels ? "0" : "1");
                setAllLabels(!allLabels);
              }}
            >
              {t("system.allLabels")}
            </button>
          </>
        )}
        <button
          disabled={!sys || !editable}
          title={t("system.arrangeHint")}
          onClick={() => {
            if (!sys) return;
            change(arrange(sys, defs));
            window.setTimeout(() => canvas.current?.fit(), 30);
          }}
        >
          ▦ {t("system.arrange")}
        </button>
        <button onClick={() => canvas.current?.fit()}>⤢ {t("system.fit")}</button>
        <span className="sep" />
        {simId === null ? (
          <button className="primary" disabled={!sys} onClick={() => void startSim()}>
            ▶ {t("system.sim.start")}
          </button>
        ) : (
          <>
            <button className="primary" onClick={stopSim}>
              ■ {t("system.sim.stop")}
            </button>
            <button onClick={() => setPaused(!paused)}>{paused ? "▶" : "❚❚"}</button>
            <select value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
              {[1, 2, 5, 10].map((s) => (
                <option key={s} value={s}>
                  {s}×
                </option>
              ))}
            </select>
            <span className="muted small">{((frame?.snapshot.t ?? 0) / 1000).toFixed(1)} s</span>
          </>
        )}
        <span className="grow" />
        <button disabled={!sys} onClick={() => void exportImage("svg")}>
          SVG
        </button>
        <button disabled={!sys} onClick={() => void exportImage("png")}>
          PNG
        </button>
        <button disabled={!sys} onClick={() => void passport()}>
          {t("system.passport")}
        </button>
        <button
          disabled={!sys || !editable}
          onClick={() => void deployAll()}
          title={t("system.deploy.hint")}
        >
          ⇪ {t("system.deploy.button")}
        </button>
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
        <div className="sys-body no-print">
          <aside className="sys-palette">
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
          <div className="sys-center">
            {simId !== null && <div className="sys-sim-banner">{t("system.sim.banner")}</div>}
            <Canvas
              ref={canvas}
              sys={sys}
              defs={defs}
              mode={mode}
              findings={findings}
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
              }}
              onSelect={setSelection}
              onMoveStart={moveStart}
              onMove={move}
              onWire={addWire}
              onLink={addLink}
              onSimInput={simInput}
              onDropPart={addPart}
              onOpenNode={openNode}
            />
            <Panels
              tab={tab}
              setTab={setTab}
              sys={sys}
              file={file}
              defs={defs}
              findings={findings}
              events={events}
              simRunning={simId !== null}
              onFocus={(id) => {
                setSelection({ type: "node", id });
                canvas.current?.focus(id);
              }}
              onVcd={() => void saveVcd()}
              onRestore={(old) => change({ ...old, name: sys.name })}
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
          />
        </div>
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
  return (
    <div className="sys-new no-print">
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
      <h3>{t("system.templates")}</h3>
      <div className="sys-templates">
        {templates.map((tp) => (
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
    </div>
  );
}
