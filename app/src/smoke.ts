/**
 * The interface half of `BoardIt --smoke-test` (see src-tauri/src/smoke.rs): once the app has
 * rendered, click through a few things that need no board and report to the backend, which
 * adds its own checks and exits. Does nothing in a normal start.
 */
import { invoke } from "@tauri-apps/api/core";
import en from "./i18n/en.json";
import ru from "./i18n/ru.json";

type Check = { name: string; ok: boolean; error?: string };

const errors: string[] = [];

/** Collect script errors from the very start, before React renders. */
export function watchErrors() {
  window.addEventListener("error", (e) => errors.push(String(e.message || e.error)));
  window.addEventListener("unhandledrejection", (e) =>
    errors.push(
      e.reason && typeof e.reason === "object" && !(e.reason instanceof Error)
        ? JSON.stringify(e.reason)
        : String(e.reason),
    ),
  );
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function waitFor<T>(what: () => T | null | undefined | false, ms: number): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = what();
    if (v) return v;
    if (Date.now() > end) throw new Error("timed out");
    await sleep(100);
  }
}

/** A button by its label in either language. */
function button(labels: string[]): HTMLButtonElement | null {
  return (
    [...document.querySelectorAll("button")].find((b) =>
      labels.some((l) => b.textContent?.trim().startsWith(l)),
    ) ?? null
  );
}

/** A top-bar button, also when the row has moved it into its "⋯" menu. */
async function topButton(labels: string[]): Promise<HTMLButtonElement> {
  const find = () =>
    [...document.querySelectorAll("button")].find(
      (b) => !b.closest("[inert]") && labels.some((l) => b.textContent?.trim().startsWith(l)),
    ) ?? null;
  const direct = find();
  if (direct) return direct;
  for (const more of document.querySelectorAll<HTMLButtonElement>(".ov-more-btn")) {
    more.click();
    const b = await waitFor(find, 2_000).catch(() => null);
    if (b) return b;
  }
  throw new Error(`no button ${labels[0]}`);
}

const pressKey = (code: string, key: string, ctrl = false) =>
  window.dispatchEvent(
    new KeyboardEvent("keydown", { code, key, ctrlKey: ctrl, bubbles: true, cancelable: true }),
  );

export async function runSmoke() {
  const smoke = await invoke<boolean>("smoke_mode").catch(() => false);
  if (!smoke) return;

  const checks: Check[] = [];
  const check = async (name: string, run: () => Promise<unknown> | unknown) => {
    try {
      await run();
      checks.push({ name, ok: true });
    } catch (e) {
      checks.push({ name, ok: false, error: String(e instanceof Error ? e.message : e) });
    }
  };

  await check("window renders the toolbar", () =>
    waitFor(() => document.querySelector(".toolbar"), 30_000),
  );
  await check("labels are translated", () => {
    const raw = [...document.querySelectorAll("button, h1, h2, h3, label")]
      .map((el) => el.textContent?.trim() ?? "")
      .filter((s) => /^[a-z]+(\.[a-zA-Z]+)+$/.test(s));
    if (raw.length) throw new Error(`untranslated: ${raw.slice(0, 5).join(", ")}`);
  });
  await check("app_info", async () => {
    const info = await invoke<{ version: string }>("app_info");
    if (!info.version) throw new Error("no version");
  });
  await check("settings_get", () => invoke("settings_get"));
  await check("profiles_list", async () => {
    if (!Array.isArray(await invoke("profiles_list"))) throw new Error("not a list");
  });
  await check("changelog", async () => {
    if (!(await invoke<string>("changelog")).trim()) throw new Error("empty");
  });
  await check("command palette opens and closes", async () => {
    pressKey("KeyK", "k", true);
    await waitFor(() => document.querySelector(".palette"), 5_000);
    const input = document.querySelector<HTMLInputElement>(".palette input");
    input?.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }),
    );
    await waitFor(() => !document.querySelector(".palette"), 5_000);
  });
  await check("virtual board opens with its GPIO header", async () => {
    const open = await waitFor(() => button([en.virtual.open, ru.virtual.open]), 5_000);
    open.click();
    await waitFor(
      () => [...document.querySelectorAll(".pane *")].some((el) => el.textContent === "GPIO17"),
      15_000,
    );
  });
  await check("System canvas: a template passes its checks and works in the emulator", async () => {
    (await topButton([`◇ ${en.system.title}`, `◇ ${ru.system.title}`])).click();
    const tpl = await waitFor(
      () => document.querySelector<HTMLButtonElement>('[data-template="smart-relay"]'),
      15_000,
    );
    tpl.click();
    await waitFor(() => document.querySelectorAll(".sys-canvas .sys-node").length >= 5, 15_000);
    // Checks run a moment after the system loads.
    await sleep(1_000);
    const errs = document.querySelectorAll(".sys-findings .level-error");
    if (errs.length) throw new Error(`checks report ${errs.length} errors`);
    const start = await waitFor(
      () => button([`▶ ${en.system.sim.start}`, `▶ ${ru.system.sim.start}`]),
      5_000,
    );
    start.click();
    const press = await waitFor(
      () => document.querySelector<SVGGElement>('.sys-node.pressable[role="button"]'),
      10_000,
    );
    press.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await waitFor(() => document.querySelector(".sys-node.on"), 10_000);
    const stop = button([`■ ${en.system.sim.stop}`, `■ ${ru.system.sim.stop}`]);
    stop?.click();
  });
  await check("a guide opens beside the canvas, and the tour can be skipped", async () => {
    // A fresh app shows the newcomer tour once (not again where it was already seen).
    if (!localStorage.getItem("boardit.tour.system")) throw new Error("the tour never came");
    const tour = await waitFor(() => document.querySelector(".tour"), 2_000).catch(() => null);
    if (tour) {
      document.querySelector<HTMLButtonElement>(".tour .link")?.click();
      await waitFor(() => !document.querySelector(".tour"), 5_000);
    }
    const help = await waitFor(
      () => document.querySelector<HTMLButtonElement>(".guide-btn"),
      5_000,
    );
    help.click();
    const panel = await waitFor(() => document.querySelector(".guide-panel"), 5_000);
    if (!panel.querySelector(".guide-careful li")) throw new Error("the guide has no precautions");
    panel.querySelector<HTMLButtonElement>(".row .link")?.click();
    await waitFor(() => !document.querySelector(".guide-panel"), 5_000);
  });
  await check("no script errors", () => {
    if (errors.length) throw new Error(errors.slice(0, 5).join(" | "));
  });

  await invoke("smoke_report", {
    report: { ok: checks.every((c) => c.ok), checks, errors },
  });
}
