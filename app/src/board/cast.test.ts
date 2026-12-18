import { describe, expect, it } from "vitest";
import { parse, toText, type Cast } from "./cast";

const sample = [
  '{"version": 2, "width": 80, "height": 24, "timestamp": 1765000000}',
  '[0.2, "o", "pi@garden-pi:~ $ "]',
  '[0.8, "o", "uname -m\\r\\n"]',
  '[1.0, "i", "x"]',
  "not json",
  '[1.3, "o", "aarch64\\r\\n"]',
].join("\n");

describe("asciicast v2", () => {
  it("reads the header and output events, skipping input and broken lines", () => {
    const c = parse(sample);
    expect([c.width, c.height]).toEqual([80, 24]);
    expect(c.events.map((e) => e[1])).toEqual(["pi@garden-pi:~ $ ", "uname -m\r\n", "aarch64\r\n"]);
    expect(c.events[2][0]).toBeCloseTo(1.3);
  });

  it("writes what it reads back", () => {
    const c: Cast = { width: 100, height: 30, events: [[0.5, "héllo"]] };
    const again = parse(toText(c, 1_765_000_000_000));
    expect(again).toEqual(c);
  });

  it("refuses a file that is not a recording", () => {
    expect(() => parse('{"version": 1}')).toThrow();
  });
});
