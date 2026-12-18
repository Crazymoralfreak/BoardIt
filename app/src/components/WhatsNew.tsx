import { useEffect, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { useEscape } from "../ui/useEscape";

/** The changelog in the language of the interface; markdown headings and lists only. */
export function WhatsNew({ version, onClose }: { version: string; onClose: () => void }) {
  const { t } = useT();
  useEscape(onClose);
  const [text, setText] = useState("");
  useEffect(() => {
    api
      .changelog()
      .then(setText)
      .catch(() => {});
  }, []);

  const blocks: { kind: "h" | "li" | "p"; text: string }[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trimEnd();
    if (!line || line.startsWith("# ")) continue;
    if (line.startsWith("## ")) blocks.push({ kind: "h", text: line.slice(3) });
    else if (line.startsWith("- ")) blocks.push({ kind: "li", text: line.slice(2) });
    else if (blocks.length && /^\s/.test(raw)) blocks[blocks.length - 1].text += ` ${line.trim()}`;
    else blocks.push({ kind: "p", text: line });
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>{t("whatsNew.title", { version })}</h2>
        <div className="changelog">
          {blocks.map((b, i) =>
            b.kind === "h" ? (
              <h3 key={i}>{b.text}</h3>
            ) : b.kind === "li" ? (
              <li key={i}>{b.text}</li>
            ) : (
              <p key={i}>{b.text}</p>
            ),
          )}
        </div>
        <div className="row end">
          <button className="primary" onClick={onClose}>
            {t("whatsNew.ok")}
          </button>
        </div>
      </div>
    </div>
  );
}
