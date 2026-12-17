import { useEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { api } from "../api";
import type { Session } from "../session";
import { isDark, onThemeChange } from "../app/theme";

const THEMES = {
  dark: { background: "#0d1117", foreground: "#e6edf3", cursor: "#e6edf3" },
  light: { background: "#ffffff", foreground: "#1f2328", cursor: "#1f2328" },
};

/** xterm.js bound to a session's PTY. Output that arrived before mount is replayed. */
export function TerminalView({ session, active }: { session: Session; active: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  const fitRef = useRef<FitAddon | null>(null);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const term = new Terminal({
      cursorBlink: true,
      fontFamily: '"Cascadia Mono", Consolas, "SF Mono", Menlo, monospace',
      fontSize: 13,
      scrollback: 5000,
      theme: isDark() ? THEMES.dark : THEMES.light,
    });
    const stopTheme = onThemeChange(() => {
      term.options.theme = isDark() ? THEMES.dark : THEMES.light;
    });
    const fit = new FitAddon();
    fitRef.current = fit;
    term.loadAddon(fit);
    term.open(el);
    fit.fit();

    // Clipboard like Windows Terminal: Ctrl+V / Ctrl+Shift+V paste, Ctrl+C copies when
    // text is selected (otherwise it is ^C), Ctrl+Shift+C always copies. Returning false
    // lets the browser fire its native paste/copy events, which xterm handles itself.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown" || !(e.ctrlKey || e.metaKey) || e.altKey) return true;
      const key = e.key.toLowerCase();
      if (key === "v" || key === "м") return false;
      if ((key === "c" || key === "с") && (e.shiftKey || term.hasSelection())) return false;
      return true;
    });

    const unsubscribe = session.subscribe((data) => term.write(data));
    const input = term.onData((d) => {
      if (session.state === "open") void api.termWrite(session.info.id, d);
    });
    const resized = term.onResize(({ cols, rows }) => {
      if (session.state === "open") void api.termResize(session.info.id, cols, rows);
    });
    const ro = new ResizeObserver(() => {
      if (el.offsetWidth > 0) fit.fit();
    });
    ro.observe(el);
    term.focus();
    return () => {
      stopTheme();
      ro.disconnect();
      input.dispose();
      resized.dispose();
      unsubscribe();
      term.dispose();
      fitRef.current = null;
    };
  }, [session]);

  useEffect(() => {
    if (active) requestAnimationFrame(() => fitRef.current?.fit());
  }, [active]);

  return <div className="terminal" ref={host} />;
}
