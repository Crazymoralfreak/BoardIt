import { useEffect, useRef } from "react";

// Open dialogs, newest last: Escape closes only the one on top.
const stack: { current: () => void }[] = [];

function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape" || e.defaultPrevented || stack.length === 0) return;
  // A terminal or an open dropdown keeps its own Escape.
  const target = e.target as HTMLElement | null;
  if (target?.closest?.(".xterm") || target?.tagName === "SELECT") return;
  e.preventDefault();
  stack[stack.length - 1].current();
}

/** Closes a dialog on Escape while it is the topmost one. */
export function useEscape(close: () => void) {
  const ref = useRef(close);
  useEffect(() => {
    ref.current = close;
  });
  useEffect(() => {
    const entry = { current: () => ref.current() };
    if (stack.length === 0) window.addEventListener("keydown", onKey);
    stack.push(entry);
    return () => {
      stack.splice(stack.indexOf(entry), 1);
      if (stack.length === 0) window.removeEventListener("keydown", onKey);
    };
  }, []);
}
