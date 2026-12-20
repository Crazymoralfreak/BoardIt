import { invoke } from "@tauri-apps/api/core";

export type LinkKind = "usb" | "wifi" | "bluetooth" | "mqtt" | "ethernet" | "uart";
export const LINK_KINDS: LinkKind[] = ["usb", "wifi", "bluetooth", "mqtt", "ethernet", "uart"];

export interface End {
  node: string;
  pin: string;
}
export type Binding =
  | { kind: "profile"; id: string }
  /** `board`: a saved ESP (its MAC); the port is the one it is on now. */
  | { kind: "espPort"; port: string; board?: string }
  | { kind: "espNet"; host: string; port?: number };
export interface SysNode {
  id: string;
  part: string;
  label: string;
  x: number;
  y: number;
  /** Turned clockwise on the layout view, degrees: 0, 90, 180, 270. */
  rot?: number;
  props?: Record<string, unknown>;
  binding?: Binding;
}
export interface Wire {
  id: string;
  a: End;
  b: End;
  points?: [number, number][];
  color?: string;
  /** A leg pushed into a breadboard hole: joined, with no wire drawn. */
  plug?: boolean;
}
export interface Link {
  id: string;
  kind: LinkKind;
  a: string;
  b: string;
  note?: string;
}
export type Edge = "rising" | "falling" | "change";
export type Trigger =
  | { kind: "start" }
  | { kind: "pin"; pin: string; edge: Edge }
  | { kind: "every"; ms: number }
  | { kind: "mqtt"; topic: string; payload: string }
  | {
      kind: "sensor";
      sensor: string;
      quantity: string;
      above?: number | null;
      below?: number | null;
    }
  | { kind: "message"; payload: string }
  | { kind: "card"; sensor: string; cards?: string[]; other?: boolean };
export type Cond =
  | {
      kind: "sensor";
      sensor: string;
      quantity: string;
      above?: number | null;
      below?: number | null;
    }
  | { kind: "pin"; pin: string; level: boolean }
  | { kind: "hours"; from: number; to: number };
export type Action =
  | { kind: "set"; pin: string; level: boolean; afterMs?: number }
  | { kind: "toggle"; pin: string; afterMs?: number }
  | { kind: "publish"; topic: string; payload: string; afterMs?: number }
  | { kind: "send"; to: string; payload: string; afterMs?: number }
  | { kind: "value"; target: string; value: unknown; afterMs?: number }
  | { kind: "log"; text: string }
  | { kind: "pwm"; pin: string; duty: number | string; afterMs?: number }
  | { kind: "pixels"; target: string; color: string; afterMs?: number }
  | { kind: "step"; target: string; steps: number; afterMs?: number };
export interface Rule {
  id: string;
  node: string;
  name: string;
  when: Trigger;
  /** Only when all of these hold. */
  if?: Cond[];
  then: Action[];
}
export interface System {
  format: number;
  name: string;
  note: string;
  nodes: SysNode[];
  wires: Wire[];
  links: Link[];
  rules: Rule[];
  /** Programs the user edited by hand, by controller node id. */
  code?: Record<string, CodeEdit>;
  /** Emulation setup: the hour at the start and sensor scenarios. */
  sim?: SimSetup;
  /** Wires ticked off in the assembly mode. */
  built?: string[];
  /** How each board node's program was last started on deploy. */
  deploy?: Record<string, RunMode>;
  /** Pre-power checklist items ticked off. */
  checked?: string[];
}

/** How a deployed program starts: on a Pi copy / run / service; MicroPython file; sketch flash. */
export type RunMode = "copy" | "run" | "service" | "file" | "flash";

export type Scenario =
  | { kind: "line"; from: number; to: number; ms: number }
  | { kind: "day"; from: number; to: number; ms?: number }
  | { kind: "steps"; from: number; to: number; ms: number }
  | { kind: "noise"; from: number; to: number; ms: number }
  | { kind: "points"; points: [number, number][] };
export interface SimSetup {
  startHour?: number;
  /** Node id → quantity → scenario. */
  scenarios?: Record<string, Record<string, Scenario>>;
}

export interface CodeEdit {
  text: string;
  /** The generated program the edit started from. */
  base: string;
}

export type Category =
  "board" | "mcu" | "input" | "output" | "sensor" | "display" | "power" | "service";
export const CATEGORIES: Category[] = [
  "board",
  "mcu",
  "input",
  "output",
  "sensor",
  "display",
  "power",
  "service",
];
export interface PinDef {
  id: string;
  label: string;
  kind: "power" | "ground" | "io";
  v: number;
  source: boolean;
  vMin?: number;
  vMax?: number;
  output: boolean;
  pullup: boolean;
  funcs?: string[];
  side: string;
  role?: string;
}
export interface Quantity {
  id: string;
  unit: string;
  min: number;
  max: number;
  default: number;
}
export interface PartDef {
  id: string;
  name: string;
  nameRu: string;
  category: Category;
  sim: string;
  pins: PinDef[];
  controller?: { lang: string; ioV: number; espChip?: string | null; network: boolean };
  i2c?: number[];
  supplyMa: number;
  quantities?: Quantity[];
  props?: Record<string, unknown>;
  bomNote?: string;
  bomNoteRu?: string;
  /** Pin headers in physical order (boards and microcontrollers). */
  headers?: Header[];
  /** Pins joined inside the part (a breadboard's rows and rails). */
  bus?: string[][];
  custom: boolean;
}

/** One row of a board's pins as it is on the real board; `pin` is absent for EN, RST… */
export interface Header {
  name: string;
  pins: { label: string; pin?: string }[];
}

export interface Finding {
  level: "error" | "warning" | "info";
  code: string;
  nodes: string[];
  pins: End[];
  en: string;
  ru: string;
}
export type Lvl = "high" | "low" | "float";
export interface Snapshot {
  t: number;
  wires: Record<string, Lvl>;
  pins: Record<string, Lvl>;
  nodes: Record<string, Record<string, unknown>>;
}
export interface SimEvent {
  t: number;
  node: string;
  kind: string;
  en: string;
  ru: string;
}
export interface Frame {
  snapshot: Snapshot;
  events: SimEvent[];
  total: number;
}
export interface Program {
  node: string;
  lang: string;
  file: string;
  /** What runs: the user's edit, or the generated program. */
  code: string;
  generated: string;
  edited: boolean;
  /** The canvas now makes a different program than the one the edit started from. */
  stale: boolean;
  /** arduino-cli board for a sketch. */
  fqbn?: string;
  /** What the program needs installed to run. */
  needs: Need[];
}
export interface Need {
  kind: "pip" | "apt" | "mip" | "lib" | "core" | "unknown";
  name: string;
  module: string;
}
export interface BomLine {
  part: string;
  name: string;
  nameRu: string;
  category: Category | null;
  qty: number;
  labels: string[];
  note: string;
  noteRu: string;
}
export interface Diff {
  addedNodes: string[];
  removedNodes: string[];
  changedNodes: string[];
  addedWires: number;
  removedWires: number;
  addedLinks: number;
  removedLinks: number;
  changedRules: number;
}
export interface SystemEntry {
  file: string;
  name: string;
  modifiedMs: number;
  nodes: number;
}
export interface TemplateInfo {
  id: string;
  name: string;
  nameRu: string;
  about: string;
  aboutRu: string;
  /** "home", "security", "learn" or "monitor". */
  group: string;
}

/** One "Deploy all": the programs it sent, and where. */
export interface Deploy {
  stamp: number;
  items: Deployed[];
}

export interface Deployed {
  node: string;
  label: string;
  target: Binding;
  file: string;
  code: string;
  run?: RunMode;
  ok: boolean;
  error?: string;
}

export const systemApi = {
  list: () => invoke<{ systems: SystemEntry[]; templates: TemplateInfo[] }>("system_list"),
  parts: () => invoke<{ parts: PartDef[]; broken: string[]; dir: string }>("system_parts"),
  create: (name: string, template: string | null) =>
    invoke<string>("system_new", { name, template }),
  load: (file: string) => invoke<{ system: System; modifiedMs: number }>("system_load", { file }),
  modified: (file: string) => invoke<number>("system_modified", { file }),
  save: (file: string, system: System) => invoke<number>("system_save", { file, system }),
  remove: (file: string) => invoke<void>("system_delete", { file }),
  importFile: (path: string) =>
    invoke<{
      file: string;
      wokwi: { unknown: string[]; skippedWires: number; program: string | null } | null;
    }>("system_import", { path }),
  recordDeploy: (file: string, items: Deployed[]) =>
    invoke<Deploy>("system_deploy_record", { file, items }),
  deploys: (file: string) => invoke<Deploy[]>("system_deploys", { file }),
  wokwiExport: (system: System, node: string, dir: string) =>
    invoke<{ files: string[]; skipped: string[]; skippedWires: number }>("system_wokwi_export", {
      system,
      node,
      dir,
    }),
  check: (system: System) => invoke<Finding[]>("system_check", { system }),
  code: (system: System) => invoke<Program[]>("system_code", { system }),
  fix: (system: System, f: Finding) =>
    invoke<System>("system_fix", { system, code: f.code, nodes: f.nodes, pins: f.pins }),
  codeFolder: (file: string, system: System) =>
    invoke<{ root: string; nodes: Record<string, string> }>("system_code_folder", {
      file,
      system,
    }),
  openVscode: (path: string, remote: string | null) =>
    invoke<void>("system_open_vscode", { path, remote }),
  bom: (system: System, russian: boolean) =>
    invoke<{ lines: BomLine[]; csv: string }>("system_bom", { system, russian }),
  versions: (file: string) => invoke<number[]>("system_versions", { file }),
  compare: (file: string, stamp: number, current: System) =>
    invoke<{ old: System; diff: Diff }>("system_compare", { file, stamp, current }),
  i2cParts: (addrs: number[]) => invoke<Record<string, string[]>>("system_i2c_parts", { addrs }),
  simStart: (system: System) => invoke<[number, Frame]>("system_sim_start", { system }),
  simStep: (id: number, ms: number, seen: number) =>
    invoke<Frame>("system_sim_step", { id, ms, seen }),
  simInput: (id: number, node: string, input: string, value: number, seen: number) =>
    invoke<Frame>("system_sim_input", { id, node, input, value, seen }),
  simVcd: (id: number) => invoke<string>("system_sim_vcd", { id }),
  simStop: (id: number) => invoke<void>("system_sim_stop", { id }),
};
