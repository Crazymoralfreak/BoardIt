import { api } from "../api";
import type { Session } from "../session";

/** A saved command. Without `profileId` it is offered on every board. */
export interface Snippet {
  id: string;
  name: string;
  command: string;
  profileId?: string;
}

const DOC = "snippets";

export async function loadSnippets(): Promise<Snippet[]> {
  const v = await api.docGet<Snippet[]>(DOC).catch(() => null);
  return Array.isArray(v) ? v.filter((s) => s && typeof s.command === "string") : [];
}

export async function saveSnippets(list: Snippet[]) {
  await api.docSet(DOC, list);
  for (const f of listeners) f();
}

export const forBoard = (list: Snippet[], profileId: string) =>
  list.filter((s) => !s.profileId || s.profileId === profileId);

// ---- Input to every terminal of the split ----

const terminals = new Set<Session>();
const listeners = new Set<() => void>();
let broadcast = false;

export const onSnippetsChange = (f: () => void) => {
  listeners.add(f);
  return () => void listeners.delete(f);
};

export function registerTerminal(s: Session) {
  terminals.add(s);
  for (const f of listeners) f();
  return () => {
    terminals.delete(s);
    for (const f of listeners) f();
  };
}

export const isBroadcast = () => broadcast;
export const terminalCount = () => [...terminals].filter((s) => s.state === "open").length;

export function setBroadcast(on: boolean) {
  broadcast = on;
  for (const f of listeners) f();
}

/** Type into this terminal, or into every open terminal when broadcasting. */
export function typeInto(from: Session, data: string) {
  const targets = broadcast ? [...terminals] : [from];
  for (const s of targets) if (s.state === "open") void api.termWrite(s.info.id, data);
}

// ---- Recent terminal output, for the assistant ----

const readers = new Map<number, () => string>();

export function registerReader(s: Session, read: () => string) {
  readers.set(s.info.id, read);
  return () => void readers.delete(s.info.id);
}

/** The last lines of every open terminal of a board session (or all sessions). */
export function terminalText(sessionId?: number, lines = 80): string {
  const out: string[] = [];
  for (const [id, read] of readers) {
    if (sessionId !== undefined && id !== sessionId) continue;
    const text = read().split("\n").slice(-lines).join("\n").trim();
    if (text) out.push(text);
  }
  return out.join("\n\n");
}
