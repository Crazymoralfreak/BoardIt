import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n";

/**
 * In-app replacements for the system ask/message boxes: same call shape as
 * `@tauri-apps/plugin-dialog`, drawn by BoardIt in its own style.
 * `<DialogHost />` is rendered once at the root; calls queue up and show one at a time.
 */

export type DialogKind = "info" | "warning" | "error";
export interface DialogOptions {
  title?: string;
  kind?: DialogKind;
  okLabel?: string;
  cancelLabel?: string;
}

interface Pending {
  id: number;
  text: string;
  opts: DialogOptions;
  /** A message has only OK. */
  confirm: boolean;
  resolve: (ok: boolean) => void;
}

let queue: Pending[] = [];
let nextId = 1;
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());

function push(text: string, opts: DialogOptions, confirm: boolean): Promise<boolean> {
  return new Promise((resolve) => {
    queue = [...queue, { id: nextId++, text, opts, confirm, resolve }];
    notify();
  });
}

/** Asks a yes/no question; resolves true on yes. */
export function ask(text: string, opts: DialogOptions = {}): Promise<boolean> {
  return push(text, opts, true);
}

/** Tells something; resolves when it is closed. */
export async function message(text: string, opts: DialogOptions = {}): Promise<void> {
  await push(text, opts, false);
}

/** For tests: what is waiting to be answered. */
export function pendingDialogs(): readonly { text: string; confirm: boolean }[] {
  return queue;
}

/** For tests and for closing everything: answers the front dialog. */
export function answerDialog(ok: boolean) {
  const [head, ...rest] = queue;
  if (!head) return;
  queue = rest;
  notify();
  head.resolve(ok);
}

const ICON: Record<DialogKind, string> = { info: "ℹ", warning: "⚠", error: "✕" };

export function DialogHost() {
  const { t } = useT();
  const [, setTick] = useState(0);
  const okRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const l = () => setTick((n) => n + 1);
    listeners.add(l);
    return () => {
      listeners.delete(l);
    };
  }, []);

  const head = queue[0];
  useEffect(() => {
    okRef.current?.focus();
  }, [head?.id]);

  useEffect(() => {
    if (!head) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        answerDialog(false);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [head]);

  if (!head) return null;
  const kind = head.opts.kind ?? "info";
  return (
    <div className="modal-backdrop app-dialog-backdrop">
      <div
        className={`modal app-dialog ${kind}`}
        role={head.confirm ? "alertdialog" : "dialog"}
        aria-modal="true"
        aria-labelledby={head.opts.title ? `app-dialog-${head.id}` : undefined}
      >
        <div className="app-dialog-body">
          <span className={`app-dialog-icon ${kind}`} aria-hidden>
            {ICON[kind]}
          </span>
          <div>
            {head.opts.title && <h2 id={`app-dialog-${head.id}`}>{head.opts.title}</h2>}
            <p className="app-dialog-text">{head.text}</p>
          </div>
        </div>
        <div className="row end">
          {head.confirm && (
            <button onClick={() => answerDialog(false)}>
              {head.opts.cancelLabel ?? t("dialog.no")}
            </button>
          )}
          <button ref={okRef} className="primary" onClick={() => answerDialog(true)}>
            {head.opts.okLabel ?? (head.confirm ? t("dialog.yes") : t("dialog.ok"))}
          </button>
        </div>
      </div>
    </div>
  );
}
