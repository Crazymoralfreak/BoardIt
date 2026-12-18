import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { errorOf } from "../api";
import { useT } from "../i18n";
import { useEscape } from "../ui/useEscape";

interface BundleFile {
  name: string;
  text: string;
}

/** Collect logs, diagnostics and board state, show them, save them as a zip. */
export function SupportBundle({ onClose }: { onClose: () => void }) {
  const { t } = useT();
  useEscape(onClose);
  const [files, setFiles] = useState<BundleFile[] | null>(null);
  const [open, setOpen] = useState(0);
  const [skip, setSkip] = useState<Set<string>>(new Set());
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    invoke<BundleFile[]>("support_preview").then(setFiles, (e) => setNote(errorOf(e).message));
  }, []);

  const keep = files?.filter((f) => !skip.has(f.name)) ?? [];

  const store = async () => {
    const day = new Date().toISOString().slice(0, 10);
    const path = await save({
      defaultPath: `boardit-support-${day}.zip`,
      filters: [{ name: "Zip", extensions: ["zip"] }],
    });
    if (!path) return;
    try {
      await invoke("support_save", { path, files: keep });
      setNote(t("support.saved", { path }));
    } catch (e) {
      setNote(errorOf(e).message);
    }
  };

  return (
    <div className="modal-backdrop">
      <div className="modal wide support">
        <h2>{t("support.title")}</h2>
        <p className="muted small">{t("support.hint")}</p>
        {!files ? (
          <p>{note ?? t("support.collecting")}</p>
        ) : (
          <div className="support-body">
            <div className="support-files">
              {files.map((f, i) => (
                <label
                  key={f.name}
                  className={`check ${i === open ? "on" : ""}`}
                  onClick={() => setOpen(i)}
                >
                  <input
                    type="checkbox"
                    checked={!skip.has(f.name)}
                    onChange={(e) => {
                      const next = new Set(skip);
                      if (e.target.checked) next.delete(f.name);
                      else next.add(f.name);
                      setSkip(next);
                    }}
                  />
                  {f.name}
                  <span className="muted small"> {Math.ceil(f.text.length / 1024)} KB</span>
                </label>
              ))}
            </div>
            <pre className="log-box support-text">{files[open]?.text || t("support.empty")}</pre>
          </div>
        )}
        {note && files && <p className="notice">{note}</p>}
        <div className="row end">
          <button onClick={onClose}>{t("common.close")}</button>
          <button
            className="primary"
            disabled={!files || keep.length === 0}
            onClick={() => void store()}
          >
            {t("support.save")}
          </button>
        </div>
      </div>
    </div>
  );
}
