// The user's own ESP boards and which port each of them is on now.
//
// Nothing here opens a port: a board is found by the USB serial number the port list shows
// (the MAC on an ESP's own USB) or, failing that, by a port name it was last seen on.
import { useCallback, useEffect, useState } from "react";

import { espApi, type EspPort, type SavedEsp } from "./api";

/** A serial number that names one board, not a placeholder ("123456", "0001", zeros). */
export function distinctiveSerial(serial: string | null | undefined): boolean {
  const s = (serial ?? "").trim();
  if (s.length < 8) return false;
  if ([...s].every((c) => c === s[0])) return false;
  return s !== "12345678" && s !== "123456789";
}

export interface Located {
  /** Where each saved board is: `sure` when its serial number matched. */
  byBoard: Map<string, { port: EspPort; sure: boolean }>;
  /** Which saved board each port is. */
  byPort: Map<string, { board: SavedEsp; sure: boolean }>;
}

export function locate(saved: SavedEsp[], ports: EspPort[]): Located {
  const byBoard = new Map<string, { port: EspPort; sure: boolean }>();
  const byPort = new Map<string, { board: SavedEsp; sure: boolean }>();
  const put = (board: SavedEsp, port: EspPort, sure: boolean) => {
    byBoard.set(board.id, { port, sure });
    byPort.set(port.name, { board, sure });
  };
  // By serial number: certain.
  for (const port of ports) {
    if (!distinctiveSerial(port.serial)) continue;
    const board = saved.find((b) => b.usbSerials.includes(port.serial!));
    if (board && !byBoard.has(board.id)) put(board, port, true);
  }
  // By the port name it was last seen on: probable. Newer sightings win.
  const rank = (b: SavedEsp, name: string) => {
    const i = b.ports.indexOf(name);
    return i < 0 ? Infinity : i;
  };
  for (const port of ports) {
    if (byPort.has(port.name)) continue;
    // A port whose serial names another board is not this one.
    if (distinctiveSerial(port.serial) && saved.some((b) => b.usbSerials.includes(port.serial!)))
      continue;
    const board = saved
      .filter((b) => !byBoard.has(b.id) && rank(b, port.name) < Infinity)
      .sort((a, b) => rank(a, port.name) - rank(b, port.name))[0];
    if (board) put(board, port, false);
  }
  return { byBoard, byPort };
}

/** The port to use for a node bound to a saved board: where it is now, else where it was. */
export function portOf(
  binding: { port: string; board?: string },
  located: Located,
  present: string[],
): { port: string; online: boolean } {
  if (binding.board) {
    const at = located.byBoard.get(binding.board);
    return at ? { port: at.port.name, online: true } : { port: binding.port, online: false };
  }
  return { port: binding.port, online: present.includes(binding.port) };
}

/** Ports and saved boards, refreshed while `visible`. */
/* One list of saved boards for every page: a change on one shows on the others at once. */
let shared: SavedEsp[] = [];
const sharedListeners = new Set<(l: SavedEsp[]) => void>();

/** Replaces the shared list of saved boards (after the backend returned the new one). */
export function setSavedEsp(list: SavedEsp[]) {
  shared = list;
  sharedListeners.forEach((l) => l(list));
}

/** Reads the saved boards from disk into the shared list. */
export function reloadSavedEsp() {
  void espApi
    .saved()
    .then(setSavedEsp)
    .catch(() => {});
}

/** The shared list of saved boards and its setter. */
export function useSavedEsp(): [SavedEsp[], (list: SavedEsp[]) => void] {
  const [list, setList] = useState(shared);
  useEffect(() => {
    sharedListeners.add(setList);
    return () => {
      sharedListeners.delete(setList);
    };
  }, []);
  return [list, setSavedEsp];
}

export function useEspBoards(visible: boolean, everyMs = 3000) {
  const [ports, setPorts] = useState<EspPort[]>([]);
  const [saved, setSaved] = useSavedEsp();
  const reloadSaved = useCallback(() => reloadSavedEsp(), []);
  useEffect(() => {
    if (!visible) return;
    reloadSaved();
    const tick = () =>
      void espApi
        .ports()
        .then(setPorts)
        .catch(() => {});
    tick();
    const id = window.setInterval(tick, everyMs);
    return () => window.clearInterval(id);
  }, [visible, everyMs, reloadSaved]);
  return { ports, saved, setSaved, reloadSaved, located: locate(saved, ports) };
}

/** A MAC as saved boards keep it: lower case with colons; `null` when it is not one. */
export function normalizeMac(mac: string | null | undefined): string | null {
  const hex = (mac ?? "").replace(/[:\-_. ]/g, "");
  if (!/^[0-9a-fA-F]{12}$/.test(hex)) return null;
  return hex.toLowerCase().match(/../g)!.join(":");
}

/** A port the page was on that has just gone away. */
export interface LostPort {
  port: string;
  at: number;
  /** The saved board that was on it, if any. */
  board?: string;
}

/** How long the page waits for a board that left its port to show up on a new one. */
export const FOLLOW_WAIT_MS = 15_000;

/**
 * Which port the ESP page shows after a new list of ports. A board on its own USB
 * changes its port when it enters or leaves the bootloader (BOOT+RST), and the old
 * port often vanishes a poll before the new one appears: the page waits for it rather
 * than jumping to an unrelated port, then follows it (`hop`).
 */
export function followPort(
  s: {
    cur: string;
    seen: string[];
    lost: LostPort | null;
    boardOf: (port: string) => string | undefined;
  },
  ports: EspPort[],
  now: number,
): {
  port: string;
  lost: LostPort | null;
  hop: { from: string; to: string; board?: string } | null;
} {
  if (s.cur && ports.some((p) => p.name === s.cur)) return { port: s.cur, lost: null, hop: null };
  const lost: LostPort | null = !s.cur
    ? null
    : s.lost?.port === s.cur
      ? s.lost
      : { port: s.cur, at: now, board: s.boardOf(s.cur) };
  const esp = ports.filter((p) => p.adapter === "espressifUsb");
  // Before the first list every port looks new: that is no move.
  const fresh = s.seen.length ? esp.find((p) => !s.seen.includes(p.name)) : undefined;
  if (lost && fresh)
    return {
      port: fresh.name,
      lost: null,
      hop: { from: lost.port, to: fresh.name, board: lost.board },
    };
  if (lost && s.seen.length && now - lost.at < FOLLOW_WAIT_MS)
    return { port: s.cur, lost, hop: null };
  return { port: (esp[0] ?? ports[0])?.name ?? "", lost: null, hop: null };
}

/** A board's name as part of a file name: no characters Windows refuses. */
export function fileSafe(name: string) {
  return name.replace(/[\\/:*?"<>|]+/g, "-").trim() || "esp";
}
