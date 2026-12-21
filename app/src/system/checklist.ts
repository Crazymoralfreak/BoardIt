import type { Finding, PartDef, System } from "./api";

/**
 * The pre-power checklist: what to look at with your own eyes before the power goes on,
 * built from this circuit. `key` is an i18n key under `system.checklist.`, `id` is stable
 * so the ticks kept in `System.checked` survive edits that do not touch the item.
 */
export interface CheckItem {
  id: string;
  key: string;
  params?: Record<string, string>;
}

const INDUCTIVE = new Set(["relay", "motor", "stepper", "servo", "driver"]);
const LOADS = new Set(["load"]);
/** Loads with a coil or a motor inside. */
const COILS = new Set(["pump", "fan", "lock"]);

export function checklist(sys: System, defs: Map<string, PartDef>): CheckItem[] {
  const out: CheckItem[] = [{ id: "powerOff", key: "powerOff" }];
  const nodes = sys.nodes.map((n) => ({ n, d: defs.get(n.part) })).filter((x) => x.d);
  const names = (list: typeof nodes) => list.map((x) => x.n.label).join(", ");

  const modules = nodes.filter(
    (x) => !x.d!.controller && x.d!.sim !== "source" && x.d!.pins.some((p) => p.kind === "power"),
  );
  if (modules.length)
    out.push({ id: "polarity", key: "polarity", params: { parts: names(modules) } });

  for (const x of nodes.filter((x) => x.d!.sim === "divider"))
    out.push({ id: `divider:${x.n.id}`, key: "divider", params: { part: x.n.label } });

  for (const x of nodes.filter((x) => x.d!.sim === "relay"))
    out.push({ id: `relay:${x.n.id}`, key: "relayPower", params: { part: x.n.label } });

  const coils = nodes.filter((x) => INDUCTIVE.has(x.d!.sim) || COILS.has(x.n.part));
  if (coils.length) out.push({ id: "diode", key: "diode", params: { parts: names(coils) } });

  const loads = nodes.filter((x) => LOADS.has(x.d!.sim));
  if (loads.length) out.push({ id: "loads", key: "loads", params: { parts: names(loads) } });

  const supplies = nodes.filter((x) => x.d!.sim === "source");
  for (const x of supplies)
    out.push({ id: `ground:${x.n.id}`, key: "commonGround", params: { psu: x.n.label } });
  if (supplies.some((x) => /12|24/.test(x.n.part))) out.push({ id: "mains12", key: "highVoltage" });

  out.push({ id: "noBare", key: "noBare" });
  out.push({ id: "usbLast", key: "usbLast" });
  return out;
}

export const checklistLeft = (sys: System, defs: Map<string, PartDef>) => {
  const done = new Set(sys.checked ?? []);
  return checklist(sys, defs).filter((i) => !done.has(i.id)).length;
};

export const hasErrors = (findings: Finding[]) => findings.some((f) => f.level === "error");
