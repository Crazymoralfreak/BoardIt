import { useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, errorOf } from "../api";
import { useT } from "../i18n";
import { CodeEditor } from "./CodeEditor";

/** Edit a text file on the board. Saving goes through a temporary file, so a drop never cuts it. */
export function TextFileEditor({
  id,
  path,
  onClose,
}: {
  id: number;
  path: string;
  onClose: () => void;
}) {
  const { t } = useT();
  const [orig, setOrig] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dirty = orig !== null && text !== orig;

  useEffect(() => {
    api.readText(id, path).then(
      (v) => {
        setOrig(v);
        setText(v);
      },
      (e) => {
        const msg = errorOf(e).message;
        setError(
          msg.includes("too_big")
            ? t("editor.tooBig")
            : msg.includes("not_text")
              ? t("editor.notText")
              : msg,
        );
      },
    );
  }, [id, path, t]);

  const save = async () => {
    if (!dirty || saving) return;
    setSaving(true);
    try {
      await api.writeText(id, path, text);
      setOrig(text);
      setNote(t("editor.saved"));
    } catch (e) {
      setNote(errorOf(e).message);
    } finally {
      setSaving(false);
    }
  };

  const close = async () => {
    if (dirty && !(await ask(t("editor.dropChanges", { name }), { kind: "warning" }))) return;
    onClose();
  };

  return (
    <div className="modal-backdrop">
      <div className="modal wide editor-modal">
        <div className="row">
          <h3 className="grow mono">
            {path}
            {dirty && " •"}
          </h3>
          {note && <span className="muted small">{note}</span>}
          <button className="primary" disabled={!dirty || saving} onClick={() => void save()}>
            {t("editor.save")}
          </button>
          <button onClick={() => void close()}>{t("common.close")}</button>
        </div>
        {error ? (
          <p className="error">{error}</p>
        ) : orig === null ? (
          <p className="muted">{t("common.loading")}</p>
        ) : (
          <div className="editor-body">
            <CodeEditor
              docKey={path}
              value={orig}
              fileName={name}
              onChange={(v) => {
                setText(v);
                setNote(null);
              }}
              onSave={() => void save()}
            />
          </div>
        )}
      </div>
    </div>
  );
}
