import {
  useEffect,
  useReducer,
  useRef,
  useState,
  type DragEvent,
  type PointerEvent as RPointerEvent,
} from "react";
import { OverflowRow } from "../ui/OverflowRow";
import type { Profile } from "../api";
import { VIRTUAL_PROFILE, type Session } from "../session";
import { useT } from "../i18n";
import { viewDef, viewsFor } from "../views";
import {
  MAX_PANES,
  edgeAt,
  panes,
  type Edge,
  type LayoutNode,
  type PaneNode,
  type SplitNode,
} from "./layout";

/** What is dragged: a view of a board (from a toolbar tab or a pane's view button). */
export const DRAG_TYPE = "application/x-boardit-view";
export interface DragPayload {
  profileId: string;
  view: string;
}

export function startDrag(e: DragEvent, payload: DragPayload) {
  e.dataTransfer.setData(DRAG_TYPE, JSON.stringify(payload));
  e.dataTransfer.effectAllowed = "copyMove";
}

function readDrag(e: DragEvent): DragPayload | null {
  try {
    const text = e.dataTransfer.getData(DRAG_TYPE);
    return text ? (JSON.parse(text) as DragPayload) : null;
  } catch {
    return null;
  }
}

export interface WorkspaceProps {
  root: LayoutNode;
  focused: string;
  /** Open connections by profile id. */
  sessions: Map<string, Session>;
  profiles: Profile[];
  visible: boolean;
  onFocus: (paneId: string) => void;
  onChoose: (paneId: string, profileId: string, view: string) => void;
  onSplit: (paneId: string, edge: Edge, payload: DragPayload) => void;
  onClose: (paneId: string) => void;
  onRatio: (splitId: string, ratio: number) => void;
  onConnect: (profileId: string) => void;
  onReconnect: (session: Session) => void;
}

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Bar {
  split: SplitNode;
  /** The split's own box, in percent of the work area. */
  box: Rect;
}

/** Positions of panes and splitters, in percent of the work area. */
function place(node: LayoutNode, r: Rect, out: { panes: [PaneNode, Rect][]; bars: Bar[] }) {
  if (node.kind === "pane") {
    out.panes.push([node, r]);
    return;
  }
  out.bars.push({ split: node, box: r });
  if (node.dir === "row") {
    const w = r.w * node.ratio;
    place(node.a, { ...r, w }, out);
    place(node.b, { ...r, x: r.x + w, w: r.w - w }, out);
  } else {
    const h = r.h * node.ratio;
    place(node.a, { ...r, h }, out);
    place(node.b, { ...r, y: r.y + h, h: r.h - h }, out);
  }
}

const pct = (r: Rect) => ({
  left: `${r.x}%`,
  top: `${r.y}%`,
  width: `${r.w}%`,
  height: `${r.h}%`,
});

/**
 * Panes are absolutely placed in one flat list keyed by pane id, so splitting
 * or resizing never re-creates a pane: a terminal or a screen keeps running.
 */
export function Workspace(props: WorkspaceProps) {
  const area = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Bar | null>(null);
  const out = { panes: [] as [PaneNode, Rect][], bars: [] as Bar[] };
  place(props.root, { x: 0, y: 0, w: 100, h: 100 }, out);

  const move = (e: RPointerEvent) => {
    if (!drag || !area.current) return;
    const a = area.current.getBoundingClientRect();
    const { box, split } = drag;
    const ratio =
      split.dir === "row"
        ? (((e.clientX - a.left) / a.width) * 100 - box.x) / box.w
        : (((e.clientY - a.top) / a.height) * 100 - box.y) / box.h;
    props.onRatio(split.id, ratio);
  };

  return (
    <div
      ref={area}
      className={`workspace ${drag ? `dragging drag-${drag.split.dir}` : ""}`}
      hidden={!props.visible}
      onPointerMove={move}
      onPointerUp={() => setDrag(null)}
    >
      {out.panes.map(([p, r]) => (
        <div key={p.id} className="pane-slot" style={pct(r)}>
          <Pane {...props} pane={p} />
        </div>
      ))}
      {out.bars.map((bar) => {
        const { split, box } = bar;
        const style =
          split.dir === "row"
            ? { left: `${box.x + box.w * split.ratio}%`, top: `${box.y}%`, height: `${box.h}%` }
            : { top: `${box.y + box.h * split.ratio}%`, left: `${box.x}%`, width: `${box.w}%` };
        return (
          <div
            key={split.id}
            className={`splitter ${split.dir}`}
            style={style}
            role="separator"
            aria-orientation={split.dir === "row" ? "vertical" : "horizontal"}
            onPointerDown={(e) => {
              (e.target as HTMLElement).setPointerCapture(e.pointerId);
              setDrag(bar);
            }}
            onPointerMove={move}
            onPointerUp={() => setDrag(null)}
            onDoubleClick={() => props.onRatio(split.id, 0.5)}
          />
        );
      })}
    </div>
  );
}

function Pane(props: WorkspaceProps & { pane: PaneNode }) {
  const { t } = useT();
  const { pane, sessions, profiles, focused, root } = props;
  const [edge, setEdge] = useState<Edge | null>(null);
  const body = useRef<HTMLDivElement>(null);
  const session = pane.profileId ? sessions.get(pane.profileId) : undefined;
  // The board profile arrives after connecting: redraw the view list then.
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  useEffect(() => session?.onStateChange(redraw), [session]);
  const profile = profiles.find((p) => p.id === pane.profileId);
  const count = panes(root).length;
  const full = count >= MAX_PANES;
  const isFocused = focused === pane.id;

  const onDragOver = (e: DragEvent) => {
    if (!e.dataTransfer.types.includes(DRAG_TYPE) || !body.current) return;
    e.preventDefault();
    const next = edgeAt(body.current.getBoundingClientRect(), e.clientX, e.clientY);
    setEdge(full && next !== "center" ? "center" : next);
  };
  const onDrop = (e: DragEvent) => {
    const payload = readDrag(e);
    const where = edge;
    setEdge(null);
    if (!payload || !where) return;
    e.preventDefault();
    props.onSplit(pane.id, where, payload);
  };

  const connected = [...sessions.values()];

  return (
    <div
      className={`pane ${isFocused ? "focused" : ""}`}
      onPointerDownCapture={() => props.onFocus(pane.id)}
    >
      <div className="pane-bar">
        <select
          className="pane-board"
          value={pane.profileId}
          aria-label={t("work.board")}
          onChange={(e) => props.onChoose(pane.id, e.target.value, pane.view)}
        >
          <option value="">{t("work.chooseBoard")}</option>
          {sessions.has(VIRTUAL_PROFILE) && (
            <option value={VIRTUAL_PROFILE}>◇ {sessions.get(VIRTUAL_PROFILE)!.info.title}</option>
          )}
          {profiles.map((p) => (
            <option key={p.id} value={p.id}>
              {sessions.has(p.id) ? "● " : "○ "}
              {p.name}
            </option>
          ))}
        </select>
        <OverflowRow
          className="seg pane-views"
          grow
          moreTitle={t("work.moreViews")}
          items={viewsFor(session, pane.profileId === VIRTUAL_PROFILE).map((v) => ({
            key: v.id,
            active: pane.view === v.id,
            onSelect: () => props.onChoose(pane.id, pane.profileId, v.id),
            menu: (
              <>
                <span className="pane-view-icon">{v.icon}</span>
                {t(v.label)}
              </>
            ),
            node: (
              <button
                className={pane.view === v.id ? "on" : ""}
                title={t(v.label)}
                draggable={!!pane.profileId}
                onDragStart={(e) => startDrag(e, { profileId: pane.profileId, view: v.id })}
                onClick={() => props.onChoose(pane.id, pane.profileId, v.id)}
              >
                <span className="pane-view-icon">{v.icon}</span>
                <span className="pane-view-label">{t(v.label)}</span>
              </button>
            ),
          }))}
        />
        <span className="pane-tools">
          {session && (
            <span className="muted pane-info" title={session.info.address}>
              {t("session.info", {
                user: session.info.user,
                address: session.info.address,
                ms: session.info.connectMs,
              })}
            </span>
          )}
          <button
            className="ghost"
            title={t("work.splitRight")}
            aria-label={t("work.splitRight")}
            disabled={full}
            onClick={() =>
              props.onSplit(pane.id, "right", { profileId: pane.profileId, view: pane.view })
            }
          >
            ◫
          </button>
          <button
            className="ghost"
            title={t("work.splitDown")}
            aria-label={t("work.splitDown")}
            disabled={full}
            onClick={() =>
              props.onSplit(pane.id, "bottom", { profileId: pane.profileId, view: pane.view })
            }
          >
            ⊟
          </button>
          {count > 1 && (
            <button
              className="ghost"
              title={t("work.closePane")}
              aria-label={t("work.closePane")}
              onClick={() => props.onClose(pane.id)}
            >
              ✕
            </button>
          )}
        </span>
      </div>
      <div
        ref={body}
        className="pane-body"
        onDragOver={onDragOver}
        onDragLeave={() => setEdge(null)}
        onDrop={onDrop}
      >
        {session ? (
          <>
            {session.state === "closed" && (
              <div className="banner warn">
                <span>{session.expectReboot ? t("work.rebooting") : t("work.lost")}</span>
                <button className="primary" onClick={() => props.onReconnect(session)}>
                  {t("session.reconnect")}
                </button>
              </div>
            )}
            {(session.state === "open" || pane.view === "term") && (
              <div className="pane-view" key={`${session.info.id}-${pane.view}`}>
                {viewDef(pane.view).render({ session, active: props.visible })}
              </div>
            )}
          </>
        ) : profile ? (
          <div className="pane-empty">
            <p>{t("work.notConnected", { name: profile.name })}</p>
            <button className="primary" onClick={() => props.onConnect(profile.id)}>
              {t("common.connect")}
            </button>
          </div>
        ) : (
          <div className="pane-empty">
            <p>{t("work.empty")}</p>
            {connected.map((s) => (
              <button
                key={s.info.id}
                onClick={() => props.onChoose(pane.id, s.info.profileId, pane.view)}
              >
                {s.info.title}
              </button>
            ))}
          </div>
        )}
        {edge && <div className={`drop-zone ${edge}`} />}
      </div>
    </div>
  );
}
