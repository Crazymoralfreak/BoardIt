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
export function useEspBoards(visible: boolean, everyMs = 3000) {
  const [ports, setPorts] = useState<EspPort[]>([]);
  const [saved, setSaved] = useState<SavedEsp[]>([]);
  const reloadSaved = useCallback(() => {
    void espApi
      .saved()
      .then(setSaved)
      .catch(() => {});
  }, []);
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
