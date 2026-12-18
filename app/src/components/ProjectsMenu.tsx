import { useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { useT } from "../i18n";
import { loadProjects, newId, saveProjects, type Project } from "../projects";
import { panes, type LayoutNode } from "../workspace/layout";
import { useEscape } from "../ui/useEscape";

/** The projects dialog: save what is open now, open, edit, delete. */
export function ProjectsDialog({
  layout,
  openBoards,
  boardName,
  onOpen,
  onClose,
}: {
  layout: LayoutNode | null;
  openBoards: string[];
  boardName: (profileId: string) => string;
  onOpen: (p: Project) => void;
  onClose: () => void;
}) {
  const { t } = useT();
  useEscape(onClose);
  const [list, setList] = useState<Project[] | null>(null);
  const [edit, setEdit] = useState<Project | null>(null);

  useEffect(() => {
    void loadProjects().then(setList);
  }, []);

  const store = async (next: Project[]) => {
    setList(next);
    await saveProjects(next);
  };

  const fromNow = (): Project => {
    const boards = [...new Set([...panes(layout).map((p) => p.profileId), ...openBoards])].filter(
      (b) => b !== "virtual",
    );
    return { id: newId(), name: t("projects.newName"), boards, layout, commands: [], note: "" };
  };

  return (
    <div className="modal-backdrop">
      <div className="modal wide">
        <div className="row">
          <h2 className="grow">{t("projects.title")}</h2>
          <button className="primary" onClick={() => setEdit(fromNow())}>
            {t("projects.saveNow")}
          </button>
        </div>
        <p className="muted small">{t("projects.hint")}</p>
        {list && list.length === 0 && <p className="muted">{t("projects.none")}</p>}
        <table className="board-table">
          <tbody>
            {list?.map((p) => (
              <tr key={p.id}>
                <td>
                  <b>{p.name}</b>
                  <div className="muted small">{p.boards.map(boardName).join(", ") || "—"}</div>
                </td>
                <td className="muted small">
                  {t("projects.panes", { n: String(panes(p.layout).length) })}
                </td>
                <td className="actions">
                  <button className="primary" onClick={() => onOpen(p)}>
                    {t("projects.open")}
                  </button>
                  <button className="ghost" onClick={() => setEdit({ ...p, layout: p.layout })}>
                    ✎
                  </button>
                  <button
                    className="ghost"
                    onClick={async () => {
                      if (await ask(t("projects.deleteAsk", { name: p.name }), { kind: "warning" }))
                        void store(list.filter((x) => x.id !== p.id));
                    }}
                  >
                    🗑
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>

        {edit && (
          <div className="sys-card">
            <label>
              {t("projects.name")}
              <input
                value={edit.name}
                onChange={(e) => setEdit({ ...edit, name: e.target.value })}
              />
            </label>
            <p className="muted small">
              {t("projects.boards")}: {edit.boards.map(boardName).join(", ") || "—"} ·{" "}
              {t("projects.panes", { n: String(panes(edit.layout).length) })}
            </p>
            <button
              className="ghost"
              onClick={() => setEdit({ ...edit, ...{ boards: fromNow().boards, layout } })}
            >
              {t("projects.takeNow")}
            </button>
            <label>
              {t("projects.note")}
              <textarea
                rows={2}
                value={edit.note}
                onChange={(e) => setEdit({ ...edit, note: e.target.value })}
              />
            </label>
            <h4>{t("projects.commands")}</h4>
            {edit.commands.map((c, i) => (
              <div className="row" key={i}>
                <input
                  placeholder={t("projects.cmdName")}
                  value={c.name}
                  onChange={(e) =>
                    setEdit({
                      ...edit,
                      commands: edit.commands.map((x, j) =>
                        j === i ? { ...x, name: e.target.value } : x,
                      ),
                    })
                  }
                />
                <input
                  className="grow mono"
                  placeholder="python3 ~/app/main.py"
                  value={c.command}
                  onChange={(e) =>
                    setEdit({
                      ...edit,
                      commands: edit.commands.map((x, j) =>
                        j === i ? { ...x, command: e.target.value } : x,
                      ),
                    })
                  }
                />
                <button
                  className="ghost"
                  onClick={() =>
                    setEdit({ ...edit, commands: edit.commands.filter((_, j) => j !== i) })
                  }
                >
                  ✕
                </button>
              </div>
            ))}
            <button
              className="ghost"
              onClick={() =>
                setEdit({ ...edit, commands: [...edit.commands, { name: "", command: "" }] })
              }
            >
              + {t("projects.addCmd")}
            </button>
            <div className="row end">
              <button onClick={() => setEdit(null)}>{t("common.cancel")}</button>
              <button
                className="primary"
                disabled={!edit.name.trim()}
                onClick={() => {
                  const p = {
                    ...edit,
                    name: edit.name.trim(),
                    commands: edit.commands.filter((c) => c.command.trim()),
                  };
                  const rest = (list ?? []).filter((x) => x.id !== p.id);
                  void store([...rest, p].sort((a, b) => a.name.localeCompare(b.name)));
                  setEdit(null);
                }}
              >
                {t("common.save")}
              </button>
            </div>
          </div>
        )}
        <div className="row end">
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
      </div>
    </div>
  );
}
