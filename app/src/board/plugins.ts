import { invoke } from "@tauri-apps/api/core";
import type { RecipeInfo } from "./api";

export interface PluginParam {
  name: string;
  kind: "choice" | "name" | "path" | "int" | "text";
  options?: string[];
  min?: number;
  max?: number;
  default: string | null;
}
export interface Plugin {
  id: string;
  title: string;
  icon: string;
  description: string;
  output: "text" | "json" | "table";
  labels: [string, string][];
  recipe: RecipeInfo & { params: PluginParam[]; timeoutS: number };
  dir: string;
}
export interface PluginList {
  dir: string;
  plugins: Plugin[];
  broken: { dir: string; error: string }[];
}

export const listPlugins = () => invoke<PluginList>("plugin_list");
export const addExamplePlugins = () => invoke<number>("plugin_examples");

// ---- Opening a plugin from the command palette ----
let pending: string | null = null;
export function requestPlugin(id: string) {
  pending = id;
  window.dispatchEvent(new CustomEvent("boardit:plugin", { detail: id }));
}
export function takePendingPlugin(): string | null {
  const p = pending;
  pending = null;
  return p;
}
