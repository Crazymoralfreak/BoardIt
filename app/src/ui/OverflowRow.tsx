import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

export interface OverflowItem {
  key: string;
  /** The item as it sits in the row. */
  node: ReactNode;
  /** The item as a line of the "⋯" menu. */
  menu: ReactNode;
  onSelect: () => void;
  /** The selected item always stays in the row. */
  active?: boolean;
  /** Shown greyed out in the "⋯" menu. */
  disabled?: boolean;
}

const MORE_WIDTH = 34;

/**
 * A row that shows as many items as fit and puts the rest under a "⋯" button. Widths are
 * taken from an invisible copy of the full row, so the row grows back as the window widens.
 * `grow`: take the free space (tabs); otherwise ask for the full row's width and give way.
 */
export function OverflowRow({
  items,
  className = "",
  grow = false,
  moreTitle,
}: {
  items: OverflowItem[];
  className?: string;
  grow?: boolean;
  moreTitle: string;
}) {
  const outer = useRef<HTMLDivElement>(null);
  const measure = useRef<HTMLDivElement>(null);
  const moreBtn = useRef<HTMLButtonElement>(null);
  const [fit, setFit] = useState(-1);
  const [natural, setNatural] = useState<number | null>(null);
  const [least, setLeast] = useState(0);
  const [menu, setMenu] = useState<{ top: number; right: number } | null>(null);

  const recount = () => {
    const box = outer.current;
    const m = measure.current;
    if (!box || !m) return;
    const kids = [...m.children] as HTMLElement[];
    const gap = parseFloat(getComputedStyle(m).columnGap) || 0;
    const widths = kids.map((k) => k.getBoundingClientRect().width);
    const total = widths.reduce((a, w) => a + w, 0) + gap * Math.max(0, widths.length - 1);
    // A row that only gives way would never grow back: it asks for the full width.
    setNatural((n) => (n !== null && Math.abs(n - total) < 0.5 ? n : Math.ceil(total)));
    // The selected item (or the first) and "⋯" must always fit.
    const at = Math.max(
      0,
      items.findIndex((i) => i.active),
    );
    const need = widths.length ? Math.ceil(widths[at] + gap + MORE_WIDTH) : 0;
    setLeast((l) => (l === need ? l : need));
    const room = box.getBoundingClientRect().width;
    // -1: everything fits. Otherwise how many of the other items fit next to the selected one.
    let n = -1;
    if (total > room + 0.5) {
      const active = items.findIndex((i) => i.active);
      let used = MORE_WIDTH + (active >= 0 ? widths[active] + gap : 0);
      n = 0;
      for (let i = 0; i < widths.length; i++) {
        if (i === active) continue;
        if (used + widths[i] + gap > room) break;
        used += widths[i] + gap;
        n += 1;
      }
    }
    setFit((f) => (f === n ? f : n));
  };

  // Every render: labels or the item list may have changed size.
  useLayoutEffect(recount);
  useEffect(() => {
    const ro = new ResizeObserver(() => recount());
    if (outer.current) ro.observe(outer.current);
    // Fonts, zoom and the screen's DPI change item widths without resizing the row.
    if (measure.current) ro.observe(measure.current);
    return () => ro.disconnect();
  });

  useEffect(() => {
    if (!menu) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent && e.key !== "Escape") return;
      if (e.target instanceof Node && moreBtn.current?.parentElement?.contains(e.target)) return;
      setMenu(null);
    };
    window.addEventListener("pointerdown", close, true);
    window.addEventListener("keydown", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("pointerdown", close, true);
      window.removeEventListener("keydown", close, true);
      window.removeEventListener("resize", close);
    };
  }, [menu]);

  // The selected item always stays in the row, the others fill the room left in order.
  const shown = new Set<number>();
  if (fit < 0) items.forEach((_, i) => shown.add(i));
  else {
    let left = fit;
    items.forEach((it, i) => {
      if (it.active) shown.add(i);
      else if (left > 0) {
        shown.add(i);
        left -= 1;
      }
    });
  }
  const visible = items.filter((_, i) => shown.has(i));
  const hidden = items.filter((_, i) => !shown.has(i));

  return (
    <div
      className="ov-row"
      ref={outer}
      style={
        grow
          ? { flex: "1 1 0", minWidth: Math.min(least, natural ?? least) }
          : // A width (not a flex-basis) is what the parent row sizes itself by.
            { flex: "0 1 auto", width: natural ?? "auto" }
      }
    >
      <div className="ov-clip">
        <div className={`ov-items ${className}`}>
          {visible.map((i) => (
            <Slot key={i.key}>{i.node}</Slot>
          ))}
        </div>
      </div>
      {hidden.length > 0 && (
        <div className="ov-more">
          <button
            ref={moreBtn}
            className={`ov-more-btn ${hidden.some((i) => i.active) ? "on" : ""}`}
            title={moreTitle}
            aria-label={moreTitle}
            aria-expanded={!!menu}
            onClick={() => {
              if (menu) return setMenu(null);
              const r = moreBtn.current!.getBoundingClientRect();
              setMenu({ top: r.bottom + 4, right: Math.max(8, window.innerWidth - r.right) });
            }}
          >
            ⋯ <span className="ov-count">{hidden.length}</span>
          </button>
          {menu && (
            <div className="ov-menu" role="menu" style={{ top: menu.top, right: menu.right }}>
              {hidden.map((i) => (
                <button
                  key={i.key}
                  role="menuitem"
                  className={i.active ? "on" : ""}
                  disabled={i.disabled}
                  onClick={() => {
                    setMenu(null);
                    i.onSelect();
                  }}
                >
                  {i.menu}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
      {/* The full row, invisible, to know every item's width. */}
      <div className={`ov-measure ${className}`} ref={measure} aria-hidden inert>
        {items.map((i) => (
          <Slot key={i.key}>{i.node}</Slot>
        ))}
      </div>
    </div>
  );
}

function Slot({ children }: { children: ReactNode }) {
  return <>{children}</>;
}
