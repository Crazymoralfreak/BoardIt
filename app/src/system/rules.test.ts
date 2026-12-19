import { describe, expect, it } from "vitest";
import { translate } from "../i18n/translate";
import type { Rule } from "./api";
import { describeRule } from "./Inspector";

const t = (k: string, p?: Record<string, string | number>) => translate("ru", k, p);
const label = (id: string) => ({ n2: "Почва", n3: "Лента", n4: "Считыватель" })[id] ?? id;

describe("rule text", () => {
  it("says the condition between the trigger and the actions", () => {
    const r: Rule = {
      id: "r1",
      node: "n1",
      name: "",
      when: { kind: "every", ms: 60000 },
      if: [
        { kind: "sensor", sensor: "n2", quantity: "moisture", above: null, below: 30 },
        { kind: "hours", from: 6, to: 22 },
      ],
      then: [
        { kind: "pwm", pin: "GPIO18", duty: 40 },
        { kind: "pixels", target: "n3", color: "#00ff00" },
      ],
    };
    const s = describeRule(r, label, t);
    expect(s).toContain("каждые 60 с");
    expect(s).toContain("если Почва");
    expect(s).toContain("< 30");
    expect(s).toContain("с 6 до 22 ч");
    expect(s).toContain("GPIO18: ШИМ 40 %");
    expect(s).toContain("Лента: цвет #00ff00");
  });
  it("names an unknown card", () => {
    const r: Rule = {
      id: "r2",
      node: "n1",
      name: "",
      when: { kind: "card", sensor: "n4", cards: ["A1B2C3D4"], other: true },
      then: [{ kind: "step", target: "n5", steps: 512 }],
    };
    expect(describeRule(r, label, t)).toBe(
      "Считыватель: чужая карта (не A1B2C3D4) → n5: 512 шагов",
    );
  });
});
