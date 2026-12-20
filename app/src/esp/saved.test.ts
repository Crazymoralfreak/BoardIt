import { describe, expect, it } from "vitest";

import type { EspPort, SavedEsp } from "./api";
import { distinctiveSerial, locate, portOf } from "./saved";

const port = (name: string, serial: string | null = null): EspPort => ({
  name,
  vid: 0x303a,
  pid: 0x1001,
  product: null,
  serial,
  adapter: "espressifUsb",
  certain: true,
});
const board = (id: string, ports: string[], usbSerials: string[] = []): SavedEsp => ({
  id,
  name: id,
  chip: "esp32S3",
  flashBytes: 0,
  usbSerials,
  ports,
  hosts: [],
  addedMs: 0,
});

describe("saved ESP boards", () => {
  it("ignores placeholder serial numbers", () => {
    expect(distinctiveSerial("123456")).toBe(false);
    expect(distinctiveSerial("00000000")).toBe(false);
    expect(distinctiveSerial(null)).toBe(false);
    expect(distinctiveSerial("AA:BB:CC:00:11:22")).toBe(true);
  });

  it("finds a board by its serial number on any port", () => {
    const a = board("a", ["COM5"], ["AA:BB:CC:00:11:22"]);
    const l = locate([a], [port("COM9", "AA:BB:CC:00:11:22")]);
    expect(l.byBoard.get("a")).toMatchObject({ sure: true, port: { name: "COM9" } });
  });

  it("falls back to the last port name, newest sighting first", () => {
    const a = board("a", ["COM13", "COM18"]);
    const b = board("b", ["COM14", "COM13"]);
    const l = locate([a, b], [port("COM13", "123456")]);
    expect(l.byPort.get("COM13")).toMatchObject({ sure: false, board: { id: "a" } });
    expect(l.byBoard.has("b")).toBe(false);
  });

  it("does not take a port whose serial names another board", () => {
    const a = board("a", ["COM7"]);
    const b = board("b", [], ["SERIAL-OF-B"]);
    const l = locate([a, b], [port("COM7", "SERIAL-OF-B")]);
    expect(l.byPort.get("COM7")?.board.id).toBe("b");
    expect(l.byBoard.has("a")).toBe(false);
  });

  it("gives a bound node the port its board is on now", () => {
    const a = board("a", ["COM5"], ["AA:BB:CC:00:11:22"]);
    const ports = [port("COM9", "AA:BB:CC:00:11:22")];
    const l = locate([a], ports);
    const names = ports.map((p) => p.name);
    expect(portOf({ port: "COM5", board: "a" }, l, names)).toEqual({ port: "COM9", online: true });
    expect(portOf({ port: "COM5", board: "x" }, l, names)).toEqual({ port: "COM5", online: false });
    expect(portOf({ port: "COM9" }, l, names)).toEqual({ port: "COM9", online: true });
  });
});
