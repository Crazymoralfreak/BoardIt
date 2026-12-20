import { describe, expect, it } from "vitest";

import type { EspPort, SavedEsp } from "./api";
import { distinctiveSerial, fileSafe, FOLLOW_WAIT_MS, followPort, locate, portOf } from "./saved";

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

describe("followPort", () => {
  const port = (name: string, adapter: EspPort["adapter"] = "espressifUsb"): EspPort =>
    ({ name, adapter, certain: adapter === "espressifUsb" }) as EspPort;
  const none = () => undefined;

  it("stays on a port that is still there", () => {
    const r = followPort(
      { cur: "COM13", seen: ["COM13"], lost: null, boardOf: none },
      [port("COM13")],
      0,
    );
    expect(r).toEqual({ port: "COM13", lost: null, hop: null });
  });

  it("waits when the port vanishes a poll before the new one appears, then follows", () => {
    const s0 = { cur: "COM13", seen: ["COM13", "COM14"], lost: null, boardOf: () => "aa" };
    const gone = followPort(s0, [port("COM14", "ch34x")], 1000);
    expect(gone.port).toBe("COM13");
    expect(gone.lost).toEqual({ port: "COM13", at: 1000, board: "aa" });
    const back = followPort(
      { cur: "COM13", seen: ["COM14"], lost: gone.lost, boardOf: none },
      [port("COM14", "ch34x"), port("COM18")],
      4000,
    );
    expect(back).toEqual({
      port: "COM18",
      lost: null,
      hop: { from: "COM13", to: "COM18", board: "aa" },
    });
  });

  it("gives up waiting after a while and picks an ESP port", () => {
    const lost = { port: "COM13", at: 0 };
    const r = followPort(
      { cur: "COM13", seen: ["COM14"], lost, boardOf: none },
      [port("COM14", "ch34x")],
      FOLLOW_WAIT_MS + 1,
    );
    expect(r).toEqual({ port: "COM14", lost: null, hop: null });
  });

  it("the first list is no move", () => {
    const r = followPort({ cur: "COM9", seen: [], lost: null, boardOf: none }, [port("COM13")], 0);
    expect(r).toEqual({ port: "COM13", lost: null, hop: null });
  });
});

describe("fileSafe", () => {
  it("keeps a plain name", () => expect(fileSafe("мой ESP")).toBe("мой ESP"));
  it("replaces what Windows refuses in a file name", () =>
    expect(fileSafe('теплица: "S3"/<1>')).toBe("теплица- -S3-1-"));
  it("never gives an empty name", () => expect(fileSafe(" ?* ")).toBe("-"));
  it("falls back when there is no name at all", () => expect(fileSafe("  ")).toBe("esp"));
});
