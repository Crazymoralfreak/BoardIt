import type { ReactNode } from "react";

/** A card for a feature this board does not have: greyed, with the reason, instead of vanishing. */
export function NotHere({ title, reason }: { title: ReactNode; reason: ReactNode }) {
  return (
    <section className="sys-card not-here" aria-disabled="true">
      <h3>{title}</h3>
      <p className="muted small">{reason}</p>
    </section>
  );
}
