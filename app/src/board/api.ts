import { Channel, invoke } from "@tauri-apps/api/core";

export type Risk = "read" | "change" | "danger";

export interface RecipeInfo {
  id: string;
  risk: Risk;
  sudo: boolean;
  stream: boolean;
  dropsConnection: boolean;
}

export type StreamMsg =
  | { type: "text"; data: string }
  | { type: "frame"; jpeg: string }
  | { type: "pcm"; data: string }
  | { type: "end"; code: number | null; error: string | null };

export interface Forward {
  task: number;
  localPort: number;
  url: string;
}

export interface Service {
  unit: string;
  active: string;
  sub: string;
  description: string;
  enabled: string;
}

export interface Proc {
  pid: number;
  user: string;
  cpu: number;
  mem: number;
  seconds: number;
  name: string;
  args: string;
}

export interface Port {
  port: number;
  addresses: string[];
  program: string | null;
  pid: number | null;
  name: string | null;
  web: boolean;
  local: boolean;
}

export interface AptStatus {
  packages: { name: string; source: string; version: string; security: boolean }[];
  security: number;
  listsAgeS: number | null;
  rebootRequired: boolean;
}

export type Params = Record<string, string | number | boolean>;

export type FileMsg =
  | { type: "progress"; bytes: number }
  | { type: "done"; bytes: number }
  | { type: "error"; message: string };

export type SyncMsg =
  | { type: "uploaded"; path: string; bytes: number }
  | { type: "batch"; files: number; ms: number }
  | { type: "command"; code: number | null; output: string }
  | { type: "error"; message: string };

export interface SyncSpec {
  local: string;
  remote: string;
  exclude: string[];
  after: string;
  initial: boolean;
}

export const boardApi = {
  recipes: () => invoke<RecipeInfo[]>("recipe_list"),
  run: <T>(id: number, recipe: string, params: Params = {}, password?: string) =>
    invoke<T>("recipe_run", { id, recipe, params, password }),
  stream: (
    id: number,
    recipe: string,
    params: Params,
    on: (m: StreamMsg) => void,
    password?: string,
  ) => {
    const ch = new Channel<StreamMsg>();
    ch.onmessage = on;
    return invoke<number>("recipe_stream", { id, recipe, params, password, onEvent: ch });
  },
  stop: (id: number, task: number) => invoke<void>("task_stop", { id, task }),
  forward: (id: number, port: number) => invoke<Forward>("port_forward", { id, port }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  saveBase64: (path: string, data: string) => invoke<void>("save_base64", { path, data }),
  toFile: (
    id: number,
    recipe: string,
    params: Params,
    path: string,
    on: (m: FileMsg) => void,
    password?: string,
  ) => {
    const ch = new Channel<FileMsg>();
    ch.onmessage = on;
    return invoke<number>("recipe_to_file", { id, recipe, params, password, path, onEvent: ch });
  },
  syncStart: (id: number, spec: SyncSpec, on: (m: SyncMsg) => void) => {
    const ch = new Channel<SyncMsg>();
    ch.onmessage = on;
    return invoke<number>("sync_start", { id, spec, onEvent: ch });
  },
  syncDefaultExclude: () => invoke<string[]>("sync_default_exclude"),
};
