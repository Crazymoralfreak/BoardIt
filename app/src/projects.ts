import { api } from "./api";
import type { LayoutNode } from "./workspace/layout";

/** A project: the boards you work with, how the split looks, and its own commands. */
export interface Project {
  id: string;
  name: string;
  boards: string[];
  layout: LayoutNode | null;
  /** Commands typed into the first board's terminal from the palette. */
  commands: { name: string; command: string }[];
  note: string;
}

const DOC = "projects";

export async function loadProjects(): Promise<Project[]> {
  const v = await api.docGet<Project[]>(DOC).catch(() => null);
  return Array.isArray(v)
    ? v.filter((p) => p && typeof p.name === "string" && Array.isArray(p.boards))
    : [];
}

export const saveProjects = (list: Project[]) => api.docSet(DOC, list);

export const newId = () => Math.random().toString(36).slice(2, 10);
