// The theme and the accent colour of the window, taken from the settings.

import type { Settings } from "../api";

/** Puts the theme and the accent on the root element, where `App.css` reads them. */
export function applyTheme(settings: Pick<Settings, "theme" | "accent">): void {
  const root = document.documentElement;
  if (settings.theme === "system") delete root.dataset.theme;
  else root.dataset.theme = settings.theme;
  root.dataset.accent = settings.accent;
  window.dispatchEvent(new Event("boardit:theme"));
}

/** Whether the window currently shows the dark theme. */
export function isDark(): boolean {
  const chosen = document.documentElement.dataset.theme;
  if (chosen) return chosen === "dark";
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/** Calls `fn` whenever the shown theme changes (settings or the system). */
export function onThemeChange(fn: () => void): () => void {
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  media.addEventListener("change", fn);
  window.addEventListener("boardit:theme", fn);
  return () => {
    media.removeEventListener("change", fn);
    window.removeEventListener("boardit:theme", fn);
  };
}

/**
 * The context menu of the web view offers "Reload" and "Inspect", which make
 * no sense in an application. Text fields keep theirs for copy and paste.
 */
export function tameContextMenu(): void {
  window.addEventListener("contextmenu", (event) => {
    const target = event.target;
    const editable =
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      (target instanceof HTMLElement && target.isContentEditable);
    if (!editable && !import.meta.env.DEV) event.preventDefault();
  });
}
