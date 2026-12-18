import { describe, expect, it } from "vitest";
import { firedRules, togglePin, type Rule } from "./Scenarios";

const rule = (over: Partial<Rule> = {}): Rule => ({
  id: "r",
  pin: 27,
  edge: "falling",
  action: "toggle",
  arg: "",
  enabled: true,
  ...over,
});

describe("scenario rules", () => {
  it("fire on the chosen edge only", () => {
    const r = rule();
    expect(firedRules([r], { 27: 1 }, { "27": 0 })).toHaveLength(1);
    expect(firedRules([r], { 27: 0 }, { "27": 1 })).toHaveLength(0);
    expect(firedRules([rule({ enabled: false })], { 27: 1 }, { "27": 0 })).toHaveLength(0);
  });

  it("toggle the pin the list shows when none was picked", () => {
    expect(togglePin(rule())).toBe(17);
    expect(togglePin(rule({ arg: "22" }))).toBe(22);
  });
});
