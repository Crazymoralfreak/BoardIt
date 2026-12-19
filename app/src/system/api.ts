import { invoke } from "@tauri-apps/api/core";

export type LinkKind = "usb" | "wifi" | "bluetooth" | "mqtt" | "ethernet" | "uart";
export const LINK_KINDS: LinkKind[] = ["usb", "wifi", "bluetooth", "mqtt", "ethernet", "uart"];

export interface End {
  node: string;
  pin: string;
}
export type Binding = { kind: "profile"; id: string } | { kind: "espPort"; port: string };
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
  | { kind: "message"; payload: string };
export type Action =
  | { kind: "set"; pin: string; level: boolean; afterMs?: number }
  | { kind: "toggle"; pin: string; afterMs?: number }
  | { kind: "publish"; topic: string; payload: string; afterMs?: number }
  | { kind: "send"; to: string; payload: string; afterMs?: number }
  | { kind: "value"; target: string; value: unknown; afterMs?: number }
  | { kind: "log"; text: string };
export interface Rule {
  id: string;
  node: string;
  name: string;
  when: Trigger;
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
  code: string;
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
  importFile: (path: string) => invoke<string>("system_import", { path }),
  check: (system: System) => invoke<Finding[]>("system_check", { system }),
  code: (system: System) => invoke<Program[]>("system_code", { system }),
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
