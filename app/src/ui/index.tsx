// Small building blocks shared by the pages: sections, rows, switches.

import { useState, type ReactNode } from "react";

/** A titled block of a page that can be folded. */
export function Section({
  title,
  children,
  open = true,
}: {
  title: string;
  children: ReactNode;
  open?: boolean;
}) {
  const [shown, setShown] = useState(open);
  return (
    <section className={`ui-section ${shown ? "open" : ""}`}>
      <button className="ui-section-head" onClick={() => setShown((s) => !s)}>
        <span className="chev">{shown ? "▾" : "▸"}</span>
        {title}
      </button>
      {shown && <div className="ui-section-body">{children}</div>}
    </section>
  );
}

/** One setting: its label on the left, its control on the right. */
export function Row({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="ui-row">
      <div className="ui-row-label">
        <div>{label}</div>
        {hint && <div className="muted small">{hint}</div>}
      </div>
      <div className="ui-row-control">{children}</div>
    </div>
  );
}

export function Switch({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <label className="ui-switch">
      <input
        type="checkbox"
        role="switch"
        aria-label={label}
        disabled={disabled}
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span className="ui-switch-track" />
    </label>
  );
}

export function Select<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <select value={value} onChange={(e) => onChange(e.target.value as T)}>
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}
