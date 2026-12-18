import { useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";

export interface Cmd {
  id: string;
  title: string;
  group: string;
  hint?: string;
  keys?: string;
  run: () => void;
}

/** Subsequence match with bonuses for word starts and runs; null when it does not match. */
export function fuzzy(query: string, text: string): number | null {
  const q = query.toLowerCase().replace(/\s+/g, "");
  if (!q) return 0;
  const s = text.toLowerCase();
  let score = 0;
  let at = 0;
  let prev = -2;
  for (const ch of q) {
    const i = s.indexOf(ch, at);
    if (i < 0) return null;
    score += 1;
    if (i === prev + 1) score += 3;
    if (i === 0 || /[\s:·/—-]/.test(s[i - 1])) score += 5;
    score -= Math.min(3, (i - at) * 0.1);
    prev = i;
    at = i + 1;
  }
  return score - s.length * 0.01;
}

/** Ctrl+K: every action of the app, found by typing a few letters. */
export function Palette({ commands, onClose }: { commands: Cmd[]; onClose: () => void }) {
  const { t } = useT();
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  const found = useMemo(() => {
    const scored = commands
      .map((c) => ({ c, s: fuzzy(query, `${c.group} ${c.title} ${c.hint ?? ""}`) }))
      .filter((x): x is { c: Cmd; s: number } => x.s !== null);
    if (query.trim()) scored.sort((a, b) => b.s - a.s);
    return scored.slice(0, 60).map((x) => x.c);
  }, [commands, query]);

  useEffect(() => {
    listRef.current?.querySelector(".on")?.scrollIntoView({ block: "nearest" });
  }, [sel, found]);

  const go = (c: Cmd | undefined) => {
    if (!c) return;
    onClose();
    c.run();
  };

  return (
    <div className="modal-backdrop palette-backdrop" onMouseDown={onClose}>
      <div
        className="palette"
        onMouseDown={(e) => e.stopPropagation()}
        role="dialog"
        aria-label={t("palette.title")}
      >
        <input
          autoFocus
          value={query}
          placeholder={t("palette.placeholder")}
          onChange={(e) => {
            setQuery(e.target.value);
            setSel(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setSel((i) => Math.min(found.length - 1, i + 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setSel((i) => Math.max(0, i - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              go(found[sel]);
            } else if (e.key === "Escape") {
              e.preventDefault();
              onClose();
            }
          }}
        />
        <div className="palette-list" ref={listRef}>
          {found.length === 0 && <p className="muted">{t("palette.nothing")}</p>}
          {found.map((c, i) => (
            <button
              key={c.id}
              className={i === sel ? "on" : ""}
              onMouseEnter={() => setSel(i)}
              onClick={() => go(c)}
            >
              <span className="palette-group">{c.group}</span>
              <span className="grow">{c.title}</span>
              {c.hint && <span className="muted small">{c.hint}</span>}
              {c.keys && <kbd>{c.keys}</kbd>}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
