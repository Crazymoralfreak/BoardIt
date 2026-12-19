import { useEffect, useRef } from "react";
import { basicSetup, EditorView } from "codemirror";
import { Compartment, EditorState } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { StreamLanguage } from "@codemirror/language";
import { python } from "@codemirror/lang-python";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { markdown } from "@codemirror/lang-markdown";
import { shell } from "@codemirror/legacy-modes/mode/shell";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { yaml } from "@codemirror/legacy-modes/mode/yaml";
import { properties } from "@codemirror/legacy-modes/mode/properties";
import { cpp } from "@codemirror/legacy-modes/mode/clike";
import { oneDark } from "@codemirror/theme-one-dark";

/** The language of a file, from its name. */
function languageFor(name: string) {
  const n = name.toLowerCase();
  const ext = n.includes(".") ? n.slice(n.lastIndexOf(".") + 1) : "";
  if (ext === "py") return python();
  if (["js", "mjs", "cjs", "ts", "tsx", "jsx"].includes(ext))
    return javascript({ typescript: ext.startsWith("ts") });
  if (ext === "json") return json();
  if (["ino", "c", "cc", "cpp", "h", "hpp"].includes(ext)) return StreamLanguage.define(cpp);
  if (ext === "md") return markdown();
  if (["sh", "bash"].includes(ext) || n.endsWith("bashrc") || n.endsWith("profile"))
    return StreamLanguage.define(shell);
  if (ext === "toml") return StreamLanguage.define(toml);
  if (["yaml", "yml"].includes(ext)) return StreamLanguage.define(yaml);
  if (
    ["txt", "conf", "cfg", "ini", "service", "timer", "env"].includes(ext) ||
    n.endsWith("config.txt")
  )
    return StreamLanguage.define(properties);
  return [];
}

const dark = () => {
  const t = document.documentElement.dataset.theme;
  return t ? t === "dark" : window.matchMedia("(prefers-color-scheme: dark)").matches;
};

/** CodeMirror 6, sized by its parent. `value` is read once per `docKey`. */
export function CodeEditor({
  docKey,
  value,
  fileName,
  onChange,
  onSave,
  wrap = false,
  readOnly = false,
  viewRef,
}: {
  docKey: string;
  value: string;
  fileName: string;
  onChange: (text: string) => void;
  onSave?: () => void;
  /** Long lines wrap instead of scrolling sideways. */
  wrap?: boolean;
  readOnly?: boolean;
  /** The editor itself, for the selection. */
  viewRef?: { current: EditorView | null };
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const opts = useRef({ wrap: new Compartment(), ro: new Compartment() });
  const cb = useRef({ onChange, onSave });
  useEffect(() => {
    cb.current = { onChange, onSave };
  });

  useEffect(() => {
    if (!host.current) return;
    const theme = new Compartment();
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          keymap.of([
            {
              key: "Mod-s",
              preventDefault: true,
              run: () => {
                cb.current.onSave?.();
                return true;
              },
            },
          ]),
          basicSetup,
          languageFor(fileName),
          theme.of(dark() ? oneDark : []),
          opts.current.wrap.of(wrap ? EditorView.lineWrapping : []),
          opts.current.ro.of(EditorState.readOnly.of(readOnly)),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) cb.current.onChange(u.state.doc.toString());
          }),
          EditorView.theme({
            "&": { height: "100%" },
            ".cm-scroller": { fontFamily: "var(--mono, monospace)" },
          }),
        ],
      }),
    });
    view.current = v;
    if (viewRef) viewRef.current = v;
    const fix = () => v.dispatch({ effects: theme.reconfigure(dark() ? oneDark : []) });
    window.addEventListener("boardit:theme", fix);
    return () => {
      window.removeEventListener("boardit:theme", fix);
      v.destroy();
      view.current = null;
      if (viewRef) viewRef.current = null;
    };
    // A new document for each docKey; value changes while typing are the editor's own.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [docKey, fileName]);

  useEffect(() => {
    view.current?.dispatch({
      effects: [
        opts.current.wrap.reconfigure(wrap ? EditorView.lineWrapping : []),
        opts.current.ro.reconfigure(EditorState.readOnly.of(readOnly)),
      ],
    });
  }, [wrap, readOnly]);

  return <div className="code-editor" ref={host} />;
}
