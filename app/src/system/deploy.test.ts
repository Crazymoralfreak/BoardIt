import { describe, expect, it } from "vitest";
import ru from "../i18n/ru.json";
import en from "../i18n/en.json";
import type { PartDef, System } from "./api";
import { checklist, checklistLeft } from "./checklist";
import { gpioOf, i2cExpected, interfacesOf, needCommand, unitName, venvOf } from "./Deploy";
import { FINDING_HELP } from "./findingHelp";
import { GUIDES, guideKeys } from "./guides";
import { isBad, splitLines } from "./Journal";
import { TOUR } from "./Tour";
import systemPage from "./SystemPage.tsx?raw";
import panels from "./Panels.tsx?raw";
import inspector from "./Inspector.tsx?raw";
import check from "../../../crates/boardit-system/src/check.rs?raw";
import fix from "../../../crates/boardit-system/src/fix.rs?raw";

type Tree = { [k: string]: string | Tree };
const has = (tree: Tree, key: string) => {
  let node: string | Tree | undefined = tree;
  for (const part of key.split(".")) {
    if (typeof node !== "object") return false;
    node = node[part];
  }
  return typeof node === "string" && node.length > 0;
};

describe("guides", () => {
  it("have every text in both languages", () => {
    for (const g of GUIDES)
      for (const k of guideKeys(g)) {
        expect(has(ru as Tree, k), `ru ${k}`).toBe(true);
        expect(has(en as Tree, k), `en ${k}`).toBe(true);
      }
  });
  it("only point at guides that exist", () => {
    const ids = new Set(GUIDES.map((g) => g.id));
    for (const g of GUIDES) for (const s of g.see) expect(ids.has(s)).toBe(true);
    for (const h of Object.values(FINDING_HELP)) expect(ids.has(h.guide)).toBe(true);
    // Every <GuideButton id="..."> in the code names a guide.
    const code = [systemPage, panels].join("\n");
    for (const m of code.matchAll(/<GuideButton id="(\w+)"/g))
      expect(ids.has(m[1] as never)).toBe(true);
  });
});

describe("findings", () => {
  const codes = new Set(
    [...check.matchAll(/^\s+"([a-z0-9_]+)",\s*$/gm)]
      .map((m) => m[1])
      .filter((c) => c.includes("_")),
  );

  it("every finding the checks make has a why and a guide", () => {
    for (const c of codes) {
      expect(FINDING_HELP[c], c).toBeDefined();
      expect(has(ru as Tree, `system.why.${c}`), `ru ${c}`).toBe(true);
      expect(has(en as Tree, `system.why.${c}`), `en ${c}`).toBe(true);
    }
  });

  it("offers Fix exactly for what fix.rs repairs", () => {
    const list = fix.slice(fix.indexOf("FIXABLE"), fix.indexOf("];"));
    const fixable = new Set([...list.matchAll(/"([a-z0-9_]+)"/g)].map((m) => m[1]));
    const offered = new Set(
      Object.entries(FINDING_HELP)
        .filter(([, h]) => h.fix)
        .map(([c]) => c),
    );
    expect([...offered].sort()).toEqual([...fixable].sort());
  });
});

describe("tour", () => {
  it("lights up elements that are on the page, with texts", () => {
    const code = [systemPage, inspector].join("\n");
    for (const s of TOUR) {
      expect(code.includes(`data-tour="${s.target}"`), s.target).toBe(true);
      expect(has(ru as Tree, `tour.${s.key}.text`)).toBe(true);
      expect(has(en as Tree, `tour.${s.key}.title`)).toBe(true);
    }
  });
});

describe("journal", () => {
  it("keeps the unfinished line for the next piece", () => {
    const [a, rest] = splitLines("", "one\r\ntwo\nthr");
    expect(a).toEqual(["one", "two"]);
    expect(rest).toBe("thr");
    const [b, rest2] = splitLines(rest, "ee\n");
    expect(b).toEqual(["three"]);
    expect(rest2).toBe("");
  });
  it("marks tracebacks, exceptions and ESP panics", () => {
    expect(isBad("Traceback (most recent call last):")).toBe(true);
    expect(isBad("OSError: [Errno 121] Remote I/O error")).toBe(true);
    expect(isBad("Guru Meditation Error: Core  1 panic'ed (LoadProhibited)")).toBe(true);
    expect(isBad("Backtrace: 0x400d1234:0x3ffb1f00")).toBe(true);
    expect(isBad("Brownout detector was triggered")).toBe(true);
    expect(isBad("moisture 41 %, pump off")).toBe(false);
    expect(isBad("Errors: 0")).toBe(false);
  });
});

describe("deploy", () => {
  it("names a program's service in ASCII, the same every time", () => {
    const u = unitName("boardit/teplitsa/main.py", "Теплица", "n1");
    expect(u).toBe("boardit-teplitsa-n1");
    expect(u).toMatch(/^boardit-[a-z0-9-]+$/);
    // A system name with no ASCII letters still gives a valid, stable name.
    const v = unitName("boardit/-/main.py", "Теплица", "n2");
    expect(v).toMatch(/^boardit-s[0-9a-f]+-n2$/);
    expect(unitName("boardit/-/main.py", "Теплица", "n2")).toBe(v);
    const a = unitName("boardit/проверка-boardit/main.py", "Проверка BoardIt", "n1");
    const b = unitName("boardit/тест-boardit/main.py", "Тест BoardIt", "n1");
    expect(a).toMatch(/^boardit-boardit-[0-9a-f]+-n1$/);
    expect(a).not.toBe(b);
  });
  it("keeps the venv in the system's folder", () => {
    expect(venvOf("boardit/garden/main.py")).toBe("~/boardit/garden/.venv/bin/python");
  });
  it("tells how to install each kind of need", () => {
    expect(needCommand({ kind: "pip", name: "smbus2", module: "smbus2" })).toBe(
      "pip install smbus2",
    );
    expect(needCommand({ kind: "apt", name: "python3-gpiozero", module: "gpiozero" })).toBe(
      "sudo apt install python3-gpiozero",
    );
    expect(needCommand({ kind: "mip", name: "umqtt.simple", module: "umqtt" })).toContain(
      "mip.install",
    );
    expect(needCommand({ kind: "core", name: "arduino:avr", module: "" })).toBe(
      "arduino-cli core install arduino:avr",
    );
  });
  it("reads the interfaces a program uses", () => {
    expect(interfacesOf("from smbus2 import SMBus")).toEqual(["i2c"]);
    expect(interfacesOf("from mfrc522 import SimpleMFRC522")).toEqual(["spi"]);
    expect(interfacesOf("open('/sys/bus/w1/devices/28-x/w1_slave')")).toEqual(["onewire"]);
    expect(interfacesOf("from gpiozero import LED")).toEqual([]);
  });
});

// A small circuit: a Pi, a BME280 on I2C, a relay with a 12 V supply and a pump.
const pin = (id: string, kind: string, extra: object = {}) => ({
  id,
  label: id,
  kind,
  v: 3.3,
  side: "l",
  ...extra,
});
const DEFS = new Map<string, PartDef>(
  (
    [
      {
        id: "rpi5",
        sim: "controller",
        category: "board",
        controller: { lang: "python", ioV: 3.3, network: true },
        pins: [
          pin("GPIO17", "io"),
          pin("GPIO2", "io", { funcs: ["SDA"] }),
          pin("GND", "ground"),
          pin("5V", "power", { source: true, v: 5 }),
        ],
      },
      {
        id: "bme280",
        sim: "sensor",
        category: "input",
        i2c: [0x76],
        pins: [pin("VCC", "power"), pin("GND", "ground"), pin("SDA", "io", { funcs: ["SDA"] })],
      },
      {
        id: "relay",
        sim: "relay",
        category: "output",
        pins: [pin("VCC", "power"), pin("GND", "ground"), pin("IN", "io")],
      },
      {
        id: "psu-12v",
        sim: "source",
        category: "power",
        pins: [pin("+", "power", { source: true, v: 12 }), pin("-", "ground")],
      },
      {
        id: "pump",
        sim: "load",
        category: "output",
        pins: [pin("+", "power"), pin("-", "ground")],
      },
    ] as unknown as PartDef[]
  ).map((d) => [d.id, Object.assign({ name: d.id, nameRu: d.id, supplyMa: 0 }, d)]),
);
const node = (id: string, part: string, label: string) => ({
  id,
  part,
  label,
  x: 0,
  y: 0,
  rot: 0,
  props: {},
});
const SYS = {
  name: "Greenhouse",
  nodes: [
    node("n1", "rpi5", "Pi"),
    node("n2", "bme280", "Air"),
    node("n3", "relay", "Relay"),
    node("n4", "psu-12v", "PSU"),
    node("n5", "pump", "Pump"),
  ],
  wires: [
    { id: "w1", a: { node: "n1", pin: "GPIO2" }, b: { node: "n2", pin: "SDA" } },
    { id: "w2", a: { node: "n1", pin: "GPIO17" }, b: { node: "n3", pin: "IN" } },
  ],
  links: [],
  rules: [],
} as unknown as System;

describe("pre-power checklist", () => {
  const items = checklist(SYS, DEFS);
  const ids = items.map((i) => i.id);
  it("asks about what this circuit has", () => {
    expect(ids[0]).toBe("powerOff");
    expect(ids).toContain("relay:n3");
    expect(ids).toContain("ground:n4");
    expect(ids).toContain("mains12");
    expect(ids).toContain("diode");
    expect(ids).toContain("loads");
    expect(items.find((i) => i.id === "polarity")?.params?.parts).toContain("Air");
  });
  it("has a text for every item in both languages", () => {
    for (const i of items) {
      expect(has(ru as Tree, `system.checklist.${i.key}`), i.key).toBe(true);
      expect(has(en as Tree, `system.checklist.${i.key}`), i.key).toBe(true);
    }
  });
  it("counts what is left", () => {
    expect(checklistLeft(SYS, DEFS)).toBe(items.length);
    expect(checklistLeft({ ...SYS, checked: ["powerOff", "relay:n3"] }, DEFS)).toBe(
      items.length - 2,
    );
  });
  it("finds the board's GPIO and I2C sensors for the board check", () => {
    expect(gpioOf(SYS, "n1")).toEqual([2, 17]);
    expect(i2cExpected(SYS, DEFS, "n1")).toEqual([{ label: "Air", addr: 0x76 }]);
  });
});
