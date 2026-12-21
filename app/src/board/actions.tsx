import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { listPlugins } from "./plugins";
import { boardApi, type FileMsg, type Params, type RecipeInfo, type StreamMsg } from "./api";

let recipes: Promise<Map<string, RecipeInfo>> | null = null;
const builtIn = () =>
  (recipes ??= boardApi.recipes().then((l) => new Map(l.map((r) => [r.id, r]))));

/** Built-in recipes, plus the user's plugins (read fresh: they change on disk). */
const recipeInfo = async () => {
  const map = await builtIn();
  const plugins = await listPlugins().catch(() => null);
  if (!plugins?.plugins.length) return map;
  const all = new Map(map);
  for (const p of plugins.plugins) all.set(p.id, p.recipe);
  return all;
};

/** sudo passwords the board accepted, per connection, for this run of the app only. */
const passwords = new Map<number, string>();

interface Ask {
  title: string;
  text?: string;
  danger: boolean;
  resolve: (ok: boolean) => void;
}

interface AskPassword {
  wrong: boolean;
  resolve: (pw: string | null) => void;
}

export interface RunOptions {
  /** What the confirmation says; changing recipes always ask. */
  title?: string;
  text?: string;
}

/**
 * Runs board recipes for a view: asks before anything that changes the board,
 * asks for the sudo password when the board wants one, and keeps it for the connection.
 */
export function useBoardActions(session: Session) {
  const { t } = useT();
  const [ask, setAsk] = useState<Ask | null>(null);
  const [askPw, setAskPw] = useState<AskPassword | null>(null);
  const id = session.info.id;

  const confirm = useCallback(
    (title: string, text: string | undefined, danger: boolean) =>
      new Promise<boolean>((resolve) => setAsk({ title, text, danger, resolve })),
    [],
  );

  const password = useCallback(
    (wrong: boolean) => new Promise<string | null>((resolve) => setAskPw({ wrong, resolve })),
    [],
  );

  const withPassword = useCallback(
    async <T,>(call: (pw: string | undefined) => Promise<T>): Promise<T | null> => {
      let pw = passwords.get(id);
      for (;;) {
        try {
          const v = await call(pw);
          if (pw) passwords.set(id, pw);
          return v;
        } catch (e) {
          const err = errorOf(e);
          if (err.kind !== "sudo_password" && err.kind !== "sudo_wrong") throw e;
          passwords.delete(id);
          const next = await password(err.kind === "sudo_wrong" || pw !== undefined);
          if (next === null) return null;
          pw = next;
        }
      }
    },
    [id, password],
  );

  const run = useCallback(
    async <T,>(recipe: string, params: Params = {}, opts: RunOptions = {}): Promise<T | null> => {
      const info = (await recipeInfo()).get(recipe);
      if (!info) throw new Error(recipe);
      if (info.risk !== "read") {
        const ok = await confirm(
          opts.title ?? t("board.confirmTitle"),
          opts.text,
          info.risk === "danger",
        );
        if (!ok) return null;
      }
      if (!info.sudo) return boardApi.run<T>(id, recipe, params);
      return withPassword((pw) => boardApi.run<T>(id, recipe, params, pw));
    },
    [confirm, id, t, withPassword],
  );

  const stream = useCallback(
    async (
      recipe: string,
      params: Params,
      on: (m: StreamMsg) => void,
      opts: RunOptions = {},
    ): Promise<number | null> => {
      const info = (await recipeInfo()).get(recipe);
      if (!info) throw new Error(recipe);
      if (info.risk !== "read") {
        const ok = await confirm(
          opts.title ?? t("board.confirmTitle"),
          opts.text,
          info.risk === "danger",
        );
        if (!ok) return null;
      }
      if (!info.sudo) return boardApi.stream(id, recipe, params, on);
      // A stream reports a wrong password only at its end: check sudo first.
      const ok = await withPassword((pw) =>
        boardApi.run(id, "sudo.check", {}, pw).then(() => true),
      );
      if (!ok) return null;
      return boardApi.stream(id, recipe, params, on, passwords.get(id));
    },
    [confirm, id, t, withPassword],
  );

  /** Stream a recipe's output into a local file (backups). */
  const toFile = useCallback(
    async (
      recipe: string,
      params: Params,
      path: string,
      on: (m: FileMsg) => void,
      opts: RunOptions = {},
    ): Promise<number | null> => {
      const info = (await recipeInfo()).get(recipe);
      if (!info) throw new Error(recipe);
      if (info.risk !== "read") {
        const ok = await confirm(
          opts.title ?? t("board.confirmTitle"),
          opts.text,
          info.risk === "danger",
        );
        if (!ok) return null;
      }
      if (!info.sudo) return boardApi.toFile(id, recipe, params, path, on);
      const ok = await withPassword((pw) =>
        boardApi.run(id, "sudo.check", {}, pw).then(() => true),
      );
      if (!ok) return null;
      return boardApi.toFile(id, recipe, params, path, on, passwords.get(id));
    },
    [confirm, id, t, withPassword],
  );

  const dialogs: ReactNode = (
    <>
      {ask && (
        <div className="modal-backdrop">
          <div className="modal">
            <h2>{ask.title}</h2>
            {ask.text && <p>{ask.text}</p>}
            {ask.danger && <p className="notice warn">{t("board.dangerNote")}</p>}
            <div className="row end">
              <button
                onClick={() => {
                  ask.resolve(false);
                  setAsk(null);
                }}
              >
                {t("common.cancel")}
              </button>
              <button
                className={ask.danger ? "danger" : "primary"}
                autoFocus
                onClick={() => {
                  ask.resolve(true);
                  setAsk(null);
                }}
              >
                {t("board.go")}
              </button>
            </div>
          </div>
        </div>
      )}
      {askPw && (
        <PasswordDialog
          wrong={askPw.wrong}
          user={session.info.user}
          onDone={(pw) => {
            askPw.resolve(pw);
            setAskPw(null);
          }}
        />
      )}
    </>
  );

  return { run, stream, toFile, dialogs };
}

/**
 * Runs a recipe the caller has already confirmed, asking for the sudo password through
 * `ask` when the board wants one (kept per connection like the views do).
 */
export async function runConfirmed<T>(
  id: number,
  recipe: string,
  params: Params,
  ask: (wrong: boolean) => Promise<string | null>,
): Promise<T | null> {
  const info = (await recipeInfo()).get(recipe);
  if (!info) throw new Error(recipe);
  if (!info.sudo) return boardApi.run<T>(id, recipe, params);
  let pw = passwords.get(id);
  for (;;) {
    try {
      const v = await boardApi.run<T>(id, recipe, params, pw);
      if (pw) passwords.set(id, pw);
      return v;
    } catch (e) {
      const err = errorOf(e);
      if (err.kind !== "sudo_password" && err.kind !== "sudo_wrong") throw e;
      passwords.delete(id);
      const next = await ask(err.kind === "sudo_wrong" || pw !== undefined);
      if (next === null) return null;
      pw = next;
    }
  }
}

export function PasswordDialog({
  wrong,
  user,
  onDone,
}: {
  wrong: boolean;
  user: string;
  onDone: (pw: string | null) => void;
}) {
  const { t } = useT();
  const [pw, setPw] = useState("");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  return (
    <div className="modal-backdrop">
      <form
        className="modal"
        onSubmit={(e) => {
          e.preventDefault();
          if (pw) onDone(pw);
        }}
      >
        <h2>{t("board.sudoTitle")}</h2>
        <p>{t("board.sudoText", { user })}</p>
        {wrong && <p className="notice warn">{t("board.sudoWrong")}</p>}
        <input
          ref={input}
          type="password"
          value={pw}
          autoComplete="off"
          onChange={(e) => setPw(e.target.value)}
        />
        <div className="row end">
          <button type="button" onClick={() => onDone(null)}>
            {t("common.cancel")}
          </button>
          <button className="primary" type="submit" disabled={!pw}>
            {t("board.go")}
          </button>
        </div>
      </form>
    </div>
  );
}
