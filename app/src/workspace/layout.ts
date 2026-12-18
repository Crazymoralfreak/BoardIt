/**
 * The split layout of the work area: a binary tree of panes. Each pane shows
 * one view ("terminal", "screen", …) of one board, named by its profile id so
 * the layout survives reconnects and restarts.
 */

export type Dir = "row" | "col";
export type Edge = "left" | "right" | "top" | "bottom" | "center";

export interface PaneNode {
  kind: "pane";
  id: string;
  /** Saved board (profile id); empty = nothing chosen yet. */
  profileId: string;
  view: string;
}

export interface SplitNode {
  kind: "split";
  id: string;
  dir: Dir;
  /** Share of the first child, 0.15–0.85. */
  ratio: number;
  a: LayoutNode;
  b: LayoutNode;
}

export type LayoutNode = PaneNode | SplitNode;

export const MAX_PANES = 4;

let counter = 0;
export const newId = () => `n${Date.now().toString(36)}${(counter++).toString(36)}`;

export function pane(profileId: string, view: string): PaneNode {
  return { kind: "pane", id: newId(), profileId, view };
}

export function panes(node: LayoutNode | null): PaneNode[] {
  if (!node) return [];
  return node.kind === "pane" ? [node] : [...panes(node.a), ...panes(node.b)];
}

export function findPane(node: LayoutNode | null, id: string): PaneNode | undefined {
  return panes(node).find((p) => p.id === id);
}

/** The pane already showing this board and view, if any. */
export function paneShowing(
  node: LayoutNode | null,
  profileId: string,
  view: string,
): PaneNode | undefined {
  return panes(node).find((p) => p.profileId === profileId && p.view === view);
}

/** Replaces nodes top-down; a replaced node is not visited again. */
function map(node: LayoutNode, fn: (n: LayoutNode) => LayoutNode): LayoutNode {
  const out = fn(node);
  if (out !== node || out.kind === "pane") return out;
  const a = map(out.a, fn);
  const b = map(out.b, fn);
  return a === out.a && b === out.b ? out : { ...out, a, b };
}

export function updatePane(
  root: LayoutNode,
  id: string,
  change: (p: PaneNode) => PaneNode,
): LayoutNode {
  return map(root, (n) => (n.kind === "pane" && n.id === id ? change(n) : n));
}

export function setRatio(root: LayoutNode, splitId: string, ratio: number): LayoutNode {
  const r = Math.min(0.85, Math.max(0.15, ratio));
  return map(root, (n) => (n.kind === "split" && n.id === splitId ? { ...n, ratio: r } : n));
}

/**
 * Puts `incoming` next to the pane `targetId` on `edge`; "center" replaces the
 * target's content instead. Refused (returns the root as is) past MAX_PANES.
 */
export function splitAt(
  root: LayoutNode,
  targetId: string,
  edge: Edge,
  incoming: PaneNode,
): LayoutNode {
  if (edge === "center") {
    return updatePane(root, targetId, (p) => ({
      ...p,
      profileId: incoming.profileId,
      view: incoming.view,
    }));
  }
  if (panes(root).length >= MAX_PANES) return root;
  const dir: Dir = edge === "left" || edge === "right" ? "row" : "col";
  const first = edge === "left" || edge === "top";
  return map(root, (n) => {
    if (n.kind !== "pane" || n.id !== targetId) return n;
    return {
      kind: "split",
      id: newId(),
      dir,
      ratio: 0.5,
      a: first ? incoming : n,
      b: first ? n : incoming,
    };
  });
}

/** Removes a pane; its sibling takes the place of the split. Null when it was the last. */
export function removePane(root: LayoutNode, id: string): LayoutNode | null {
  if (root.kind === "pane") return root.id === id ? null : root;
  if (root.a.kind === "pane" && root.a.id === id) return root.b;
  if (root.b.kind === "pane" && root.b.id === id) return root.a;
  const a = removePane(root.a, id);
  const b = removePane(root.b, id);
  if (a === null) return b;
  if (b === null) return a;
  return a === root.a && b === root.b ? root : { ...root, a, b };
}

/** Parses a saved layout; anything broken becomes null. */
export function parseLayout(text: string): LayoutNode | null {
  if (!text) return null;
  try {
    const node = JSON.parse(text) as LayoutNode;
    return valid(node) ? node : null;
  } catch {
    return null;
  }
}

function valid(n: unknown, depth = 0): n is LayoutNode {
  if (!n || typeof n !== "object" || depth > 6) return false;
  const x = n as Record<string, unknown>;
  if (x.kind === "pane")
    return (
      typeof x.id === "string" && typeof x.profileId === "string" && typeof x.view === "string"
    );
  if (x.kind === "split")
    return (
      typeof x.id === "string" &&
      (x.dir === "row" || x.dir === "col") &&
      typeof x.ratio === "number" &&
      valid(x.a, depth + 1) &&
      valid(x.b, depth + 1)
    );
  return false;
}

/** Edge of a rectangle the pointer is nearest to; the middle third is "center". */
export function edgeAt(rect: DOMRect, x: number, y: number): Edge {
  const fx = (x - rect.left) / rect.width;
  const fy = (y - rect.top) / rect.height;
  if (fx > 0.3 && fx < 0.7 && fy > 0.3 && fy < 0.7) return "center";
  const dists: [Edge, number][] = [
    ["left", fx],
    ["right", 1 - fx],
    ["top", fy],
    ["bottom", 1 - fy],
  ];
  dists.sort((p, q) => p[1] - q[1]);
  return dists[0][0];
}
