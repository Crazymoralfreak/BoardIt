import { useEffect, useRef } from "react";
import { errorOf } from "../api";
import type { Session } from "../session";
import { useBoardActions } from "../board/actions";
import type { Params } from "../board/api";

export interface RunRequest {
  session: Session;
  recipe: string;
  params?: Params;
  title: string;
  text?: string;
}

/** Runs one recipe asked for from outside a board view (the command palette), with the usual confirmation. */
export function RecipeRunner({
  req,
  onDone,
}: {
  req: RunRequest;
  onDone: (error: string | null, value: unknown) => void;
}) {
  const { run, dialogs } = useBoardActions(req.session);
  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    run(req.recipe, req.params ?? {}, { title: req.title, text: req.text }).then(
      (v) => onDone(null, v),
      (e) => onDone(errorOf(e).message, null),
    );
  }, [req, run, onDone]);
  return dialogs;
}
