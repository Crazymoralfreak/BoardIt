import { useEffect, useRef, type RefObject } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";

/**
 * Files dropped from Explorer/Finder. Tauri hands us paths and a point; the deepest
 * registered element under that point gets them (terminal, file list, board screen).
 */
type Target = { el: HTMLElement; onDrop: (paths: string[]) => void };
const targets = new Set<Target>();
let started = false;
let over: HTMLElement | null = null;

function at(x: number, y: number): Target | null {
  const hit = document.elementFromPoint(x, y);
  if (!hit) return null;
  let best: Target | null = null;
  for (const t of targets) {
    if (t.el.contains(hit) && (!best || best.el.contains(t.el))) best = t;
  }
  return best;
}

function setOver(el: HTMLElement | null) {
  if (over === el) return;
  over?.classList.remove("drop-over");
  over = el;
  over?.classList.add("drop-over");
}

function start() {
  if (started) return;
  started = true;
  void getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === "leave") return setOver(null);
    const dpr = window.devicePixelRatio || 1;
    const t = at(p.position.x / dpr, p.position.y / dpr);
    if (p.type === "drop") {
      setOver(null);
      if (t && p.paths.length) t.onDrop(p.paths);
    } else {
      setOver(t?.el ?? null);
    }
  });
}

export function useFileDrop(
  ref: RefObject<HTMLElement | null>,
  onDrop: (paths: string[]) => void,
  enabled = true,
) {
  const latest = useRef(onDrop);
  useEffect(() => {
    latest.current = onDrop;
  });
  useEffect(() => {
    const el = ref.current;
    if (!el || !enabled) return;
    start();
    const t = { el, onDrop: (p: string[]) => latest.current(p) };
    targets.add(t);
    return () => {
      targets.delete(t);
      if (over === el) setOver(null);
    };
  }, [ref, enabled]);
}

export const baseNameOf = (p: string) => p.split(/[\\/]/).pop() || p;

/** Quote a path for the board's shell. */
export const shQuote = (s: string) =>
  /^[\w@%+=:,./-]+$/.test(s) ? s : `'${s.replace(/'/g, `'\\''`)}'`;
