import { api } from "../api";

/** Apps to install on a board the first time it is connected, by host name. */
export type Queue = Record<string, string[]>;
const DOC = "provision-queue";

export const APP_IDS = [
  "docker",
  "nodered",
  "mosquitto",
  "homeassistant",
  "pihole",
  "grafana",
  "portainer",
  "tailscale",
  "rpi-connect",
] as const;

export async function queueFor(hostname: string, apps: string[]): Promise<void> {
  const q = (await api.docGet<Queue>(DOC)) ?? {};
  if (apps.length) q[hostname.toLowerCase()] = apps;
  else delete q[hostname.toLowerCase()];
  await api.docSet(DOC, q);
}

/** Apps waiting for this board: matched by the saved name or the address's host part. */
export async function pendingFor(names: string[]): Promise<{ key: string; apps: string[] } | null> {
  const q = (await api.docGet<Queue>(DOC)) ?? {};
  for (const n of names) {
    const k = n.toLowerCase().replace(/\.local\.?$/, "");
    if (q[k]?.length) return { key: k, apps: q[k] };
  }
  return null;
}

export async function done(key: string): Promise<void> {
  const q = (await api.docGet<Queue>(DOC)) ?? {};
  delete q[key];
  await api.docSet(DOC, q);
}

/** pi-01, pi-02…: the base name without a trailing number. */
export function seriesName(base: string, i: number, width = 2): string {
  const b = base.trim().replace(/-\d+$/, "") || "pi";
  return `${b}-${String(i).padStart(width, "0")}`;
}
