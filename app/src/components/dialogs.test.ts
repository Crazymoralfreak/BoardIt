import { describe, expect, it } from "vitest";
import { answerDialog, ask, message, pendingDialogs } from "./dialogs";

describe("in-app dialogs", () => {
  it("queues questions and answers them in order", async () => {
    const a = ask("first?");
    const b = ask("second?", { kind: "warning" });
    expect(pendingDialogs().map((d) => d.text)).toEqual(["first?", "second?"]);
    answerDialog(true);
    answerDialog(false);
    await expect(a).resolves.toBe(true);
    await expect(b).resolves.toBe(false);
    expect(pendingDialogs()).toHaveLength(0);
  });

  it("a message has only OK and resolves when closed", async () => {
    const m = message("done");
    expect(pendingDialogs()[0]).toMatchObject({ text: "done", confirm: false });
    answerDialog(false);
    await expect(m).resolves.toBeUndefined();
  });
});
