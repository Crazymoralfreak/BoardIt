import { describe, expect, it } from "vitest";
import {
  MAX_PANES,
  edgeAt,
  pane,
  panes,
  paneShowing,
  parseLayout,
  removePane,
  setRatio,
  splitAt,
  type LayoutNode,
} from "./layout";

describe("layout", () => {
  it("splits to the right and keeps order", () => {
    const a = pane("p1", "term");
    const b = pane("p1", "desk");
    const root = splitAt(a, a.id, "right", b);
    expect(root.kind).toBe("split");
    expect(panes(root).map((p) => p.view)).toEqual(["term", "desk"]);
  });

  it("splits to the top puts the new pane first", () => {
    const a = pane("p1", "term");
    const root = splitAt(a, a.id, "top", pane("p2", "files"));
    expect(panes(root).map((p) => p.profileId)).toEqual(["p2", "p1"]);
    expect(root.kind === "split" && root.dir).toBe("col");
  });

  it("center replaces the content", () => {
    const a = pane("p1", "term");
    const root = splitAt(a, a.id, "center", pane("p2", "tele"));
    expect(panes(root)).toHaveLength(1);
    expect(panes(root)[0]).toMatchObject({ id: a.id, profileId: "p2", view: "tele" });
  });

  it("refuses more than MAX_PANES", () => {
    let root: LayoutNode = pane("p", "v0");
    for (let i = 1; i < MAX_PANES + 2; i++) {
      root = splitAt(root, panes(root)[0].id, "right", pane("p", `v${i}`));
    }
    expect(panes(root)).toHaveLength(MAX_PANES);
  });

  it("removing a pane lifts its sibling", () => {
    const a = pane("p1", "term");
    const b = pane("p1", "desk");
    const c = pane("p1", "files");
    let root = splitAt(a, a.id, "right", b);
    root = splitAt(root, b.id, "bottom", c);
    root = removePane(root, b.id)!;
    expect(panes(root).map((p) => p.view)).toEqual(["term", "files"]);
    expect(removePane(a, a.id)).toBeNull();
  });

  it("clamps ratios and finds panes", () => {
    const a = pane("p1", "term");
    const root = splitAt(a, a.id, "right", pane("p1", "desk"));
    const moved = setRatio(root, root.id, 0.99);
    expect(moved.kind === "split" && moved.ratio).toBe(0.85);
    expect(paneShowing(root, "p1", "desk")?.view).toBe("desk");
    expect(paneShowing(root, "p2", "desk")).toBeUndefined();
  });

  it("parses saved layouts and rejects junk", () => {
    const a = pane("p1", "term");
    const root = splitAt(a, a.id, "right", pane("p1", "desk"));
    expect(parseLayout(JSON.stringify(root))).toEqual(root);
    expect(parseLayout("{bad")).toBeNull();
    expect(parseLayout('{"kind":"split","id":"x"}')).toBeNull();
    expect(parseLayout("")).toBeNull();
  });

  it("finds the nearest edge", () => {
    const r = { left: 0, top: 0, width: 100, height: 100 } as DOMRect;
    expect(edgeAt(r, 5, 50)).toBe("left");
    expect(edgeAt(r, 95, 50)).toBe("right");
    expect(edgeAt(r, 50, 3)).toBe("top");
    expect(edgeAt(r, 50, 97)).toBe("bottom");
    expect(edgeAt(r, 50, 50)).toBe("center");
  });
});
